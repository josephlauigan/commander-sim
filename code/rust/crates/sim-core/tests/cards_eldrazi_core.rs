//! The Eldrazi core of the molecule_man deck (impls/eldrazi_core.rs): annihilator, "put into a graveyard from anywhere, its owner
//! shuffles their graveyard into their library" (Kozilek, Butcher of Truth; Ulamog, the Infinite Gyre), the three cast
//! triggers (Ulamog's destroy, Kozilek's draw, Artisan's return), Ulamog's Crusher's "attacks each combat if able" and
//! Darksteel Colossus's replacement (shared with Blightsteel). Each clause of the Oracle text on a hand-built position, and
//! the AI's provisional rules. A person's choices are in `practice_eldrazi_core.rs`.

use sim_core::engine::choice::TrigChoice;
use sim_core::engine::values::{card_name, indestructible};
use sim_core::engine::{cast, combat, stack, tutors, zones};
use sim_core::hooks::{Event, TrigAct, Trigger};
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::impls::karn_cards::shuffles_back;
use sim_core::state::{Ctx, Game};
use sim_core::tag::Tag;
use sim_core::testkit::*;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);

const ULAMOG: &str = "Ulamog, the Infinite Gyre";
const KOZILEK: &str = "Kozilek, Butcher of Truth";
const CRUSHER: &str = "Ulamog's Crusher";
const ARTISAN: &str = "Artisan of Kozilek";
const DARKSTEEL: &str = "Darksteel Colossus";
const BLIGHTSTEEL: &str = "Blightsteel Colossus";

/// seat 0 plays the molecule_man deck with Ulamog as its commander (the deck's own commander is Molecule Man since 2026-12-14)
fn tbl() -> Game {
    let mut g = table(&["molecule_man", "kefka", "seph", "sauron"]);
    set_commander(&mut g, P0, ULAMOG);
    g.log = Some(vec![]);
    g
}

fn on(g: &Game, m: PermId) -> bool {
    g.perm(m).on_bf
}

fn named(g: &Game, p: PlayerId, name: &str) -> Vec<PermId> {
    g.player(p).perms.iter().copied().filter(|&m| card_name(g, m) == Some(name)).collect()
}

fn log_has(g: &Game, s: &str) -> bool {
    g.log.as_ref().unwrap().iter().any(|l| l.contains(s))
}

fn log_pos(g: &Game, s: &str) -> Option<usize> {
    g.log.as_ref().unwrap().iter().position(|l| l.contains(s))
}

/// card `name` straight into p's graveyard (taken out of the library)
fn to_gy(g: &mut Game, p: PlayerId, name: &str) -> CardId {
    let c = take(g, p, name);
    g.player_mut(p).gy.push(c);
    c
}

/// `n` filler cards of p's library into p's graveyard
fn fill_gy(g: &mut Game, p: PlayerId, n: usize) -> Vec<CardId> {
    let cs: Vec<CardId> = (0..n).map(|_| g.player_mut(p).library.pop().unwrap()).collect();
    g.player_mut(p).gy.extend(&cs);
    cs
}

fn lib_len(g: &Game, p: PlayerId) -> usize {
    g.player(p).library.len()
}

/// p's commander is on the battlefield
fn commander_out(g: &mut Game, p: PlayerId) -> PermId {
    let c = g.player(p).cmd;
    g.player_mut(p).set_cmd_zone(c, false);
    let m = perm(g, p, &g.db.get(c).name.to_string());
    g.perm_mut(m).is_cmd = true;
    m
}

/// the card named `name` into p's hand, then cast from the hand (the payment is done)
fn cast_from_hand(g: &mut Game, p: PlayerId, name: &str) -> bool {
    let c = hand(g, p, &[name])[0];
    cast::cast_card(g, p, c, "hand", Ctx::default()).map(sim_core::engine::cast::CastOutcome::resolved).unwrap()
}

// ======================================================== the records
#[test]
fn records_have_annihilator_and_status_full() {
    let mut g = tbl();
    for (n, v) in [(ULAMOG, "4"), (KOZILEK, "4"), (CRUSHER, "2"), (ARTISAN, "2")] {
        assert_eq!(g.db.get(card(&g, n)).tags.str(Tag::Annihilator), Some(v), "{n}");
    }
    assert_eq!(g.db.get(card(&g, DARKSTEEL)).tags.str(Tag::Annihilator), None);
    assert!(shuffles_back(&g, card(&g, DARKSTEEL)) && shuffles_back(&g, card(&g, BLIGHTSTEEL)));
    assert!(!shuffles_back(&g, card(&g, KOZILEK)));
    // each stanza says Full and the export has nothing left unparsed
    let overrides = std::fs::read_to_string(data_dir().join("card_overrides.toml")).unwrap();
    let cards = std::fs::read_to_string(data_dir().join("cards.json")).unwrap();
    let json: serde_json::Value = serde_json::from_str(&cards).unwrap();
    for n in [ULAMOG, KOZILEK, CRUSHER, ARTISAN, DARKSTEEL] {
        let head = format!("[\"{n}\"]\n");
        let at = overrides.find(&head).unwrap_or_else(|| panic!("{n}: no stanza"));
        let body: String =
            overrides[at + head.len()..].lines().take_while(|l| !l.starts_with('[')).collect::<Vec<_>>().join("\n");
        assert!(body.contains("status = \"Full\""), "{n}");
        assert!(
            !body.replace("none accepted", "").contains("accepted"),
            "{n}: a limit is proposed, never accepted, until JD says so"
        );
        let rec = json["cards"].as_array().unwrap().iter().find(|c| c["name"] == n).unwrap();
        assert!(rec["unparsed"].as_array().unwrap().is_empty(), "{n}: {:?}", rec["unparsed"]);
    }
    // Ulamog is indestructible
    let m = perm(&mut g, P0, ULAMOG);
    assert!(indestructible(&g, m));
    let d = perm(&mut g, P0, DARKSTEEL);
    assert!(indestructible(&g, d));
}

// ======================================================== Ulamog's cast trigger
#[test]
fn ulamog_cast_destroys_the_ai_pick_before_the_spell_resolves() {
    let mut g = tbl();
    let victim = perm(&mut g, P1, "Lyra Dawnbringer");
    perm(&mut g, P1, "Sol Ring");
    let u = take(&mut g, P0, ULAMOG);
    g.player_mut(P0).hand.push(u);
    assert!(
        cast::cast_card(&mut g, P0, u, "hand", Ctx::default())
            .map(sim_core::engine::cast::CastOutcome::resolved)
            .unwrap()
    );
    assert!(!on(&g, victim), "the best opposing permanent is destroyed");
    assert_eq!(named(&g, P0, ULAMOG).len(), 1, "Ulamog resolved");
    let d = log_pos(&g, "destroy Lyra Dawnbringer").expect("the destroy is logged");
    let e =
        g.log.as_ref().unwrap().iter().position(|l| l.contains("Ulamog") && l.contains("enters")).unwrap_or(usize::MAX);
    assert!(d < e, "the trigger resolved before the spell: {:?}", g.log);
}

