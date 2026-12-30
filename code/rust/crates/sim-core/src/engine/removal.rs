//! Removal and wipes (engine.py's "removal" section): legal targets, removing a permanent (with protection, ward and
//! taxes), enters-the-battlefield removal and Auras that lock their target, board wipes.

use crate::ai;
use crate::cardcode;
use crate::cards::{Colors, Types};
use crate::engine::life::{check_state, gain, lose_life};
use crate::engine::mana::can_pay;
use crate::engine::repl;
use crate::engine::values::*;
use crate::engine::zones::*;
use crate::flow::Res;
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{Ctx, Game};
use crate::sym::{Sym, intern};
use crate::tag::Tag;

/// a planeswalker that is no creature
fn walker_only(g: &Game, m: PermId) -> bool {
    !g.is_creature(m) && crate::engine::values::ptypes(g, m).has(Types::PLANESWALKER)
}

fn dmg_amount(kind: &str, prefix: &str) -> Option<i32> {
    kind.strip_prefix(prefix).and_then(|x| x.parse().ok())
}

/// the lands an Aura of this `rem` kind may enchant: Song of the Dryads ("enchant permanent") and Imprisoned in the Moon
/// ("creature, land, or planeswalker") any land, Encrust ("artifact or creature") an artifact land
pub fn aura_reaches_land(g: &Game, kind: &str, m: PermId) -> bool {
    match kind {
        "forest" | "moon" => true,
        "encrust" => is_artifact_perm(g, m),
        _ => false,
    }
}

/// Does target kind `tgt` (the `tgt` tag) take permanent m, which is a `ty` (`values::ptypes`)? The one reading of
/// "what may this aim at" for the AI and a person.
pub fn takes(g: &Game, tgt: &str, m: PermId, ty: Types) -> bool {
    let (cre, art) = (ty.has(Types::CREATURE), ty.has(Types::ARTIFACT));
    let (ench, walker) = (ty.has(Types::ENCHANTMENT), ty.has(Types::PLANESWALKER));
    let flier = || cre && (g.perm(m).fly || crate::dsl::has_kw(g, m, "flying"));
    if let Some((one, rest)) = tgt.split_once('|') {
        return takes(g, one, m, ty) || takes(g, rest, m, ty); // a modal spell: what any of its modes takes
    }
    match tgt {
        "p" => true,
        "nl" => !ty.has(Types::LAND), // neither a land nor a creature standing in for one
        "blue" => colors_of(g, m).has('U'),
        "cp" => cre || walker,
        "pw" => walker,
        "en" => ench,
        "al" => art || ty.has(Types::LAND),
        "nbl" => ty.has(Types::LAND) && !g.perm(m).cd.is_some_and(|c| g.db.get(c).basic),
        "cap" => cre || art || walker,
        "ce" => cre || ench,
        "cep" => cre || ench || walker,
        "a" => art,
        "cna" => cre && !art,
        "ae" => art || ench,
        "ac" => cre || art,
        "ace" => cre || art || ench,
        "c1" => cre && (crate::engine::values::epow(g, m) <= 1 || etgh(g, m) <= 1), // Warping Wail
        "fe" => ench || flier(),                                                    // Crushing Canopy
        "fa" => art || flier(),                                                     // Glorious Decay
        "fae" => art || ench || flier(),                                            // Carnivorous Canopy
        _ => cre,
    }
}

/// q's lands, listed apart from q's permanents, that a removal of target kind `tgt` can reach: a creature land, a land
/// the kind takes (any for "permanent", an artifact land for an artifact, ...), an artifact land for a removal that
/// may destroy an artifact too (`alsoart`), and what a land Aura of this `kind` may enchant
pub fn reached_lands<'a>(
    g: &'a Game,
    q: PlayerId,
    kind: &'a str,
    tgt: &'a str,
    alsoart: bool,
) -> impl Iterator<Item = PermId> + 'a {
    let pl = g.player(q);
    pl.lands.iter().copied().filter(move |&l| {
        !pl.perms.contains(&l) && {
            let ty = crate::engine::values::ptypes(g, l);
            g.is_land_creature(l)
                || takes(g, tgt, l, ty)
                || alsoart && ty.has(Types::ARTIFACT)
                || aura_reaches_land(g, kind, l)
        }
    })
}

/// the opposing permanents p may target with removal of this kind (`tgt`: which permanent types). Python's
/// `legal_targets`.
pub fn legal_targets(g: &Game, p: PlayerId, kind: &str, tgt: &str, mv4: bool, spell: Option<CardId>) -> Vec<PermId> {
    targets_of(g, p, kind, tgt, mv4, spell, false, false)
}

/// `legal_targets` for a spell that is past paying (a copy, or one whose targets are changed): its X is what it is,
/// not what p could pay
pub fn targets_past_cost(g: &Game, p: PlayerId, kind: &str, tgt: &str, mv4: bool, spell: CardId) -> Vec<PermId> {
    targets_of(g, p, kind, tgt, mv4, Some(spell), true, false)
}

