//! The repair of the review of round 6 of the shared-deck set (`adv_fix_shared8.rs`): each fix on a case other than
//! the reviewer's.

use sim_core::ai::brain;
use sim_core::control::Answer;
use sim_core::engine::hooks::fire_trigger;
use sim_core::engine::{cast, combat, damage, life, removal, stack, turn, values, zones};
use sim_core::hooks::{Call, Event};
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::settings::Profile;
use sim_core::state::{Ctx, Game, Step};
use sim_core::sym::intern;
use sim_core::testkit::*;
use std::sync::Arc;

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);
const KR: &str = "kraum-tymna-blue-breach-midrange";
const RED: &str = "krenko-mono-red-goblins";

fn game() -> Game {
    let mut g = table(&[KR, RED, "captain_sisay"]);
    let mut s = (*g.settings).clone();
    s.profile = Profile::Loose;
    g.settings = Arc::new(s);
    g.active = Some(P);
    g.step = Step::Main1;
    g.log = Some(vec![]);
    for q in [P, Q, R] {
        g.player_mut(q).hand.clear();
        let cmds: Vec<_> = g.player(q).cmds_in_zone().collect();
        for c in cmds {
            g.player_mut(q).set_cmd_zone(c, false);
        }
    }
    g
}

fn body(g: &mut Game, p: PlayerId, t: i32) -> PermId {
    let m = token(g, p, 1);
    g.perm_mut(m).tgh = t;
    m
}

fn settle(g: &mut Game) {
    stack::settle_stack(g).unwrap();
    life::check_state(g).unwrap();
}

/// a person who passes priority, says yes, and picks the first choice holding one of `want` (else the first)
fn person(g: &mut Game, p: PlayerId, want: &'static [&'static str]) {
    g.humans.add(
        p,
        Arc::new(ScriptHuman::from_fn(move |r| {
            if r.kind == "priority" {
                return Answer::Action(serde_json::json!({"do":"pass"}));
            }
            if r.choices.is_empty() {
                return Answer::Yes;
            }
            let hit = want.iter().find_map(|w| r.choices.iter().position(|c| c.contains(w)));
            Answer::Pick(hit.unwrap_or(0))
        })),
    );
}

fn resolve(g: &mut Game, p: PlayerId, name: &str, ctx: Ctx) -> CardId {
    for col in ['W', 'U', 'B', 'R', 'G'] {
        g.player_mut(p).pool.add(col, 12);
    }
    let c = hand(g, p, &[name])[0];
    cast::cast_card(g, p, c, "hand", ctx).unwrap();
    settle(g);
    c
}

/// perform the first option of P's main phase whose label holds `what`
fn take(g: &mut Game, post: bool, what: &str) {
    let opts = brain::main_options(g, P, post).unwrap();
    let labels: Vec<String> = opts.iter().map(|o| o.label.clone()).collect();
    let a = opts.into_iter().find(|o| o.label.contains(what)).unwrap_or_else(|| panic!("no {what} in {labels:?}"));
    assert!(sim_core::ai::act::perform(g, P, &a.act.unwrap()).unwrap());
    settle(g);
}

/// the person at P activates the one ability card code offers on permanent m
fn take_person(g: &mut Game, m: PermId) {
    use sim_core::human::human::{AbilityKind, abilities_of};
    let offered = abilities_of(g, P, m).unwrap();
    let a = offered.into_iter().find_map(|x| if let AbilityKind::Hook(a) = x.1 { Some(a) } else { None });
    assert!(sim_core::ai::act::perform(g, P, &a.expect("an ability is offered")).unwrap());
    settle(g);
}

fn on_field(g: &Game, p: PlayerId, name: &str) -> Option<PermId> {
    g.player(p)
        .perms
        .iter()
        .chain(g.player(p).lands.iter())
        .copied()
        .find(|&m| g.perm(m).on_bf && g.perm(m).cd.is_some_and(|c| &*g.db.get(c).name == name))
}

