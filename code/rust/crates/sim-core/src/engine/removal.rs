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
use crate::state::{Ctx, DataKey, Game, Val};
use crate::sym::{Sym, intern};
use crate::tag::Tag;

fn dmg_amount(kind: &str, prefix: &str) -> Option<i32> {
    kind.strip_prefix(prefix).and_then(|x| x.parse().ok())
}

/// the opposing permanents p may target with removal of this kind (`tgt`: which permanent types). Python's
/// `legal_targets`.
pub fn legal_targets(g: &Game, p: PlayerId, kind: &str, tgt: &str, mv4: bool, spell: Option<CardId>) -> Vec<PermId> {
    let mut res = vec![];
    let st = spell.map(|s| g.db.get(s));
    let stag = |t: Tag| st.is_some_and(|s| s.tag(t));
    for q in g.opps(p) {
        for &m in &g.player(q).perms {
            if untargetable(g, m) {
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
            if stag(Tag::Evil) && !(ty.has(Types::ENCHANTMENT) || (is_c && etgh(g, m) >= 4)) {
                continue;
            }
            if stag(Tag::Verdict) && !g.in_combat.contains(&m) {
                continue;
            }
            if LOCK_KINDS.contains(&kind) && !g.auras.is_empty() && cardcode::lock_factor(g, m) < 1.0 {
                continue;
            }
            if let (Some(s), Some(d), Some(spell)) = (st, cd, spell) {
                if &*s.name == "Fatal Push" && d.cmc > 2 && !cardcode::revolt(g, p) {
                    continue;
                }
                if &*s.name == "Lay Down Arms" && d.cmc > crate::impls::bulk_white::plains(g, p) {
                    continue; // mana value at most the Plains you control
                }
                if &*s.name == "Depressurize" && crate::engine::values::epow(g, m) > 3 {
                    continue; // -3/-0 must leave it at 0 power or less
                }
                if &*s.name == "Bloodchief's Thirst"
                    && d.cmc > 2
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
            if mv4 && cd.is_some_and(|d| d.cmc > 4) {
                continue;
            }
            if let Some(s) = st {
                let ward = crate::engine::ward::mana_ward(g, m);
                if ward > 0 && !can_pay(g, p, s.generic + ward, &s.pips, false) {
                    continue;
                }
            }
            if crate::engine::chars::abilities_on(g, m)
                && cd.is_some_and(|d| d.tag(Tag::Sauron))
                && ward_legends(g, p).is_empty()
            {
                continue; // ward: sacrifice a legend
            }
            if crate::engine::ward::card_ward_blocks(g, p, m, spell) {
                continue; // a card to discard (Forum Necroscribe) or 2 life (Strife Scholar) p does not have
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
    res
}

/// actor removes m (kind: 'destroy', 'exile', 'bounce', 'tuck', 'top', 'dmgN', 'shrinkN', 'zero', a lock ...) with
/// spell, if any. Python's `apply_removal`.
pub fn apply_removal(g: &mut Game, actor: Option<PlayerId>, m: PermId, kind: &str, spell: Option<CardId>) -> Res {
    let owner = g.perm(m).owner;
    let mut kind: Sym = intern(kind);
    let damage = dmg_amount(kind, "dmg")
        .map(|n| crate::engine::damage::chosen_amount(g, actor, g.damage_src, owner, n))
        .transpose()?;
    if let Some(d) = damage {
        kind = intern(&format!("dmg{d}")); // what is dealt, after everything that changes the amount
    }
    if !g.perm(m).on_bf || untargetable(g, m) {
        return Ok(());
    }
    if let Some(a) = actor.filter(|&a| a != owner) {
        crate::impls::bites::becomes_target(g, m, a)?; // Tenured Concocter: "becomes the target of ... an opponent controls"
        crate::impls::green_cards::becomes_target(g, m, a)?; // Cactarantula
    }
    if !matches!(&*kind, "edict" | "wipe") && crate::impls::t6_copies::image_targeted(g, m)? && !g.perm(m).on_bf {
        return Ok(()); // --- card-models-2: a Phantasmal Image that became the target is sacrificed
    }
    if let Some(d) = damage
        && (d <= 0 || crate::engine::life::damage_is_prevented(g, g.damage_src, m))
    {
        // nothing is dealt, so there is nothing to protect against; ward triggers on the targeting all the same
        if actor.map_or(Ok(true), |a| crate::engine::damage::ward(g, a, m))? && d > 0 {
            crate::glog!(g, "    the damage to {} is prevented", g.perm(m).name);
        }
        return Ok(());
    }
    if let Some(d) = damage
        && crate::engine::damage::is_walker(g, m)
        && d < g.perm(m).loyalty.unwrap_or(0)
    {
        // damage a planeswalker survives takes that much loyalty
        if actor.map_or(Ok(true), |a| crate::engine::damage::ward(g, a, m))? {
            g.damage_dealt = d;
            crate::engine::damage::lose_loyalty(g, m, d);
            crate::glog!(g, "    {} ({}) is dealt {d} damage", g.perm(m).name, g.player(owner).name);
        }
        return check_state(g);
    }
    if (kind == "destroy" || kind.starts_with("dmg")) && indestructible(g, m) && !crate::engine::damage::is_walker(g, m)
    {
        // damage is dealt to it all the same and stays marked (CR 702.12b); an opponent's source pays ward first
        let src = g.damage_src;
        if let Some(n) = damage
            && g.is_creature(m)
            && actor.map_or(Ok(true), |a| crate::engine::damage::ward(g, a, m))?
        {
            survive_damage(g, src, m, n, spell)?;
        }
        crate::glog!(g, "    {} ({}) is indestructible", g.perm(m).name, g.player(owner).name);
        if spell.is_some_and(|s| &*g.db.get(s).name == "Assassin's Trophy") {
            optional_land_ramp(g, owner, 1, false)?; // the search does not ask whether it was destroyed
        }
        return Ok(());
    }
    if ai::protect_response(g, owner, m, kind, actor, spell)? {
        crate::glog!(g, "    {} protects {}", g.player(owner).name, g.perm(m).name);
        crate::holdstats::protected(g, owner, m);
        return Ok(());
    }
    apply_removal_rest(g, actor, m, kind, spell)
}

/// `n` damage from `src` that doesn't kill creature m, or is dealt to an indestructible one
fn survive_damage(g: &mut Game, src: Option<PermId>, m: PermId, n: i32, spell: Option<CardId>) -> Res {
    g.damage_dealt = n;
    crate::engine::life::put_damage(g, src, m, n);
    if spell.is_some_and(|s| g.db.get(s).tags.has(Tag::Exiledie)) {
        let st = g.turn_stamp();
        g.perm_mut(m).data.set(DataKey::ExileIfDies, Val::Stamp(st));
    }
    crate::engine::life::damaged_creature(g, m, n)?;
    crate::engine::life::die_without_toughness(g, &[m])
}

/// --- phase4-search-b: actor's removal of m once its owner has not protected it: ward, then the removal itself (the
/// second half of `apply_removal`, also a protection playout's "let it resolve")
pub fn apply_removal_rest(g: &mut Game, actor: Option<PlayerId>, m: PermId, kind: Sym, spell: Option<CardId>) -> Res {
    let owner = g.perm(m).owner;
    let src = g.damage_src.take(); // (nothing this removal sets off deals its damage)
    if !g.perm(m).on_bf {
        return Ok(());
    }
    // ward: any spell or ability an opponent controls that targets m (`ward::pay_ward`)
    if let Some(a) = actor.filter(|&a| a != owner)
        && !crate::engine::damage::ward(g, a, m)?
    {
        return Ok(());
    }
    if g.perm(m).cd.is_some() && spell.is_some() && actor != Some(owner) && !cardcode::removal_taxes(g, actor, m, kind)?
    {
        return Ok(());
    }
    if let Some(n) = dmg_amount(kind, "dmg")
        && (n <= 0 || crate::engine::life::damage_is_prevented(g, src, m))
    {
        if n > 0 {
            crate::glog!(g, "    the damage to {} is prevented", g.perm(m).name);
        }
        return Ok(());
    }
    // a creature already to die of this event's damage takes the rest and is not removed again
    if let Some(n) = dmg_amount(kind, "dmg")
        && crate::engine::damage::dying(g, m)
    {
        return survive_damage(g, src, m, n, spell);
    }
    // damage short of lethal stays marked, and only damage (a card that exiles "instead" still waits for the death)
    if let Some(n) = dmg_amount(kind, "dmg")
        && g.is_creature(m)
        && !src.is_some_and(|s| crate::engine::life::has_deathtouch(g, s))
        && n < crate::engine::life::toughness_left(g, m)
    {
        crate::glog!(g, "    {} ({}) is dealt {} damage and survives", g.perm(m).name, g.player(owner).name, n);
        return survive_damage(g, src, m, n, spell);
    }
    let mut cause = "destroy";
    if let Some(n) = dmg_amount(kind, "dmg") {
        g.damage_dealt = n;
        // from a source with wither or infect it is counters, which stay if it isn't destroyed
        if g.is_creature(m)
            && src
                .is_some_and(|s| crate::engine::combat::kw(g, s, "wither") || crate::engine::combat::kw(g, s, "infect"))
        {
            let by = src.map_or(owner, |s| g.perm(s).owner); // the counters are the source's controller's to put
            repl::put_counters(g, by, m, -n);
            if etgh(g, m) <= 0 {
                cause = "sba";
            } else if !src.is_some_and(|s| crate::engine::life::has_deathtouch(g, s))
                && crate::engine::life::toughness_left(g, m) > 0
            {
                // no counters could be put on it (Melira): it took the damage and is not destroyed
                return crate::engine::life::damaged_creature(g, m, n);
            }
        }
        if crate::engine::damage::is_walker(g, m) {
            crate::engine::damage::lose_loyalty(g, m, n);
            cause = "sba";
        }
    }
    crate::glog!(g, "    {} ({}) is removed: {}", g.perm(m).name, g.player(owner).name, kind);
    if let Some(n) = dmg_amount(kind, "dmg") {
        crate::engine::life::damaged_creature(g, m, n)?;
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
    let (power, mv, tgh) = (epow(g, m), g.perm(m).cd.map_or(0, |c| g.db.get(c).cmc), g.perm(m).tgh);
    let st = spell.map(|s| g.db.get(s).tags.clone()).unwrap_or_default();
    if kind.starts_with("dmg") {
        // damage: the death waits for the rest of the event's
        crate::engine::damage::kill(g, m, intern(cause), actor, st.has(Tag::Noregen), st.has(Tag::Exiledie))?;
    } else if st.has(Tag::Exiledie) && (kind == "destroy" || kind.starts_with("shrink")) {
        exile_perm(g, m)?; // Scorching Dragonfire: exiled instead of dying
    } else if let Some(n) = dmg_amount(kind, "shrink") {
        if etgh(g, m) <= n {
            die(g, m, "sba")?; // -X/-X: toughness 0, no regeneration
        }
    } else if kind == "zero" {
        if etgh(g, m) - g.perm(m).tgh <= 0 {
            die(g, m, "sba")?; // Multiply by Zero: base 0/0 (counters still count)
        }
    } else if kind == "destroy" {
        g.noregen = st.has(Tag::Noregen);
        let prev = std::mem::replace(&mut g.destroyer, actor); // Karmic Justice: who destroyed it
        let r = die(g, m, intern(cause));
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
            optional_land_ramp(g, owner, 1, sname != "Assassin's Trophy")?; // Path to Exile: tapped; the Trophy's is not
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
        // a type-changing Aura that was cast enchants what it was aimed at
        let aimed = STATIC_AURA_KINDS
            .contains(&rem)
            .then(|| g.cast_target.filter(|&t| g.perm(t).on_bf && !untargetable(g, t)))
            .flatten();
        let prev = g.rem_src.replace(m);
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
    let tg = legal_targets(g, p, rem, t.str(Tag::Tgt).unwrap_or("c"), t.has(Tag::Mv4), Some(cd));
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

/// Permanents that leave the battlefield from here to `batch_end` leave at the same time (`Game::cur_batch`): a board
/// wipe, one step of combat damage, the state-based actions of one check. Returns what `batch_end` is given.
pub(crate) fn batch_begin(g: &mut Game) -> Option<u32> {
    g.batch += 1;
    g.cur_batch.replace(g.batch)
}

pub(crate) fn batch_end(g: &mut Game, prev: Option<u32>) {
    g.cur_batch = prev;
    if prev.is_none() {
        g.batch_left.clear();
    }
}

/// run `f`, whose removals are one event (damage to several creatures at once): their deaths happen together (CR 704.3),
/// and nothing they trigger resolves before the last of them
pub(crate) fn at_once(g: &mut Game, f: impl FnOnce(&mut Game) -> Res) -> Res {
    let batch = batch_begin(g);
    g.resolving += 1;
    // the event: nothing dies or is looked at until all of it is dealt, so every amount is worked out on the same board
    let outer = g.dmg_event.is_none();
    if outer {
        g.dmg_event = Some(Box::default());
    }
    let mut r = f(g);
    let mut look = false;
    if outer && let Some(e) = g.dmg_event.take() {
        look = e.skipped;
        if r.is_ok() {
            r = e.finish(g);
        }
    }
    g.resolving -= 1;
    batch_end(g, batch);
    r?;
    if look {
        check_state(g)?;
    }
    if g.resolving == 0 && !g.trig_queue.is_empty() && !g.over {
        crate::engine::stack::flush_triggers(g)?;
    }
    Ok(())
}

/// a board wipe of this kind resolves (card: the wipe spell, whose tags matter). Python's `apply_wipe`.
/// card: the wipe spell (its tags matter: Toxic Deluge), None for a wipe with no card
pub fn apply_wipe(g: &mut Game, p: PlayerId, kind: Sym, card: Option<CardId>, ctx: &Ctx) -> Res {
    crate::t6stats::wipe(g, p, card);
    let prev_batch = batch_begin(g); // creatures destroyed together die simultaneously
    let prev = g.destroyer.replace(p); // Karmic Justice: who destroyed them
    g.resolving += 1;
    // --- Tiers 4/5 (miirym): Wrathful Red Dragon sees each Dragon dealt the wipe's damage, dying with them or not
    let wrath = if kind == "dmg13" { crate::impls::t45_miirym::wrathful_wipe(g, 13) } else { vec![] };
    // "They can't be regenerated" (Wrath of God: the card's `noregen` tag)
    let prev_noregen = g.noregen;
    g.noregen |= card.is_some_and(|c| g.db.get(c).tag(Tag::Noregen));
    let r = if matches!(kind, "dmg13" | "nib") {
        // damage: all of it is worked out and dealt before anything dies of it
        at_once(g, |g| apply_wipe_inner(g, p, kind, card, ctx))
    } else {
        apply_wipe_inner(g, p, kind, card, ctx)
    };
    g.noregen = prev_noregen;
    batch_end(g, prev_batch);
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
        // the player River's Rebuke targets, still a legal target as it resolves
        "rebuke" => ctx
            .victim
            .filter(|&v| crate::engine::values::may_target_player(g, p, v, Colors::from_letters("U")))
            .into_iter()
            .collect(),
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
    let (mut biggest, mut x_dmg) = (None, 0);
    if kind == "nib" {
        let cr: Vec<PermId> = g.player(p).perms.iter().copied().filter(|&m| g.is_creature(m)).collect();
        biggest = NIB_SRC.with(|c| c.get()).filter(|m| cr.contains(m)).or_else(|| max_by(&cr, |m| epow(g, m) as f64));
        x_dmg = biggest.map_or(0, |b| epow(g, b));
    }
    let mon_q = crate::impls::marchesa::monument_live(g, q); // q's creatures are indestructible: -X/-X still kills them
    // the wipe destroys its victims together (CR 701.8 destroy, 702.12b indestructible: it is checked as they all go), but
    // the engine one at a time: with q's Monument among them, it goes last, or its statics would be off for the creatures after it
    let mut order = g.player(q).perms.clone();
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
        let cmc = g.perm(m).cd.map(|c| g.db.get(c).cmc);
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
                    // -X/-X: only toughness X or less. Under its controller's Eldrazi Monument it dies to toughness,
                    // not to destroy (indestructible does not stop it)
                    die(g, m, if mon_q { "sba" } else { "destroy" })?;
                }
            }
            "destroy" => die(g, m, "destroy")?,
            "minus" => die(g, m, if mon_q { "sba" } else { "destroy" })?,
            "exile" => exile_perm(g, m)?,
            "dmg13" => {
                if crate::engine::life::strike(g, p, None, m, 13)? {
                    crate::engine::damage::kill(g, m, intern("destroy"), Some(p), g.noregen, false)?;
                }
            }
            "austere" => {
                if cmc.is_some_and(|c| c >= 4) {
                    die(g, m, "destroy")?;
                }
            }
            "nib" if Some(m) != biggest && crate::engine::life::strike(g, p, biggest, m, x_dmg)? => {
                crate::engine::damage::kill(g, m, intern("destroy"), Some(p), g.noregen, false)?;
            }
            _ => {}
        }
        let line = |g: &Game| format!("      {} ({}) is removed by the wipe ({})", wiped, g.player(q).name, kind);
        if !g.perm(m).on_bf && !g.perm(m).phased {
            crate::glog!(g, "{}", line(g));
        } else if crate::engine::damage::dying(g, m) && g.log.is_some() {
            let text = line(g); // (a death by damage waits for the end of the event)
            crate::engine::damage::note_death(g, m, || text);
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