/// is `legal_targets` not empty? (it stops at the first: asked of every removal card in a hand, each time it could be
/// cast)
pub fn has_legal_target(g: &Game, p: PlayerId, kind: &str, tgt: &str, mv4: bool, spell: Option<CardId>) -> bool {
    !targets_of(g, p, kind, tgt, mv4, spell, false, true).is_empty()
}

/// `legal_targets`; `paid`: `spell`'s own cost has been paid (its enters trigger is being aimed), so a ward only has to
/// be paid on top
#[allow(clippy::too_many_arguments)]
fn targets_of(
    g: &Game,
    p: PlayerId,
    kind: &str,
    tgt: &str,
    mv4: bool,
    spell: Option<CardId>,
    paid: bool,
    first: bool,
) -> Vec<PermId> {
    let mut res = vec![];
    let st = spell.map(|s| g.db.get(s));
    let stag = |t: Tag| st.is_some_and(|s| s.tag(t));
    let allowed = crate::dsl::Allowed::new(g, spell); // (once for the spell, not for each permanent)
    for q in g.opps(p) {
        // lands are listed apart
        let lands = reached_lands(g, q, kind, tgt, stag(Tag::Alsoart));
        for m in g.player(q).perms.iter().copied().chain(lands) {
            let is_c = g.is_creature(m);
            let cd = g.perm(m).cd.map(|c| g.db.get(c));
            let ty = crate::engine::values::ptypes(g, m);
            let art = ty.has(Types::ARTIFACT);
            // Abrade and the like: the other mode destroys an artifact, which need be no creature
            let destroy_art = stag(Tag::Alsoart) && art && !is_c;
            let ok = takes(g, tgt, m, ty) || aura_reaches_land(g, kind, m) && ty.has(Types::LAND);
            if tgt == "blue" && !colors_of(g, m).has('U') {
                continue;
            }
            if tgt == "fa" && !art && etgh(g, m) > 4 {
                continue; // Glorious Decay deals a flier 4 damage: cast at one it kills
            }
            if stag(Tag::Nonblack) && colors_of(g, m).has('B') {
                continue;
            }
            if stag(Tag::Evil) && !(ty.has(Types::ENCHANTMENT) || (is_c && etgh(g, m) >= 4)) {
                continue;
            }
            if stag(Tag::Verdict) && !g.in_combat.contains(&m) {
                continue;
            }
            if LOCK_KINDS.contains(&kind) && !g.auras.is_empty() && cardcode::lock_factor(g, m) < 1.0 {
                continue;
            }
            if let (Some(s), Some(_), Some(spell)) = (st, cd, spell) {
                if &*s.name == "Fatal Push" && crate::engine::values::mana_value(g, m) > 2 && !cardcode::revolt(g, p) {
                    continue;
                }
                if &*s.name == "Lay Down Arms"
                    && crate::engine::values::mana_value(g, m) > crate::impls::bulk_white::plains(g, p)
                {
                    continue; // mana value at most the Plains you control
                }
                if &*s.name == crate::impls::t6_redirects::MARCH
                    && !paid
                    && !crate::impls::t6_redirects::march_payable(
                        g,
                        p,
                        spell,
                        crate::engine::values::mana_value(g, m) as i32,
                    )
                {
                    continue; // X is its mana value: more than can be paid
                }
                if &*s.name == "Depressurize" && crate::engine::values::epow(g, m) > 3 {
                    continue; // -3/-0 must leave it at 0 power or less
                }
                if &*s.name == "Bloodchief's Thirst"
                    && crate::engine::values::mana_value(g, m) > 2
                    && !{
                        let (gn, pips) = crate::engine::mana::cost_of_with(g, p, spell, 2, "BB");
                        crate::engine::mana::can_pay_spell(g, p, spell, gn, &pips, false)
                    }
                {
                    continue;
                }
            }
            if !destroy_art && (!ok || !allowed.takes(g, p, m)) {
                continue;
            }
            if untargetable(g, m) {
                continue; // (asked after the types: it reads every static on the battlefield)
            }
            if g.perm(m).token && st.is_some_and(|s| &*s.name == "Skyclave Apparition") {
                continue; // "nonland, nontoken permanent"
            }
            if mv4 && crate::engine::values::mana_value(g, m) > 4 {
                continue;
            }
            // (a permanent that lost its abilities has none of its card's wards)
            let own = cd.filter(|_| !g.perm(m).neutered);
            if let (Some(d), Some(s)) = (own, st)
                && d.ward > 0
                && !(if paid {
                    can_pay(g, p, d.ward, "", false)
                } else {
                    can_pay(g, p, s.generic + d.ward, &s.pips, false)
                })
            {
                continue;
            }
            if own.is_some_and(|d| d.tag(Tag::Sauron)) && ward_legends(g, p).is_empty() {
                continue; // ward: sacrifice a legend
            }
            if crate::impls::t12_kaalia_sythis::ward_blocks(g, p, m) {
                continue; // --- Tiers 1/2 (kaalia-sythis): Valgavoth's ward (sacrifice three nonland permanents)
            }
            if crate::engine::ward::sac_ward_blocks(g, p, m) {
                continue; // Ward—Sacrifice N permanents (Emrakul, the Exigent Doom): p has fewer than N to give
            }
            if crate::impls::fullauto_fixes::mv_ward_blocks(g, p, m) {
                continue; // Ulamog's Dreadsire's ward: p has nothing with mana value 1 or more to sacrifice
            }
            if let Some(s) = st
                && (protected_from(g, m, s.colors) || crate::impls::tymna_cards::hexproof_from(g, m, s.colors))
            {
                continue;
            }
            // damage is aimed where it kills: a creature's toughness, or a planeswalker's loyalty
            let walker = !is_c && ty.has(Types::PLANESWALKER);
            // (what a modal spell's other mode takes it may destroy instead: Rip Apart's artifact or enchantment)
            let other_mode = tgt.split_once('|').is_some_and(|(_, rest)| takes(g, rest, m, ty));
            if let Some(n) = dmg_amount(kind, "dmg").filter(|_| !destroy_art && !other_mode)
                && (match crate::impls::t3_aurelia::gisela_scale(g, q, n) {
                    n if walker => g.perm(m).loyalty.unwrap_or(0) > n,
                    n => !is_c || etgh(g, m) > n,
                } || repl::no_damage(g, m))
            {
                continue; // (Gisela, Blade of Goldnight changes the damage)
            }
            if let Some(n) = dmg_amount(kind, "shrink")
                && (!is_c || etgh(g, m) > n)
            {
                continue;
            }
            if kind == "zero" && (!is_c || etgh(g, m) - g.perm(m).tgh > 0) {
                continue; // base 0/0: dies unless pumped
            }
            if stag(Tag::Newonly) && !entered_since_last_turn(g, p, m) {
                continue;
            }
            if (kind == "destroy" || kind.starts_with("dmg") && !walker) && indestructible(g, m) {
                continue;
            }
            res.push(m);
            if first {
                return res;
            }
        }
    }
    res
}

