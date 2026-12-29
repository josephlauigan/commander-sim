//! The ninth repair round of the copy-effect set: what the eighth round's review found (`adv_fix_copies9.rs` holds
//! its tests), what the round before left open, and what the review did not reach.
mod play_common;

use play_common::{F, act, by_text, json, main, pass, pick, pool, seat};
use sim_core::rng::Rng;

use sim_core::ai::brain;
use sim_core::cardcode::transform_away;
use sim_core::engine::remade::{self, Gift, Kind};
use sim_core::engine::{cast, chars, combat, life, removal, stack, turn, values, zones};
use sim_core::ids::{PermId, PlayerId};
use sim_core::state::{Ctx, DataKey, Game};
use sim_core::sym::intern;
use sim_core::testkit::*;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

/// an empty table, P0 to play
fn game() -> Game {
    let mut g = table(&["sheoldred", "seph", "sauron"]);
    for p in &mut g.players {
        p.hand.clear();
        p.perms.clear();
        p.lands.clear();
    }
    g.active = Some(P0);
    g
}

fn oko(g: &mut Game, m: PermId) {
    transform_away(g, m, intern("elk")).unwrap();
}

fn sba(g: &mut Game) {
    life::check_state(g).unwrap();
    stack::settle_stack(g).unwrap();
}

fn destroy(g: &mut Game, m: PermId) {
    zones::die(g, m, "destroy").unwrap();
    sba(g);
}

fn pt(g: &Game, m: PermId) -> (i32, i32) {
    (values::epow(g, m), values::etgh(g, m))
}

// ---- what is given while something has changed a permanent

#[test]
fn a_deathtouch_given_to_an_elk_holds_until_the_turn_ends() {
    let mut g = game();
    let m = perm(&mut g, P0, "Serra Angel");
    turn::step_start(&mut g, P0).unwrap();
    oko(&mut g, m);
    remade::give(&mut g, m, Gift::DEATHTOUCH, true, "kaya_dt");
    assert!(g.perm(m).dt, "newer than the loss");
    remade::apply(&mut g, m, Kind::Tezzeret, None);
    assert!(g.perm(m).dt, "an effect that takes no ability leaves it");
    turn::step_start(&mut g, P0).unwrap(); // an extra turn
    assert!(!g.perm(m).dt);
    assert_eq!(pt(&g, m), (3, 3));
}

#[test]
fn a_loss_that_ends_this_turn_gives_the_turn_long_keyword_back() {
    let mut g = game();
    let m = perm(&mut g, P0, "Serra Angel");
    g.perm_mut(m).eot_kw.push("trample");
    let tide = perm(&mut g, P1, "Tishana's Tidebinder");
    remade::apply(&mut g, m, Kind::Bound, Some(tide));
    assert!(!chars::has_keyword(&g, m, "trample"));
    destroy(&mut g, tide);
    assert!(chars::has_keyword(&g, m, "trample") && g.perm(m).fly);
}

#[test]
fn gideon_animating_as_an_elk_is_a_4_4_until_the_turn_ends() {
    let mut g = game();
    let m = perm(&mut g, P0, "Serra Angel");
    oko(&mut g, m);
    remade::give(&mut g, m, Gift { pt: Some((4, 4)), indestr: true, anim: true, ..Gift::NONE }, true, "gideon");
    assert_eq!(pt(&g, m), (4, 4));
    assert!(values::indestructible(&g, m));
    turn::step_start(&mut g, P1).unwrap();
    assert_eq!(pt(&g, m), (3, 3));
    assert!(!values::indestructible(&g, m));
}

#[test]
fn a_copy_of_an_elk_is_the_card() {
    let mut g = game();
    let m = perm(&mut g, P0, "Serra Angel");
    oko(&mut g, m);
    let made = zones::token_copy_of(&mut g, P0, m, &[]).unwrap();
    let c = made[0];
    assert_eq!((pt(&g, c), g.perm(c).fly, g.perm(c).neutered), ((4, 4), true, false));
    assert!(!chars::subtypes(&g, c).contains(&"elk"));
}

#[test]
fn a_copy_of_an_elk_that_was_a_token_with_no_card_is_the_token() {
    let mut g = game();
    let spec = zones::Tokens { types: vec!["soldier"], fly: true, ..zones::Tokens::new(1, 1) };
    let t = zones::make_tokens(&mut g, P0, spec).unwrap()[0];
    oko(&mut g, t);
    let c = zones::token_copy_of(&mut g, P0, t, &[]).unwrap()[0];
    assert_eq!((pt(&g, c), g.perm(c).fly, g.perm(c).neutered), ((1, 1), true, false));
}

#[test]
fn equipment_attached_after_the_loss_still_grants() {
    let mut g = game();
    let m = perm(&mut g, P0, "Serra Angel");
    let boots = perm(&mut g, P0, "Swiftfoot Boots");
    oko(&mut g, m);
    g.attach(boots, m);
    assert!(combat::has_haste(&g, m) && values::untargetable(&g, m));
}

#[test]
fn equipment_moved_onto_an_elk_again_grants_again() {
    let mut g = game();
    let m = perm(&mut g, P0, "Serra Angel");
    let other = perm(&mut g, P0, "Llanowar Elves");
    let boots = perm(&mut g, P0, "Swiftfoot Boots");
    g.attach(boots, m);
    oko(&mut g, m);
    assert!(!combat::has_haste(&g, m));
    g.attach(boots, other);
    g.attach(boots, m);
    assert!(combat::has_haste(&g, m));
}

// ---- an animated land under a loss of abilities

#[test]
fn an_animated_land_bound_by_tidebinder_stays_without_abilities_as_a_land() {
    let mut g = game();
    let l = lands(&mut g, P0, "Mutavault", 1, false)[0];
    let m = sim_core::impls::lands::animate(&mut g, P0, l, 2, 2, &[], false);
    let tide = perm(&mut g, P1, "Tishana's Tidebinder");
    remade::apply(&mut g, m, Kind::Bound, Some(tide));
    turn::step_start(&mut g, P1).unwrap();
    assert!(g.player(P0).lands.contains(&l) && !g.is_creature(l));
    assert!(g.perm(l).neutered, "the Tidebinder is still there");
    assert!(!g.perm(l).data.truthy(DataKey::Anim));
    destroy(&mut g, tide);
    assert!(!g.perm(l).neutered && !g.is_creature(l));
}

