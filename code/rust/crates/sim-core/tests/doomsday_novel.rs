//! The novel Doomsday piles of the tymna_thrasios_retired deck (`impls/doomsday.rs`, "the novel piles"): the Vault with Doctor Doom, Gifts
//! Ungiven's "up to four", the Vault with Fblthp, Last Breath (Teferi's Protection brought to the end step for the Near-Death
//! Experience line) and the Thirteen pile of Triskaidekaphile. The expected results come from the Oracle text of the cards and
//! from the engine design (/tmp/handoff/opus-engine-design.md, unit U4), not from what the engine did before.

mod play_common;
use play_common::*;
use sim_core::ai::brain;
use sim_core::engine::{combat, turn};
use sim_core::hooks::Action;
use sim_core::impls::doomsday::{self, NovelKind, Scn};
use sim_core::state::Step;
use std::sync::{Arc, Mutex};

const DD: &str = "Doomsday";
const DOOM: &str = "Doctor Doom, Unrivaled";
const FB: &str = "Fblthp, Impossibly Lost";
const NECRO: &str = "Necropotence";
const NDE: &str = "Near-Death Experience";
const TP: &str = "Teferi's Protection";
const GIFTS: &str = "Gifts Ungiven";
const CONSULT: &str = "Demonic Consultation";

/// P0 plays the tymna_thrasios_retired deck in its first main phase with 40 life and an empty hand, P1 another deck with an empty hand
/// (nobody to stop a spell); the trace log is on
fn tbl() -> Game {
    let mut g = table(&["tymna_thrasios_retired", "sheoldred"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g.player_mut(P0).hand.clear();
    g.player_mut(P1).hand.clear();
    g.player_mut(P0).life = 40;
    g.log = Some(vec![]);
    // the cards a vault is built from are in the library, whatever the opening hand took
    for n in [
        FB,
        TP,
        DOOM,
        "Force of Will",
        "Fierce Guardianship",
        "Force of Negation",
        "Dovin's Veto",
        "Counterspell",
        "Silence",
    ] {
        let c = card(&g, n);
        if !g.player(P0).library.contains(&c) {
            g.player_mut(P0).library.insert(0, c);
        }
    }
    g
}

fn names(g: &Game, cs: &[sim_core::ids::CardId]) -> Vec<String> {
    cs.iter().map(|&c| g.db.get(c).name.to_string()).collect()
}

fn labels(g: &mut Game) -> Vec<String> {
    brain::main_options(g, P0, false).unwrap().into_iter().map(|o| o.label).collect()
}

/// perform the option whose label starts with `prefix`
fn go(g: &mut Game, prefix: &str) {
    let o = brain::main_options(g, P0, false)
        .unwrap()
        .into_iter()
        .find(|o| o.label.starts_with(prefix))
        .unwrap_or_else(|| panic!("missing {prefix}: {:?}", labels(g)));
    assert!(sim_core::ai::act::perform(g, P0, o.act.as_ref().unwrap()).unwrap(), "{:?}", g.log);
}

fn won(g: &Game, kind: &'static str) {
    assert_eq!(g.winner, Some(P0), "{:?}", g.log);
    assert_eq!(g.wintype, Some(kind));
}

/// a P1 person who casts `spell` (paid from the pool) the first time they get priority with a prompt containing `when`; their
/// choices go to the first entry containing `target`
fn p1_answer(g: &mut Game, spell: &'static str, mana: &[(char, u32)], when: &'static str, target: &'static str) {
    hand(g, P1, &[spell]);
    pool(g, P1, mana);
    let done = Mutex::new(false);
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            let mut d = done.lock().unwrap();
            if !*d && r.prompt.contains(when) {
                *d = true;
                return Answer::Action(json!({"do": "cast", "card": 0}));
            }
            return Answer::Action(json!({"do": "pass"}));
        }
        Answer::Pick(r.choices.iter().position(|s| s.contains(target)).unwrap_or(0))
    }));
    h.set_autopass("all");
    g.humans.add(P1, h);
}

/// Doctor Doom ready, Necropotence out, {B}{B}{B} open, Doomsday in hand
fn vault_game() -> Game {
    let mut g = tbl();
    perm(&mut g, P0, DOOM);
    perm(&mut g, P0, NECRO);
    hand(&mut g, P0, &[DD]);
    lands(&mut g, P0, "Swamp", 3, false);
    g
}