/// actor removes m (kind: 'destroy', 'exile', 'bounce', 'tuck', 'top', 'dmgN', 'shrinkN', 'zero', a lock ...) with
/// spell, if any. Python's `apply_removal`.
pub fn apply_removal(g: &mut Game, actor: Option<PlayerId>, m: PermId, kind: &str, spell: Option<CardId>) -> Res {
    g.keep_object(|g| remove_one(g, actor, m, kind, spell, true))
}

// (whether the effect targets is an argument all the way down: a dies trigger that resolves inside a wipe targets as
// usual, so nothing nested may inherit it)

/// `apply_removal` for an effect that targets nothing ("each creature", damage dealt back): no hexproof, shroud or
/// ward, nothing "becomes the target", and nothing to redirect
pub fn apply_removal_each(g: &mut Game, actor: Option<PlayerId>, m: PermId, kind: &str, spell: Option<CardId>) -> Res {
    g.keep_object(|g| remove_one(g, actor, m, kind, spell, false))
}

fn remove_one(
    g: &mut Game,
    actor: Option<PlayerId>,
    m: PermId,
    kind: &str,
    spell: Option<CardId>,
    targets: bool,
) -> Res {
    let owner = g.perm(m).owner;
    let mut kind: Sym = intern(kind);
    if let (Some(n), Some(a)) = (dmg_amount(kind, "dmg"), actor)
        && a != owner
    {
        // Fiery Emancipation: triple damage (--- Tiers 4/5 (winota): Angrath's Marauders: double)
        let k = crate::engine::combat::fiery(g, a);
        if k > 1 {
            kind = intern(&format!("dmg{}", n.saturating_mul(k)));
        }
    }
    if let Some(n) = dmg_amount(kind, "dmg")
        && crate::engine::life::stagger_mult(g, owner) > 1
    {
        kind = intern(&format!("dmg{}", n.saturating_mul(2))); // Lightning, Army of One: damage to its victim's permanents is doubled
    }
    if let Some(n) = dmg_amount(kind, "dmg")
        && crate::impls::t3_aurelia::gisela_scale(g, owner, n) != n
    {
        kind = intern(&format!("dmg{}", crate::impls::t3_aurelia::gisela_scale(g, owner, n))); // Gisela
    }
    if !g.perm(m).on_bf || g.perm(m).phased || (targets && untargetable(g, m)) {
        return Ok(());
    }
    if let Some(a) = actor.filter(|&a| a != owner && targets) {
        crate::engine::ward::became_target(g, a, m)?; // Tenured Concocter, Cactarantula
    }
    let aimed = targets && !matches!(kind, "edict" | "wipe");
    if aimed && crate::impls::t6_copies::image_targeted(g, m)? && !g.perm(m).on_bf {
        return Ok(()); // --- card-models-2: a Phantasmal Image that became the target is sacrificed
    }
    if (kind == "destroy" || kind.starts_with("dmg") && !walker_only(g, m)) && indestructible(g, m) {
        if targets
            && let Some(a) = actor.filter(|&a| a != owner)
            && !crate::engine::ward::ward_cost(g, a, m)?
        {
            return Ok(());
        }
        if g.perm(m).ability_name(&g.db) == "Smaug the Impenetrable"
            && let Some(n) = dmg_amount(kind, "dmg")
            && !repl::no_damage(g, m)
            && !repl::tajic_prevents(g, m)
            && (!targets || actor.is_none_or(|a| a == owner) || crate::engine::ward::ward_cost(g, actor.unwrap(), m)?)
        {
            crate::impls::smaug::impenetrable_damaged(g, m, n)?;
        }
        if let Some(n) = dmg_amount(kind, "dmg") {
            let by = g.rem_src;
            let actual = crate::engine::life::creature_damage(g, actor.unwrap_or(owner), by, m, n);
            crate::impls::shelob::damaged(g, by, m, actual);
        }
        crate::glog!(g, "    {} ({}) is indestructible", g.perm(m).name, g.player(owner).name);
        return Ok(());
    }
    if ai::protect_response_for(g, owner, m, kind, actor, spell, targets)? {
        crate::glog!(g, "    {} protects {}", g.player(owner).name, g.perm(m).name);
        crate::holdstats::protected(g, owner, m);
        return Ok(());
    }
    apply_removal_rest_for(g, actor, m, kind, spell, targets)
}