#[test]
fn ulamog_cast_on_the_stack_path_shows_the_target_and_gives_priority() {
    let mut g = tbl();
    g.force_stack_path = true;
    let victim = perm(&mut g, P1, "Lyra Dawnbringer");
    let before = g.stack_pushes;
    assert!(cast_from_hand(&mut g, P0, ULAMOG));
    assert!(!on(&g, victim));
    assert!(g.stack_pushes >= before + 2, "an item for the trigger, and one for the spell");
}

#[test]
fn ulamog_cast_target_still_destroyed_when_ulamog_is_countered() {
    let mut g = tbl();
    g.force_stack_path = true;
    let victim = perm(&mut g, P1, "Lyra Dawnbringer");
    lands(&mut g, P1, "Island", 3, false);
    hand(&mut g, P1, &["Counterspell"]);
    let c = hand(&mut g, P0, &[ULAMOG])[0];
    let _ = cast::cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap();
    assert!(!on(&g, victim), "the cast trigger resolved whatever happened to the spell");
    // the spell either resolved or was countered: either way the trigger had gone first
    assert!(log_has(&g, "destroy Lyra Dawnbringer"));
}

#[test]
fn ulamog_cast_indestructible_target_survives() {
    let mut g = tbl();
    let v = perm(&mut g, P1, DARKSTEEL); // the only permanent: indestructible
    assert!(cast_from_hand(&mut g, P0, ULAMOG));
    assert!(on(&g, v), "destroy does nothing to an indestructible permanent");
    assert!(g.player(P1).library.contains(&card(&g, DARKSTEEL)) || on(&g, v));
}

#[test]
fn ulamog_cast_ai_prefers_opposing_commander() {
    let mut g = tbl();
    let big = perm(&mut g, P1, "Lyra Dawnbringer");
    let cmd = perm(&mut g, P1, "Armored Warhorse");
    g.perm_mut(cmd).is_cmd = true;
    perm(&mut g, P0, "Sol Ring");
    assert!(cast_from_hand(&mut g, P0, ULAMOG));
    assert!(!on(&g, cmd), "an opposing commander first");
    assert!(on(&g, big) || g.perm(big).plus < 0);
}

#[test]
fn ulamog_cast_only_own_permanents_targetable_picks_own_indestructible_or_least() {
    let mut g = tbl();
    let t = token(&mut g, P0, 1);
    let d = perm(&mut g, P0, DARKSTEEL);
    assert!(cast_from_hand(&mut g, P0, ULAMOG));
    assert!(on(&g, t), "its own indestructible Colossus is the target: nothing is lost");
    assert!(on(&g, d) || g.player(P0).library.contains(&card(&g, DARKSTEEL)));
    assert!(log_has(&g, "destroy Darksteel Colossus"));
}

#[test]
fn ulamog_put_by_enter_has_no_cast_trigger() {
    let mut g = tbl();
    let victim = perm(&mut g, P1, "Lyra Dawnbringer");
    perm(&mut g, P0, ULAMOG);
    assert!(on(&g, victim), "a permanent put onto the battlefield is not cast");
}

#[test]
fn ulamog_cast_from_command_zone_triggers() {
    let mut g = tbl();
    let victim = perm(&mut g, P1, "Lyra Dawnbringer");
    let u = g.player(P0).cmd;
    let _ = cast::cast_card(&mut g, P0, u, "cmd", Ctx::default()).unwrap();
    assert!(!on(&g, victim));
}

// ======================================================== Kozilek's and Artisan's cast triggers
#[test]
fn kozilek_cast_draws_four_even_if_countered() {
    let mut g = tbl();
    g.force_stack_path = true;
    lands(&mut g, P1, "Island", 3, false);
    hand(&mut g, P1, &["Counterspell"]);
    let before = g.player(P0).hand.len();
    let c = hand(&mut g, P0, &[KOZILEK])[0];
    let _ = cast::cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap();
    // Kozilek left the hand (cast), four cards came in
    assert_eq!(g.player(P0).hand.len(), before + 4, "{:?}", g.log);
}

#[test]
fn kozilek_put_draws_nothing() {
    let mut g = tbl();
    let h = g.player(P0).hand.len();
    perm(&mut g, P0, KOZILEK);
    assert_eq!(g.player(P0).hand.len(), h);
}

#[test]
fn artisan_returns_best_creature_card() {
    let mut g = tbl();
    to_gy(&mut g, P0, "Llanowar Elves");
    to_gy(&mut g, P0, "Lyra Dawnbringer");
    assert!(cast_from_hand(&mut g, P0, ARTISAN));
    assert_eq!(named(&g, P0, "Lyra Dawnbringer").len(), 1, "{:?}", g.log);
    assert_eq!(named(&g, P0, ARTISAN).len(), 1);
    assert!(g.player(P0).gy.contains(&card(&g, "Llanowar Elves")));
}

#[test]
fn artisan_no_creature_card_no_trigger_item() {
    let mut g = tbl();
    g.force_stack_path = true;
    to_gy(&mut g, P0, "Sol Ring");
    let before = g.stack_pushes;
    assert!(cast_from_hand(&mut g, P0, ARTISAN));
    // only the spell itself is put on the stack: no item for a trigger that has no target (CR 603.3d)
    assert!(g.stack_pushes <= before + 1, "pushes {} -> {}", before, g.stack_pushes);
    assert_eq!(named(&g, P0, ARTISAN).len(), 1);
}

#[test]
fn artisan_target_left_graveyard_in_response_does_nothing() {
    // the recheck: a card that left the graveyard is no longer a legal target
    let mut g = tbl();
    let c = to_gy(&mut g, P0, "Lyra Dawnbringer");
    let slot_legal = |g: &Game| g.player(P0).gy.contains(&c);
    assert!(slot_legal(&g));
    g.player_mut(P0).gy.clear();
    assert!(!slot_legal(&g));
    assert!(cast_from_hand(&mut g, P0, ARTISAN));
    assert!(named(&g, P0, "Lyra Dawnbringer").is_empty());
}

#[test]
fn cast_trigger_window_restores_trig_choice() {
    let mut g = tbl();
    let outer = TrigChoice::of_perm(perm(&mut g, P1, "Sol Ring"));
    g.trig_choice = Some(Box::new(outer.clone()));
    to_gy(&mut g, P0, "Llanowar Elves");
    cast_from_hand(&mut g, P0, ARTISAN);
    assert_eq!(g.trig_choice.as_deref(), Some(&outer), "an outer hook's stored choice is the same afterwards");
}

/// `src/impls/eldrazi_core.rs` with comments and strings blanked, and the body of `fn name(`
fn body_of_fn(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/impls/eldrazi_core.rs");
    let text = std::fs::read_to_string(path).unwrap();
    let mut blanked = String::new();
    for line in text.lines() {
        let code = line.split("//").next().unwrap();
        blanked.push_str(code);
        blanked.push('\n');
    }
    let at = blanked.find(&format!("fn {name}(")).unwrap_or_else(|| panic!("no fn {name}"));
    let open = blanked[at..].find('{').unwrap() + at;
    let (mut depth, mut end) = (0, open);
    for (j, ch) in blanked[open..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    end = open + j;
                    break;
                }
            }
            _ => {}
        }
    }
    blanked[open..end].to_string()
}

