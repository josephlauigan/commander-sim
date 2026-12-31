//! Independent adversarial review of the last round of the mana set (17c1f4f65..e6b72d7ba). An ignored test is an open
//! defect and fails with --ignored.
mod play_common;
use play_common::*;
use sim_core::cards::Colors;
use sim_core::engine::values::{etgh, pval};
use sim_core::engine::zones::die;
use sim_core::human::mana as hm;
use sim_core::state::{DataKey, Step};
use sim_core::sym::intern;
use std::sync::Arc;

fn board(ident: &str) -> Game {
    let mut g = table(&["kefka", "seph", "kefka"]);
    for p in [P0, P1, P2] {
        g.player_mut(p).hand.clear();
        g.player_mut(p).cmd_in_zone = false;
        let lib = card(&g, "Wastes");
        g.player_mut(p).library = vec![lib; 30];
    }
    g.player_mut(P0).ident = Colors::from_letters(ident);
    g.player_mut(P0).turns = 10;
    g.step = Step::Main1;
    g.active = Some(P0);
    g
}
fn person(g: &mut Game) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(|r| {
        if r.kind == "priority" || r.kind == "respond" {
            Answer::Action(json!({"do": "pass"}))
        } else if r.choices.is_empty() {
            Answer::Yes
        } else {
            Answer::Pick(0)
        }
    }));
    g.humans.add(P0, h.clone());
    h
}

// ------------------------------------------------------------------ passes

#[test]
fn the_ai_regenerates_with_mana_for_creature_abilities() {
    for name in ["Spectral Lynx", "Korlash, Heir to Blackblade"] {
        let mut g = board("BG");
        // (Korlash's size is the Swamps: a tapped one keeps it alive and pays nothing)
        lands(&mut g, P0, "Swamp", 1, true);
        perm(&mut g, P0, "Shang-Chi, Master of Kung Fu");
        let m = perm(&mut g, P0, name);
        die(&mut g, m, intern("destroy")).unwrap();
        assert!(g.perm(m).on_bf, "{name}");
    }
}

#[test]
fn a_person_at_one_life_uses_the_painless_lent_colourless_mana() {
    let mut g = board("B");
    lands(&mut g, P0, "Ancient Tomb", 2, false);
    perm(&mut g, P0, "Nyxbloom Ancient");
    perm(&mut g, P1, "Damping Sphere");
    lands(&mut g, P1, "Urborg, Tomb of Yawgmoth", 1, true);
    g.player_mut(P0).life = 1;
    person(&mut g);
    assert!(hm::pay_tax(&mut g, P0, 2, "a tax").unwrap());
    assert_eq!(g.player(P0).life, 1);
}

// ------------------------------------------------------------------ NEW: the last round added these