/// --- phase4-search-b: actor's removal of m once its owner has not protected it: ward, then the removal itself (the
/// second half of `apply_removal`, also a protection playout's "let it resolve")
pub fn apply_removal_rest(g: &mut Game, actor: Option<PlayerId>, m: PermId, kind: Sym, spell: Option<CardId>) -> Res {
    apply_removal_rest_for(g, actor, m, kind, spell, true)
}

/// `apply_removal_rest` for an effect that targets `m` (`targets`) or does not (`apply_removal_each`)
pub fn apply_removal_rest_for(
    g: &mut Game,
    actor: Option<PlayerId>,
    m: PermId,
    kind: Sym,
    spell: Option<CardId>,
    targets: bool,
) -> Res {
    let owner = g.perm(m).owner;
    if !g.perm(m).on_bf {
        return Ok(());
    }
    // ward: any spell or ability an opponent controls that targets m (`ward::pay_ward`)
    if let Some(a) = actor.filter(|&a| a != owner && targets)
        && !crate::engine::ward::ward_cost(g, a, m)?
    {
        return Ok(());
    }
    // (the costs of targeting a permanent; "whenever damage is dealt to it" applies to what does not target too)
    let taxed = targets || g.perm(m).ability_name(&g.db) == "Phyrexian Obliterator";
    if g.perm(m).cd.is_some()
        && spell.is_some()
        && actor != Some(owner)
        && taxed
        && !cardcode::removal_taxes(g, actor, m, kind)?
    {
        return Ok(());
    }
    if kind.starts_with("dmg") && repl::no_damage(g, m) {
        crate::glog!(g, "    the damage to {} is prevented", g.perm(m).name);
        return Ok(());
    }
    if kind.starts_with("dmg") && repl::tajic_prevents(g, m) {
        crate::glog!(g, "    damage to {} is prevented (Tajic)", g.perm(m).name);
        return Ok(());
    }
    crate::glog!(g, "    {} ({}) is removed: {}", g.perm(m).name, g.player(owner).name, kind);
    if let Some(n) = dmg_amount(kind, "dmg") {
        let by = g.rem_src;
        let actual = crate::engine::life::creature_damage(g, actor.unwrap_or(owner), by, m, n);
        crate::impls::shelob::damaged(g, by, m, actual);
        crate::impls::t0_giada::damaged(g, m, n)?; // Metropolis Reformer
        crate::impls::smaug::impenetrable_damaged(g, m, n)?;
    }
    g.last_removed = Some((g.perm(m).cd, owner, kind, actor));
    if let Some(a) = actor {
        crate::t6stats::removal_hit(g, a, spell, owner);
        crate::holdstats::removal_hit(g, a, m, spell);
    }
    if kind == "exile"
        && let Some(src) = g.rem_src
        && card_name(g, src) == Some("Skyclave Apparition")
    {
        // its owner gets an Illusion when the Apparition leaves
        let cd = g.perm(m).phys.or(g.perm(m).cd); // the card in exile (a Clone there, whatever it copied)
        cardcode::apparition_note(g, src, cd, owner);
    }
    let name = g.perm(m).name;
    *g.player_mut(owner).lost_names.entry(name).or_insert(0) += 1;
    if pval(g, m) >= 5.0 {
        g.player_mut(owner).stat("threats_lost", 1);
    }
    let (power, mv, tgh) = (epow(g, m), crate::engine::values::mana_value(g, m), g.perm(m).tgh);
    let st = spell.map(|s| g.db.get(s).tags.clone()).unwrap_or_default();
    if let Some(n) = dmg_amount(kind, "dmg").filter(|_| walker_only(g, m)) {
        // damage to a planeswalker is loyalty lost (CR 120.3c): at none it goes to the graveyard
        let l = (g.perm(m).loyalty.unwrap_or(0) - n).max(0);
        g.perm_mut(m).loyalty = Some(l);
        if l == 0 {
            if st.has(Tag::Exiledie) { exile_perm(g, m)? } else { die(g, m, "sba")? }
        }
    } else if st.has(Tag::Exiledie) && (kind == "destroy" || kind.starts_with("dmg") || kind.starts_with("shrink")) {
        exile_perm(g, m)?; // Scorching Dragonfire: exiled instead of dying
    } else if let Some(n) = dmg_amount(kind, "shrink") {
        if etgh(g, m) <= n {
            die(g, m, "sba")?; // -X/-X: toughness 0, no regeneration
        }
    } else if kind == "zero" {
        if etgh(g, m) - g.perm(m).tgh <= 0 {
            die(g, m, "sba")?; // Multiply by Zero: base 0/0 (counters still count)
        }
    } else if kind == "destroy" || kind.starts_with("dmg") {
        g.noregen = st.has(Tag::Noregen);
        let prev = std::mem::replace(&mut g.destroyer, actor); // Karmic Justice: who destroyed it
        let r = die(g, m, "destroy");
        g.noregen = false;
        g.destroyer = prev;
        r?;
    } else if kind == "exile" {
        exile_perm(g, m)?;
    } else if kind == "top" {
        leave(g, m)?; // Plan for All Outcomes: on top of the library
        to_zone_card(g, m, Zone::Top);
    } else if kind == "bounce" {
        bounce(g, m)?;
    } else if kind == "tuck" {
        tuck(g, m)?;
    } else if kind == "topbot" {
        crate::impls::bulk_blue::top_or_bottom(g, m)?; // Sudden Setback, Vanish from Sight: its owner chooses
    } else if matches!(kind, "elk" | "mutate" | "forest" | "moon" | "coward") {
        cardcode::transform_away(g, m, kind)?;
    } else if LOCK_KINDS.contains(&kind) {
        cardcode::apply_lock(g, actor, m, kind)?; // Arrest, Encrust ...
    }
    if let Some(s) = spell {
        let t = g.db.get(s).tags.clone();
        let sname = g.db.get(s).name.to_string();
        if t.has(Tag::Rgain) {
            gain(g, owner, power)?; // Swords to Plowshares
        }
        if t.has(Tag::Rland) {
            land_ramp(g, owner, 1, true)?; // Path to Exile
        }
        if let Some(n) = t.int(Tag::Rtok) {
            let color = if sname.contains("Reality") { "" } else { "G" };
            make_tokens(g, owner, Tokens { color: Some(Colors::from_letters(color)), ..Tokens::new(1, n) })?;
        }
        if let Some(a) = actor {
            if t.has(Tag::Losemv) {
                lose_life(g, a, mv as i32, Some(a), "other", None)?; // Feed the Swarm
            }
            if t.has(Tag::Gaintgh) {
                gain(g, a, tgh)?; // Noxious Gearhulk
            }
        }
        if t.has(Tag::Enddraw) && !g.in_combat.contains(&m) {
            draw(g, owner, 1, false)?; // Prophesied End
        }
    }
    check_state(g)
}

