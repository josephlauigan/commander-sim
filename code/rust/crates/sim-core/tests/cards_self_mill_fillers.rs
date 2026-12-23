//! Dark Matter Manipulator's size rule, Stitcher's Supplier's mills, Unmarked Grave and the `leg` tags it reads
//! (impls/self_mill.rs; the `emet_selch` deck). Each expectation follows the Oracle text (data/scryfall_cache.json).
mod play_common;
use play_common::*;
use sim_core::ai::act::perform;
use sim_core::engine::values::epow;
use sim_core::engine::zones;
use sim_core::state::{Ctx, Step};
use sim_core::tag::Tag;

const DMM: &str = "Dark Matter Manipulator";
const SUPPLIER: &str = "Stitcher's Supplier";
const GRAVE: &str = "Unmarked Grave";
const MIK: &str = "Mikaeus, the Unhallowed";

fn board() -> Game {
    let mut g = table(&["emet_selch_retired", "sheoldred"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g
}

fn gy_len(g: &Game, p: PlayerId) -> usize {
    g.player(p).gy.len()
}

fn lib_len(g: &Game, p: PlayerId) -> usize {
    g.player(p).library.len()
}

fn in_gy(g: &Game, p: PlayerId, name: &str) -> bool {
    g.player(p).gy.iter().any(|&c| &*g.db.get(c).name == name)
}

fn in_lib(g: &Game, p: PlayerId, name: &str) -> bool {
    g.player(p).library.iter().any(|&c| &*g.db.get(c).name == name)
}

/// n cards from the top of the library into the graveyard
fn fill_gy(g: &mut Game, p: PlayerId, n: usize) {
    for _ in 0..n {
        let c = g.player_mut(p).library.pop().unwrap();
        g.player_mut(p).gy.push(c);
    }
}

/// these cards on top of the library (the first is milled first)
fn top(g: &mut Game, p: PlayerId, names: &[&str]) {
    for n in names.iter().rev() {
        let c = take(g, p, n);
        g.player_mut(p).library.push(c);
    }
}

// ================================================================== Dark Matter Manipulator
#[test]
fn dmm_is_1_3_5_at_6_7_14_cards_and_follows_the_graveyard_through_the_engines_power() {
    // it enters and mills three: the graveyard counts what it holds after that
    for (before, power) in [(3, 1), (4, 3), (11, 5)] {
        let mut g = board();
        fill_gy(&mut g, P0, before);
        let m = perm(&mut g, P0, DMM);
        assert_eq!(gy_len(&g, P0), before + 3, "its enter mill");
        assert_eq!(epow(&g, m), power, "{} cards in the graveyard", before + 3);
    }
    // a card leaves (Sauron exiles it, the exhaust returns it): the size follows
    let mut g = board();
    fill_gy(&mut g, P0, 4);
    let m = perm(&mut g, P0, DMM);
    assert_eq!(epow(&g, m), 3);
    g.player_mut(P0).gy.pop();
    assert_eq!(epow(&g, m), 1, "six cards: back to 1");
    fill_gy(&mut g, P0, 8);
    assert_eq!(epow(&g, m), 5, "fourteen cards");
    // it is the owner's graveyard that counts, not the opponent's
    fill_gy(&mut g, P1, 20);
    assert_eq!(epow(&g, m), 5);
}

#[test]
fn dmm_is_a_human_so_mikaeus_gives_it_no_undying() {
    let mut g = board();
    perm(&mut g, P0, MIK);
    let m = perm(&mut g, P0, DMM);
    zones::die(&mut g, m, "destroy").unwrap();
    assert!(!g.player(P0).perms.iter().any(|&x| g.perm(x).on_bf && g.perm(x).name == DMM));
}

#[test]
fn dmm_size_counts_after_it_is_cast_from_the_hand_too() {
    // the registration is applied however it enters: a token copy of it is the same card
    let mut g = board();
    fill_gy(&mut g, P0, 4);
    let c = take(&mut g, P0, DMM);
    let t = zones::enter_token_copy(&mut g, P0, c).unwrap().expect("a token copy");
    assert_eq!(epow(&g, t), 3, "seven cards after its own enter mill");
}

// ================================================================== Stitcher's Supplier
#[test]
fn supplier_mills_three_entering_and_three_dying_and_again_under_undying() {
    let mut g = board();
    let s = perm(&mut g, P0, SUPPLIER);
    assert_eq!(gy_len(&g, P0), 3, "enters: mill three");
    zones::die(&mut g, s, "destroy").unwrap();
    assert_eq!(gy_len(&g, P0), 3 + 3 + 1, "dies: mill three, and the card itself");
    // under Mikaeus (it is a non-Human Zombie) each return mills again, entering and then dying
    let mut g = board();
    perm(&mut g, P0, MIK);
    let s = perm(&mut g, P0, SUPPLIER);
    let base = gy_len(&g, P0);
    zones::die(&mut g, s, "destroy").unwrap();
    let back: Vec<_> =
        g.player(P0).perms.iter().copied().filter(|&m| g.perm(m).on_bf && g.perm(m).name == SUPPLIER).collect();
    assert_eq!(back.len(), 1, "undying brought it back");
    assert_eq!(gy_len(&g, P0), base + 3 + 3, "death mill, then the return's enter mill (the card left the graveyard)");
}

#[test]
fn supplier_death_mill_is_skipped_under_rest_in_peace_and_hushbringer() {
    for blocker in ["Rest in Peace", "Hushbringer"] {
        let mut g = board();
        let s = perm(&mut g, P0, SUPPLIER);
        perm(&mut g, P1, blocker);
        let lib = lib_len(&g, P0);
        zones::die(&mut g, s, "destroy").unwrap();
        assert_eq!(lib_len(&g, P0), lib, "{blocker}: no death mill");
    }
}

#[test]
fn syr_konrad_pings_once_for_each_creature_card_the_fillers_mill() {
    // Supplier's enter mill, its death mill and DMM's enter mill; the top cards are creature cards
    let mut g = board();
    perm(&mut g, P0, "Syr Konrad, the Grim");
    top(&mut g, P0, &["Guttersnipe", "Burglar Rat", "Triskelion"]);
    let life = g.player(P1).life;
    let s = perm(&mut g, P0, SUPPLIER);
    assert_eq!(g.player(P1).life, life - 3, "Supplier's enter mill");
    top(&mut g, P0, &["Notion Thief", "Stinkweed Imp", "Carrion Feeder"]);
    let life = g.player(P1).life;
    zones::die(&mut g, s, "destroy").unwrap();
    // Supplier's own death is a creature dying (one more ping) besides the three creature cards milled
    assert_eq!(g.player(P1).life, life - 4, "death mill and the death itself");
    top(&mut g, P0, &["Walking Ballista", "Woe Strider", "Llanowar Elves"]);
    let life = g.player(P1).life;
    perm(&mut g, P0, DMM);
    assert_eq!(g.player(P1).life, life - 3, "Dark Matter Manipulator's enter mill");
}

// ================================================================== the `leg` tags
#[test]
fn barad_dur_and_nicol_bolas_are_legendary_for_the_engine() {
    let g = board();
    for n in ["Barad-dûr", "Nicol Bolas, Dragon-God", "Liliana the Repentant"] {
        assert!(g.db.get(card(&g, n)).tag(Tag::Leg), "{n}");
    }
    assert!(!g.db.get(card(&g, "Grave Titan")).tag(Tag::Leg));
}

// ================================================================== Unmarked Grave
fn resolve(g: &mut Game, p: PlayerId) {
    let c = card(g, GRAVE);
    let f = g.registry.get(c).unwrap().resolve.expect("a resolve hook");
    assert_eq!(f(g, p, c, &Ctx::default()).unwrap(), "gy");
}

#[test]
fn the_ai_never_takes_a_legendary_card_and_with_mikaeus_out_takes_triskelion() {
    let mut g = board();
    g.player_mut(P0).library = vec![];
    for n in [MIK, "Sauron, the Necromancer", "Nicol Bolas, Dragon-God", "Barad-dûr", "Grave Titan"] {
        let c = card(&g, n);
        g.player_mut(P0).library.push(c);
    }
    resolve(&mut g, P0);
    assert!(in_gy(&g, P0, "Grave Titan"), "Grave Titan, the one nonlegendary creature");
    assert_eq!(gy_len(&g, P0), 1);
    assert_eq!(lib_len(&g, P0), 4);
    // only legendary cards left: it finds nothing worth binning and loses nothing
    resolve(&mut g, P0);
    assert_eq!(gy_len(&g, P0), 1);
    assert!(g.player(P0).alive);
    // with Mikaeus on the battlefield Triskelion beats Grave Titan
    let mut g = board();
    perm(&mut g, P0, MIK);
    g.player_mut(P0).library = vec![];
    for n in ["Grave Titan", "Triskelion"] {
        let c = card(&g, n);
        g.player_mut(P0).library.push(c);
    }
    resolve(&mut g, P0);
    assert!(in_gy(&g, P0, "Triskelion"));
    assert!(in_lib(&g, P0, "Grave Titan"));
}

#[test]
fn the_card_found_pings_syr_konrad_once_and_the_library_is_shuffled() {
    let mut g = board();
    perm(&mut g, P0, "Syr Konrad, the Grim");
    top(&mut g, P0, &["Grave Titan"]);
    let before: Vec<_> = g.player(P0).library.clone();
    let life = g.player(P1).life;
    resolve(&mut g, P0);
    assert!(in_gy(&g, P0, "Grave Titan"));
    assert_eq!(g.player(P1).life, life - 1, "once, for the one creature card");
    let mut after = g.player(P0).library.clone();
    assert_ne!(
        after,
        before.iter().copied().filter(|&c| &*g.db.get(c).name != "Grave Titan").collect::<Vec<_>>(),
        "shuffled"
    );
    after.sort_by_key(|c| c.0);
    let mut want: Vec<_> = before.into_iter().filter(|&c| &*g.db.get(c).name != "Grave Titan").collect();
    want.sort_by_key(|c| c.0);
    assert_eq!(after, want, "the same cards");
    assert_eq!(g.player(P0).stats.get("ug_cast").copied(), Some(1));
    assert_eq!(g.player(P0).stats.get("ug_pick_Grave Titan").copied(), Some(1));
}

#[test]
fn opposition_agent_takes_the_card() {
    let mut g = board();
    perm(&mut g, P1, "Opposition Agent");
    // the Agent's controller makes the choice: the Titan is the only card there is to find
    g.player_mut(P0).library.clear();
    top(&mut g, P0, &["Grave Titan"]);
    resolve(&mut g, P0);
    assert!(!in_gy(&g, P0, "Grave Titan"));
    assert!(g.player(P1).hand.iter().any(|&c| &*g.db.get(c).name == "Grave Titan"), "the Agent's controller has it");
}

#[test]
fn an_empty_library_loses_nothing() {
    let mut g = board();
    g.player_mut(P0).library.clear();
    resolve(&mut g, P0);
    assert!(g.player(P0).alive);
    assert_eq!(gy_len(&g, P0), 0);
}

#[test]
fn a_person_picks_by_hand_never_a_legendary_card_and_the_card_found_pings_konrad() {
    let mut g = board();
    perm(&mut g, P0, "Syr Konrad, the Grim");
    top(&mut g, P0, &["Grave Titan", "Barad-dûr", "Nicol Bolas, Dragon-God", MIK]);
    let h = std::sync::Arc::new(ScriptHuman::from_fn(|r| {
        if r.kind == "priority" {
            return Answer::Action(json!({"do": "pass"}));
        }
        match r.choices.iter().position(|c| c.contains("Grave Titan")) {
            Some(i) => Answer::Pick(i),
            None => Answer::Decline,
        }
    }));
    g.humans.add(P0, h.clone());
    let life = g.player(P1).life;
    resolve(&mut g, P0);
    let offered: Vec<String> =
        h.asked().iter().filter(|r| r.kind == "search").flat_map(|r| r.choices.clone()).collect();
    assert!(!offered.is_empty() && offered.iter().any(|c| c.contains("Grave Titan")), "{offered:?}");
    for bad in ["Barad", "Nicol Bolas", "Mikaeus", "Konrad", "Sauron"] {
        assert!(!offered.iter().any(|c| c.contains(bad)), "{bad} is legendary and must not be offered: {offered:?}");
    }
    assert!(in_gy(&g, P0, "Grave Titan"));
    assert_eq!(g.player(P1).life, life - 1, "the person's path pings Konrad once too");
}

/// the AI's options in its main phase now
fn ai_options(g: &mut Game) -> Vec<sim_core::hooks::Opt> {
    sim_core::ai::brain::main_options(g, P0, false).unwrap()
}

fn grave_option(g: &mut Game) -> Option<sim_core::hooks::Opt> {
    ai_options(g).into_iter().find(|o| o.label.starts_with("Unmarked Grave"))
}

#[test]
fn the_ai_casts_it_for_a_card_it_can_use_with_liliana_out_and_not_at_the_floor() {
    let mut g = board();
    perm(&mut g, P0, "Liliana the Repentant");
    lands(&mut g, P0, "Swamp", 3, false);
    hand(&mut g, P0, &[GRAVE]);
    top(&mut g, P0, &["Grave Titan"]);
    let o = grave_option(&mut g).expect("offered with Liliana out and a card worth binning");
    assert!(o.label.contains("Grave Titan"), "{}", o.label);
    // the cast puts the card into the graveyard
    assert!(perform(&mut g, P0, o.act.as_ref().unwrap()).unwrap());
    assert!(in_gy(&g, P0, "Grave Titan"));

    // not at or under the cast floor
    let mut g = board();
    perm(&mut g, P0, "Liliana the Repentant");
    lands(&mut g, P0, "Swamp", 3, false);
    hand(&mut g, P0, &[GRAVE]);
    top(&mut g, P0, &["Grave Titan"]);
    let n = sim_core::impls::self_mill::LILI_CAST_FLOOR;
    let keep = lib_len(&g, P0) - n;
    g.player_mut(P0).library.drain(..keep);
    assert!(grave_option(&mut g).is_none());

    // nothing to use it for: no Liliana, no Sauron
    let mut g = board();
    lands(&mut g, P0, "Swamp", 3, false);
    hand(&mut g, P0, &[GRAVE]);
    top(&mut g, P0, &["Grave Titan"]);
    assert!(grave_option(&mut g).is_none());
}

#[test]
fn it_is_not_cast_when_only_legendary_cards_remain() {
    let mut g = board();
    perm(&mut g, P0, "Liliana the Repentant");
    lands(&mut g, P0, "Swamp", 3, false);
    hand(&mut g, P0, &[GRAVE]);
    // the library is the legendary cards and lands
    g.player_mut(P0).library = vec![];
    for n in [MIK, "Sauron, the Necromancer", "Marchesa, the Black Rose"] {
        let c = card(&g, n);
        g.player_mut(P0).library.push(c);
    }
    for _ in 0..40 {
        let c = card(&g, "Swamp");
        g.player_mut(P0).library.push(c);
    }
    assert!(grave_option(&mut g).is_none());
}