// ------------------------------------------------------------------ defects 1, 2: the shock land
#[test]
fn a_shock_land_is_paid_for_a_spell_behind_a_mana_vault() {
    let mut g = game();
    lands(&mut g, P, "Island", 1, false);
    hand(&mut g, P, &["Mana Vault", "Trinket Mage"]);
    let c = card(&g, "Watery Grave");
    assert!(turn::pays_for_land(&g, P, c, 2), "the Island casts the Vault, the Grave gives {{U}}");
}

#[test]
fn a_shock_land_buys_no_second_spell_under_eidolon_of_rhetoric() {
    let mut g = game();
    g.player_mut(P).turns = 6;
    g.round = 6;
    lands(&mut g, P, "Island", 1, false);
    hand(&mut g, P, &["Brainstorm", "Vampiric Tutor"]);
    perm(&mut g, Q, "Eidolon of Rhetoric");
    let c = card(&g, "Steam Vents");
    assert!(!turn::pays_for_land(&g, P, c, 2), "each needs only what is already there, and only one may be cast");
}

// ------------------------------------------------------------------ defect 4: a turn counter
#[test]
fn a_players_once_each_turn_flag_is_new_in_an_extra_turn() {
    let mut g = game();
    let key = intern("fix_shared9");
    turn::step_start(&mut g, P).unwrap();
    assert!(values::once_per_turn(&mut g, P, key));
    assert!(!values::once_per_turn(&mut g, P, key));
    turn::step_start(&mut g, P).unwrap();
    assert!(values::once_per_turn(&mut g, P, key), "the extra turn has the same round and active player");
}

// ------------------------------------------------------------------ defect 5: lands that enter untapped anyway
#[test]
fn a_pay_three_modal_land_is_not_paid_for_under_spelunking() {
    let mut g = game();
    perm(&mut g, P, "Spelunking");
    hand(&mut g, P, &["Dark Ritual"]);
    let c = hand(&mut g, P, &["Agadeem's Awakening // Agadeem, the Undercrypt"])[0];
    turn::play_land_card(&mut g, P, c, "plays").unwrap();
    assert_eq!(g.player(P).life, 40, "{:?}", g.log);
}

// ------------------------------------------------------------------ defects 7-9, 14: what a damage event does
#[test]
fn twinflame_tyrant_doubles_nothing_on_its_controllers_side() {
    let mut g = game();
    let tyrant = perm(&mut g, P, "Twinflame Tyrant");
    let mine = body(&mut g, P, 20);
    let theirs = body(&mut g, Q, 20);
    life::aimed_damage(&mut g, P, Some(tyrant), mine, 2, None).unwrap();
    life::damage_creatures(&mut g, P, Some(tyrant), &[(theirs, 2)]).unwrap();
    assert_eq!((life::marked(&g, mine), life::marked(&g, theirs)), (2, 4));
}

#[test]
fn angraths_marauders_double_damage_to_their_controllers_own_creature() {
    let mut g = game();
    perm(&mut g, P, "Angrath's Marauders");
    let mine = body(&mut g, P, 20);
    removal::apply_removal(&mut g, Some(P), mine, "dmg2", None).unwrap();
    assert_eq!(life::marked(&g, mine), 4);
}

#[test]
fn no_damage_from_a_deathtouch_source_destroys_nothing() {
    let mut g = game();
    let src = body(&mut g, P, 3);
    g.perm_mut(src).dt = true;
    let m = body(&mut g, Q, 5);
    life::removal_damage(&mut g, P, Some(src), m, 0, None).unwrap();
    settle(&mut g);
    assert!(g.perm(m).on_bf, "{:?}", g.log);
}