/// m entered the battlefield after p's last turn ended (Premature Burial)
pub fn entered_since_last_turn(g: &Game, p: PlayerId, m: PermId) -> bool {
    g.perm(m).born > g.player(p).last_turn_end
}

/// a permanent's enters-the-battlefield removal (or an Aura's lock: attached as it resolves)
pub fn etb_removal(g: &mut Game, p: PlayerId, m: PermId) -> Res {
    let cd = g.perm(m).cd.unwrap();
    let db = g.db.clone();
    let rem = db.get(cd).tags.str(Tag::Rem).unwrap_or("destroy");
    if !LOCK_KINDS.contains(&rem) {
        let prev = g.rem_src.replace(m);
        let r = etb_removal_pick(g, p, m);
        g.rem_src = prev;
        return r;
    }
    if g.aura_put {
        return Ok(()); // put onto the battlefield (Zur): no target; placed by Zur
    }
    let prev = g.rem_src.replace(m);
    let r = match g.cast_target.filter(|&t| g.perm(t).on_bf && !untargetable(g, t)) {
        Some(t) => apply_removal(g, Some(p), t, rem, Some(cd)), // the target chosen as it was cast
        None => etb_removal_pick(g, p, m),
    };
    g.rem_src = prev;
    r?;
    if g.perm(m).on_bf && g.perm(m).attached.is_none() {
        leave(g, m)?; // nothing to enchant: the Aura goes to the graveyard
        to_zone_card(g, m, Zone::Gy);
    }
    Ok(())
}