#[test]
#[ignore = "engine audit: `pay_cost_ask` takes `paying_ability`, so a person's \"may pay\" for an ability can't use mana restricted to abilities (NEW, f43ff15a8)"]
fn a_person_regenerates_with_mana_for_creature_abilities() {
    let mut bad = vec![];
    for name in ["Spectral Lynx", "Korlash, Heir to Blackblade"] {
        let mut g = board("BG");
        lands(&mut g, P0, "Swamp", 1, true);
        let shang = perm(&mut g, P0, "Shang-Chi, Master of Kung Fu");
        let m = perm(&mut g, P0, name);
        let h = person(&mut g);
        die(&mut g, m, intern("destroy")).unwrap();
        if !g.perm(m).on_bf || !g.perm(shang).tapped {
            bad.push(format!("{name}: alive {} questions {}", g.perm(m).on_bf, h.asked().len()));
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

#[test]
#[ignore = "engine audit: the first `pay` of a play ends `paying_ability`, so its second activation can't use mana restricted to abilities (NEW, f43ff15a8)"]
fn a_second_activation_in_one_play_may_use_mana_for_creature_abilities() {
    // two activations of {2}{B}: six mana, two of them Shang-Chi's
    let mut g = board("B");
    let pat = perm(&mut g, P0, "Cabal Patriarch");
    perm(&mut g, P0, "Shang-Chi, Master of Kung Fu");
    lands(&mut g, P0, "Swamp", 4, false);
    for _ in 0..2 {
        token(&mut g, P0, 1);
    }
    let big = perm(&mut g, P1, "Yawgmoth, Thran Physician");
    assert_eq!((etgh(&g, big), pval(&g, big) >= 3.0), (4, true));
    // the AI lists and makes the play as its main phase does (restricted mana reads the ability's source)
    let f = g.registry.get(g.perm(pat).cd.unwrap()).unwrap().options.unwrap();
    g.paying_ability = Some((P0, pat));
    let opts = f(&mut g, pat, P0, Some(false)).unwrap();
    g.paying_ability = None;
    let o = opts.first().expect("no option");
    assert!(sim_core::ai::act::perform(&mut g, P0, o.act.as_ref().unwrap()).unwrap());
    assert!(!g.perm(big).on_bf, "one activation only: toughness now {}", etgh(&g, big));
}

#[test]
#[ignore = "engine audit: `exert_for_haste` no longer exerts Arena for a creature whose combo needs haste (NEW, 67ffba0f4)"]
fn a_krenko_that_completes_its_combo_still_gets_arenas_haste() {
    let mut g = board("R");
    perm(&mut g, P0, "Thornbite Staff");
    perm(&mut g, P0, "Goblin Bombardment");
    lands(&mut g, P0, "Mountain", 4, false);
    let arena = lands(&mut g, P0, "Arena of Glory", 1, false)[0];
    perm(&mut g, P1, "Wall of Omens");
    perm(&mut g, P2, "Wall of Omens");
    let c = hand(&mut g, P0, &["Krenko, Mob Boss"])[0];
    assert!(sim_core::cardcode::combo_imp(&g, P0, c) >= 9.0);
    assert!(sim_core::engine::mana::pay_spell(&mut g, P0, c, 2, "RR", false).unwrap());
    assert_eq!(g.perm(arena).data.int(DataKey::Frozen), 1, "no haste for the combo's Krenko");
}

// ------------------------------------------------------------------ BRANCH: added earlier on this branch

#[test]
#[ignore = "engine audit: a person's filter activation (`pay_one_of_choice`) spends Arena's {R} and keeps its haste (BRANCH, the rest of defect 5)"]
fn a_persons_filter_activation_uses_up_arenas_mana() {
    let mut g = board("RWU");
    perm(&mut g, P0, "Azorius Signet");
    lands(&mut g, P0, "Mountain", 1, false);
    hand(&mut g, P0, &["Goblin Lackey"]);
    person(&mut g);
    // the one {R} in the pool is Arena's: the Signet's {1} takes it
    g.player_mut(P0).pool.add('R', 1);
    g.player_mut(P0).pool.haste = 1;
    for name in ["Azorius Signet", "Mountain"] {
        let id = hm::sources(&g, P0).into_iter().find(|s| s.name.contains(name)).unwrap().id as i64;
        assert_eq!(hm::tap(&mut g, P0, id, None).unwrap(), None);
    }
    let c = card(&g, "Goblin Lackey");
    assert_eq!(hm::pay_card_from_pool(&mut g, P0, c, 0, "R"), None);
    assert!(g.haste_cast.is_none(), "the Mountain's {{R}} gave haste");
}

#[test]
#[ignore = "engine audit: a person's automatic filter activation (`spend_on_activation`) spends Arena's {R} before a plain one (BRANCH)"]
fn a_persons_automatic_activation_spends_plain_red_before_arenas() {
    let mut g = board("RWU");
    perm(&mut g, P0, "Azorius Signet");
    hand(&mut g, P0, &["Goblin Lackey"]);
    person(&mut g);
    g.player_mut(P0).pool.add('R', 2);
    g.player_mut(P0).pool.haste = 1;
    assert!(hm::tap_to_pay(&mut g, P0, 0, "WU").unwrap());
    assert!(hm::pay_from_pool(&mut g, P0, 0, "WU").is_none());
    let c = card(&g, "Goblin Lackey");
    assert_eq!(hm::pay_card_from_pool(&mut g, P0, c, 0, "R"), None);
    assert!(g.haste_cast.is_some(), "the marked {{R}} paid the Signet though a plain {{R}} floated");
}

#[test]
#[ignore = "engine audit: the AI's payment taps lands and leaves its floating mana, which then empties (OLDER: also on main)"]
fn floating_mana_is_spent_before_a_land_is_tapped() {
    use sim_core::engine::pool::Kind;
    let mut g = board("GU");
    lands(&mut g, P0, "Forest", 2, false);
    g.player_mut(P0).mana.add(Kind::G, 1);
    assert!(sim_core::engine::mana::pay(&mut g, P0, 1, "", false).unwrap());
    assert_eq!(g.player(P0).mana.total(), 0, "a Forest was tapped and the floating {{G}} left to empty");
}