#[test]
fn removal_damage_to_a_planeswalker_is_multiplied() {
    let mut g = game();
    perm(&mut g, P, "Angrath's Marauders");
    let w = perm(&mut g, Q, "Teferi, Time Raveler");
    g.perm_mut(w).loyalty = Some(10);
    removal::apply_removal(&mut g, Some(P), w, "dmg2", None).unwrap();
    assert_eq!(g.perm(w).loyalty, Some(6), "{:?}", g.log);
}

#[test]
fn a_fight_the_warded_creature_stops_deals_no_damage_either_way() {
    let mut g = game();
    let mine = body(&mut g, P, 20);
    let turtle = perm(&mut g, Q, "Colossal Skyturtle");
    let ctx = Ctx { host: Some(mine), target: Some(turtle), ..Default::default() };
    let c = hand(&mut g, P, &["Chelonian Tackle"])[0];
    g.player_mut(P).pool.add('G', 3);
    cast::cast_card(&mut g, P, c, "hand", ctx).unwrap();
    settle(&mut g);
    assert_eq!((life::marked(&g, mine), life::marked(&g, turtle)), (0, 0), "ward unpaid: {:?}", g.log);
}

#[test]
fn inferno_titans_damage_has_the_titan_for_its_source() {
    let mut g = game();
    let titan = perm(&mut g, P, "Inferno Titan");
    g.perm_mut(titan).eot_kw.push(intern("lifelink"));
    body(&mut g, Q, 2);
    combat::attack_triggers(&mut g, P, &[titan], Q).unwrap();
    settle(&mut g);
    assert_eq!(g.player(P).life, 43, "three damage from a lifelink source: {:?}", g.log);
}

// ------------------------------------------------------------------ item 5c: every multiplier and preventer, both ways
#[test]
fn each_damage_multiplier_applies_by_its_own_text() {
    // (card under P, what 4 damage from P's source becomes on P's side and on an opponent's)
    for (name, own, theirs) in [
        ("Fiery Emancipation", 12, 12),
        ("Angrath's Marauders", 8, 8),
        ("Twinflame Tyrant", 4, 8),
        ("Thor, Asgard's Avenger", 4, 5),
        ("Gisela, Blade of Goldnight", 2, 8),
    ] {
        let mut g = game();
        assert_eq!(damage::amount(&g, Some(P), None, Q, 4), 4, "control");
        perm(&mut g, P, name);
        assert_eq!(damage::amount(&g, Some(P), None, P, 4), own, "{name}: own side");
        assert_eq!(damage::amount(&g, Some(P), None, Q, 4), theirs, "{name}: an opponent");
        assert_eq!(damage::amount(&g, Some(P), None, Q, 0), 0, "{name}: 0 stays 0");
    }
}

#[test]
fn solitary_confinement_prevents_its_controllers_own_damage_too() {
    let mut g = game();
    perm(&mut g, P, "Solitary Confinement");
    assert!(life::prevents_damage(&g, P, Some(Q)));
    assert!(life::prevents_damage(&g, P, Some(P)), "\"all damage that would be dealt to you\"");
    assert!(!life::prevents_damage(&g, Q, Some(P)), "nobody else's");
}

#[test]
fn each_damage_preventer_covers_what_its_text_says() {
    let mut g = game();
    let mine = body(&mut g, P, 2);
    let theirs = body(&mut g, Q, 2);
    let tajic = perm(&mut g, P, "Tajic, Legion's Edge");
    assert!(life::damage_is_prevented(&g, None, mine), "Tajic: other creatures you control");
    assert!(!life::damage_is_prevented(&g, None, tajic), "not Tajic");
    assert!(!life::damage_is_prevented(&g, None, theirs), "not an opponent's");
    let cho = perm(&mut g, Q, "Cho-Manno, Revolutionary");
    assert!(life::damage_is_prevented(&g, None, cho));
    assert!(!life::damage_is_prevented(&g, None, theirs), "only Cho-Manno");
    lands(&mut g, R, "Glacial Chasm", 1, false);
    assert!(life::prevents_damage(&g, R, Some(R)) && life::prevents_damage(&g, R, Some(P)));
    assert!(!life::prevents_damage(&g, Q, Some(P)), "only the Chasm's controller");
}