const VAULT_DOOM: &str = "Doomsday (Vault, Doctor Doom line)";

/// life 40: Doomsday halves it (20), Necropotence pays the five cards (15), Doom's tap loses one (14)
#[test]
fn vault_doom_wins_in_the_main_phase() {
    let mut g = vault_game();
    assert!(labels(&mut g).iter().any(|l| l == VAULT_DOOM), "{:?}", labels(&mut g));
    go(&mut g, VAULT_DOOM);
    won(&g, "Doctor Doom");
    assert_eq!(g.player(P0).life, 14, "{:?}", g.log);
    assert_eq!(g.player(P0).necro_wait.len(), 5);
    assert!(g.player(P0).library.is_empty());
}

#[test]
fn vault_pile_holds_the_backup_finisher_and_protection() {
    let mut g = vault_game();
    go(&mut g, VAULT_DOOM);
    let held: Vec<_> = g.player(P0).necro_wait.iter().map(|x| x.0).collect();
    let n = names(&g, &held);
    assert!(n.contains(&FB.to_string()) && n.contains(&TP.to_string()), "{n:?}");
    let mut distinct = n.clone();
    distinct.sort();
    distinct.dedup();
    assert_eq!((n.len(), distinct.len()), (5, 5), "five distinct names: {n:?}");
    // Doomsday itself is not among them and the rest of the library and graveyard were exiled
    assert!(!n.contains(&DD.to_string()));
}

/// one of the five Necropotence activations is countered (Tishana's Tidebinder): one card stays, Doom's draw empties the library
#[test]
fn vault_survives_a_counter_on_one_necropotence_activation() {
    let mut g = vault_game();
    p1_answer(&mut g, "Tishana's Tidebinder", &[('U', 1), ('W', 2)], "exile the top card face down", "Necropotence");
    go(&mut g, VAULT_DOOM);
    assert!(g.log.as_ref().unwrap().iter().any(|l| l.contains("Tidebinder")), "{:?}", g.log);
    assert_eq!(g.player(P0).necro_wait.len(), 4, "one activation was countered");
    won(&g, "Doctor Doom");
}

/// Doom is killed in response to Doomsday: the five are vaulted anyway, the library is empty and the AI is alive; at the end
/// step the five come to the hand
#[test]
fn vault_with_doom_killed_in_response_still_vaults() {
    let mut g = vault_game();
    p1_answer(&mut g, "Swords to Plowshares", &[('W', 1)], "Doomsday", "Doctor Doom");
    go(&mut g, VAULT_DOOM);
    assert!(!has_perm(&g, P0, DOOM), "{:?}", g.log);
    assert!(!g.over && g.player(P0).alive);
    assert!(g.player(P0).library.is_empty());
    assert_eq!(g.player(P0).necro_wait.len(), 5);
    let before = g.player(P0).hand.len();
    turn::end_step(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).hand.len(), before + 5, "{:?}", g.log);
    assert!(g.player(P0).library.is_empty() && g.player(P0).alive);
}

/// a countered Doomsday loses nothing but the card: the library and the life are as they were
#[test]
fn a_countered_doomsday_loses_nothing() {
    let mut g = vault_game();
    let lib = g.player(P0).library.len();
    p1_answer(&mut g, "Counterspell", &[('U', 2)], "Doomsday", "Doomsday");
    go(&mut g, VAULT_DOOM);
    assert_eq!(g.player(P0).library.len(), lib, "{:?}", g.log);
    assert_eq!(g.player(P0).life, 40);
    assert!(!g.over && g.player(P0).alive && g.player(P0).necro_wait.is_empty());
    assert!(g.player(P0).gy.contains(&card(&g, DD)));
}

fn fblthp_game() -> Game {
    let mut g = tbl();
    perm(&mut g, P0, NECRO);
    token(&mut g, P0, 2); // the connector: P1 has no creature
    hand(&mut g, P0, &[DD, FB]);
    lands(&mut g, P0, "Swamp", 3, false);
    lands(&mut g, P0, "Island", 2, false);
    g
}

#[test]
fn vault_fblthp_arms_and_wins_in_combat() {
    let mut g = fblthp_game();
    go(&mut g, "Doomsday (Vault, Fblthp line)");
    assert!(has_perm(&g, P0, FB), "Fblthp was cast: {:?}", g.log);
    assert!(g.player(P0).library.is_empty(), "the library is paid away");
    assert_eq!(g.player(P0).life, 15);
    assert!(!g.over);
    combat::combat(&mut g, P0).unwrap();
    won(&g, "Fblthp");
    // the pile held the backup finisher
    let held: Vec<_> = g.player(P0).necro_wait.iter().map(|x| x.0).collect();
    assert!(names(&g, &held).contains(&DOOM.to_string()));
}