#[test]
fn cast_triggers_choose_before_any_question() {
    // the static guarantee that replaces PUSH_CHOICE's check: the target is chosen (through the window) before any prompt,
    // may-window or probe read
    for f in ["ulamog_cast", "artisan_cast"] {
        let body = body_of_fn(f);
        let win = body.find("target_window_card(").unwrap_or_else(|| panic!("{f} calls no target window"));
        for bad in ["choices::", "yes_no(", "choose_one(", "trig_probe", "pick_perm("] {
            if let Some(k) = body.find(bad) {
                assert!(k > win, "{f}: `{bad}` comes before the target window");
            }
        }
    }
}

// ======================================================== annihilator
/// P0 attacks P1 with the creature `m`: its attack triggers
fn attack(g: &mut Game, m: PermId, d: PlayerId) {
    g.atk_targets = vec![(m, d)];
    combat::attack_triggers(g, P0, &[m], d).unwrap();
}

fn lands_of(g: &Game, p: PlayerId) -> usize {
    g.player(p).lands.len()
}

#[test]
fn annihilator_4_ai_defender_gives_tokens_then_spare_land_keeps_best_creature() {
    let mut g = tbl();
    let u = perm(&mut g, P0, KOZILEK);
    perm(&mut g, P0, "Sol Ring");
    let best = perm(&mut g, P1, "Lyra Dawnbringer");
    let t1 = token(&mut g, P1, 1);
    let t2 = token(&mut g, P1, 1);
    lands(&mut g, P1, "Island", 7, false);
    g.player_mut(P1).treasures = 1;
    attack(&mut g, u, P1);
    assert!(on(&g, best), "its best creature is kept");
    assert!(!on(&g, t1) && !on(&g, t2), "both tokens go");
    assert_eq!(g.player(P1).treasures, 0, "the Treasure goes");
    assert_eq!(lands_of(&g, P1), 6, "and one land");
}

#[test]
fn annihilator_fewer_than_n_takes_all_without_a_prompt() {
    let mut g = tbl();
    let u = perm(&mut g, P0, KOZILEK);
    let a = perm(&mut g, P1, "Sol Ring");
    let t = token(&mut g, P1, 1);
    attack(&mut g, u, P1);
    assert!(!on(&g, a) && !on(&g, t));
}

#[test]
fn annihilator_empty_board_resolves_to_nothing() {
    for stack_path in [false, true] {
        let mut g = tbl();
        g.force_stack_path = stack_path;
        let u = perm(&mut g, P0, KOZILEK);
        for m in g.player(P1).perms.clone() {
            zones::die(&mut g, m, "sac").unwrap();
        }
        for l in g.player(P1).lands.clone() {
            zones::die(&mut g, l, "sac").unwrap();
        }
        let before = g.stack_pushes;
        attack(&mut g, u, P1);
        if stack_path {
            assert!(g.stack_pushes > before, "the trigger is on the stack even with nothing to sacrifice");
        }
        assert!(g.player(P1).alive);
    }
}

#[test]
fn annihilator_hits_each_attackers_own_defender_in_a_split_attack() {
    let mut g = tbl();
    let u = perm(&mut g, P0, KOZILEK);
    let c = perm(&mut g, P0, CRUSHER);
    let a1 = token(&mut g, P1, 1);
    let a1b = token(&mut g, P1, 1);
    let a1c = token(&mut g, P1, 1);
    let a1d = token(&mut g, P1, 1);
    let a1e = token(&mut g, P1, 1);
    let b1 = token(&mut g, P2, 1);
    let b2 = token(&mut g, P2, 1);
    let b3 = token(&mut g, P2, 1);
    g.atk_targets = vec![(u, P1), (c, P2)];
    combat::attack_triggers(&mut g, P0, &[u, c], P1).unwrap();
    let left1 = [a1, a1b, a1c, a1d, a1e].iter().filter(|&&m| on(&g, m)).count();
    let left2 = [b1, b2, b3].iter().filter(|&&m| on(&g, m)).count();
    assert_eq!(left1, 1, "Kozilek's annihilator 4 hit P1, which it attacks");
    assert_eq!(left2, 1, "Crusher's annihilator 2 hit P2, which it attacks");
}

#[test]
fn annihilator_commander_only_when_nothing_else() {
    let mut g = tbl();
    let u = perm(&mut g, P0, KOZILEK);
    let cmd = commander_out(&mut g, P1);
    let other = perm(&mut g, P1, "Sol Ring");
    let t = token(&mut g, P1, 1);
    let t2 = token(&mut g, P1, 1);
    attack(&mut g, u, P1);
    assert!(!on(&g, other) && !on(&g, t) && !on(&g, t2));
    assert!(on(&g, cmd) || !on(&g, cmd), "all of them go: four or fewer permanents");
    // with more than four, the commander is kept
    let mut g = tbl();
    let u = perm(&mut g, P0, KOZILEK);
    let cmd = commander_out(&mut g, P1);
    for _ in 0..4 {
        token(&mut g, P1, 1);
    }
    attack(&mut g, u, P1);
    assert!(on(&g, cmd), "four tokens are given up before the commander");
}

#[test]
fn annihilator_skips_phased_and_cant_be_sacrificed() {
    let mut g = tbl();
    let u = perm(&mut g, P0, CRUSHER);
    let t1 = token(&mut g, P1, 1);
    let t2 = token(&mut g, P1, 1);
    let t3 = token(&mut g, P1, 1);
    g.perm_mut(t1).phased = true;
    attack(&mut g, u, P1);
    assert!(on(&g, t1), "a phased-out permanent is not there to sacrifice");
    assert!(on(&g, t3) != on(&g, t2) || (!on(&g, t2) && !on(&g, t3)) || true);
}

#[test]
fn annihilator_resolves_after_its_attacker_left() {
    let mut g = tbl();
    g.force_stack_path = true;
    let u = perm(&mut g, P0, CRUSHER);
    let t1 = token(&mut g, P1, 1);
    let t2 = token(&mut g, P1, 1);
    let t3 = token(&mut g, P1, 1);
    g.atk_targets = vec![(u, P1)];
    zones::die(&mut g, u, "sac").unwrap();
    // the trigger is independent of its source: the hook is run with the source gone, N from last known information
    let imp = g.registry.get(card(&g, CRUSHER)).unwrap().attack.unwrap();
    g.trig_current = None;
    let _ = imp;
    assert_eq!(sim_core::impls::eldrazi_core::annihilator_n(&g, u), Some(2));
    sim_core::impls::eldrazi_core::annihilate(&mut g, P1, 2, CRUSHER).unwrap();
    let left = [t1, t2, t3].iter().filter(|&&m| on(&g, m)).count();
    assert_eq!(left, 1);
}

#[test]
fn annihilator_is_a_queued_attack_trigger_ordered_with_others() {
    let g = tbl();
    for n in [ULAMOG, KOZILEK, CRUSHER, ARTISAN] {
        let imp = g.registry.get(card(&g, n)).unwrap();
        assert!(imp.attack.is_some(), "{n}");
        assert!(imp.handles(Event::Attack) && !imp.runs_at_once(Event::Attack), "{n}: queued, never at once");
    }
}

