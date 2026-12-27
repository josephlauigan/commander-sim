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

fn dmg_amount(kind: &str, prefix: &str) -> Option<i32> {
    kind.strip_prefix(prefix).and_then(|x| x.parse().ok())
}

/// the opposing permanents p may target with removal of this kind (`tgt`: which permanent types). Python's
/// `legal_targets`.
/// q's lands that a removal of target kind `tgt` reaches beside q's permanents: any land for "target permanent", the
/// lands that are artifacts (an artifact land, every land under Mycosynth Lattice) for a kind that takes an artifact,
/// and, for a "blue permanent" (Red Elemental Blast), any land: it may have been made blue
pub fn reached_lands<'a>(g: &'a Game, q: PlayerId, tgt: &'a str, alsoart: bool) -> impl Iterator<Item = PermId> + 'a {
    let pl = g.player(q);
    let art = alsoart || matches!(tgt, "a" | "ae" | "ac" | "cap" | "fa" | "fae");
    let lands = pl.lands.iter().copied().filter(|l| !pl.perms.contains(l));
    lands.filter(move |&l| matches!(tgt, "p" | "blue") || (art && is_artifact_perm(g, l)))
}

pub fn legal_targets(g: &Game, p: PlayerId, kind: &str, tgt: &str, mv4: bool, spell: Option<CardId>) -> Vec<PermId> {
    let mut res = vec![];
    let st = spell.map(|s| g.db.get(s));
    let stag = |t: Tag| st.is_some_and(|s| s.tag(t));
    for q in g.opps(p) {
        let pl = g.player(q);
        for m in pl.perms.iter().copied().chain(reached_lands(g, q, tgt, stag(Tag::Alsoart))) {
            if untargetable(g, m) {
                continue;
            }
            // a spell of card code takes what its own targets take (Dismantling Wave: no creature)
            if spell.is_some_and(|s| !crate::impls::slotted::takes_some(g, p, s, m)) {
                continue;
            }
            let is_c = g.is_creature(m);
            let cd = g.perm(m).cd.map(|c| g.db.get(c));
            let ty = crate::engine::values::ptypes(g, m);
            let ok = match tgt {
                "c" => is_c,
                "cp" => is_c || ty.has(Types::PLANESWALKER),
                "cap" => is_c || ty.has(Types::ARTIFACT) || ty.has(Types::PLANESWALKER),
                "ce" => is_c || ty.has(Types::ENCHANTMENT),
                "cep" => is_c || ty.has(Types::ENCHANTMENT) || ty.has(Types::PLANESWALKER), // --- card-models-3: Get Lost
                "nl" | "p" | "blue" => true,
                "c1" => is_c && (crate::engine::values::epow(g, m) <= 1 || etgh(g, m) <= 1), // Warping Wail
                "a" => ty.has(Types::ARTIFACT),
                "cna" => is_c && !ty.has(Types::ARTIFACT),
                "ae" => ty.has(Types::ARTIFACT) || ty.has(Types::ENCHANTMENT),
                "ac" => is_c || ty.has(Types::ARTIFACT),
                "fe" => {
                    // Crushing Canopy: an enchantment or a creature with flying
                    ty.has(Types::ENCHANTMENT) || (is_c && (g.perm(m).fly || crate::dsl::has_kw(g, m, "flying")))
                }
                "fa" => {
                    // Glorious Decay: an artifact, or a creature with flying that 4 damage kills
                    ty.has(Types::ARTIFACT)
                        || (is_c && (g.perm(m).fly || crate::dsl::has_kw(g, m, "flying")) && etgh(g, m) <= 4)
                }
                "fae" => {
                    // Carnivorous Canopy: an artifact, an enchantment or a creature with flying
                    ty.has(Types::ARTIFACT)
                        || ty.has(Types::ENCHANTMENT)
                        || (is_c && (g.perm(m).fly || crate::dsl::has_kw(g, m, "flying")))
                }
                _ => is_c,
            };
            if tgt == "blue" && !colors_of(g, m).has('U') {
                continue;
            }
            if stag(Tag::Nonblack) && colors_of(g, m).has('B') {
                continue;
            }
            if st.is_some_and(|s| &*s.name == "Skyclave Apparition") && g.perm(m).token {
                continue; // "nontoken permanent"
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
                if &*s.name == "Fatal Push" && crate::engine::values::mv_of(g, m) > 2 && !cardcode::revolt(g, p) {
                    continue;
                }
                if &*s.name == "Lay Down Arms"
                    && crate::engine::values::mv_of(g, m) > crate::impls::bulk_white::plains(g, p)
                {
                    continue; // mana value at most the Plains you control
                }
                if &*s.name == "Depressurize" && crate::engine::values::epow(g, m) > 3 {
                    continue; // -3/-0 must leave it at 0 power or less
                }
                if &*s.name == "Bloodchief's Thirst"
                    && crate::engine::values::mv_of(g, m) > 2
                    && !{
                        let (gn, pips) = crate::engine::mana::cost_of_with(g, p, spell, 2, "BB");
                        crate::engine::mana::can_pay_spell(g, p, spell, gn, &pips, false)
                    }
                {
                    continue;
                }
            }
            if stag(Tag::Alsoart) && ty.has(Types::ARTIFACT) && !is_c {
                res.push(m); // Abrade: destroy target artifact mode
                continue;
            }
            if !ok {
                continue;
            }
            if mv4 && crate::engine::values::mv_of(g, m) > 4 {
                continue;
            }
            if let (Some(d), Some(s)) = (cd, st)
                && d.ward > 0
                && !can_pay(g, p, s.generic + d.ward, &s.pips, false)
            {
                continue;
            }
            if cd.is_some_and(|d| d.tag(Tag::Sauron)) && ward_legends(g, p).is_empty() {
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
            if let Some(n) = dmg_amount(kind, "dmg")
                && (!is_c || etgh(g, m) > crate::impls::t3_aurelia::gisela_scale(g, q, n) || repl::no_damage(g, m))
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
            if (kind == "destroy" || kind.starts_with("dmg")) && indestructible(g, m) {
                continue;
            }
            res.push(m);
        }
    }
    if let Some(c) = spell
        && let Some(slot) = crate::dsl::spell_slot(g, c, None)
    {
        res.retain(|&m| crate::dsl::slot_takes(g, p, &slot, m, None, spell)); // the words of the card
    }
    if tgt == "p" {
        // "target permanent": the lands come after every nonland permanent, so the first of equal values is no land
        res.sort_by_key(|&m| {
            let pl = g.player(g.perm(m).owner);
            pl.lands.contains(&m) && !pl.perms.contains(&m)
        });
    }
    res
}

/// Abrade, Suplex, Glorious Decay: the mode of the spell is read from what it is aimed at (damage at a creature,
/// destroy at an artifact), so a new target may not change that (CR 115.7)
pub fn keeps_mode(g: &Game, c: CardId, old: PermId, new: PermId) -> bool {
    let t = &g.db.get(c).tags;
    !(t.has(Tag::Alsoart) || t.str(Tag::Tgt) == Some("fa")) || g.is_creature(old) == g.is_creature(new)
}

/// the lands of the lands lists that are artifacts or enchantments too (artifact lands, Urza's Saga; under Mycosynth
/// Lattice every land), each with its controller: a mass effect that names those types reaches them
pub fn typed_lands(g: &Game) -> Vec<(PlayerId, PermId)> {
    let mut out = vec![];
    for q in g.players.iter().filter(|q| q.alive) {
        let lands = q.lands.iter().copied().filter(|m| !q.perms.contains(m));
        let lands = lands.filter(|&m| g.perm(m).on_bf && !g.perm(m).phased);
        let typed = |m| {
            let t = crate::engine::values::ptypes(g, m);
            t.has(Types::ARTIFACT) || t.has(Types::ENCHANTMENT)
        };
        out.extend(lands.filter(|&m| typed(m)).map(|m| (q.id, m)));
    }
    out
}

/// CR 704.5g, 704.5i: `n` more damage destroys `m`: a creature with that much damage marked on it then has lethal
/// damage, a planeswalker has no loyalty left. (Damage aimed at anything else is a card's "destroy target artifact"
/// mode, Abrade: it destroys.)
pub fn damage_destroys(g: &Game, m: PermId, n: i32) -> bool {
    let creature = g.is_creature(m);
    let loyalty = g.perm(m).loyalty.filter(|_| crate::engine::values::ptypes(g, m).has(Types::PLANESWALKER));
    match (creature, loyalty) {
        (false, None) => true,
        _ => (creature && n + crate::human::combos::marked(g, m) >= etgh(g, m)) || loyalty.is_some_and(|l| n >= l),
    }
}

/// damage that leaves `m` on the battlefield: it stays marked on a creature (CR 120.3e), a planeswalker loses that much
/// loyalty (CR 120.3c)
fn survives_damage(g: &mut Game, actor: Option<PlayerId>, m: PermId, n: i32) -> Res {
    let owner = g.perm(m).owner;
    crate::glog!(g, "    {} damage to {} ({}): it survives", n, g.perm(m).name, g.player(owner).name);
    if g.is_creature(m) {
        crate::human::combos::mark(g, m, n);
    }
    if crate::engine::values::ptypes(g, m).has(Types::PLANESWALKER)
        && let Some(l) = g.perm(m).loyalty
    {
        g.perm_mut(m).loyalty = Some(l - n);
    }
    g.last_removed = Some((g.perm(m).cd, owner, "dmg", actor)); // the damage was dealt (lifelink)
    crate::impls::t0_giada::damaged(g, m, n)?;
    crate::impls::smaug::impenetrable_damaged(g, m, n)
}

/// actor removes m (kind: 'destroy', 'exile', 'bounce', 'tuck', 'top', 'dmgN', 'shrinkN', 'zero', a lock ...) with
/// spell, if any. Python's `apply_removal`.
pub fn apply_removal(g: &mut Game, actor: Option<PlayerId>, m: PermId, kind: &str, spell: Option<CardId>) -> Res {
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
    // hexproof doesn't stop its controller's own spell (CR 702.11b); shroud and protection still do (an edict or a wipe
    // targets nothing)
    let blocked = if actor == Some(owner) && !matches!(kind, "edict" | "wipe") {
        let colors = spell.map(|c| g.db.get(c).colors).unwrap_or_default();
        g.perm(m).phased || crate::engine::values::untargetable_by_its_controller(g, m, colors)
    } else {
        untargetable(g, m)
    };
    if !g.perm(m).on_bf || blocked {
        return Ok(());
    }
    if let Some(a) = actor.filter(|&a| a != owner) {
        crate::impls::bites::becomes_target(g, m, a)?; // Tenured Concocter: "becomes the target of ... an opponent controls"
        crate::impls::green_cards::becomes_target(g, m, a)?; // Cactarantula
    }
    if !matches!(&*kind, "edict" | "wipe") && crate::impls::t6_copies::image_targeted(g, m)? && !g.perm(m).on_bf {
        return Ok(()); // --- card-models-2: a Phantasmal Image that became the target is sacrificed
    }
    if (kind == "destroy" || kind.starts_with("dmg")) && indestructible(g, m) {
        if g.perm(m).name == "Smaug the Impenetrable"
            && let Some(n) = dmg_amount(kind, "dmg")
            && !repl::no_damage(g, m)
            && !repl::tajic_prevents(g, m)
            && (actor == Some(owner) || actor.is_none() || crate::engine::ward::pay_ward(g, actor.unwrap(), m)?)
        {
            crate::impls::smaug::impenetrable_damaged(g, m, n)?;
        }
        crate::glog!(g, "    {} ({}) is indestructible", g.perm(m).name, g.player(owner).name);
        return Ok(());
    }
    if dmg_amount(kind, "dmg").is_none_or(|n| damage_destroys(g, m, n))
        && ai::protect_response(g, owner, m, kind, actor, spell)?
    {
        crate::glog!(g, "    {} protects {}", g.player(owner).name, g.perm(m).name);
        crate::holdstats::protected(g, owner, m);
        return Ok(());
    }
    apply_removal_rest(g, actor, m, kind, spell)
}

/// --- phase4-search-b: actor's removal of m once its owner has not protected it: ward, then the removal itself (the
/// second half of `apply_removal`, also a protection playout's "let it resolve")
pub fn apply_removal_rest(g: &mut Game, actor: Option<PlayerId>, m: PermId, kind: Sym, spell: Option<CardId>) -> Res {
    let owner = g.perm(m).owner;
    if !g.perm(m).on_bf {
        return Ok(());
    }
    // ward: any spell or ability an opponent controls that targets m (`ward::pay_ward`)
    if let Some(a) = actor.filter(|&a| a != owner)
        && !crate::engine::ward::pay_ward(g, a, m)?
    {
        return Ok(());
    }
    if g.perm(m).cd.is_some() && spell.is_some() && actor != Some(owner) && !cardcode::removal_taxes(g, actor, m, kind)?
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
    if let Some(n) = dmg_amount(kind, "dmg")
        && !damage_destroys(g, m, n)
    {
        return survives_damage(g, actor, m, n);
    }
    crate::glog!(g, "    {} ({}) is removed: {}", g.perm(m).name, g.player(owner).name, kind);
    if let Some(n) = dmg_amount(kind, "dmg") {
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
        let cd = g.perm(m).cd;
        cardcode::apparition_note(g, src, cd, owner);
    }
    let name = g.perm(m).name;
    *g.player_mut(owner).lost_names.entry(name).or_insert(0) += 1;
    if pval(g, m) >= 5.0 {
        g.player_mut(owner).stat("threats_lost", 1);
    }
    let (power, mv, tgh) = (epow(g, m), crate::engine::values::mv_of(g, m), g.perm(m).tgh);
    let st = spell.map(|s| g.db.get(s).tags.clone()).unwrap_or_default();
    if st.has(Tag::Exiledie) && (kind == "destroy" || kind.starts_with("dmg") || kind.starts_with("shrink")) {
        exile_perm(g, m)?; // Scorching Dragonfire: exiled instead of dying
    } else if let Some(n) = dmg_amount(kind, "shrink") {
        if etgh(g, m) <= n {
            die(g, m, "sba")?; // -X/-X: toughness 0, no regeneration
        }
    } else if kind == "zero" {
        if etgh(g, m) - g.perm(m).tgh <= 0 {
            die(g, m, "sba")?; // Multiply by Zero: base 0/0 (counters still count)
        }
    } else if kind == "destroy" && g.player(owner).lands.contains(&m) {
        crate::impls::fixes::destroy_land(g, owner, m)?;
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
        // (an Aura cast at a target takes that one: `cast::resolve` has checked it)
        let aimed =
            g.cast_target.filter(|&t| crate::engine::zones::rem_is_static(rem) && !g.aura_put && g.perm(t).on_bf);
        let r = match aimed {
            Some(t) => apply_removal(g, Some(p), t, rem, Some(cd)),
            None => etb_removal_pick(g, p, m),
        };
        g.rem_src = prev;
        return r;
    }
    if g.aura_put {
        return Ok(()); // put onto the battlefield (Zur): no target; placed by Zur
    }
    let prev = g.rem_src.replace(m);
    // (their own hexproof permanent may be the target; `apply_removal` asks about shroud and protection)
    let chosen = g.cast_target.filter(|&t| g.perm(t).on_bf && (g.perm(t).owner == p || !untargetable(g, t)));
    let r = match chosen {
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
    let tg = legal_targets(g, p, rem, t.str(Tag::Tgt).unwrap_or("c"), t.has(Tag::Mv4), Some(cd));
    max_by(&tg, |x| pval(g, x)).filter(|&best| pval(g, best) >= 2.0)
}

/// the permanents an enters trigger of removal (permanent `m`, card `cd`) may target: a person's set is the card's legal
/// targets (`human::legal::spell_targets`, but not the permanent itself), the AI's is `legal_targets`. Pure.
/// "return target spell or permanent" (Venser), "return target creature" (Man-o'-War), "1 damage to target creature"
/// (Forge Devil): the creature that entered is a legal target of its own trigger
const MAY_TARGET_ITSELF: [&str; 3] = ["Venser, Shaper Savant", "Man-o'-War", "Forge Devil"];

/// the enters triggers of the card tags that say "you may" or "up to one" target: the others must take a target
const OPTIONAL_TARGET: [&str; 2] = ["Noxious Gearhulk", "Skyclave Apparition"];

pub fn etb_target_optional(g: &Game, cd: CardId) -> bool {
    OPTIONAL_TARGET.contains(&&*g.db.get(cd).name)
}

pub fn etb_removal_cands(g: &Game, p: PlayerId, m: PermId, cd: CardId) -> Vec<PermId> {
    let t = &g.db.get(cd).tags;
    if crate::human::human_of(g, p).is_none() {
        let tg = legal_targets(
            g,
            p,
            t.str(Tag::Rem).unwrap_or("destroy"),
            t.str(Tag::Tgt).unwrap_or("c"),
            t.has(Tag::Mv4),
            Some(cd),
        );
        // a trigger that must take a target takes one of its controller's when there is no other (CR 603.3d)
        if !tg.is_empty() || etb_target_optional(g, cd) {
            return tg;
        }
    }
    printed_targets(g, p, m, cd)
}

/// the permanents the card's words allow, whoever controls them
fn printed_targets(g: &Game, p: PlayerId, m: PermId, cd: CardId) -> Vec<PermId> {
    let mut ms: Vec<PermId> = crate::human::legal::spell_targets(g, p, cd)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|x| match x {
            crate::human::Target::Perm(x) if x != m || MAY_TARGET_ITSELF.contains(&&*g.db.get(cd).name) => Some(x),
            _ => None,
        })
        .collect();
    // "return target spell or permanent": a land too
    if &*g.db.get(cd).name == crate::engine::stack::RETURNS_ON_ENTER {
        let lands = g.players.iter().flat_map(|q| q.lands.iter().copied());
        let fits = |x: &PermId| g.perm(*x).on_bf && !g.perm(*x).phased && !untargetable(g, *x) && !ms.contains(x);
        let more: Vec<PermId> = lands.filter(fits).collect();
        ms.extend(more);
    }
    ms
}

/// the target a mandatory enters removal is left with when nothing is worth taking: the best of an opponent's, else
/// the least of its controller's own
pub fn etb_forced_target(g: &Game, p: PlayerId, m: PermId, cd: CardId) -> Option<PermId> {
    if etb_target_optional(g, cd) {
        return None;
    }
    let tg = etb_removal_cands(g, p, m, cd);
    let theirs: Vec<PermId> = tg.iter().copied().filter(|&x| g.perm(x).owner != p).collect();
    max_by(&theirs, |x| pval(g, x)).or_else(|| max_by(&tg, |x| -pval(g, x)))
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
        "rebuke" | "settle" => ctx.victim.filter(|&v| g.player(v).alive).into_iter().collect(),
        _ => g.players.iter().filter(|q| q.alive).map(|q| q.id).collect(),
    };
    let deluge_x = ctx.deluge_x;
    if kind == "minus" && card.is_some_and(|c| g.db.get(c).tag(Tag::Deluge)) {
        let x = match ctx.deluge_x {
            Some(x) => x, // practice mode: the person chose X
            None => {
                let xs: Vec<i32> = g
                    .opps(p)
                    .flat_map(|q| g.player(q).perms.iter().copied())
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
    // Nibelheim Aflame's creature is the target chosen as it was cast
    NIB_SRC.with(|c| c.set(if kind == "nib" { ctx.host } else { None }));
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

/// q's permanents a wipe of `kind` looks at: one that names artifacts or enchantments reaches the lands on the lands
/// list too (an artifact land; under Mycosynth Lattice every land)
pub fn in_reach(g: &Game, q: PlayerId, kind: &str) -> Vec<PermId> {
    let pl = g.player(q);
    let mut out = pl.perms.clone();
    if matches!(kind, "vandal" | "farewell" | "austere2") {
        out.extend(pl.lands.iter().copied().filter(|m| !pl.perms.contains(m)));
    }
    out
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
    let (mut biggest, mut x_dmg) = (None, 0);
    if kind == "nib" {
        let cr: Vec<PermId> = g.player(p).perms.iter().copied().filter(|&m| g.is_creature(m)).collect();
        biggest = NIB_SRC.with(|c| c.get()).filter(|m| cr.contains(m)).or_else(|| max_by(&cr, |m| epow(g, m) as f64));
        x_dmg = biggest.map_or(0, |b| epow(g, b));
    }
    let mon_q = crate::impls::marchesa::monument_live(g, q); // q's creatures are indestructible: -X/-X still kills them
    // the wipe destroys its victims together (CR 701.8 destroy, 702.12b indestructible: it is checked as they all go), but
    // the engine one at a time: with q's Monument among them, it goes last, or its statics would be off for the creatures after it
    let mut order = in_reach(g, q, kind);
    if mon_q {
        order.sort_by_key(|&m| &*g.perm(m).name == crate::impls::marchesa::MONUMENT); // stable: false first
    }
    for m in order {
        if !g.perm(m).on_bf {
            continue;
        }
        if g.perm(m).phased || (prot == Some("indes") && destroyish.contains(&kind)) {
            continue;
        }
        let ty = crate::engine::values::ptypes(g, m);
        let cre = g.is_creature(m);
        let cmc = g.perm(m).cd.map(|_| crate::engine::values::mv_of(g, m));
        let wiped = g.perm(m).name.to_string();
        if !g.player(q).perms.contains(&m) {
            // a land of the lands list: destroyed, or exiled by Farewell
            let has = |mode: &str, t: Types| modes.contains(&mode) && ty.has(t);
            let hit = if kind == "vandal" {
                ty.has(Types::ARTIFACT)
            } else {
                has("art", Types::ARTIFACT) || has("ench", Types::ENCHANTMENT)
            };
            if hit {
                if kind == "farewell" {
                    crate::engine::turn::remove_land(g, q, m, Some(Zone::Exile));
                } else {
                    crate::impls::fixes::destroy_land(g, q, m)?;
                }
            }
            continue;
        }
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
            "rift" | "rebuke" => {
                if g.perm(m).token {
                    leave(g, m)?
                } else {
                    bounce(g, m)?
                }
            }
            _ if !cre => {}
            "evac" => {
                // Evacuation: all creatures to owners' hands
                if g.perm(m).token { leave(g, m)? } else { bounce(g, m)? }
            }
            "minus" if deluge_x.is_some() => {
                if etgh(g, m) <= deluge_x.unwrap() {
                    // -X/-X: only toughness X or less. That is no destruction (CR 704.5f): neither indestructible nor
                    // regeneration stops it
                    die(g, m, "sba")?;
                }
            }
            "destroy" => die(g, m, "destroy")?,
            "minus" => die(g, m, "sba")?,
            "exile" => exile_perm(g, m)?,
            "settle" if g.in_combat.contains(&m) => exile_perm(g, m)?, // the attacking creatures only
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