#[test]
fn a_bound_land_animated_again_has_no_abilities_and_is_a_creature() {
    let mut g = game();
    let l = lands(&mut g, P0, "Mutavault", 1, false)[0];
    let tide = perm(&mut g, P1, "Tishana's Tidebinder");
    remade::apply(&mut g, l, Kind::Bound, Some(tide));
    let m = sim_core::impls::lands::animate(&mut g, P0, l, 2, 2, &[], false);
    assert!(g.is_creature(m) && g.perm(m).neutered);
    assert_eq!(pt(&g, m), (2, 2));
    destroy(&mut g, tide);
    assert!(!g.perm(m).neutered);
    assert_eq!(pt(&g, m), (2, 2));
}

#[test]
fn an_animations_keywords_apply_over_an_older_loss_and_stay_through_a_later_change() {
    let mut g = game();
    let l = lands(&mut g, P0, "Mutavault", 1, false)[0];
    let tide = perm(&mut g, P1, "Tishana's Tidebinder");
    remade::apply(&mut g, l, Kind::Bound, Some(tide));
    let m = sim_core::impls::lands::animate(&mut g, P0, l, 4, 4, &[], true);
    remade::give(&mut g, m, Gift::DEATHTOUCH, true, "");
    assert!(g.perm(m).fly && g.perm(m).dt);
    assert_eq!(pt(&g, m), (4, 4));
}

#[test]
fn kasminas_on_an_animated_land_falls_off_as_the_animation_ends() {
    let mut g = game();
    let l = lands(&mut g, P0, "Mutavault", 1, false)[0];
    let m = sim_core::impls::lands::animate(&mut g, P0, l, 2, 2, &[], false);
    let c = hand(&mut g, P1, &["Kasmina's Transmutation"])[0];
    let ctx = Ctx { target: Some(m), ..Ctx::default() };
    assert!(sim_core::engine::cast::cast_card(&mut g, P1, c, "hand", ctx).unwrap());
    stack::settle_stack(&mut g).unwrap();
    let a = *g.player(P1).perms.iter().find(|&&a| g.perm(a).cd == Some(c)).expect("on the battlefield");
    assert_eq!(pt(&g, m), (1, 1));
    turn::step_start(&mut g, P1).unwrap(); // P0's animation is over only at P0's next turn in this engine's cards
    turn::step_start(&mut g, P0).unwrap();
    sim_core::cardcode::turn_start(&mut g, P0).unwrap();
    sba(&mut g);
    assert!(!g.perm(a).on_bf, "704.5m: a land is no creature");
    assert!(!g.perm(l).neutered && !g.is_creature(l));
}

// ---- a card that counters or does something else, cast by a person for the something else

fn cast_first() -> F {
    act(json!({"do": "cast", "card": 0}))
}

#[test]
fn a_person_casts_fatehold_charms_draw_and_team_modes_in_their_main_phase() {
    for mode in ["draw a card", "+1/+2"] {
        let mut g = game();
        let m = perm(&mut g, P0, "Serra Angel");
        hand(&mut g, P0, &["Fatehold Charm"]);
        pool(&mut g, P0, &[('W', 1), ('U', 1)]);
        main(&mut g, P0, vec![cast_first(), by_text(mode)]);
        let drew = mode == "draw a card";
        assert_eq!(g.player(P0).hand.len(), usize::from(drew), "{mode}");
        assert_eq!(pt(&g, m), if drew { (4, 4) } else { (5, 6) }, "{mode}");
        assert_eq!(g.player(P0).gy, vec![card(&g, "Fatehold Charm")], "{mode}");
    }
}

#[test]
fn a_person_returns_a_creature_with_fatehold_charm() {
    let mut g = game();
    perm(&mut g, P1, "Serra Angel");
    hand(&mut g, P0, &["Fatehold Charm"]);
    pool(&mut g, P0, &[('W', 1), ('U', 1)]);
    main(&mut g, P0, vec![cast_first(), by_text("return target creature"), by_text("Serra Angel")]);
    assert_eq!(g.player(P1).hand, vec![card(&g, "Serra Angel")]);
    assert!(g.player(P1).perms.is_empty());
}

#[test]
fn a_person_tucks_a_permanent_with_sudden_setback_at_sorcery_speed_and_in_response() {
    for responding in [false, true] {
        let mut g = game();
        perm(&mut g, P1, "Serra Angel");
        g.player_mut(P1).library.clear();
        hand(&mut g, P0, &["Sudden Setback"]);
        pool(&mut g, P0, &[('U', 2), ('C', 2)]);
        let answers = vec![cast_first(), by_text("Serra Angel")];
        if responding {
            g.active = Some(P1);
            seat(&mut g, P0, answers.into_iter().chain([pass()]).collect());
            sim_core::human::human::respond(&mut g, P0, "end of turn", None, None).unwrap();
        } else {
            main(&mut g, P0, answers);
        }
        assert!(g.player(P1).perms.is_empty(), "responding: {responding}");
        assert_eq!(g.player(P1).library, vec![card(&g, "Serra Angel")], "responding: {responding}");
    }
}

#[test]
fn rite_of_oblivion_is_cast_by_sacrificing_a_nonland_permanent() {
    let mut g = game();
    perm(&mut g, P1, "Serra Angel");
    perm(&mut g, P0, "Sol Ring");
    lands(&mut g, P0, "Plains", 1, false);
    hand(&mut g, P0, &["Rite of Oblivion"]);
    pool(&mut g, P0, &[('W', 1), ('B', 1)]);
    main(&mut g, P0, vec![cast_first(), by_text("Serra Angel"), by_text("Sol Ring")]);
    assert!(g.player(P1).perms.is_empty());
    assert_eq!(g.player(P1).exile, vec![card(&g, "Serra Angel")]);
    assert!(g.player(P0).gy.contains(&card(&g, "Sol Ring")));
}

#[test]
fn the_ai_pays_rite_of_oblivion_with_what_it_can_spare() {
    let mut g = game();
    lands(&mut g, P0, "Plains", 3, false);
    let rite = card(&g, "Rite of Oblivion");
    assert!(!cast::additional_cost(&mut g, P0, rite, true).unwrap(), "a land is no payment");
    g.player_mut(P0).tokens.make("Treasure", 1, false);
    assert!(cast::additional_cost(&mut g, P0, rite, false).unwrap());
    assert_eq!(g.player(P0).tokens_there().treasures, 0);
    assert_eq!(g.player(P0).lands.len(), 3);
}