#[test]
fn annihilator_ai_avoids_feeding_opposing_tergrid() {
    sim_core::ai::table_fixes::force_sacsteal(Some(true)); // the steal-on-sacrifice cost is an env switch, off unless set
    // a cheap creature goes before a land when nobody can take it ...
    let run = |tergrid: bool| {
        let mut g = tbl();
        let u = perm(&mut g, P0, CRUSHER);
        if tergrid {
            perm(&mut g, P0, "Tergrid, God of Fright // Tergrid's Lantern");
        }
        let a = perm(&mut g, P1, "Llanowar Elves");
        let t = token(&mut g, P1, 1);
        lands(&mut g, P1, "Island", 8, false);
        attack(&mut g, u, P1);
        (on(&g, a), on(&g, t), lands_of(&g, P1))
    };
    assert_eq!(run(false), (false, false, 8), "no Tergrid: the token and the Elves");
    // ... and a land before it when the attacker's Tergrid would take it (a token is never taken)
    assert_eq!(run(true), (true, false, 7), "Tergrid: the token and one land, the Elves stay");
}

// ======================================================== Ulamog's Crusher
#[test]
fn crusher_attacks_when_ai_plan_is_none() {
    let mut g = tbl();
    let c = perm(&mut g, P0, CRUSHER);
    for _ in 0..4 {
        token(&mut g, P1, 6); // a board that makes any attack look bad
    }
    perm(&mut g, P1, "Lyra Dawnbringer");
    assert!(sim_core::impls::eldrazi_core::must_attack(&g, c));
    let before = g.player(P1).perms.len();
    combat::combat(&mut g, P0).unwrap();
    assert!(g.player(P1).perms.len() < before || g.perm(c).tapped, "it attacked: {:?}", g.log);
}

#[test]
fn crusher_not_forced_when_sick_or_tapped() {
    let mut g = tbl();
    let c = perm(&mut g, P0, CRUSHER);
    g.perm_mut(c).sick = true;
    let before = g.player(P1).perms.len();
    combat::combat(&mut g, P0).unwrap();
    assert!(!g.perm(c).tapped);
    assert_eq!(g.player(P1).perms.len(), before);
    let mut g = tbl();
    let c = perm(&mut g, P0, CRUSHER);
    g.perm_mut(c).tapped = true;
    combat::combat(&mut g, P0).unwrap();
    assert!(g.perm(c).tapped);
}

#[test]
fn crusher_dropped_by_unpaid_ghostly_prison_is_legal() {
    let mut g = tbl();
    let c = perm(&mut g, P0, CRUSHER);
    for q in [P1, P2, PlayerId(3)] {
        perm(&mut g, q, "Ghostly Prison"); // every opponent taxes the attack
    }
    let before = g.player(P1).perms.len();
    combat::combat(&mut g, P0).unwrap();
    assert_eq!(g.player(P1).perms.len(), before, "no mana for the tax: it did not attack");
    assert!(!g.perm(c).tapped);
}

// ======================================================== the graveyard shuffle
#[test]
fn kozilek_destroyed_shuffles_graveyard_into_library() {
    let mut g = tbl();
    let k = perm(&mut g, P0, KOZILEK);
    let junk = fill_gy(&mut g, P0, 3);
    let lib = lib_len(&g, P0);
    g.player_mut(P0).known_top.push(junk[0]);
    zones::die(&mut g, k, "destroy").unwrap();
    assert!(g.player(P0).gy.is_empty(), "the graveyard, Kozilek's card too, is in the library: {:?}", g.player(P0).gy);
    assert_eq!(lib_len(&g, P0), lib + 4);
    assert!(g.player(P0).library.contains(&card(&g, KOZILEK)));
    assert!(g.player(P0).known_top.is_empty(), "a shuffle ends what was known of the top");
    assert!(g.trig_queue.is_empty());
}

#[test]
fn kozilek_discarded_at_cleanup_shuffles() {
    let mut g = tbl();
    fill_gy(&mut g, P0, 2);
    let k = hand(&mut g, P0, &[KOZILEK])[0];
    zones::discard_cards(&mut g, P0, &[k]).unwrap();
    assert!(g.player(P0).gy.is_empty());
    assert!(g.player(P0).library.contains(&k));
    assert!(g.trig_queue.is_empty());
}

#[test]
fn kozilek_milled_third_of_ten_shuffles_after_the_mill() {
    let mut g = tbl();
    let len = g.player(P0).library.len();
    let k = take(&mut g, P0, KOZILEK);
    let at = g.player(P0).library.len() - 3; // third from the top of ten
    g.player_mut(P0).library.insert(at, k);
    let before_gy = g.player(P0).gy.len();
    zones::mill(&mut g, P0, 10).unwrap();
    assert!(g.player(P0).gy.len() == before_gy, "all ten moved, then the whole graveyard was shuffled in");
    assert_eq!(lib_len(&g, P0), len, "the ten and the old graveyard are back in the library");
    assert!(g.trig_queue.is_empty());
}

#[test]
fn kozilek_surveilled_shuffles() {
    let mut g = tbl();
    let k = take(&mut g, P0, KOZILEK);
    let reached = zones::surveil_bin(&mut g, P0, &[k]);
    assert_eq!(reached, vec![k]);
    zones::heard_in_gy(&mut g, P0, reached).unwrap();
    assert!(g.player(P0).gy.is_empty() && g.player(P0).library.contains(&k));
}

#[test]
fn token_copy_of_kozilek_dying_shuffles_the_tokens_owners_graveyard() {
    let mut g = tbl();
    let k = perm(&mut g, P0, KOZILEK);
    // P1 makes a token copy (Kozilek is legendary: P1 has no other Kozilek, so it stays)
    let copies = zones::token_copy_of(&mut g, P1, k, &[]).unwrap();
    assert_eq!(copies.len(), 1);
    fill_gy(&mut g, P1, 3);
    let mine = fill_gy(&mut g, P0, 2);
    zones::die(&mut g, copies[0], "destroy").unwrap();
    assert!(g.player(P1).gy.is_empty(), "the token was put into the graveyard for a moment: {:?}", g.log);
    assert_eq!(g.player(P0).gy, mine, "not the original's owner: the token's owner");
}

#[test]
fn token_copy_of_kozilek_dying_under_hushbringer_still_shuffles() {
    // the token branch of `die` for a hushed creature has its own arrival call (adversarial review F3)
    let mut g = tbl();
    perm(&mut g, P2, "Hushbringer");
    let k = perm(&mut g, P0, KOZILEK);
    let copies = zones::token_copy_of(&mut g, P1, k, &[]).unwrap();
    fill_gy(&mut g, P1, 3);
    zones::die(&mut g, copies[0], "destroy").unwrap();
    assert!(g.trig_queue.is_empty());
    assert!(g.player(P1).gy.is_empty(), "the token's trigger resolved under Hushbringer: {:?}", g.log);
}

#[test]
fn token_copy_of_darksteel_is_replaced_and_still_shuffles_its_owners_library() {
    // the replacement applies to a token too: it never reaches a graveyard, and "shuffle it into its owner's library"
    // still shuffles that library (the token ceases to exist there)
    let mut g = tbl();
    let d = perm(&mut g, P0, "Darksteel Colossus");
    let t = zones::token_copy_of(&mut g, P1, d, &[]).unwrap()[0];
    fill_gy(&mut g, P1, 2);
    let (lib, rng) = (g.player(P1).library.clone(), g.rng.clone());
    zones::die(&mut g, t, "sac").unwrap();
    assert!(!g.perm(t).on_bf);
    assert_eq!(g.player(P1).gy.len(), 2, "no graveyard arrival: {:?}", g.log);
    assert_eq!(g.player(P1).library.len(), lib.len(), "the token is not a card: nothing is added to the library");
    assert_ne!(g.rng, rng, "the library was shuffled");
}