fn etb_removal_pick(g: &mut Game, p: PlayerId, m: PermId) -> Res {
    if crate::human::is_human(g, p) {
        return crate::human::choices::etb_removal(g, p, m);
    }
    let cd = g.perm(m).cd.unwrap();
    let Some(best) = etb_removal_ai(g, p, cd) else { return Ok(()) };
    let db = g.db.clone();
    let rem = db.get(cd).tags.str(Tag::Rem).unwrap_or("destroy");
    apply_removal(g, Some(p), best, rem, Some(cd))
}

/// the AI's target for an enters trigger of removal (card `cd`): the opposing permanent worth most, if it is worth 2 or more.
/// Pure.
pub fn etb_removal_ai(g: &Game, p: PlayerId, cd: CardId) -> Option<PermId> {
    let t = &g.db.get(cd).tags;
    let rem = t.str(Tag::Rem).unwrap_or("destroy");
    let tg = targets_of(g, p, rem, t.str(Tag::Tgt).unwrap_or("c"), t.has(Tag::Mv4), Some(cd), true, false);
    max_by(&tg, |x| pval(g, x)).filter(|&best| pval(g, best) >= 2.0)
}

/// the permanents an enters trigger of removal (permanent `m`, card `cd`) may target: a person's set is the card's legal
/// targets (`human::legal::spell_targets`, but not the permanent itself), the AI's is `legal_targets`. Pure.
pub fn etb_removal_cands(g: &Game, p: PlayerId, m: PermId, cd: CardId) -> Vec<PermId> {
    if crate::human::human_of(g, p).is_some() {
        return crate::human::legal::spell_targets(g, p, cd)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|x| match x {
                crate::human::Target::Perm(x) if x != m => Some(x),
                _ => None,
            })
            .collect();
    }
    let t = &g.db.get(cd).tags;
    legal_targets(g, p, t.str(Tag::Rem).unwrap_or("destroy"), t.str(Tag::Tgt).unwrap_or("c"), t.has(Tag::Mv4), Some(cd))
}

/// an enters trigger's removal of the chosen permanent `x` (the source is permanent `m`)
pub fn etb_removal_apply(g: &mut Game, p: PlayerId, m: PermId, x: PermId) -> Res {
    let cd = g.perm(m).cd.unwrap();
    let db = g.db.clone();
    let rem = db.get(cd).tags.str(Tag::Rem).unwrap_or("destroy");
    let prev = g.rem_src.replace(m);
    let r = apply_removal(g, Some(p), x, rem, Some(cd));
    g.rem_src = prev;
    r
}

/// Does the answer to a wipe (`ai::wipe_response`) keep m from being destroyed? "indes": everything its controller
/// has (Heroic Intervention); "indes_cre": their creatures (Flawless Maneuver, a regeneration shield on each);
/// "indes_tok": their creature tokens (Ainok Strike Leader)
pub fn shields(g: &Game, prot: Option<Sym>, m: PermId) -> bool {
    match prot {
        Some("indes") => true,
        Some("indes_cre") => g.is_creature(m),
        Some("indes_tok") => g.is_creature(m) && g.perm(m).token,
        _ => false,
    }
}

/// does the wipe still destroy the counted tokens (none is a creature) of a player who answered `prot`?
pub fn reaches_tokens(prot: Option<Sym>) -> bool {
    !matches!(prot, Some("all" | "indes"))
}

/// a board wipe of this kind resolves (card: the wipe spell, whose tags matter). Python's `apply_wipe`.
/// card: the wipe spell (its tags matter: Toxic Deluge), None for a wipe with no card
pub fn apply_wipe(g: &mut Game, p: PlayerId, kind: Sym, card: Option<CardId>, ctx: &Ctx) -> Res {
    crate::t6stats::wipe(g, p, card);
    g.batch += 1; // creatures destroyed together die simultaneously
    let prev_batch = g.cur_batch.replace(g.batch);
    let prev = g.destroyer.replace(p); // Karmic Justice: who destroyed them
    g.resolving += 1;
    // --- Tiers 4/5 (miirym): Wrathful Red Dragon sees each Dragon dealt the wipe's damage, dying with them or not
    let wrath = if kind == "dmg13" { crate::impls::t45_miirym::wrathful_wipe(g, 13) } else { vec![] };
    // "They can't be regenerated" (Wrath of God: the card's `noregen` tag)
    let prev_noregen = g.noregen;
    g.noregen |= card.is_some_and(|c| g.db.get(c).tag(Tag::Noregen));
    let r = apply_wipe_inner(g, p, kind, card, ctx);
    g.noregen = prev_noregen;
    g.cur_batch = prev_batch;
    g.destroyer = prev;
    let r = r.and_then(|_| crate::impls::t45_miirym::wrathful_after_wipe(g, wrath));
    g.resolving -= 1;
    r?;
    if g.resolving == 0 && !g.trig_queue.is_empty() {
        crate::engine::stack::flush_triggers(g)?;
    }
    Ok(())
}