#[test]
fn the_ai_uses_the_rip_apart_mode_that_takes_the_better_target() {
    for (theirs, other) in
        [("Mana Vault", None), ("Sylvan Library", None), ("Sylvan Library", Some("Birds of Paradise"))]
    {
        let mut g = game();
        lands(&mut g, P0, "Mountain", 1, false);
        lands(&mut g, P0, "Plains", 1, false);
        let better = perm(&mut g, P1, theirs);
        if let Some(n) = other {
            perm(&mut g, P1, n);
        }
        hand(&mut g, P0, &["Rip Apart"]);
        g.stack.clear();
        let c = card(&g, "Rip Apart");
        let s = brain::Situation::new(&g, P0);
        let opts = brain::removal_options(&g, P0, &s);
        assert!(
            opts.iter().any(|o| o.label.starts_with("Rip Apart")),
            "{theirs}: {:?}",
            opts.iter().map(|o| &o.label).collect::<Vec<_>>()
        );
        assert!(brain::cast_removal(&mut g, P0, c, &[better], 0, None).unwrap(), "{theirs}");
        sba(&mut g);
        assert!(!g.perm(better).on_bf, "{theirs} is destroyed");
    }
}

#[test]
fn a_creature_turned_treasure_by_vraska_is_no_creature_and_makes_one_mana_once() {
    let mut g = game();
    let m = perm(&mut g, P1, "Serra Angel");
    remade::make_treasure(&mut g, m);
    sba(&mut g);
    assert!(g.perm(m).on_bf && !g.is_creature(m) && !g.perm(m).fly);
    assert!(values::is_artifact_perm(&g, m));
    assert!(sim_core::engine::mana::pay(&mut g, P1, 0, "B", false).unwrap());
    assert!(!g.perm(m).on_bf);
    assert!(g.player(P1).gy.contains(&card(&g, "Serra Angel")));
}

#[test]
fn infinite_courseworks_creature_is_tapped_has_no_abilities_and_stays_tapped() {
    let mut g = game();
    let m = perm(&mut g, P1, "Serra Angel");
    let a = perm(&mut g, P0, "Infinite Coursework");
    sba(&mut g);
    assert_eq!(g.perm(a).attached, Some(m));
    assert!(g.perm(m).tapped && g.perm(m).neutered && !g.perm(m).fly);
    turn::step_start(&mut g, P1).unwrap();
    assert!(g.perm(m).tapped, "it doesn't untap");
    destroy(&mut g, a);
    assert!(g.perm(m).fly);
    turn::step_start(&mut g, P1).unwrap();
    assert!(!g.perm(m).tapped);
}

#[test]
fn final_showdown_destroys_through_indestructible_and_saves_the_chosen_creature() {
    let mut g = game();
    let theirs = perm(&mut g, P1, "Serra Angel");
    remade::give(&mut g, theirs, Gift::INDESTRUCTIBLE, false, "");
    let mine = perm(&mut g, P0, "Serra Angel");
    hand(&mut g, P0, &["Final Showdown"]);
    pool(&mut g, P0, &[('W', 3), ('C', 5)]);
    main(
        &mut g,
        P0,
        vec![cast_first(), by_text("lose all abilities"), by_text("gains indestructible"), by_text("destroy all")],
    );
    assert!(!g.perm(theirs).on_bf, "it lost its indestructible");
    assert!(g.perm(mine).on_bf);
    assert!(!g.perm(mine).fly, "until end of turn");
    turn::step_start(&mut g, P1).unwrap();
    assert!(g.perm(mine).fly);
}

#[test]
fn final_showdown_for_one_mode_gives_one_creature_indestructible() {
    let mut g = game();
    let mine = perm(&mut g, P0, "Serra Angel");
    let other = perm(&mut g, P0, "Birds of Paradise");
    hand(&mut g, P0, &["Final Showdown"]);
    pool(&mut g, P0, &[('W', 1), ('C', 1)]);
    main(
        &mut g,
        P0,
        vec![cast_first(), by_text("gains indestructible"), by_text("no more modes"), by_text("Serra Angel")],
    );
    assert!(values::indestructible(&g, mine) && !values::indestructible(&g, other));
}

#[test]
fn a_person_casts_a_permanent_that_counters_as_an_ordinary_permanent() {
    let mut g = game();
    hand(&mut g, P0, &["Mystic Snake"]);
    pool(&mut g, P0, &[('G', 2), ('U', 2)]);
    main(&mut g, P0, vec![cast_first()]);
    assert!(play_common::has_perm(&g, P0, "Mystic Snake"));
}

#[test]
fn a_cheap_modal_spell_runs_the_mode_that_takes_what_was_named() {
    // Rip Apart with a creature it can kill on the table, cast at the enchantment
    let mut g = game();
    lands(&mut g, P0, "Mountain", 1, false);
    lands(&mut g, P0, "Plains", 1, false);
    let library = perm(&mut g, P1, "Sylvan Library");
    let bird = perm(&mut g, P1, "Birds of Paradise");
    hand(&mut g, P0, &["Rip Apart"]);
    let c = card(&g, "Rip Apart");
    assert!(brain::cast_removal(&mut g, P0, c, &[library], 0, None).unwrap());
    sba(&mut g);
    assert!(!g.perm(library).on_bf && g.perm(bird).on_bf);
}

#[test]
fn a_person_sacrifices_artifact_lands_to_breya() {
    let mut g = game();
    let breya = perm(&mut g, P0, "Breya, Etherium Shaper");
    let citadel = lands(&mut g, P0, "Darksteel Citadel", 1, false)[0];
    let furnace = lands(&mut g, P0, "Great Furnace", 1, false)[0];
    g.player_mut(P0).life = 12;
    let h = seat(&mut g, P0, vec![pick(2), by_text("Darksteel Citadel"), by_text("Great Furnace")]); // gain 5 life; the lands
    pool(&mut g, P0, &[('C', 2)]);
    let abil = sim_core::human::human::abilities_of(&mut g, P0, breya).unwrap();
    let (_, kind) = abil.into_iter().find(|(l, _)| l.contains("Breya")).expect("Breya's ability is listed");
    let sim_core::human::human::AbilityKind::Hook(a) = kind else { panic!("a hook ability") };
    assert!(sim_core::ai::act::perform(&mut g, P0, &a).unwrap());
    assert_eq!(g.player(P0).life, 17);
    assert!(!g.perm(citadel).on_bf && !g.perm(furnace).on_bf, "{:?}", h.asked());
    assert!(g.player(P0).gy.contains(&card(&g, "Great Furnace")));
}

#[test]
fn a_person_destroys_a_blue_permanent_with_a_red_blast_at_any_legal_time() {
    for name in ["Pyroblast", "Red Elemental Blast"] {
        let mut g = game();
        let blue = perm(&mut g, P1, "Rhystic Study");
        hand(&mut g, P0, &[name]);
        pool(&mut g, P0, &[('R', 1)]);
        main(&mut g, P0, vec![cast_first(), by_text("Rhystic Study")]);
        assert!(!g.perm(blue).on_bf, "{name}");
    }
}

// ---- C. each way a land is sacrificed, seen once (a counter on Korvold, an Elemental from Titania)