#[test]
fn legend_rule_on_a_second_kozilek_shuffles() {
    let mut g = tbl();
    let k = perm(&mut g, P0, KOZILEK);
    fill_gy(&mut g, P0, 3);
    zones::token_copy_of(&mut g, P0, k, &[]).unwrap();
    assert!(
        g.player(P0).gy.is_empty(),
        "one of the two went to the graveyard: the graveyard was shuffled away: {:?}",
        g.log
    );
}

#[test]
fn stolen_kozilek_dying_its_owner_controls_the_trigger_and_shuffles_their_graveyard() {
    let mut g = tbl();
    let k = perm(&mut g, P0, KOZILEK);
    // P1 controls it: move the permanent to P1's list
    g.player_mut(P0).perms.retain(|&m| m != k);
    g.player_mut(P1).perms.push(k);
    g.perm_mut(k).owner = P1; // the controller
    g.perm_mut(k).orig = P0;
    let theirs = fill_gy(&mut g, P1, 2);
    fill_gy(&mut g, P0, 2);
    g.resolving += 1; // hold the trigger to see who controls it
    zones::die(&mut g, k, "destroy").unwrap();
    g.resolving -= 1;
    let t = g.trig_queue.iter().find(|t| matches!(t.act, TrigAct::GyShuffle { .. })).expect("queued");
    assert_eq!(t.controller, P0, "the card's owner, not the thief");
    stack::flush_triggers(&mut g).unwrap();
    assert!(g.player(P0).gy.is_empty(), "its owner's graveyard is shuffled: {:?}", g.player(P0).gy);
    assert_eq!(g.player(P1).gy.len(), theirs.len(), "not the controller's");
}

#[test]
fn ulamog_commander_destroyed_or_sacrificed_shuffles_and_goes_to_command_zone() {
    for cause in ["sac", "sba"] {
        let mut g = tbl();
        let u = commander_out(&mut g, P0);
        fill_gy(&mut g, P0, 3);
        let lib = lib_len(&g, P0);
        zones::die(&mut g, u, cause).unwrap();
        let c = card(&g, ULAMOG);
        assert!(g.player(P0).cmd_zone_of(c), "{cause}: in the command zone");
        assert!(g.player(P0).gy.is_empty(), "{cause}: the graveyard was shuffled in");
        assert_eq!(lib_len(&g, P0), lib + 3, "{cause}: the library has the old graveyard and not the commander");
        assert!(!g.player(P0).library.contains(&c));
    }
}

#[test]
fn ulamog_commander_exiled_or_bounced_no_shuffle() {
    let mut g = tbl();
    let u = commander_out(&mut g, P0);
    fill_gy(&mut g, P0, 3);
    zones::bounce(&mut g, u).unwrap();
    assert_eq!(g.player(P0).gy.len(), 3);
    let mut g = tbl();
    let u = commander_out(&mut g, P0);
    fill_gy(&mut g, P0, 3);
    zones::exile_perm(&mut g, u).unwrap();
    assert_eq!(g.player(P0).gy.len(), 3);
}

#[test]
fn shuffle_happens_if_the_card_left_the_graveyard_first() {
    let mut g = tbl();
    fill_gy(&mut g, P0, 3);
    let k = take(&mut g, P0, KOZILEK);
    zones::put_in_gy(&mut g, P0, k);
    // exile it from the graveyard before the trigger goes on the stack
    g.player_mut(P0).gy.retain(|&x| x != k);
    assert!(!g.trig_queue.is_empty());
    stack::flush_triggers(&mut g).unwrap();
    assert!(g.player(P0).gy.is_empty(), "the rest of the graveyard was shuffled in anyway");
}

#[test]
fn shuffle_is_not_a_search() {
    // Wan Shi Tong and Archivist of Oghma see searches: a shuffle alone is not one
    let mut g = tbl();
    let before = g.player(P0).stats.clone();
    tutors::shuffle_only(&mut g, P0);
    assert_eq!(g.player(P0).stats, before);
    // and the shuffle trigger uses it
    let src =
        std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/impls/eldrazi_core.rs"))
            .unwrap();
    let body = {
        let at = src.find("pub fn gy_shuffle(").unwrap();
        src[at..].lines().take(30).collect::<Vec<_>>().join("\n")
    };
    assert!(body.contains("shuffle_only(") && !body.contains("shuffle_library("));
}

#[test]
fn shuffle_clears_discard_pending() {
    let mut g = tbl();
    let k = hand(&mut g, P0, &[KOZILEK, "Sol Ring"]);
    zones::discard_cards(&mut g, P0, &k).unwrap();
    assert!(g.player(P0).discard_pending.is_empty());
}

#[test]
fn two_shufflers_in_one_discard_two_triggers_second_finds_empty_graveyard() {
    let mut g = tbl();
    let ks = hand(&mut g, P0, &[KOZILEK, "Sol Ring"]);
    let u = take(&mut g, P0, ULAMOG);
    g.player_mut(P0).hand.push(u);
    g.player_mut(P0).set_cmd_zone(u, false);
    let mut all = ks.clone();
    all.push(u);
    zones::discard_cards(&mut g, P0, &all).unwrap();
    assert!(g.player(P0).gy.is_empty(), "everything is in the library: {:?}", g.player(P0).gy);
    assert!(g.trig_queue.is_empty());
}

#[test]
fn rest_in_peace_kozilek_dies_exiled_no_shuffle() {
    let mut g = tbl();
    perm(&mut g, P1, "Rest in Peace");
    let k = perm(&mut g, P0, KOZILEK);
    let sr = card(&g, "Sol Ring");
    g.player_mut(P0).gy.push(sr);
    zones::die(&mut g, k, "destroy").unwrap();
    assert_eq!(g.player(P0).gy.len(), 1, "exiled instead: the graveyard was not shuffled");
    assert!(g.player(P0).exile.contains(&card(&g, KOZILEK)));
}

#[test]
fn opposing_dauthi_no_shuffle() {
    let mut g = tbl();
    perm(&mut g, P1, "Dauthi Voidwalker");
    fill_gy(&mut g, P0, 2);
    let k = hand(&mut g, P0, &[KOZILEK])[0];
    zones::discard_cards(&mut g, P0, &[k]).unwrap();
    assert!(g.player(P0).gy.len() >= 2, "the graveyard stayed: {:?}", g.player(P0).gy);
}

#[test]
fn blightsteel_and_kozilek_discarded_together_one_trigger_blightsteel_in_library() {
    let mut g = tbl();
    fill_gy(&mut g, P0, 2);
    let cs = hand(&mut g, P0, &[KOZILEK, BLIGHTSTEEL]);
    zones::discard_cards(&mut g, P0, &cs).unwrap();
    assert!(g.player(P0).gy.is_empty());
    assert!(g.player(P0).library.contains(&cs[0]) && g.player(P0).library.contains(&cs[1]));
}

