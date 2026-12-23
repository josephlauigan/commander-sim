//! Frozen HEAD~2 entry implementation used only as a differential reference.
mod play_common;
use play_common::*;
use sim_core::cardcode;
use sim_core::engine::hooks::fire_trigger;
use sim_core::engine::repl;
use sim_core::engine::values::*;
use sim_core::engine::zones::*;
use sim_core::flow::Res;
use sim_core::hooks::{Call, Event};
use sim_core::ids::CardId;
use sim_core::state::{CopyExc, CopyOf, DataKey, Val};
use sim_core::tag::Tag;

#[test]
fn ordinary_entry_matches_pre_refactor_state_and_rng() {
    for deck in ["captain_sisay", "tymna_esior", "yoshimaru"] {
        for name in [
            "Llanowar Elves",
            "Grave Titan",
            "Moss Diamond",
            "Hangarback Walker",
            "Freestrider Commando",
            "Soul Warden",
            "Yoshimaru, Ever Faithful",
            "Mox Diamond",
            "Diamond Mare",
            "Village Bell-Ringer",
        ] {
            let mut current = table(&[deck, "yshtola"]);
            current.log = Some(vec![]);
            perm(&mut current, P0, "Panharmonicon");
            let c = take(&mut current, P0, name);
            let mut before = current.clone();
            let how = Enter { was_cast: true, x: 2, ..Enter::default() };
            let a = enter(&mut current, P0, c, how).unwrap();
            let b = baseline_enter(&mut before, P0, c, how).unwrap();
            assert_eq!(a, b, "{deck}: {name}");
            // Game's Debug includes the whole player/arena state, trigger queue, hook order,
            // counters, libraries, log and all RNG streams. Both games share the registry.
            assert_eq!(format!("{current:?}"), format!("{before:?}"), "{deck}: {name}");
        }
    }
}

#[test]
fn counters_token_copy_and_commander_entry_match_pre_refactor() {
    for deck in ["captain_sisay", "tymna_esior", "yoshimaru"] {
        for is_token in [false, true] {
            let mut current = table(&[deck, "yshtola"]);
            current.log = Some(vec![]);
            for n in ["Doubling Season", "Hardened Scales", "Panharmonicon", "Soul Warden"] {
                perm(&mut current, P0, n);
            }
            let c = current.player(P0).cmd;
            let mut before = current.clone();
            let how = Enter { token: is_token, plus: 1, ..Enter::default() };
            enter(&mut current, P0, c, how).unwrap();
            baseline_enter(&mut before, P0, c, how).unwrap();
            assert_eq!(format!("{current:?}"), format!("{before:?}"), "{deck}: token={is_token}");
        }
    }
}