fn korvold_and_titania() -> (Game, PermId) {
    let mut g = game();
    let korvold = perm(&mut g, P0, "Korvold, Fae-Cursed King");
    perm(&mut g, P0, "Titania, Protector of Argoth");
    (g, korvold)
}

/// (lands P0 sacrificed, land cards Titania saw put into the graveyard)
fn seen(g: &Game, korvold: PermId) -> (i32, usize) {
    let e = g.player(P0).perms.iter().filter(|&&m| g.perm(m).ttypes.contains(&"elemental")).count();
    (g.perm(korvold).plus, e)
}

/// a table where `land` has something to do
fn sac_table(land: &str) -> (Game, PermId, PermId) {
    let (mut g, korvold) = korvold_and_titania();
    for name in ["The One Ring", "Serra Angel", "Darksteel Colossus", "Blightsteel Colossus"] {
        perm(&mut g, P1, name);
    }
    lands(&mut g, P1, "Gaea's Cradle", 1, false);
    lands(&mut g, P1, "Cabal Coffers", 1, false);
    lands(&mut g, P1, "Rogue's Passage", 4, false);
    lands(&mut g, P0, "Wastes", 10, false);
    for _ in 0..3 {
        perm(&mut g, P0, "Sol Ring");
    }
    for n in ["The One Ring", "Old Gnawbone"] {
        let c = card(&g, n);
        g.player_mut(P0).gy.push(c);
    }
    let l = lands(&mut g, P0, land, 1, false)[0];
    (g, l, korvold)
}

/// P0, a person: the land's ability that sacrifices, aimed at an opponent's thing
fn person_uses(g: &mut Game, l: PermId) -> Option<String> {
    let h = std::sync::Arc::new(sim_core::human::script::ScriptHuman::from_fn(|r| {
        use sim_core::control::Answer;
        if r.choices.is_empty() {
            return Answer::Action(json!({"do": "pass"}));
        }
        if r.prompt.contains("which ability") {
            let i = r.choices.iter().position(|c| c.to_lowercase().contains("sacrifice"));
            return i.map_or(Answer::Cancel, Answer::Pick);
        }
        Answer::Pick(r.choices.iter().position(|c| !c.contains("(you")).unwrap_or(0))
    }));
    g.humans.add(P0, h);
    pool(g, P0, &[('C', 10)]);
    let why = sim_core::human::human::use_land(g, P0, l).unwrap();
    stack::settle_stack(g).unwrap();
    why
}

#[test]
fn a_persons_land_abilities_sacrifice_once() {
    for name in [
        "Strip Mine",
        "Wasteland",
        "Ghost Quarter",
        "Scavenger Grounds",
        "Urza's Cave",
        "Treasure Vault",
        "Buried Ruin",
        "Maelstrom of the Spirit Dragon",
        "Command Beacon",
        "Inventors' Fair",
        "Polluted Delta",
        "Prismatic Vista",
    ] {
        let (mut g, l, korvold) = sac_table(name);
        let why = person_uses(&mut g, l);
        assert!(!g.perm(l).on_bf, "{name}: {why:?}");
        assert_eq!(seen(&g, korvold), (1, 1), "{name}");
    }
}

/// the AI's use of `name` from the land's own options; None when it sees no use for it here
fn ai_uses(name: &str, tune: impl Fn(&mut Game, PermId)) -> Option<(Game, PermId, PermId)> {
    for (active, post) in [(P0, Some(false)), (P0, Some(true)), (P1, None), (P0, None)] {
        let (mut g, l, korvold) = sac_table(name);
        g.active = Some(active);
        tune(&mut g, l);
        let opts = sim_core::cardcode::land_options(&mut g, P0, post).unwrap();
        if let Some(o) = opts.into_iter().find(|o| o.act.is_some()) {
            sim_core::ai::act::perform(&mut g, P0, o.act.as_ref().unwrap()).unwrap();
            stack::settle_stack(&mut g).unwrap();
            return Some((g, l, korvold));
        }
    }
    None
}

#[test]
fn the_ais_land_abilities_sacrifice_once() {
    let mut missing = vec![];
    for name in [
        "Urza's Cave",
        "Horizon Canopy",
        "Strip Mine",
        "Wasteland",
        "Ghost Quarter",
        "Tectonic Edge",
        "Command Beacon",
        "Inventors' Fair",
        "Buried Ruin",
        "Maelstrom of the Spirit Dragon",
        "Haven of the Spirit Dragon",
        "Emergence Zone",
        "Mount Doom",
        "Boiling Rock Prison",
        "Dark Depths",
    ] {
        let tune = |g: &mut Game, l: PermId| {
            g.player_mut(P0).tax = 6;
            if name == "Command Beacon" || name == "Mount Doom" {
                lands(g, P0, "Swamp", 4, false);
                lands(g, P0, "Mountain", 2, false);
            }
            if name == "Mount Doom" {
                perm(g, P0, "The One Ring");
                for _ in 0..6 {
                    perm(g, P1, "Serra Angel");
                }
            }
            if name == "Dark Depths" {
                g.perm_mut(l).data.set(DataKey::IceRemoved, sim_core::state::Val::Int(9));
            }
            if name == "Emergence Zone" {
                hand(g, P0, &["Llanowar Elves"]);
            }
            if name == "Maelstrom of the Spirit Dragon" {
                let c = card(g, "Old Gnawbone");
                g.player_mut(P0).library.push(c);
            }
        };
        let Some((g, l, korvold)) = ai_uses(name, tune) else {
            missing.push(name);
            continue;
        };
        assert!(!g.perm(l).on_bf, "{name}");
        if name == "Mount Doom" {
            // (its cost sacrifices a legendary artifact too, and its wipe takes Titania's Elemental)
            assert_eq!(g.perm(korvold).plus, 2, "{name}");
        } else {
            assert_eq!(seen(&g, korvold), (1, 1), "{name}");
        }
    }
    assert_eq!(missing, Vec::<&str>::new(), "the AI saw no use for these");
}

// ---- C. damage to a planeswalker

fn walker(g: &mut Game, p: PlayerId, loyalty: i32) -> PermId {
    let m = perm(g, p, "Karn, the Great Creator");
    g.perm_mut(m).loyalty = Some(loyalty);
    m
}

#[test]
fn damage_to_a_planeswalker_is_loyalty_lost_and_is_tripled_but_tajic_does_not_prevent_it() {
    let mut g = game();
    perm(&mut g, P1, "Tajic, Legion's Edge");
    let karn = walker(&mut g, P1, 5);
    let bolt = card(&g, "Scorching Dragonfire");
    removal::apply_removal(&mut g, Some(P0), karn, "dmg3", Some(bolt)).unwrap();
    assert_eq!(g.perm(karn).loyalty, Some(2));
    perm(&mut g, P0, "Fiery Emancipation");
    let big = walker(&mut g, P1, 12);
    removal::apply_removal(&mut g, Some(P0), big, "dmg3", Some(bolt)).unwrap();
    assert_eq!(g.perm(big).loyalty, Some(3));
}