fn apply_wipe_inner(g: &mut Game, p: PlayerId, kind: Sym, card: Option<CardId>, ctx: &Ctx) -> Res {
    crate::glog!(g, "    board wipe resolves ({})", kind);
    if crate::impls::sweepers::is_kind(kind) {
        return crate::impls::sweepers::resolve(g, p, kind, ctx);
    }
    let mut victims: Vec<PlayerId> = match kind {
        "rift" | "vandal" => g.opps(p).collect(),
        "rebuke" => ctx.victim.filter(|&v| g.player(v).alive).into_iter().collect(),
        _ => g.players.iter().filter(|q| q.alive).map(|q| q.id).collect(),
    };
    let deluge_x = ctx.deluge_x;
    if kind == "minus" && card.is_some_and(|c| g.db.get(c).tag(Tag::Deluge)) {
        let x = match ctx.deluge_x {
            Some(x) => x, // practice mode: the person chose X
            None => {
                let xs: Vec<i32> = g
                    .opps(p)
                    .flat_map(|q| g.creature_field(q).copied())
                    .filter(|&m| g.is_creature(m))
                    .map(|m| etgh(g, m))
                    .collect();
                xs.iter().copied().max().unwrap_or(1).min(10) // Toxic Deluge: pay X life
            }
        };
        lose_life(g, p, x, Some(p), "other", None)?;
    }
    let modes: Vec<Sym> = if matches!(kind, "farewell" | "austere2") {
        let m = if crate::human::is_human(g, p) {
            crate::human::choices::wipe_modes(g, p, kind)?
        } else {
            ai::wipe_modes(g, p, kind)
        };
        crate::glog!(g, "      modes: {:?}", m);
        m
    } else {
        vec![]
    };
    if kind == "vandal" {
        victims = g.opps(p).collect();
    }
    // practice mode: Nibelheim Aflame's creature is the one the person chose as they cast it
    NIB_SRC.with(|c| c.set(if kind == "nib" && crate::human::is_human(g, p) { ctx.host } else { None }));
    for (i, &q) in victims.iter().enumerate() {
        if g.over {
            NIB_SRC.with(|c| c.set(None));
            return Ok(());
        }
        // --- phase4-search-b: what the wipe response's search needs to play the rest of the wipe in a copy
        WIPE_CTX.with(|w| {
            *w.borrow_mut() =
                Some(WipeCtx { caster: p, kind, modes: modes.clone(), deluge_x, rest: victims[i + 1..].to_vec() })
        });
        let prot = ai::wipe_response(g, q, kind, p)?;
        WIPE_CTX.with(|w| *w.borrow_mut() = None);
        let r = wipe_victim(g, p, kind, q, prot, &modes, deluge_x);
        if r.is_err() {
            NIB_SRC.with(|c| c.set(None));
        }
        r?;
    }
    NIB_SRC.with(|c| c.set(None));
    wipe_finish(g, kind, &modes)
}

/// --- phase4-search-b: a wipe of p's in progress (`apply_wipe_inner`), while one victim decides its response: the
/// wipe's modes and X, and the victims still to come
#[derive(Clone)]
pub struct WipeCtx {
    pub caster: PlayerId,
    pub kind: Sym,
    pub modes: Vec<Sym>,
    pub deluge_x: Option<i32>,
    pub rest: Vec<PlayerId>,
}

thread_local! {
    /// Nibelheim Aflame's creature when a person chose it as they cast it (None: the caster's biggest creature)
    static NIB_SRC: std::cell::Cell<Option<PermId>> = const { std::cell::Cell::new(None) };
}

thread_local! {
    pub static WIPE_CTX: std::cell::RefCell<Option<WipeCtx>> = const { std::cell::RefCell::new(None) };
}