#[test]
fn repeated_blink_entries_preserve_queue_order_and_rng() {
    for deck in ["captain_sisay", "tymna_esior", "yoshimaru"] {
        let mut current = table(&[deck, "yshtola"]);
        current.log = Some(vec![]);
        for n in ["Panharmonicon", "Soul Warden", "Yoshimaru, Ever Faithful"] {
            perm(&mut current, P0, n);
        }
        let mut m = perm(&mut current, P0, "Village Bell-Ringer");
        let mut before = current.clone();
        let c = current.perm(m).card();
        for _ in 0..5 {
            leave(&mut current, m).unwrap();
            leave(&mut before, m).unwrap();
            let old = m;
            m = enter(&mut current, P0, c, Enter::default()).unwrap();
            assert_eq!(baseline_enter(&mut before, P0, c, Enter::default()).unwrap(), m);
            exiled_from_bf(&mut current, old, Some(m)).unwrap();
            exiled_from_bf(&mut before, old, Some(m)).unwrap();
            assert_eq!(format!("{current:?}"), format!("{before:?}"), "{deck}: blink return");
            assert!(!current.stopped);
        }
    }
}
#[test]
fn crusade_tapped_mox_copy_and_quiet_entries_match_pre_refactor() {
    // (setup permanents as (seat, name), a card in hand, the card entering, skip_etb, was_cast): each case runs the current
    // `enter` and the frozen one on the same clone and compares the whole state and RNG streams
    type Case = (&'static [(usize, &'static str)], Option<&'static str>, &'static str, bool, bool);
    let cases: &[Case] = &[
        // Cathars' Crusade's inline counters (`repl::crusade_counters`)
        (&[(0, "Cathars' Crusade"), (0, "Llanowar Elves")], None, "Grave Titan", false, true),
        (&[(0, "Cathars' Crusade"), (0, "Soul Warden")], None, "Hangarback Walker", false, true),
        // enters-tapped replacements, an opposing one and a general one
        (&[(1, "Thalia, Heretic Cathar")], None, "Llanowar Elves", false, true),
        (&[(0, "Thalia, Heretic Cathar")], None, "Llanowar Elves", false, true),
        (&[(1, "Authority of the Consuls")], None, "Grave Titan", false, true),
        // Mox Diamond put onto the battlefield (not cast): a land to discard, and none
        (&[], Some("Forest"), "Mox Diamond", false, false),
        (&[], None, "Mox Diamond", false, false),
        // `enter_copy` cards: a copy of the best permanent, a mirror, a Spark Double, Metamorph
        (&[(1, "Grave Titan")], None, "Clever Impersonator", false, true),
        (&[(1, "Grave Titan")], None, "Phyrexian Metamorph", false, true),
        (&[(0, "Llanowar Elves")], None, "Cursed Mirror", false, true),
        (&[(0, "Grave Titan")], None, "Spark Double", false, true),
        // the quiet paths: no enters effects (Venser's counter), Hushbringer
        (&[], None, "Grave Titan", true, true),
        (&[(0, "Soul Warden")], None, "Llanowar Elves", true, true),
        (&[(1, "Hushbringer")], None, "Grave Titan", false, true),
        (&[(1, "Tishana's Tidebinder")], None, "Grave Titan", false, true),
    ];
    for (i, (setup, in_hand, name, skip_etb, was_cast)) in cases.iter().enumerate() {
        let mut current = table(&["captain_sisay", "yshtola"]);
        current.log = Some(vec![]);
        for &(seat, n) in *setup {
            perm(&mut current, PlayerId(seat as u8), n);
        }
        if let Some(h) = in_hand {
            let c = take(&mut current, P0, h);
            current.player_mut(P0).hand.push(c);
        }
        current.skip_etb = *skip_etb;
        let c = take(&mut current, P0, name);
        let mut before = current.clone();
        let how = Enter { was_cast: *was_cast, ..Enter::default() };
        let a = enter(&mut current, P0, c, how).unwrap();
        let b = baseline_enter(&mut before, P0, c, how).unwrap();
        assert_eq!(a, b, "case {i}: {name}");
        assert_eq!(format!("{current:?}"), format!("{before:?}"), "case {i}: {name} {setup:?}");
    }
}