// ------------------------------------------------------------------ defect 6: kill picks
#[test]
fn walking_ballista_pings_past_a_locked_life_total() {
    let mut g = game();
    let c = card(&g, "Walking Ballista");
    zones::enter(&mut g, P, c, zones::Enter { plus: 1, ..Default::default() }).unwrap();
    g.player_mut(Q).life = 1;
    g.player_mut(Q).life_locked = true;
    g.player_mut(R).life = 1;
    take(&mut g, true, "Walking Ballista ping");
    assert_eq!((g.player(Q).life, g.player(R).life), (1, 0), "{:?}", g.log);
}

// ------------------------------------------------------------------ defect 13: ward is for being targeted
#[test]
fn damage_that_gisela_prevents_still_triggers_ward() {
    let mut g = game();
    lands(&mut g, P, "Island", 2, false);
    let m = perm(&mut g, Q, "Colossal Skyturtle");
    perm(&mut g, Q, "Gisela, Blade of Goldnight");
    assert_eq!(life::aimed_damage(&mut g, P, None, m, 1, None).unwrap(), 0);
    assert_eq!(sim_core::engine::mana::total_mana(&g, P, false), 0);
}

// ------------------------------------------------------------------ defects 10-12, 15
#[test]
fn a_check_land_does_not_see_the_island_entering_with_it() {
    let mut g = game();
    let cs = [card(&g, "Island"), card(&g, "Glacial Fortress")];
    turn::lands_put_in(&mut g, P, &cs, Default::default()).unwrap();
    let fortress = on_field(&g, P, "Glacial Fortress").unwrap();
    assert!(g.perm(fortress).tapped, "CR 614.12: neither was there as the other entered");
}

#[test]
fn an_opponents_card_put_in_as_a_land_returns_to_their_hand() {
    let mut g = game();
    let c = card(&g, "Island");
    let l = turn::land_put_in(&mut g, P, c, turn::PutIn { owner: Some(R), ..Default::default() }).unwrap();
    assert!(turn::remove_land(&mut g, P, l, Some(zones::Zone::Hand)));
    assert!(g.player(R).hand.contains(&c) && !g.player(P).hand.contains(&c));
}

#[test]
fn flux_channeler_proliferates_a_land() {
    let mut g = game();
    let l = lands(&mut g, P, "Island", 1, false)[0];
    g.perm_mut(l).plus = 2;
    perm(&mut g, P, "Flux Channeler");
    resolve(&mut g, P, "Mind Stone", Ctx::default());
    assert_eq!(g.perm(l).plus, 3);
}

// ------------------------------------------------------------------ lands put in run their enters abilities
#[test]
fn a_bojuka_bog_put_in_by_an_effect_exiles_a_graveyard() {
    let mut g = game();
    let dead = card(&g, "Craterhoof Behemoth"); // a graveyard worth exiling: the AI leaves a worthless one
    g.player_mut(Q).gy = vec![dead, dead, dead];
    let c = card(&g, "Bojuka Bog");
    turn::lands_put_in(&mut g, P, &[c], Default::default()).unwrap();
    settle(&mut g);
    assert!(g.player(Q).gy.is_empty(), "{:?}", g.log);
}

// ------------------------------------------------------------------ item 10: one search, one shuffle
#[test]
fn entish_restoration_shuffles_once() {
    let mut g = game();
    lands(&mut g, P, "Forest", 1, false);
    let forest = card(&g, "Forest");
    let other = card(&g, "Sol Ring");
    let third = card(&g, "Mind Stone");
    let mut lib = vec![other; 20];
    lib.extend([third; 20]);
    lib.extend([forest; 2]);
    g.player_mut(P).library = lib;
    let mut want = g.clone();
    zones::land_ramp(&mut want, P, 2, true).unwrap();
    resolve(&mut g, P, "Entish Restoration", Ctx::default());
    assert_eq!(g.player(P).library, want.player(P).library);
}