/// Gifts Ungiven: four of the five (two to the hand, two to the graveyard), Doom draws the last one and wins; 40 -> 20 -> 19
#[test]
fn gifts_variant_wins() {
    let mut g = tbl();
    perm(&mut g, P0, DOOM);
    hand(&mut g, P0, &[DD, GIFTS]);
    lands(&mut g, P0, "Swamp", 3, false);
    lands(&mut g, P0, "Island", 4, false);
    go(&mut g, "Doomsday (Gifts, Doctor Doom line)");
    won(&g, "Doctor Doom");
    assert_eq!(g.player(P0).life, 19, "{:?}", g.log);
    assert!(g.player(P0).library.is_empty());
    assert_eq!(g.player(P0).hand.len(), 3, "two of Gifts and the one Doom drew: {:?}", names(&g, &g.player(P0).hand));
    assert!(g.gifts_intent.is_none(), "the intent is restored");
}

/// "up to four": Doom killed in response to Gifts Ungiven, the spell finds nothing and the five stay on top
#[test]
fn gifts_finds_nothing_when_doom_is_gone() {
    let mut g = tbl();
    perm(&mut g, P0, DOOM);
    hand(&mut g, P0, &[DD, GIFTS]);
    lands(&mut g, P0, "Swamp", 3, false);
    lands(&mut g, P0, "Island", 4, false);
    p1_answer(&mut g, "Swords to Plowshares", &[('W', 1)], GIFTS, "Doctor Doom");
    go(&mut g, "Doomsday (Gifts, Doctor Doom line)");
    assert!(!has_perm(&g, P0, DOOM), "{:?}", g.log);
    assert_eq!(g.player(P0).library.len(), 5, "{:?}", g.log);
    assert!(!g.over && g.player(P0).alive);
    assert!(g.gifts_intent.is_none());
}

/// Last Breath: Teferi's Protection is in the pile, Necropotence brings it to the hand at the end step, the Near-Death
/// Experience line casts it and pays down to 1, the next upkeep wins
fn last_breath_game() -> Game {
    let mut g = tbl();
    perm(&mut g, P0, NDE);
    perm(&mut g, P0, NECRO);
    hand(&mut g, P0, &[DD]);
    lands(&mut g, P0, "Swamp", 3, false);
    lands(&mut g, P0, "Plains", 3, false);
    g
}

#[test]
fn last_breath_wins_at_the_next_upkeep() {
    let mut g = last_breath_game();
    go(&mut g, "Doomsday (Last Breath line)");
    assert!(g.player(P0).library.is_empty(), "{:?}", g.log);
    assert!(g.player(P0).necro_wait.iter().any(|x| x.0 == card(&g, TP)), "Teferi's Protection is in the pile");
    assert_eq!(g.player(P0).life, 15);
    turn::end_step(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).life, 1, "{:?}", g.log);
    assert!(g.player(P0).life_locked);
    assert!(g.player(P0).library.is_empty(), "the end step's Necropotence payment moved no card");
    turn::step_start(&mut g, P0).unwrap();
    won(&g, "Near-Death Experience");
}

/// with Teferi's Protection already in the hand the Near-Death Experience line alone is the play: no Doomsday
#[test]
fn last_breath_not_cast_with_tp_in_hand() {
    let mut g = last_breath_game();
    hand(&mut g, P0, &[TP]);
    assert!(!labels(&mut g).iter().any(|l| l.starts_with(DD)), "{:?}", labels(&mut g));
    turn::end_step(&mut g, P0).unwrap();
    assert_eq!(g.player(P0).life, 1, "the line alone: {:?}", g.log);
    assert!(g.player(P0).library.len() > 40, "no Doomsday: the library is not exiled");
}