#[test]
fn a_planeswalker_that_damage_would_kill_is_exiled_by_scorching_dragonfire() {
    let mut g = game();
    let karn = walker(&mut g, P1, 3);
    let fire = card(&g, "Scorching Dragonfire");
    removal::apply_removal(&mut g, Some(P0), karn, "dmg3", Some(fire)).unwrap();
    sba(&mut g);
    assert!(!g.perm(karn).on_bf);
    assert!(g.player(P1).exile.contains(&card(&g, "Karn, the Great Creator")));
    assert!(g.player(P1).gy.is_empty());
}

/// P0's Aura `name` on m
fn aura(g: &mut Game, m: PermId, name: &str, kind: &str) -> PermId {
    let a = perm(g, P0, name);
    g.perm_mut(a).attached = Some(m);
    if !g.auras.contains(&a) {
        g.auras.push(a);
    }
    let prev = g.rem_src.replace(a);
    transform_away(g, m, intern(kind)).unwrap();
    g.rem_src = prev;
    a
}

// ---- C. a permanent that left the battlefield is read as it was (CR 603.10a)

fn sacrifice(g: &mut Game, m: PermId) {
    zones::sacrifice_one(g, P0, zones::Sacrifice::Perm(m)).unwrap();
    sba(g);
}

#[test]
fn an_elk_of_an_artifact_is_no_artifact_as_it_dies() {
    let mut g = game();
    perm(&mut g, P0, "Al Bhed Salvagers");
    perm(&mut g, P0, "Susurian Voidborn");
    let snuffler = perm(&mut g, P0, "Magnetic Snuffler");
    let ring = perm(&mut g, P0, "Sol Ring");
    transform_away(&mut g, ring, intern("elk")).unwrap();
    let life = g.player(P1).life + g.player(PlayerId(2)).life;
    let plus = g.perm(snuffler).plus;
    sacrifice(&mut g, ring);
    assert_eq!(g.perm(snuffler).plus, plus);
    // Both drain engines also trigger on a creature dying; only Snuffler requires an artifact.
    assert!(life - (g.player(P1).life + g.player(PlayerId(2)).life) >= 2, "creature death drains");
}

#[test]
fn an_artifact_creature_under_kenriths_is_no_artifact_as_it_dies() {
    let mut g = game();
    let snuffler = perm(&mut g, P0, "Magnetic Snuffler");
    let solemn = perm(&mut g, P0, "Solemn Simulacrum");
    aura(&mut g, solemn, "Kenrith's Transformation", "elk");
    let plus = g.perm(snuffler).plus;
    sacrifice(&mut g, solemn);
    assert_eq!(g.perm(snuffler).plus, plus);
}

#[test]
fn an_artifact_token_is_an_artifact_as_it_dies() {
    let mut g = game();
    let snuffler = perm(&mut g, P0, "Magnetic Snuffler");
    let spec = zones::Tokens { types: vec!["thopter", "artifact"], ..zones::Tokens::new(1, 1) };
    let thopter = zones::make_tokens(&mut g, P0, spec).unwrap()[0];
    let plus = g.perm(snuffler).plus;
    sacrifice(&mut g, thopter);
    assert_eq!(g.perm(snuffler).plus, plus + 1);
}

#[test]
fn carth_sees_a_planeswalker_die() {
    let mut g = game();
    perm(&mut g, P0, "Carth the Lion");
    let karn = walker(&mut g, P0, 1);
    let jace = card(&g, "Jace, the Mind Sculptor");
    g.player_mut(P0).library.insert(0, jace);
    g.player_mut(P0).library.push(jace);
    destroy(&mut g, karn);
    assert!(g.player(P0).hand.contains(&jace));
}

/// a card resolves for P0
fn resolve(g: &mut Game, name: &str) {
    let c = card(g, name);
    cast::resolve(g, P0, c, &Ctx::default(), "hand").unwrap();
    stack::settle_stack(g).unwrap();
}

// ---- C. the other ways a land is sacrificed

/// Korvold, Titania and these lands of P0's
fn with_lands(names: &[&str]) -> (Game, PermId, Vec<PermId>) {
    let (mut g, korvold) = korvold_and_titania();
    let ls = names.iter().map(|n| lands(&mut g, P0, n, 1, false)[0]).collect();
    (g, korvold, ls)
}

fn etb(g: &mut Game, name: &str) -> PermId {
    let c = card(g, name);
    let m = zones::enter(g, P0, c, zones::Enter::default()).unwrap();
    sba(g);
    m
}

#[test]
fn entering_and_upkeep_sacrifices_see_the_land_once() {
    // Lotus Field sacrifices two lands as it enters; Springbloom Druid one; a filled Gemstone Mine itself
    let (mut g, korvold, _) = with_lands(&["Wastes", "Wastes", "Wastes"]);
    hand(&mut g, P0, &["Lotus Field"]);
    g.active = Some(P0);
    main(&mut g, P0, vec![act(json!({"do": "land", "card": 0}))]);
    assert_eq!(seen(&g, korvold), (2, 2), "Lotus Field");

    let (mut g, korvold, _) = with_lands(&["Wastes", "Wastes", "Wastes"]);
    for n in ["Forest", "Plains"] {
        let c = card(&g, n);
        g.player_mut(P0).library.push(c);
    }
    etb(&mut g, "Springbloom Druid");
    assert_eq!(seen(&g, korvold), (1, 1), "Springbloom Druid");

    let (mut g, korvold, ls) = with_lands(&["Gemstone Mine"]);
    g.perm_mut(ls[0]).data.set(DataKey::Used, sim_core::state::Val::Int(2));
    assert!(sim_core::engine::mana::pay(&mut g, P0, 1, "", false).unwrap());
    sba(&mut g);
    assert_eq!(seen(&g, korvold), (1, 1), "Gemstone Mine");

    let (mut g, korvold, ls) = with_lands(&["City of Traitors"]);
    hand(&mut g, P0, &["Wastes"]);
    g.active = Some(P0);
    main(&mut g, P0, vec![act(json!({"do": "land", "card": 0}))]);
    assert!(!g.perm(ls[0]).on_bf);
    assert_eq!(seen(&g, korvold), (1, 1), "City of Traitors");

    let (mut g, korvold, ls) = with_lands(&["Glacial Chasm", "Wastes"]);
    g.player_mut(P0).life = 10;
    turn::upkeep(&mut g, P0).unwrap();
    sba(&mut g);
    assert!(!g.perm(ls[0]).on_bf);
    assert_eq!(seen(&g, korvold), (1, 1), "Glacial Chasm");

    let (mut g, korvold, _) = with_lands(&["Wastes", "Wastes", "Wastes", "Wastes"]);
    perm(&mut g, P0, "The Gitrog Monster");
    turn::upkeep(&mut g, P0).unwrap();
    sba(&mut g);
    assert_eq!(seen(&g, korvold), (1, 1), "The Gitrog Monster");
}