#[test]
fn erode_shuffles_once() {
    let mut g = game();
    let victim = body(&mut g, Q, 2);
    let mountain = card(&g, "Mountain");
    let other = card(&g, "Sol Ring");
    let third = card(&g, "Mind Stone");
    let mut lib = vec![other; 20];
    lib.extend([third; 20]);
    lib.push(mountain);
    g.player_mut(Q).library = lib;
    let mut want = g.clone();
    zones::land_ramp(&mut want, Q, 1, true).unwrap();
    resolve(&mut g, P, "Erode", Ctx { target: Some(victim), ..Default::default() });
    assert_eq!(g.player(Q).library, want.player(Q).library);
}

// ------------------------------------------------------------------ defect 3 and its class: card text once skipped
#[test]
fn the_restoration_of_eiganjo_returns_a_permanent_then_fights_as_a_creature() {
    let mut g = game();
    person(&mut g, P, &["Sol Ring", "Dark Ritual"]);
    let ring = card(&g, "Sol Ring");
    g.player_mut(P).gy = vec![ring];
    let plains = card(&g, "Plains");
    let swamp = card(&g, "Swamp");
    g.player_mut(P).library = vec![swamp, swamp, swamp, plains];
    resolve(&mut g, P, "The Restoration of Eiganjo // Architect of Restoration", Ctx::default());
    hand(&mut g, P, &["Dark Ritual"]);
    let saga = on_field(&g, P, "The Restoration of Eiganjo // Architect of Restoration").unwrap();
    let next_chapter = |g: &mut Game| {
        turn::step_start(g, P).unwrap();
        g.step = Step::Main1;
        fire_trigger(g, Event::Main1, Call::Player { p: P }).unwrap();
        settle(g);
    };
    next_chapter(&mut g);
    let r = on_field(&g, P, "Sol Ring").unwrap_or_else(|| panic!("chapter II returns it: {:?}", g.log));
    assert!(g.perm(r).tapped);
    next_chapter(&mut g);
    assert!(!g.perm(saga).on_bf, "chapter III exiles the Saga");
    let architect = on_field(&g, P, "The Restoration of Eiganjo // Architect of Restoration").unwrap();
    assert!(g.is_creature(architect), "{:?}", g.log);
    assert_eq!((values::epow(&g, architect), values::etgh(&g, architect)), (3, 4));
    let before = g.player(P).perms.len();
    combat::attack_triggers(&mut g, P, &[architect], Q).unwrap();
    settle(&mut g);
    assert_eq!(g.player(P).perms.len(), before + 1, "a Spirit: {:?}", g.log);
}

#[test]
fn ulamog_the_defiler_exiles_half_a_library_rounded_up() {
    let mut g = game();
    let c = card(&g, "Sol Ring");
    g.player_mut(Q).library = vec![c; 9];
    g.player_mut(R).library = vec![c; 3];
    resolve(&mut g, P, "Ulamog, the Defiler", Ctx::default());
    assert_eq!((g.player(Q).library.len(), g.player(R).library.len()), (4, 3), "{:?}", g.log);
}

#[test]
fn stiltzkin_gives_a_permanent_away_and_draws() {
    let mut g = game();
    person(&mut g, P, &["Mind Stone"]);
    let s = perm(&mut g, P, "Stiltzkin, Moogle Merchant");
    perm(&mut g, P, "Mind Stone");
    let c = card(&g, "Sol Ring");
    g.player_mut(P).library = vec![c];
    g.player_mut(P).pool.add('C', 2);
    take_person(&mut g, s);
    assert!(on_field(&g, Q, "Mind Stone").is_some() || on_field(&g, R, "Mind Stone").is_some(), "{:?}", g.log);
    assert_eq!(g.player(P).hand, vec![c]);
}