/// Thirteen: ten cards in hand besides Doomsday, so three more: the top three of the pile are counters, and at the end step
/// the hand holds thirteen
#[test]
fn thirteen_pile_puts_the_counters_on_top() {
    let mut g = tbl();
    g.step = Step::Main2;
    perm(&mut g, P0, "Triskaidekaphile");
    perm(&mut g, P0, NECRO);
    hand(&mut g, P0, &[DD]);
    hand(
        &mut g,
        P0,
        &[
            "Sol Ring",
            "Mana Crypt",
            "Mana Vault",
            "Lotus Petal",
            "Arcane Signet",
            "Chrome Mox",
            "Fellwar Stone",
            "Talisman of Progress",
            "Talisman of Dominance",
            "Mox Opal",
        ],
    );
    lands(&mut g, P0, "Swamp", 3, false);
    go(&mut g, "Doomsday (Thirteen line)");
    let held: Vec<_> = g.player(P0).necro_wait.iter().map(|x| x.0).collect();
    assert_eq!(held.len(), 3, "{:?}", g.log);
    for &c in &held {
        assert!(g.db.get(c).tag(sim_core::tag::Tag::Ctr), "{} is a counter", g.db.get(c).name);
    }
    turn::end_step(&mut g, P0).unwrap();
    assert_eq!(sim_core::engine::values::hand_proper(&g, P0).len(), 13, "{:?}", g.log);
}

/// a Doom line that is ready now is cheaper: no Doomsday
#[test]
fn no_doomsday_when_a_cheaper_outlet_line_is_ready() {
    let mut g = vault_game();
    hand(&mut g, P0, &[CONSULT]);
    let l = labels(&mut g);
    assert!(l.iter().any(|s| s.starts_with("combo: Doctor Doom + Demonic Consultation")), "{l:?}");
    assert!(!l.iter().any(|s| s.starts_with(DD)), "{l:?}");
    let c = card(&g, DD);
    assert!(doomsday::novel_plan(&g, P0, c).is_err());
}

/// the life must pay the vault: Doomsday halves it (rounded up) and the five cards cost one each, with one left for Doom's tap
#[test]
fn not_cast_when_life_cannot_pay_the_vault() {
    for (life, offered) in [(10, false), (11, false), (12, true)] {
        let mut g = vault_game();
        g.player_mut(P0).life = life;
        assert_eq!(labels(&mut g).iter().any(|l| l == VAULT_DOOM), offered, "life {life}");
    }
}

/// the kinds, in the order the AI prefers them
#[test]
fn the_plan_picks_the_vault_with_doom_before_gifts() {
    let mut g = vault_game();
    hand(&mut g, P0, &[GIFTS]);
    lands(&mut g, P0, "Island", 4, false);
    let c = card(&g, DD);
    assert_eq!(doomsday::novel_plan(&g, P0, c), Ok(NovelKind::VaultDoom));
}

/// every other deck takes the old code path: the flag is off, the Oracle seat's Doomsday is the Oracle line and keeps its
/// labels and statistics
#[test]
fn oracle_seats_take_the_old_path() {
    for k in ["thrasios", "sheoldred", "gix", "karn_gilded", "scion_dragons_retired"] {
        let g = table(&[k, "yshtola"]);
        assert!(!g.player(P0).novel_outlets, "{k}");
    }
    assert!(table(&["tymna_thrasios_retired", "yshtola"]).player(P0).novel_outlets);
    let mut g = table_with(&["thrasios", "yshtola"], 1, 40);
    g.log = Some(vec![]);
    g.active = Some(P0);
    g.step = Step::Main1;
    lands(&mut g, P0, "Underground Sea", 8, false);
    lands(&mut g, P0, "Scrubland", 2, false);
    for n in ["Silence", "Brainstorm", "Preordain", "Ponder", "Thassa's Oracle", "Gitaxian Probe"] {
        let c = card(&g, n);
        g.player_mut(P0).library.retain(|&x| x != c);
    }
    let c = card(&g, DD);
    g.player_mut(P0).library.retain(|&x| x != c);
    g.player_mut(P0).hand = vec![c];
    let plan = doomsday::plan_cast_why(&g, P0, c, Scn::Main);
    let opts = brain::main_options(&mut g, P0, false).unwrap();
    for o in &opts {
        assert!(!o.label.contains("Vault") && !o.label.contains("Last Breath"), "{}", o.label);
    }
    // the Oracle line's label has the shape `Doomsday (locked|unlocked line, N spells)` whenever it is offered
    for o in opts.iter().filter(|o| o.label.starts_with("Doomsday (")) {
        assert!(o.label.contains(" line, "), "{}", o.label);
        assert!(matches!(o.act, Some(Action::Plan { .. })));
    }
    let _ = plan; // (the reason itself is the Oracle code's: `tests/doomsday.rs` pins it)
}