#[test]
fn spells_and_mana_that_sacrifice_a_land_see_it_once() {
    for name in ["Harrow", "Crop Rotation", "Scapeshift"] {
        let (mut g, korvold, _) = with_lands(&["Forest", "Forest", "Forest", "Forest", "Forest", "Forest", "Forest"]);
        for _ in 0..3 {
            perm(&mut g, P0, "Llanowar Elves");
        }
        for n in ["Gaea's Cradle", "Mountain", "Plains", "Island", "Swamp", "Forest", "Forest"] {
            let c = card(&g, n);
            g.player_mut(P0).library.push(c);
        }
        let c = hand(&mut g, P0, &[name])[0];
        g.active = Some(P0);
        brain::do_cast(&mut g, P0, c, None).unwrap();
        stack::settle_stack(&mut g).unwrap();
        sba(&mut g);
        let (k, e) = seen(&g, korvold);
        assert!(k >= 1 && k as usize == e, "{name}: {k} {e}");
    }

    let (mut g, korvold, _) = with_lands(&["Wastes"]);
    resolve(&mut g, "Rain of Filth");
    assert!(sim_core::engine::mana::pay(&mut g, P0, 0, "B", false).unwrap());
    sba(&mut g);
    assert_eq!(seen(&g, korvold), (1, 1), "Rain of Filth");

    let (mut g, korvold, ls) = with_lands(&["Wastes"]);
    zones::sacrifice_one(&mut g, P0, zones::Sacrifice::Perm(ls[0])).unwrap();
    sba(&mut g);
    assert_eq!(seen(&g, korvold), (1, 1), "a permanent to sacrifice");
}

#[test]
fn urzas_saga_under_blood_moon_and_at_chapter_three_is_seen_once() {
    let (mut g, korvold, ls) = with_lands(&["Urza's Saga"]);
    g.player_mut(P0).sagas.push((ls[0], 1));
    perm(&mut g, P1, "Blood Moon");
    sba(&mut g);
    assert!(!g.perm(ls[0]).on_bf);
    assert_eq!(seen(&g, korvold), (1, 1), "Blood Moon");

    let (mut g, korvold, ls) = with_lands(&["Urza's Saga", "Wastes", "Wastes"]);
    g.player_mut(P0).sagas.push((ls[0], 2));
    sim_core::impls::common::saga_step(&mut g, P0).unwrap();
    sba(&mut g);
    assert!(!g.perm(ls[0]).on_bf);
    assert_eq!(seen(&g, korvold), (1, 1), "chapter III");
}

// ---- C. stolen, phased, a commander, a planner's clone

fn flies(g: &Game, m: PermId) -> bool {
    sim_core::dsl::has_kw(g, m, "flying") || g.perm(m).fly
}

#[test]
fn a_stolen_host_and_a_phased_one_stay_what_the_aura_makes_them() {
    let mut g = game();
    let angel = perm(&mut g, P1, "Serra Angel");
    let a = aura(&mut g, angel, "Kenrith's Transformation", "elk");
    assert!(sim_core::engine::control::gain_control(&mut g, P0, angel, sim_core::engine::control::Duration::Permanent));
    sba(&mut g);
    assert_eq!((pt(&g, angel), flies(&g, angel)), ((3, 3), false));
    zones::phase_out(&mut g, &[angel]);
    sba(&mut g);
    turn::phase_in_for(&mut g, P0);
    sba(&mut g);
    assert!(!g.perm(angel).phased && !g.perm(a).phased);
    assert_eq!((pt(&g, angel), flies(&g, angel)), ((3, 3), false));
    destroy(&mut g, a);
    assert_eq!((pt(&g, angel), flies(&g, angel), g.perm(angel).owner), ((4, 4), true, P0));
}

#[test]
fn a_commander_made_an_elk_comes_back_as_itself() {
    let mut g = game();
    let cmd = g.player(P0).cmd;
    let m = zones::enter(&mut g, P0, cmd, zones::Enter::default()).unwrap();
    sba(&mut g);
    oko(&mut g, m);
    destroy(&mut g, m);
    assert!(g.player(P0).cmd_in_zone && !g.changed.contains(&m));
    let again = zones::enter(&mut g, P0, cmd, zones::Enter::default()).unwrap();
    sba(&mut g);
    assert!(!g.perm(again).neutered && g.perm(again).changes.is_none());
}

#[test]
fn a_planners_clone_ends_its_own_changes_only() {
    let mut g = game();
    let angel = perm(&mut g, P1, "Serra Angel");
    let a = aura(&mut g, angel, "Kenrith's Transformation", "elk");
    let mut plan = g.clone();
    destroy(&mut plan, a);
    assert_eq!((pt(&plan, angel), flies(&plan, angel)), ((4, 4), true));
    assert_eq!((pt(&g, angel), flies(&g, angel)), ((3, 3), false));
}

// ---- C. a resolving ability whose source lost its abilities meanwhile

#[test]
fn a_persons_trigger_resolves_though_its_source_lost_its_abilities() {
    let mut g = game();
    let ring = perm(&mut g, P0, "Sol Ring");
    seat(&mut g, P0, vec![by_text("Sol Ring")]);
    g.resolving = 1;
    let korvold = perm(&mut g, P0, "Korvold, Fae-Cursed King"); // its enters trigger waits
    oko(&mut g, korvold);
    g.resolving = 0;
    stack::flush_if_idle(&mut g).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(ring).on_bf);
}

// ---- C. Tergrid takes the land while its own ability goes on

#[test]
fn a_land_tergrid_takes_still_does_what_it_was_sacrificed_for() {
    let mut g = game();
    perm(&mut g, P1, "Tergrid, God of Fright // Tergrid's Lantern");
    let coffers = lands(&mut g, P1, "Cabal Coffers", 1, false)[0];
    let strip = lands(&mut g, P0, "Strip Mine", 1, false)[0];
    person_uses(&mut g, strip);
    assert!(!g.perm(coffers).on_bf);
    assert!(g.player(P1).lands.iter().any(|&l| g.perm(l).name == "Strip Mine"));

    let mut g = game();
    perm(&mut g, P1, "Tergrid, God of Fright // Tergrid's Lantern");
    let delta = lands(&mut g, P0, "Polluted Delta", 1, false)[0];
    let island = card(&g, "Island");
    g.player_mut(P0).library.push(island);
    person_uses(&mut g, delta);
    assert!(g.player(P0).lands.iter().any(|&l| g.perm(l).name == "Island"));
}