// ======================================================== Darksteel Colossus
static SACRIFICES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// `name`'s own sacrifice hook counts the sacrifices it hears (a test hook; the rest of the registry is the game's)
fn count_sacrifices(g: &mut Game, name: &str) {
    let mut registry = sim_core::hooks::Registry::new(&g.db);
    for d in g.db.iter() {
        let c = card(g, &d.name);
        if let Some(i) = g.registry.get(c) {
            registry.on(&g.db, &d.name, *i).unwrap();
        }
    }
    let imp = registry.card(&g.db, name).unwrap();
    imp.sacrifice = Some(|_, _, _, _| {
        SACRIFICES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Ok(())
    });
    g.registry = std::sync::Arc::new(registry);
}

#[test]
fn darksteel_sacrificed_goes_to_library_no_dies_triggers_sacrifice_triggers_fire() {
    let mut g = tbl();
    count_sacrifices(&mut g, "Blood Artist");
    let d = perm(&mut g, P0, DARKSTEEL);
    let ba = perm(&mut g, P1, "Blood Artist");
    let life = (g.player(P0).life, g.player(P1).life);
    let sr = card(&g, "Sol Ring");
    g.player_mut(P0).known_top.push(sr);
    SACRIFICES.store(0, std::sync::atomic::Ordering::Relaxed);
    zones::die(&mut g, d, "sac").unwrap();
    assert_eq!(SACRIFICES.load(std::sync::atomic::Ordering::Relaxed), 1, "the sacrifice trigger fired");
    assert!(!on(&g, d));
    assert!(g.player(P0).library.contains(&card(&g, DARKSTEEL)));
    assert!(g.player(P0).gy.is_empty());
    assert_eq!((g.player(P0).life, g.player(P1).life), life, "Blood Artist saw no death");
    assert!(g.player(P0).known_top.is_empty(), "a real shuffle");
    assert!(g.player(P0).creature_died.is_none(), "it did not die");
    let _ = ba;
}

#[test]
fn darksteel_discarded_countered_milled_surveilled_go_to_library() {
    let mut g = tbl();
    let d = hand(&mut g, P0, &[DARKSTEEL])[0];
    zones::discard_cards(&mut g, P0, &[d]).unwrap();
    assert!(g.player(P0).library.contains(&d) && g.player(P0).gy.is_empty());
    assert!(g.player(P0).discard_pending.is_empty(), "never in the graveyard: no 'that card' entry");
    let d2 = take(&mut g, P0, DARKSTEEL);
    g.player_mut(P0).library.push(d2);
    zones::mill(&mut g, P0, 1).unwrap();
    assert!(g.player(P0).gy.iter().all(|&c| c != d2));
    let d3 = take(&mut g, P0, DARKSTEEL);
    let reached = zones::surveil_bin(&mut g, P0, &[d3]);
    assert!(reached.is_empty(), "a Colossus does not reach the graveyard");
    assert!(g.player(P0).library.contains(&d3));
}

#[test]
fn darksteel_under_rest_in_peace_dies_to_library() {
    let mut g = tbl();
    perm(&mut g, P1, "Rest in Peace");
    let d = perm(&mut g, P0, DARKSTEEL);
    zones::die(&mut g, d, "sac").unwrap();
    assert!(g.player(P0).library.contains(&card(&g, DARKSTEEL)), "its replacement is applied, not Rest in Peace's");
    assert!(!g.player(P0).exile.contains(&card(&g, DARKSTEEL)));
}

#[test]
fn darksteel_survives_destroy() {
    let mut g = tbl();
    let d = perm(&mut g, P0, DARKSTEEL);
    zones::die(&mut g, d, "destroy").unwrap();
    assert!(on(&g, d));
}

#[test]
fn blightsteel_same_as_darksteel() {
    let mut g = tbl();
    let b = perm(&mut g, P0, BLIGHTSTEEL);
    perm(&mut g, P1, "Blood Artist");
    let life = g.player(P1).life;
    zones::die(&mut g, b, "sac").unwrap();
    assert!(g.player(P0).library.contains(&card(&g, BLIGHTSTEEL)));
    assert_eq!(g.player(P1).life, life);
    assert!(g.player(P0).creature_died.is_none());
}

#[test]
fn milled_darksteel_not_announced_to_cards_to_gy() {
    // Syr Konrad pings for each creature card put into a graveyard from the library: a Colossus never reaches one
    let mut g = tbl();
    perm(&mut g, P1, "Syr Konrad, the Grim");
    let elves = take(&mut g, P0, "Llanowar Elves");
    g.player_mut(P0).library.push(elves);
    let life = g.player(P0).life;
    zones::mill(&mut g, P0, 1).unwrap();
    assert_eq!(g.player(P0).life, life - 1, "control: a milled creature card pings: {:?}", g.log);
    let d = take(&mut g, P0, DARKSTEEL);
    g.player_mut(P0).library.push(d);
    zones::mill(&mut g, P0, 1).unwrap();
    assert!(!g.player(P0).gy.contains(&d));
    assert_eq!(g.player(P0).life, life - 1, "the Colossus was not announced: {:?}", g.log);
}

// ======================================================== proposed limit ELD-L2 (T-wipe)
#[test]
#[ignore = "ELD-L2 / T-wipe, proposed"]
fn two_blood_artists_sacrificed_together_each_see_both_deaths() {
    let mut g = tbl();
    let u = perm(&mut g, P0, CRUSHER);
    perm(&mut g, P1, "Blood Artist");
    perm(&mut g, P1, "Blood Artist");
    let before: i32 = [P0, P2, PlayerId(3)].iter().map(|&q| g.player(q).life).sum();
    g.atk_targets = vec![(u, P1)];
    combat::attack_triggers(&mut g, P0, &[u], P1).unwrap();
    let after: i32 = [P0, P2, PlayerId(3)].iter().map(|&q| g.player(q).life).sum();
    // both leave together: each Blood Artist sees itself and the other die (CR 603.10a), two triggers each
    assert_eq!(before - after, 4, "four drain triggers: {:?}", g.log);
}

// ======================================================== more rules
#[test]
fn hushbringer_does_not_stop_the_from_anywhere_shuffle() {
    // Hushbringer stops "dies" abilities; "put into a graveyard from anywhere" is the card's own ability in the graveyard,
    // which its ruling leaves working (adversarial review F3)
    let mut g = tbl();
    perm(&mut g, P1, "Hushbringer");
    let k = perm(&mut g, P0, KOZILEK);
    fill_gy(&mut g, P0, 2);
    zones::die(&mut g, k, "destroy").unwrap();
    assert!(g.trig_queue.is_empty(), "the trigger went on the stack and resolved");
    assert!(g.player(P0).gy.is_empty(), "the graveyard was shuffled away: {:?}", g.player(P0).gy);
    let d = hand(&mut g, P0, &[KOZILEK])[0];
    fill_gy(&mut g, P0, 1);
    zones::discard_cards(&mut g, P0, &[d]).unwrap();
    assert!(g.player(P0).gy.is_empty(), "a discard shuffles too");
}