fn baseline_enter(g: &mut Game, p: PlayerId, cd: CardId, how: Enter) -> Res<PermId> {
    g.tick()?;
    let from_gy = sim_core::impls::t12_brago_meren::from_gy(g, cd); // --- Tiers 1/2 (brago-meren): Twilight Diviner
    let mut cd = cd;
    if g.db.get(cd).tag(Tag::Moxd) && !how.was_cast {
        // Mox Diamond put onto the battlefield (Urza's Saga): the same replacement as when cast
        if !mox_discard(g, p)? {
            g.player_mut(p).gy.push(cd);
            sim_core::glog!(g, "    Mox Diamond goes to the graveyard (no land card discarded)");
            return Ok(g.new_perm(p, Some(cd), "Token", 0, 0)); // never on the battlefield
        }
    }
    // "enters as a copy of ...": a replacement effect, applied as the permanent is created (no 0/0 stand-in, no
    // enters triggers of the clone itself: the copied card's are the ones that fire)
    let mut phys = None;
    let mut exc = how.exc;
    let copy = if let Some(f) = g.registry.get(cd).and_then(|i| i.enter_copy) {
        f(g, p, cd)
    } else if g.db.get(cd).tag(Tag::Clone) {
        // Phyrexian Metamorph: copy the best creature or artifact on the battlefield
        let cands: Vec<PermId> = g
            .players
            .iter()
            .filter(|q| q.alive)
            .flat_map(|q| q.perms.iter().copied())
            .filter(|&x| {
                let y = g.perm(x);
                y.cd.is_some_and(|c| {
                    let d = g.db.get(c);
                    !g.player(y.owner).is_commander(c)
                        && (g.is_creature(x) || d.types.has(sim_core::cards::Types::ARTIFACT))
                        && !d.tag(Tag::Clone)
                })
            })
            .collect();
        max_by(&cands, |x| pval(g, x)).map(|b| CopyOf { cd: g.perm(b).cd.unwrap(), exc: CopyExc::default(), of: None })
    } else {
        None
    };
    if let Some(c) = copy {
        phys = Some(cd);
        cd = c.cd;
        exc = exc.or(Some(c.exc));
        // --- urdragon: the copied card may itself say "as this enters, you may have it become a copy" (Sculpting Steel
        // copying Cursed Mirror; a token copy of Cursed Mirror): that replacement applies too, in addition
        if let Some(c2) = g.registry.get(cd).and_then(|i| i.enter_copy).and_then(|f| f(g, p, cd)) {
            cd = c2.cd;
            let (a, b) = (exc.unwrap_or_default(), c2.exc);
            exc = Some(CopyExc { haste: a.haste || b.haste, revert_to: b.revert_to.or(a.revert_to), ..a });
        }
    }
    let m = g.new_perm(p, Some(cd), "Token", 0, 0);
    g.perm_mut(m).token = how.token;
    g.enter_no += 1;
    let d = g.db.get(cd);
    let (haste, has_dsl, loyalty) = (d.tag(Tag::Haste), d.has_dsl(), d.start_loyalty);
    let born = g.enter_no;
    // Spark Double's copy: an additional +1/+1 counter if it's a creature, an additional loyalty counter if it's a
    // planeswalker
    let spark = sim_core::impls::common::spark_bonus(g, phys);
    let (spark_plus, loyalty) = match loyalty {
        Some(l) => (0, Some(l + spark)),
        None => (if d.creature { spark } else { 0 }, None),
    };
    let plus = how.plus + spark_plus + sim_core::impls::green_cards::enters_with(g, p, cd, how.was_cast) // Wildgrowth Archaic
        + sim_core::impls::karn_engines::hangar_counters(g, cd, how.was_cast, how.x); // Hangarback Walker: X counters
    // the enter step's counters (614.1c): Doubling Season doubles a planeswalker's loyalty (once: the old `etb` hook
    // in impls/t3.rs doubled it again), undying's counter and the counters it enters with; Scales, Vorinclex, Solemnity
    let (v_loy, v_undying, v_plus) = repl::enter_counters(g, p, m, loyalty, plus);
    let x = g.perm_mut(m);
    x.orig = how.orig.unwrap_or(p);
    x.sick = how.sick && !haste;
    x.phys = phys;
    x.born = born;
    if how.rivaz_exile > 0 {
        x.data.set(DataKey::RivazExile, Val::Int(how.rivaz_exile as i64));
    }
    if how.x > 0 {
        x.data.set(DataKey::CastX, Val::Int(how.x as i64));
    }
    if how.not_creature {
        x.data.set(DataKey::NotCreature, Val::Bool(true));
    }
    if loyalty.is_some() {
        x.loyalty = Some(v_loy); // Doubling Season: twice the loyalty; Vorinclex
    }
    if how.undying {
        x.plus = v_undying; // returns with its +1/+1 counter (so it survives -X/-X effects)
        x.undying = true;
    }
    if plus != 0 {
        x.plus = v_plus; // enters with counters (persist: -1)
    }
    if let Some(e) = exc {
        x.exc = e;
        if let Some((pw, th)) = e.pt {
            (x.pow, x.tgh) = (pw, th);
        }
        x.fly |= e.fly;
        x.sick = x.sick && !e.haste;
        if let Some(s) = e.add_subtype.or(e.only_subtype) {
            x.ttypes.push(s);
        }
        if e.vanishing > 0 {
            x.data.set(DataKey::Vanish, sim_core::state::Val::Int(e.vanishing as i64)); // --- card-models-2
        }
    }
    x.on_bf = true;
    if has_dsl {
        g.dsl_on = true;
    }
    g.player_mut(p).perms.push(m);
    g.bf_ver += 1;
    if from_gy {
        sim_core::impls::t12_brago_meren::mark_from_gy(g, m); // --- Tiers 1/2 (brago-meren)
    }
    if g.registry.get(cd).is_some_and(|i| i.live()) {
        g.hooks.push(m);
    }
    // a replacement effect: it is already tapped as it enters, before any enters trigger sees it
    if repl::enters_tapped(g, p, Some(m)) {
        g.perm_mut(m).tapped = true;
    }
    let entered = g.perm(m).plus; // the counters it entered with (the enter step's, undying's, Hangarback's X)
    cardcode::as_enters(g, p, m)?; // naming a creature type
    if entered > 0 && g.perm(m).on_bf {
        repl::scourge_grows(g, m); // counters it enters with are counters put on it (CR 122.6): Wildwood Scourge
    }
    let st = g.turn_stamp();
    g.entered.retain(|e| e.0 == st);
    g.entered.push((st, m));
    sim_core::impls::t45_krenko::note_entered(g, p, &[m]); // --- Tiers 4/5 (krenko): Hobgoblin Bandit Lord
    let creature = g.db.get(cd).creature && !how.not_creature;
    // (Hushbringer silences what the creature entering triggers, not how it enters: `enter_silenced`; there is no enters
    // trigger for Tishana's Tidebinder to counter then)
    let quiet = g.skip_etb || (creature && !repl::hushed(g) && cardcode::tidebinder_response(g, p, m)?);
    if quiet {
        // an enchantment's own enters hook still runs (it sets itself up)
        let d = g.db.get(cd);
        if let Some(imp) = g.registry.get(cd).copied()
            && g.perm(m).on_bf
            && d.types.has(sim_core::cards::Types::ENCHANTMENT)
            && !d.creature
            && let Some(f) = imp.etb
        {
            f(g, m, p, m)?;
        }
        return held_triggers_go(g, m);
    }
    if creature {
        creature_entered(g, p, m)?;
    }
    if g.perm(m).on_bf {
        do_etb(g, p, m)?;
    }
    if g.dsl_on && g.perm(m).on_bf {
        let fired =
            sim_core::dsl::Fired { perm: Some(m), owner: Some(p), was_cast: how.was_cast, ..Default::default() };
        sim_core::dsl::fire(g, "etb", fired)?;
    }
    if !g.hooks.is_empty() && g.perm(m).on_bf {
        g.last_cast_etb = how.was_cast;
        let r = fire_trigger(g, Event::Etb, Call::Etb { p, m });
        g.last_cast_etb = false;
        r?;
    }
    held_triggers_go(g, m)
}

/// the end of an entry at top level: what it queued without flushing (Wildwood Scourge's trigger for counters it entered with,
/// or put by Cathars' Crusade) goes on the stack now (CR 603.3); inside a spell or ability the flush at its end does it
fn held_triggers_go(g: &mut Game, m: PermId) -> Res<PermId> {
    if g.resolving == 0 && !g.trig_queue.is_empty() && !g.over {
        sim_core::engine::stack::flush_triggers(g)?;
    }
    Ok(m)
}