// ---- C. Boseiju and Otawara: Rings' copy, a stale target, the legend discount

/// p, a person or the AI, channels the land in hand (its hand option)
fn channel(g: &mut Game, c: sim_core::ids::CardId) -> bool {
    let options = g.registry.get(c).unwrap().hand_options.unwrap();
    let opts = options(g, c, P0, Some(false)).unwrap();
    let Some(o) = opts.first() else { return false };
    let done = sim_core::ai::act::perform(g, P0, o.act.as_ref().unwrap()).unwrap();
    stack::settle_stack(g).unwrap();
    done
}

#[test]
fn a_persons_channel_is_copied_by_rings_with_a_new_target() {
    for (land, second) in [("Boseiju, Who Endures", "destroy which permanent"), ("Otawara, Soaring City", "")] {
        let mut g = game();
        let ring = perm(&mut g, P1, "Sol Ring");
        let vault = perm(&mut g, P1, "Mana Vault");
        perm(&mut g, P0, "Rings of Brighthearth");
        let c = hand(&mut g, P0, &[land])[0];
        pool(&mut g, P0, &[('G', 1), ('U', 1), ('C', 8)]);
        let h = std::sync::Arc::new(sim_core::human::script::ScriptHuman::from_fn(move |r| {
            use sim_core::control::Answer;

            if r.choices.is_empty() {
                return Answer::Action(json!({"do": "pass"}));
            }
            let copy = !second.is_empty() && r.prompt.contains(second) || r.prompt.contains("copy");
            let want = if copy { "Mana Vault" } else { "Sol Ring" };
            Answer::Pick(r.choices.iter().position(|c| c.contains(want)).unwrap_or(0))
        }));
        g.humans.add(P0, h.clone());
        assert!(channel(&mut g, c), "{land}");
        assert!(!g.perm(ring).on_bf && !g.perm(vault).on_bf, "{land}: {:?}", h.asked());
    }
}

#[test]
fn the_ai_does_not_channel_at_a_target_that_is_gone_and_a_legend_makes_it_cheaper() {
    let mut g = game();
    let c = hand(&mut g, P0, &["Boseiju, Who Endures"])[0];
    lands(&mut g, P0, "Forest", 2, false);
    let one_ring = perm(&mut g, P1, "The One Ring");
    let heliod = perm(&mut g, P1, "Esper Sentinel");
    let vault = perm(&mut g, P1, "Rhystic Study");
    let options = g.registry.get(c).unwrap().hand_options.unwrap();
    let opts = options(&mut g, c, P0, Some(false)).unwrap();
    let act = opts.first().expect("the AI sees Rhystic Study").act.clone().unwrap();
    destroy(&mut g, vault);
    assert!(!sim_core::ai::act::perform(&mut g, P0, &act).unwrap());
    assert!(g.player(P0).hand.contains(&c));
    assert!(g.perm(one_ring).on_bf && g.perm(heliod).on_bf);

    // one legendary creature: {G} alone
    let mut g = game();
    perm(&mut g, P0, "Korvold, Fae-Cursed King");
    let study = perm(&mut g, P1, "Rhystic Study");
    let c = hand(&mut g, P0, &["Boseiju, Who Endures"])[0];
    lands(&mut g, P0, "Forest", 1, false);
    assert!(channel(&mut g, c));
    assert!(!g.perm(study).on_bf);
}

// ---- C. Disrupting Shoal and two X spells on the stack

fn march_cast(g: &mut Game, x: i32) -> u32 {
    let c = card(g, "March of Otherworldly Light");
    g.stack_pushes += 1;
    let id = g.stack_pushes;
    g.stack.push(sim_core::state::StackItem {
        id,
        controller: P1,
        card: Some(c),
        ctx: Ctx { x, ..Ctx::default() },
        zone: "hand",
        imp: 6.0,
        aff: vec![],
        generic: true,
        kind: sim_core::state::StackKind::Spell,
        name: "March of Otherworldly Light".into(),
        passed: vec![],
        countered: false,
        countered_by: None,
    });
    id
}

#[test]
fn disrupting_shoal_counters_the_lower_march_for_its_own_mana_value() {
    let mut g = game();
    let low = march_cast(&mut g, 0);
    let high = march_cast(&mut g, 3);
    hand(&mut g, P0, &["Disrupting Shoal", "Ponder"]);
    g.active = Some(P1);
    let h = seat(&mut g, P0, vec![cast_first(), pick(1), pick(0), pass()]);
    sim_core::human::human::respond(&mut g, P0, "March of Otherworldly Light", None, None).unwrap();
    assert!(g.player(P0).exile.contains(&card(&g, "Ponder")), "the pitch of mana value 1: {:?}", h.asked());
    let countered: Vec<u32> = g.stack.iter().filter(|i| i.countered).map(|i| i.id).collect();
    assert!(!g.stack.iter().any(|i| i.id == low && !i.countered), "{countered:?} {:?}", h.asked());
    assert!(g.stack.iter().any(|i| i.id == high && !i.countered));
}

// ---- C. Reprieve through the cast path

#[test]
fn reprieve_returns_a_spell_and_draws_for_a_person_and_the_ai() {
    // (the AI counters an important spell only most of the time: several seeds, and it must be right whenever it does)
    let mut by_ai = 0;
    for (person, seed) in std::iter::once((true, 1)).chain((1..=12).map(|s| (false, s))) {
        let mut g = game();
        g.rng = Rng::from_u64(seed);
        g.active = Some(P1);
        let reprieve = hand(&mut g, P0, &["Reprieve"])[0];
        let hoof = hand(&mut g, P1, &["Craterhoof Behemoth"])[0];
        for _ in 0..4 {
            perm(&mut g, P1, "Serra Angel");
        }
        let mut h = None;
        if person {
            h = Some(seat(&mut g, P0, vec![cast_first(), pass(), pass()]));
            pool(&mut g, P0, &[('W', 1), ('C', 1)]);
        } else {
            lands(&mut g, P0, "Plains", 4, false);
        }
        let cards = g.player(P0).library.len();
        lands(&mut g, P1, "Forest", 8, false);
        assert!(brain::do_cast(&mut g, P1, hoof, None).unwrap());
        stack::settle_stack(&mut g).unwrap();
        let asked = h.map(|h| h.asked());
        if !person && g.player(P0).hand.contains(&reprieve) {
            continue; // the AI let it resolve
        }
        by_ai += i32::from(!person);
        assert!(g.player(P1).hand.contains(&hoof), "person {person}: {asked:?}");
        assert!(g.player(P1).perms.iter().all(|&m| g.perm(m).cd != Some(hoof)), "person {person}: {asked:?}");
        assert_eq!(g.player(P0).library.len(), cards - 1, "person {person}: {asked:?}");
    }
    assert!(by_ai > 0);
}