#[test]
fn varragoth_boasts_a_card_to_the_top_after_attacking() {
    let mut g = game();
    let v = perm(&mut g, P, "Varragoth, Bloodsky Sire");
    let ring = card(&g, "Sol Ring");
    let swamp = card(&g, "Swamp");
    g.player_mut(P).library = vec![ring, swamp, swamp, swamp];
    lands(&mut g, P, "Swamp", 2, false);
    assert!(brain::main_options(&mut g, P, true).unwrap().iter().all(|o| !o.label.starts_with("boast")));
    combat::attack_triggers(&mut g, P, &[v], Q).unwrap();
    g.step = Step::Main2;
    take(&mut g, true, "boast");
    assert_eq!(g.player(P).library.last(), Some(&ring), "{:?}", g.log);
    assert!(brain::main_options(&mut g, P, true).unwrap().iter().all(|o| !o.label.starts_with("boast")), "once");
}

#[test]
fn overture_mills_half_and_the_card_stays_playable_as_a_land() {
    let mut g = game();
    lands(&mut g, P, "Island", 6, false);
    let c = hand(&mut g, P, &["Jidoor, Aristocratic Capital // Overture"])[0];
    let ring = card(&g, "Sol Ring");
    g.player_mut(Q).library = vec![ring; 11];
    g.player_mut(R).library = vec![ring; 4];
    take(&mut g, false, "Overture");
    assert_eq!(g.player(Q).library.len(), 6, "{:?}", g.log);
    assert!(g.player(P).hand.contains(&c) && values::hand_proper(&g, P).is_empty(), "exiled, may be played");
    turn::play_land_card(&mut g, P, c, "plays").unwrap();
    assert!(on_field(&g, P, "Jidoor, Aristocratic Capital // Overture").is_some());
}

#[test]
fn green_suns_zenith_goes_back_into_the_library() {
    let mut g = game();
    let elves = card(&g, "Llanowar Elves");
    g.player_mut(P).library = vec![elves];
    let c = resolve(&mut g, P, "Green Sun's Zenith", Ctx { x: 1, ..Default::default() });
    assert!(g.player(P).library.contains(&c) && !g.player(P).gy.contains(&c), "{:?}", g.log);
}

#[test]
fn urzas_saga_finds_no_artifact_that_costs_a_coloured_mana() {
    let mut g = game();
    let sentinel = card(&g, "Esper Sentinel");
    g.player_mut(P).library = vec![sentinel];
    let saga = lands(&mut g, P, "Urza's Saga", 1, false)[0];
    g.player_mut(P).sagas.push((saga, 2));
    sim_core::impls::common::saga_step(&mut g, P).unwrap();
    settle(&mut g);
    assert!(on_field(&g, P, "Esper Sentinel").is_none(), "{{W}} is not {{1}}: {:?}", g.log);
}

#[test]
fn a_person_may_decline_selvalas_draw() {
    let mut g = game();
    g.humans.add(
        P,
        Arc::new(ScriptHuman::from_fn(|r| {
            if r.kind == "priority" {
                Answer::Action(serde_json::json!({"do":"pass"}))
            } else {
                // "no" to the yes/no; the first choice otherwise
                Answer::Pick(r.choices.iter().position(|c| c == "no").unwrap_or(0))
            }
        })),
    );
    perm(&mut g, P, "Selvala, Heart of the Wilds");
    let c = card(&g, "Sol Ring");
    g.player_mut(P).library = vec![c];
    let big = card(&g, "Craterhoof Behemoth");
    zones::enter(&mut g, P, big, Default::default()).unwrap();
    settle(&mut g);
    assert!(g.player(P).hand.is_empty(), "\"its controller may draw a card\": {:?}", g.log);
}