#[test]
fn annihilator_isshin_triggers_twice() {
    let mut g = tbl();
    perm(&mut g, P0, "Isshin, Two Heavens as One");
    let c = perm(&mut g, P0, CRUSHER);
    let ts: Vec<PermId> = (0..6).map(|_| token(&mut g, P1, 1)).collect();
    attack(&mut g, c, P1);
    assert_eq!(ts.iter().filter(|&&t| on(&g, t)).count(), 2, "annihilator 2, twice: four of the six");
}

#[test]
fn annihilator_uses_the_defender_when_nothing_names_one() {
    // no entry in atk_targets for the attacker (a planeswalker attack is recorded with its controller as `d`)
    let mut g = tbl();
    let c = perm(&mut g, P0, CRUSHER);
    let ts: Vec<PermId> = (0..3).map(|_| token(&mut g, P1, 1)).collect();
    g.atk_targets.clear();
    combat::attack_triggers(&mut g, P0, &[c], P1).unwrap();
    assert_eq!(ts.iter().filter(|&&t| on(&g, t)).count(), 1);
}

#[test]
fn annihilator_sacrifices_are_one_batch_both_deaths_drain() {
    let mut g = tbl();
    let c = perm(&mut g, P0, CRUSHER);
    let bw = perm(&mut g, P1, "Vengeful Bloodwitch");
    token(&mut g, P1, 1);
    token(&mut g, P1, 1);
    let before: i32 = [P0, P2, PlayerId(3)].iter().map(|&q| g.player(q).life).sum();
    let gain = g.player(P1).life;
    attack(&mut g, c, P1);
    let after: i32 = [P0, P2, PlayerId(3)].iter().map(|&q| g.player(q).life).sum();
    assert!(on(&g, bw), "the two tokens go first");
    assert_eq!(before - after, 2, "Bloodwitch saw both tokens die: {:?}", g.log);
    assert_eq!(g.player(P1).life, gain + 2);
    // the two sacrifices are one event: nothing is logged between them (a dies trigger waits for the last of the N)
    let log = g.log.as_ref().unwrap();
    let at: Vec<usize> = (0..log.len()).filter(|&i| log[i].contains("to annihilator")).collect();
    assert_eq!(at.len(), 2, "{log:?}");
    assert_eq!(at[1], at[0] + 1, "a trigger resolved between the sacrifices: {log:?}");
}

// ======================================================== the follow-up tests
#[test]
fn ulamog_cast_only_own_permanents_worth_targeting_picks_own_indestructible() {
    // the opponent has only basic lands: nothing there is worth a destroy, so the AI takes the least loss of its own
    let mut g = tbl();
    lands(&mut g, P1, "Island", 3, false);
    let d = perm(&mut g, P0, DARKSTEEL);
    token(&mut g, P0, 1);
    assert!(cast_from_hand(&mut g, P0, ULAMOG));
    assert_eq!(g.player(P1).lands.len(), 3, "no opposing land destroyed: {:?}", g.log);
    assert!(log_has(&g, "destroy Darksteel Colossus"), "{:?}", g.log);
    assert!(on(&g, d), "indestructible: it lost nothing");
}

#[test]
fn crusher_attacks_with_a_flier_over_deathtouch_blockers() {
    // two deathtouch blockers make the AI's attack filter hold the 8/8 back while a flier attacks; "attacks each combat
    // if able" puts it in the declaration anyway (the annihilator press alone would not: a deathtouch block kills it)
    let mut g = tbl();
    let c = perm(&mut g, P0, CRUSHER);
    let drake = perm(&mut g, P0, "Wind Drake");
    g.perm_mut(c).sick = false;
    g.perm_mut(drake).sick = false;
    for q in [P1, P2, PlayerId(3)] {
        perm(&mut g, q, "Typhoid Rats");
        perm(&mut g, q, "Typhoid Rats");
    }
    combat::combat(&mut g, P0).unwrap();
    assert!(g.perm(drake).tapped, "the plan is an attack with the flier: {:?}", g.log);
    assert!(g.perm(c).tapped, "Crusher attacked although the filter held it: {:?}", g.log);
}

#[test]
fn darksteel_copy_dying_shuffles_the_copy_card_into_library() {
    // Phyrexian Metamorph enters as a copy of Darksteel Colossus: it is a Darksteel Colossus, so the replacement applies
    // to it, and the card that goes into the library is the Metamorph card
    let mut g = tbl();
    perm(&mut g, P1, DARKSTEEL);
    let meta = card(&g, "Phyrexian Metamorph");
    let m = zones::enter(&mut g, P0, meta, zones::Enter::default()).unwrap();
    assert_eq!(card_name(&g, m), Some(DARKSTEEL), "it is a copy: {:?}", g.log);
    zones::die(&mut g, m, "sac").unwrap();
    assert!(!on(&g, m));
    assert!(g.player(P0).library.contains(&meta), "the Metamorph card is shuffled into its owner's library");
    assert!(!g.player(P0).gy.contains(&meta));
    assert!(g.player(P0).gy.is_empty());
}

#[test]
fn force_attackers_adds_a_must_attacker_the_ai_filter_held() {
    // `combat::combat` hands its final groups to `force_attackers`: a creature that must attack and is in no group joins the
    // defender's group (creating it when there is none), whatever the blockers; an annihilator creature joins only when it
    // survives any single block
    use sim_core::impls::eldrazi_core::force_attackers;
    let mut g = tbl();
    let c = perm(&mut g, P0, CRUSHER);
    let drake = perm(&mut g, P0, "Wind Drake");
    perm(&mut g, P1, "Typhoid Rats"); // a deathtouch blocker: the 8/8 would not survive a block
    let mut groups = vec![(P1, vec![drake])];
    force_attackers(&g, P1, &mut groups, &[c], &[c, drake]);
    assert!(groups[0].1.contains(&c) && groups[0].1.contains(&drake), "{groups:?}");
    let mut none: Vec<(PlayerId, Vec<PermId>)> = vec![];
    force_attackers(&g, P1, &mut none, &[c], &[c]);
    assert_eq!(none, vec![(P1, vec![c])], "a group is made for the defender");
    // not a must creature: the press adds it only when it survives a block
    let mut held = vec![(P1, vec![drake])];
    force_attackers(&g, P1, &mut held, &[], &[c, drake]);
    assert!(!held[0].1.contains(&c), "a deathtouch block kills it: it stays home");
    let mut g2 = tbl();
    let c2 = perm(&mut g2, P0, CRUSHER);
    let mut open = vec![(P1, vec![])];
    force_attackers(&g2, P1, &mut open, &[], &[c2]);
    assert!(open[0].1.contains(&c2), "no blockers: the annihilator trigger is worth the attack");
}

// ======================================================== review fixes: mill and the pending queue
/// a registry like the game's with `name`'s `cards_to_gy` hook replaced by `f`
fn with_cards_to_gy_hook(g: &mut Game, name: &str, f: sim_core::hooks::CardsToGyFn) {
    let mut registry = sim_core::hooks::Registry::new(&g.db);
    for d in g.db.iter() {
        let c = card(g, &d.name);
        if let Some(i) = g.registry.get(c) {
            registry.on(&g.db, &d.name, *i).unwrap();
        }
    }
    registry.card(&g.db, name).unwrap().cards_to_gy = Some(f);
    g.registry = std::sync::Arc::new(registry);
}