/// p's wipe of `kind` hits q's permanents, q having answered `prot` ('all', 'indes' or none)
pub fn wipe_victim(
    g: &mut Game,
    p: PlayerId,
    kind: Sym,
    q: PlayerId,
    prot: Option<Sym>,
    modes: &[Sym],
    deluge_x: Option<i32>,
) -> Res {
    let destroyish = ["destroy", "dmg13", "austere", "nib", "austere2", "vandal"];
    if prot == Some("all") {
        return Ok(());
    }
    // the counted tokens go first, so the watchers among the permanents see them leave
    let artifacts = modes.contains(&"art");
    let tokens = match kind {
        "vandal" => Some(Swept::Destroyed),
        "austere2" if artifacts => Some(Swept::Destroyed),
        "farewell" if artifacts => Some(Swept::Exiled),
        "rift" | "rebuke" => Some(Swept::Returned),
        _ => None,
    };
    if let Some(how) = tokens.filter(|&how| how != Swept::Destroyed || reaches_tokens(prot)) {
        sweep_counter_tokens(g, q, how)?;
    }
    let (mut biggest, mut x_dmg) = (None, 0);
    if kind == "nib" {
        let cr: Vec<PermId> = g.creature_field(p).copied().filter(|&m| g.is_creature(m)).collect();
        biggest = NIB_SRC.with(|c| c.get()).filter(|m| cr.contains(m)).or_else(|| max_by(&cr, |m| epow(g, m) as f64));
        x_dmg = biggest.map_or(0, |b| epow(g, b));
    }
    let mon_q = crate::impls::marchesa::monument_live(g, q); // q's creatures are indestructible: -X/-X still kills them
    // the wipe destroys its victims together (CR 701.8 destroy, 702.12b indestructible: it is checked as they all go), but
    // the engine one at a time: with q's Monument among them, it goes last, or its statics would be off for the creatures after it
    let mut order: Vec<PermId> = g.creature_field(q).copied().collect();
    if mon_q {
        order.sort_by_key(|&m| g.perm(m).ability_name(&g.db) == crate::impls::marchesa::MONUMENT); // stable: false first
    }
    for m in order {
        if !g.perm(m).on_bf {
            continue;
        }
        if g.perm(m).phased || (destroyish.contains(&kind) && shields(g, prot, m)) {
            continue;
        }
        let ty = crate::engine::values::ptypes(g, m);
        let cre = g.is_creature(m);
        let cmc = g.perm(m).cd.map(|_| crate::engine::values::mana_value(g, m));
        let wiped = g.perm(m).name.to_string();
        match kind {
            "vandal" => {
                if ty.has(Types::ARTIFACT) {
                    die(g, m, "destroy")?;
                }
            }
            "farewell" | "austere2" => {
                let has_mode = |k: &str| modes.contains(&k);
                let hit = (has_mode("art") && ty.has(Types::ARTIFACT))
                    || (has_mode("ench") && ty.has(Types::ENCHANTMENT))
                    || (has_mode("cre") && cre)
                    || (has_mode("le3") && cre && cmc.is_none_or(|c| c <= 3))
                    || (has_mode("ge4") && cre && cmc.is_some_and(|c| c >= 4));
                if hit {
                    if kind == "farewell" { exile_perm(g, m)? } else { die(g, m, "destroy")? }
                }
            }
            "rift" | "rebuke" if ty.has(Types::LAND) || stands_for(g, m).is_some() => {} // nonland permanents
            "rift" | "rebuke" => {
                if ceases(g, m) {
                    leave(g, m)?
                } else {
                    bounce(g, m)?
                }
            }
            _ if !cre => {}
            "evac" => {
                // Evacuation: all creatures to owners' hands
                if ceases(g, m) { leave(g, m)? } else { bounce(g, m)? }
            }
            "minus" if deluge_x.is_some() => {
                if etgh(g, m) <= deluge_x.unwrap() {
                    // -X/-X: only toughness X or less. Under its controller's Eldrazi Monument it dies to toughness,
                    // not to destroy (indestructible does not stop it)
                    die(g, m, if mon_q { "sba" } else { "destroy" })?;
                }
            }
            "destroy" => die(g, m, "destroy")?,
            "minus" => die(g, m, if mon_q { "sba" } else { "destroy" })?,
            "exile" => exile_perm(g, m)?,
            "dmg13" => {
                if etgh(g, m) <= 13 && !repl::no_damage(g, m) {
                    die(g, m, "destroy")?;
                }
            }
            "austere" => {
                if cmc.is_some_and(|c| c >= 4) {
                    die(g, m, "destroy")?;
                }
            }
            "nib" if Some(m) != biggest && etgh(g, m) <= x_dmg && !repl::no_damage(g, m) => die(g, m, "destroy")?,
            _ => {}
        }
        if !g.perm(m).on_bf && !g.perm(m).phased {
            crate::glog!(g, "      {} ({}) is removed by the wipe ({})", wiped, g.player(q).name, kind);
        }
    }
    Ok(())
}

/// the end of a wipe: Farewell's graveyards, then state-based actions
pub fn wipe_finish(g: &mut Game, kind: Sym, modes: &[Sym]) -> Res {
    if kind == "farewell" && modes.contains(&"gy") {
        // Farewell: exile all graveyards
        for q in &mut g.players {
            let gy = std::mem::take(&mut q.gy);
            q.exile.extend(gy);
        }
        crate::glog!(g, "    Farewell exiles all graveyards");
    }
    check_state(g)
}