#[test]
fn the_ai_weighs_a_token_among_its_removal_targets() {
    let mut g = game();
    let c = hand(&mut g, P0, &["Generous Gift"])[0];
    lands(&mut g, P0, "Plains", 3, false);
    let soldier = token(&mut g, P1, 1);
    lands(&mut g, P1, "Forest", 1, false);
    let angel = perm(&mut g, P1, "Serra Angel");
    let tg = removal::legal_targets(&g, P0, "destroy", "p", false, Some(c));
    assert!(tg.contains(&soldier) && tg.contains(&angel), "{tg:?}");
    assert!(brain::cast_removal(&mut g, P0, c, &tg, 0, None).unwrap());
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(angel).on_bf || !g.perm(soldier).on_bf);
}

#[test]
fn fatehold_charms_team_mode_reaches_a_creature_land() {
    let mut g = game();
    let c = hand(&mut g, P0, &["Fatehold Charm"])[0];
    let l = lands(&mut g, P0, "Mutavault", 1, false)[0];
    let m = sim_core::impls::lands::animate(&mut g, P0, l, 2, 2, &[], false);
    let ctx = Ctx { mode: Some("pump"), ..Ctx::default() };
    cast::resolve(&mut g, P0, c, &ctx, intern("hand")).unwrap();
    assert_eq!(pt(&g, m), (3, 4));
}

#[test]
fn an_aura_made_a_land_ends_what_it_made() {
    let mut g = game();
    let angel = perm(&mut g, P1, "Serra Angel");
    let kenrith = aura(&mut g, angel, "Kenrith's Transformation", "elk");
    aura(&mut g, kenrith, "Song of the Dryads", "forest");
    sba(&mut g);
    assert_eq!((pt(&g, angel), g.perm(angel).fly, g.perm(angel).neutered), ((4, 4), true, false));
}

#[test]
fn a_stolen_elk_under_song_of_the_dryads_is_an_elk_again_for_its_new_controller() {
    let mut g = game();
    let angel = perm(&mut g, P1, "Serra Angel");
    remade::apply(&mut g, angel, Kind::Oko, None);
    assert!(sim_core::engine::control::gain_control(&mut g, P0, angel, sim_core::engine::control::Duration::Permanent));
    let song = aura(&mut g, angel, "Song of the Dryads", "forest");
    sba(&mut g);
    assert!(!g.is_creature(angel));
    destroy(&mut g, song);
    assert!(g.is_creature(angel) && g.perm(angel).neutered && g.perm(angel).owner == P0);
    assert_eq!(pt(&g, angel), (3, 3));
}

#[test]
fn a_loss_after_kyodais_grant_takes_indestructible_while_it_lasts() {
    let mut g = game();
    let angel = perm(&mut g, P0, "Serra Angel");
    perm(&mut g, P0, "Kyodai, Soul of Kamigawa");
    stack::settle_stack(&mut g).unwrap();
    assert!(values::indestructible(&g, angel));
    let kenrith = aura(&mut g, angel, "Kenrith's Transformation", "elk");
    assert!(!values::indestructible(&g, angel));
    destroy(&mut g, kenrith);
    assert!(values::indestructible(&g, angel));
}

#[test]
fn kyodais_grant_after_a_loss_stands() {
    let mut g = game();
    let angel = perm(&mut g, P0, "Serra Angel");
    remade::apply(&mut g, angel, Kind::Oko, None);
    perm(&mut g, P0, "Kyodai, Soul of Kamigawa");
    stack::settle_stack(&mut g).unwrap();
    assert!(values::indestructible(&g, angel));
}

/// P1, a person with Final Showdown: in answer to what is on the stack, all creatures lose all abilities
fn strips_in_response(g: &mut Game) {
    hand(g, P1, &["Final Showdown"]);
    pool(g, P1, &[('W', 1), ('C', 1)]);
    seat(g, P1, vec![cast_first(), by_text("lose all abilities"), by_text("no more modes"), pass(), pass()]);
}

#[test]
fn a_compiled_ability_resolves_though_its_source_lost_its_abilities_in_response() {
    let mut g = game();
    let bontu = perm(&mut g, P0, "Bontu the Glorified");
    perm(&mut g, P0, "Birds of Paradise");
    lands(&mut g, P0, "Swamp", 2, false);
    strips_in_response(&mut g);
    let life = g.player(P1).life;
    assert!(sim_core::dsl::activate(&mut g, P0, bontu, 0).unwrap());
    stack::settle_stack(&mut g).unwrap();
    assert!(g.perm(bontu).neutered, "stripped while the ability waited");
    assert_eq!(g.player(P1).life, life - 1);
}

#[test]
fn a_loyalty_ability_resolves_though_its_source_lost_its_abilities_in_response() {
    let mut g = game();
    let elspeth = perm(&mut g, P0, "Elspeth Tirel");
    g.perm_mut(elspeth).loyalty = Some(4);
    let body = Gift { pt: Some((4, 4)), anim: true, ..Gift::NONE };
    remade::give(&mut g, elspeth, body, true, "animation");
    perm(&mut g, P0, "Birds of Paradise");
    strips_in_response(&mut g);
    let life = g.player(P0).life;
    assert!(sim_core::dsl::use_loyalty(&mut g, P0, elspeth, 0).unwrap());
    stack::settle_stack(&mut g).unwrap();
    assert!(g.perm(elspeth).neutered, "stripped while the ability waited");
    assert_eq!(g.player(P0).life, life + 2, "one for each creature, Elspeth one of them");
    assert_eq!(g.perm(elspeth).loyalty, Some(6));
}

// ---- C. a copy of an X spell has the original's X (CR 707.10)

#[test]
fn a_copy_of_march_keeps_the_originals_x() {
    for x in [1, 2] {
        let mut g = game();
        let ring = perm(&mut g, P1, "Talisman of Progress");
        let march = card(&g, "March of Otherworldly Light");
        cast::copy_spell(&mut g, P0, march, Some(&Ctx { x, ..Ctx::default() }), false).unwrap();
        stack::settle_stack(&mut g).unwrap();
        assert_eq!(g.perm(ring).on_bf, x < 2, "X = {x}");
    }
}