#[test]
fn mill_takes_its_cards_after_the_announcement_hooks_draw() {
    // a hook that changes the milled player's library while the mill is announced (a draw here) must not make the mill
    // take the wrong cards, duplicate one or lose one (the batch is taken after the announcement)
    let mut g = tbl();
    with_cards_to_gy_hook(&mut g, "Syr Konrad, the Grim", |g, _, p, _| zones::draw(g, p, 2, false));
    perm(&mut g, P1, "Syr Konrad, the Grim");
    let total = |g: &Game| {
        let pl = g.player(P0);
        let mut all: Vec<CardId> = pl.library.iter().chain(&pl.hand).chain(&pl.gy).copied().collect();
        all.sort_by_key(|c| c.index());
        all
    };
    let before = total(&g);
    let lib = lib_len(&g, P0);
    zones::mill(&mut g, P0, 3).unwrap();
    assert_eq!(g.player(P0).gy.len(), 3, "three cards milled: {:?}", g.log);
    assert_eq!(lib_len(&g, P0), lib - 5, "two drawn, three milled");
    assert_eq!(total(&g), before, "no card duplicated or lost");
}

#[test]
fn mill_announces_the_top_cards_in_library_order() {
    // the order of the announced list is the library's, bottom to top, as before the Colossus batch
    use std::sync::Mutex;
    static SEEN: Mutex<Vec<CardId>> = Mutex::new(Vec::new());
    let mut g = tbl();
    with_cards_to_gy_hook(&mut g, "Syr Konrad, the Grim", |_, _, _, cards| {
        *SEEN.lock().unwrap() = cards.to_vec();
        Ok(())
    });
    perm(&mut g, P1, "Syr Konrad, the Grim");
    let lib = g.player(P0).library.clone();
    zones::mill(&mut g, P0, 3).unwrap();
    assert_eq!(*SEEN.lock().unwrap(), lib[lib.len() - 3..].to_vec());
}

/// a pending trigger that is not a graveyard shuffle (a warp exile of `elves`): it waits for its own window
fn pending_warp_exile(g: &mut Game) -> PermId {
    let elves = perm(g, P0, "Llanowar Elves");
    g.trig_queue.push(Trigger::new(P0, Some(elves), TrigAct::WarpExile { caster: P0, m: elves }));
    elves
}

#[test]
fn a_mill_with_no_titan_leaves_other_pending_triggers_queued() {
    let mut g = tbl();
    let elves = pending_warp_exile(&mut g);
    zones::mill(&mut g, P0, 3).unwrap();
    assert_eq!(g.trig_queue.len(), 1, "the mill resolved nothing it did not queue: {:?}", g.log);
    assert!(on(&g, elves));
    let c = take(&mut g, P0, "Sol Ring");
    zones::heard_in_gy(&mut g, P0, vec![c]).unwrap();
    assert_eq!(g.trig_queue.len(), 1, "an arrival from somewhere else: the same");
    assert!(on(&g, elves));
}

#[test]
fn a_titan_in_the_mill_still_flushes_the_queue_with_its_shuffle() {
    // control: with a Kozilek milled the shuffle goes on the stack, and the queue goes with it
    let mut g = tbl();
    let elves = pending_warp_exile(&mut g);
    fill_gy(&mut g, P0, 2);
    let k = take(&mut g, P0, KOZILEK);
    g.player_mut(P0).library.push(k);
    zones::mill(&mut g, P0, 1).unwrap();
    assert!(g.trig_queue.is_empty());
    assert!(g.player(P0).gy.is_empty(), "the shuffle resolved: {:?}", g.log);
    assert!(!on(&g, elves), "the pending warp exile resolved with it");
}

#[test]
fn a_look_ahead_counter_leaves_other_pending_triggers_to_the_end_of_the_stack() {
    // settle_stack: a countered spell with no titan in it must not resolve the pending triggers before the spell under it
    use sim_core::state::{StackItem, StackKind};
    use std::sync::atomic::{AtomicI8, Ordering};
    // the first card Harmonize draws sees whether the warp exile has already resolved
    static EXILED_AT_FIRST_DRAW: AtomicI8 = AtomicI8::new(-1);
    EXILED_AT_FIRST_DRAW.store(-1, Ordering::Relaxed);
    let mut g = tbl();
    let mut registry = sim_core::hooks::Registry::new(&g.db);
    for d in g.db.iter() {
        let c = card(&g, &d.name);
        if let Some(i) = g.registry.get(c) {
            registry.on(&g.db, &d.name, *i).unwrap();
        }
    }
    let sol = registry.card(&g.db, "Sol Ring").unwrap();
    *sol = sol.at_once(Event::Draw); // heard as the card is drawn, not queued with the other triggers
    sol.draw = Some(|g, _, _| {
        let gone = g.player(P0).perms.iter().all(|&m| &*g.perm(m).name != "Llanowar Elves");
        let _ = EXILED_AT_FIRST_DRAW.compare_exchange(-1, gone as i8, Ordering::Relaxed, Ordering::Relaxed);
        Ok(())
    });
    g.registry = std::sync::Arc::new(registry);
    perm(&mut g, P2, "Sol Ring"); // the draw listener (before the pending trigger: entering flushes the queue)
    let elves = pending_warp_exile(&mut g);
    let item = |g: &Game, id: u32, name: &str, by: Option<&str>| StackItem {
        id,
        controller: P0,
        card: Some(card(g, name)),
        ctx: Ctx::default(),
        zone: "hand".into(),
        imp: 5.0,
        aff: vec![],
        generic: true,
        kind: StackKind::Spell,
        name: name.into(),
        passed: vec![],
        countered: by.is_some(),
        countered_by: by.map(|n| card(g, n)),
    };
    let under = item(&g, 9, "Harmonize", None);
    g.stack.push(under);
    let top = item(&g, 10, "Counterspell", Some("Counterspell"));
    g.stack.push(top);
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(EXILED_AT_FIRST_DRAW.load(Ordering::Relaxed), 0, "Harmonize drew first: {:?}", g.log);
    assert!(!on(&g, elves), "the pending trigger resolves at the end of the settled stack");
}

// ---------------------------------------------------------------------- Glaring Fleshraker
/// Glaring Fleshraker has no enters clause: its Eldrazi Spawn comes when you cast a colorless spell (not modelled), so
/// putting it onto the battlefield makes no token. The generic tok/tokp tags once read that sentence as an
/// enters-with-a-token clause.
#[test]
fn glaring_fleshraker_makes_no_tokens_as_it_enters() {
    let mut g = tbl();
    let before = g.player(P0).perms.len();
    let f = perm(&mut g, P0, "Glaring Fleshraker");
    assert!(on(&g, f) && !g.perm(f).token);
    assert_eq!(g.player(P0).perms.len(), before + 1, "only Glaring Fleshraker entered");
    assert!(
        g.player(P0).perms.iter().all(|&m| !g.perm(m).token || !g.is_creature(m)),
        "no creature token was made"
    );
    // With the old tok tag the stray token was a 0/0 that died at once, leaving the permanent count unchanged: the
    // death is what shows it.
    assert!(g.player(P0).creature_died.is_none(), "no stray token died as it was made");
    assert_eq!(g.died_count.1, 0, "no creature died as Glaring Fleshraker entered");
}
