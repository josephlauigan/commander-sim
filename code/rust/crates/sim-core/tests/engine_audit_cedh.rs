//! Independent Oracle-based audit regressions. Open gaps assert the correct behavior, never the current bug.
//! Oracle inputs: /tmp/handoff/ea/{cedh1,cedh2,cedh3,cedh4,vivi1}.cards.md.

use sim_core::ai::{act, brain};
use sim_core::control::Answer;
use sim_core::engine::{cast, mana, stack, turn, zones};
use sim_core::hooks::{Action, Opt};
use sim_core::human::{human, legal, script::ScriptHuman};
use sim_core::ids::{CardId, PlayerId};
use sim_core::settings::Profile;
use sim_core::state::{Ctx, DataKey, Game, Step, Val};
use sim_core::testkit::*;
use std::sync::Arc;

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);

fn game() -> Game {
    game_for("sisay-legends-toolbox")
}

fn game_for(key: &str) -> Game {
    let mut g = table(&[key, "kraum-tymna-blue-breach-midrange"]);
    let mut settings = (*g.settings).clone();
    settings.profile = Profile::Loose;
    g.settings = Arc::new(settings);
    g
}

fn yard(g: &mut Game, p: PlayerId, name: &str) -> CardId {
    let c = take(g, p, name);
    g.player_mut(p).gy.push(c);
    c
}

fn library(g: &mut Game, p: PlayerId, names: &[&str]) {
    let cards = names.iter().map(|n| card(g, n)).collect();
    g.player_mut(p).library = cards;
}

// cast_card is the engine's already-paid cast entry; payment is tested separately where relevant.
fn resolve(g: &mut Game, p: PlayerId, name: &str) -> CardId {
    let c = hand(g, p, &[name])[0];
    cast::cast_card(g, p, c, "hand", Ctx::default()).unwrap();
    c
}

fn person(g: &mut Game, p: PlayerId) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(|r| {
        if r.kind == "priority" {
            Answer::Action(serde_json::json!({"do":"pass"}))
        } else if r.choices.is_empty() {
            Answer::Yes
        } else {
            Answer::Pick(0)
        }
    }));
    g.humans.add(p, h.clone());
    h
}

fn options(g: &mut Game) -> Vec<Opt> {
    let opts = brain::main_options(g, P, false).unwrap();
    println!("AI options: {:?}", opts.iter().map(|o| (&o.label, o.utility)).collect::<Vec<_>>());
    let candidates: Vec<_> = opts.iter().enumerate().map(|(i, o)| (o.utility, i)).collect();
    let temperature = sim_core::ai::temp(g, P);
    let selected = sim_core::ai::sample(&mut g.rng, &candidates, temperature).unwrap();
    println!("Adaptive sampled choice: {}", opts[selected].label);
    opts
}

#[test]
#[ignore = "engine audit: basalt monolith stays tapped in untap step, open"]
fn basalt_monolith_stays_tapped_in_untap_step() {
    // Oracle: "doesn't untap during your untap step"; engine/turn.rs:1398.
    let mut g = game();
    let m = perm(&mut g, P, "Basalt Monolith");
    g.perm_mut(m).tapped = true;
    turn::step_start(&mut g, P).unwrap();
    assert!(g.perm(m).tapped, "Basalt must remain tapped without paying its untap ability");
}

#[test]
#[ignore = "engine audit: wild growth is not an independent mana source, open"]
fn wild_growth_is_not_an_independent_mana_source() {
    // Oracle: enchanted land must be tapped for mana; engine/mana.rs:405.
    let mut g = game();
    lands(&mut g, P, "Forest", 1, true);
    perm(&mut g, P, "Wild Growth");
    assert!(!mana::can_pay(&g, P, 0, "G", false), "a tapped host cannot produce Wild Growth's bonus alone");
}

#[test]
#[ignore = "engine audit: paradise mantle needs an equipped creature, open"]
fn paradise_mantle_needs_an_equipped_creature() {
    // Oracle grants the equipped creature an ability, not the Equipment; engine/mana.rs:405.
    let mut g = game();
    perm(&mut g, P, "Paradise Mantle");
    assert_eq!(mana::total_mana(&g, P, false), 0, "unequipped Mantle makes no mana");
}

#[test]
#[ignore = "engine audit: mox amber only makes colours of legendary creatures in play, open"]
fn mox_amber_only_makes_colours_of_legendary_creatures_in_play() {
    // Oracle: colours among legendary creatures and planeswalkers controlled; engine/mana.rs:419.
    let mut g = game();
    perm(&mut g, P, "Rograkh, Son of Rohgahh");
    perm(&mut g, P, "Mox Amber");
    assert!(mana::can_pay(&g, P, 0, "R", false));
    assert!(!mana::can_pay(&g, P, 0, "U", false), "Rograkh is red, despite the seat's five-colour identity");
}

#[test]
#[ignore = "engine audit: cryptolith rite grants mana to an ordinary creature, open"]
fn cryptolith_rite_grants_mana_to_an_ordinary_creature() {
    // Oracle: all creatures you control; engine/mana.rs:488 restricts card creatures to noatk.
    let mut g = game();
    let c = perm(&mut g, P, "Rograkh, Son of Rohgahh");
    assert!(!g.perm(c).sick && !g.perm(c).noatk);
    perm(&mut g, P, "Cryptolith Rite");
    assert!(mana::can_pay(&g, P, 0, "U", false), "an ordinary nonsick creature has the granted ability");
}

#[test]
#[ignore = "engine audit: starting town enters untapped on first turn, open"]
fn starting_town_enters_untapped_on_first_turn() {
    // Oracle first/second/third turn, not number of lands; engine/turn.rs:85.
    let g = game();
    assert_eq!(g.player(P).turns, 1);
    assert!(!turn::land_enters_tapped(&g, P, card(&g, "Starting Town")), "turn one Town enters untapped");
}

#[test]
#[ignore = "engine audit: starting town coloured mana costs one life, open"]
fn starting_town_coloured_mana_costs_one_life() {
    // Oracle: {T}, Pay 1 life; engine/mana.rs:1161.
    let mut g = game();
    lands(&mut g, P, "Starting Town", 1, false);
    assert!(mana::pay(&mut g, P, 0, "U", false).unwrap());
    assert_eq!(g.player(P).life, 39, "the coloured ability costs one life");
}

#[test]
#[ignore = "engine audit: tarnished citadel coloured mana deals three damage, open"]
fn tarnished_citadel_coloured_mana_deals_three_damage() {
    // Oracle: coloured ability deals 3 damage; engine/mana.rs:1161.
    let mut g = game();
    lands(&mut g, P, "Tarnished Citadel", 1, false);
    assert!(mana::pay(&mut g, P, 0, "G", false).unwrap());
    assert_eq!(g.player(P).life, 37, "Citadel's coloured ability deals three damage");
}

#[test]
#[ignore = "engine audit: ai fetch blood crypt cannot be untapped without paying two, open"]
fn ai_fetch_blood_crypt_cannot_be_untapped_without_paying_two() {
    // Oracle: tapped unless 2 life is paid; engine/turn.rs:658.
    let mut g = game_for("rograkh-silas-turbo-breach");
    library(&mut g, P, &["Blood Crypt"]);
    let fetch = lands(&mut g, P, "Bloodstained Mire", 1, false)[0];
    turn::crack_fetch(&mut g, P, fetch).unwrap();
    let land = *g.player(P).lands.last().unwrap();
    assert_eq!(g.perm(land).card(), card(&g, "Blood Crypt"));
    assert!(
        g.perm(land).tapped || g.player(P).life == 37,
        "untapped shock must cost fetch 1 + shock 2 life; life={}",
        g.player(P).life
    );
}

#[test]
#[ignore = "engine audit: ai fetch breeding pool pays for needed untapped mana, open"]
fn ai_fetch_breeding_pool_pays_for_needed_untapped_mana() {
    // Same fetch/shock cause, separate tagged-tapped branch; engine/turn.rs:658.
    let mut g = game_for("kinnan-bonder-mana-combo");
    library(&mut g, P, &["Breeding Pool"]);
    hand(&mut g, P, &["Llanowar Elves"]);
    let fetch = lands(&mut g, P, "Misty Rainforest", 1, false)[0];
    turn::crack_fetch(&mut g, P, fetch).unwrap();
    let land = *g.player(P).lands.last().unwrap();
    assert!(!g.perm(land).tapped, "AI should pay two to cast its turn-one mana creature");
    assert_eq!(g.player(P).life, 37);
}

#[test]
#[ignore = "engine audit: eternal witness can return a land outside the fixed list, open"]
fn eternal_witness_can_return_a_land_outside_the_fixed_list() {
    // Oracle: target card (any type); ai/mod.rs:228.
    let mut g = game();
    let c = yard(&mut g, P, "Forest");
    perm(&mut g, P, "Eternal Witness");
    assert!(g.player(P).hand.contains(&c), "the only graveyard card is a legal Witness return");
}

#[test]
#[ignore = "engine audit: green suns zenith shuffles itself into library, open"]
fn green_suns_zenith_shuffles_itself_into_library() {
    // Oracle final sentence; impls/t3.rs:730.
    let mut g = game();
    library(&mut g, P, &["Llanowar Elves"]);
    let c = hand(&mut g, P, &["Green Sun's Zenith"])[0];
    cast::cast_card(&mut g, P, c, "hand", Ctx { x: 1, ..Ctx::default() }).unwrap();
    assert!(g.player(P).perms.iter().any(|&m| g.perm(m).name == "Llanowar Elves"));
    assert!(g.player(P).library.contains(&c), "resolved Zenith must shuffle back, not remain in graveyard");
    assert!(!g.player(P).gy.contains(&c));
}

#[test]
#[ignore = "engine audit: dispel rejects sorcery and enchantment spells, open"]
fn dispel_rejects_sorcery_and_enchantment_spells() {
    // Oracle: target instant spell; engine/stack.rs:2413.
    let g = game();
    let mut illegal = vec![];
    for (counter, spell) in
        [("Dispel", "Demonic Tutor"), ("Dispel", "Rhystic Study"), ("Flusterstorm", "Rhystic Study")]
    {
        let c = card(&g, counter);
        assert!(stack::counter_ok(&g, c, card(&g, "Brainstorm")));
        if stack::counter_ok(&g, c, card(&g, spell)) {
            illegal.push((counter, spell));
        }
    }
    assert!(illegal.is_empty(), "counter_ok accepts illegal targets: {illegal:?}");
}

#[test]
#[ignore = "engine audit: praetors grasp searches an opponents library, open"]
fn praetors_grasp_searches_an_opponents_library() {
    // Oracle opponent's library -> exile; engine/cast.rs:1341 uses draw=1 instead.
    let mut g = game();
    library(&mut g, Q, &["Thassa's Oracle"]);
    let own_before = g.player(P).library.len();
    resolve(&mut g, P, "Praetor's Grasp");
    assert_eq!(g.player(Q).library.len(), 0, "the opponent's only card must be exiled");
    assert_eq!(g.player(P).library.len(), own_before, "Grasp never draws from its controller's library");
}

#[test]
#[ignore = "engine audit: dramatic reversal normally untaps nonlands only, open"]
fn dramatic_reversal_normally_untaps_nonlands_only() {
    // Oracle normal spell, no combo prerequisites; engine/cast.rs:1228.
    let mut g = game();
    let rock = perm(&mut g, P, "Sol Ring");
    let creature = perm(&mut g, P, "Llanowar Elves");
    let land = lands(&mut g, P, "Island", 1, true)[0];
    let theirs = perm(&mut g, Q, "Sol Ring");
    for m in [rock, creature, theirs] {
        g.perm_mut(m).tapped = true;
    }
    resolve(&mut g, P, "Dramatic Reversal");
    assert!(!g.perm(rock).tapped && !g.perm(creature).tapped, "normal Reversal must untap controlled nonlands");
    assert!(g.perm(land).tapped && g.perm(theirs).tapped);
}

#[test]
#[ignore = "engine audit: lavinia counters a zero mana spell after it is cast, open"]
fn lavinia_counters_a_zero_mana_spell_after_it_is_cast() {
    // Oracle no mana spent -> counter (not a prohibition on casting); impls/common.rs:3659.
    let mut g = game();
    perm(&mut g, Q, "Lavinia, Azorius Renegade");
    let c = resolve(&mut g, P, "Lotus Petal");
    assert!(g.player(P).gy.contains(&c), "Lavinia must counter Lotus Petal");
    assert!(!g.player(P).perms.iter().any(|&m| g.perm(m).cd == Some(c)));
}

#[test]
#[ignore = "engine audit: bowmasters ai aims draw ping at a lethal combo creature, open"]
fn bowmasters_ai_aims_draw_ping_at_a_lethal_combo_creature() {
    // Oracle any target; engine/zones.rs:197 unconditionally damages the drawer.
    let mut g = game();
    perm(&mut g, P, "Orcish Bowmasters");
    let dork = perm(&mut g, Q, "Kinnan, Bonder Prodigy");
    g.perm_mut(dork).eot_pt = (0, -1); // one point kills Kinnan; no other opposing creature exists.
    zones::draw(&mut g, Q, 1, false).unwrap();
    assert!(!g.perm(dork).on_bf, "draw ping should remove Kinnan rather than deal irrelevant face damage");
}

#[test]
#[ignore = "engine audit: yawgmoths will exiles a recast lotus petal on sacrifice, open"]
fn yawgmoths_will_exiles_a_recast_lotus_petal_on_sacrifice() {
    // Oracle replacement applies immediately, including recast permanents; engine/turn.rs:954.
    let mut g = game();
    let petal = yard(&mut g, P, "Lotus Petal");
    resolve(&mut g, P, "Yawgmoth's Will");
    assert!(g.player(P).yawg);
    assert!(brain::do_cast(&mut g, P, petal, Some("yawg")).unwrap());
    assert!(mana::pay(&mut g, P, 0, "G", false).unwrap());
    let exiled_on_sacrifice = g.player(P).exile.contains(&petal);
    let recast =
        if g.player(P).gy.contains(&petal) { brain::do_cast(&mut g, P, petal, Some("yawg")).unwrap() } else { false };
    println!("Will/Petal: exiled immediately={exiled_on_sacrifice}, second graveyard cast={recast}");
    assert!(exiled_on_sacrifice && !recast, "sacrificed Petal must be exiled immediately and cannot be recast");
}

#[test]
#[ignore = "engine audit: persons uncracked fetch cannot be tapped for mana, open"]
fn persons_uncracked_fetch_cannot_be_tapped_for_mana() {
    // Oracle fetch has no mana ability; engine/mana.rs:275.
    let mut g = game();
    person(&mut g, P);
    let c = hand(&mut g, P, &["Scalding Tarn"])[0];
    turn::play_land_card(&mut g, P, c, "plays").unwrap();
    assert_eq!(g.player(P).lands.len(), 1, "a person retains the fetch");
    let sources = sim_core::human::mana::sources(&g, P);
    if let Some(source) = sources.first() {
        let tapped = sim_core::human::mana::tap(&mut g, P, source.id as i64, Some('U')).unwrap();
        let brainstorm = hand(&mut g, P, &["Brainstorm"])[0];
        let cast = human::cast(&mut g, P, brainstorm, "hand").unwrap();
        println!(
            "Uncracked fetch: tap error={tapped:?}, Brainstorm cast error={cast:?}, land retained={}, life={}",
            g.player(P).lands.len(),
            g.player(P).life
        );
    }
    assert!(sources.is_empty(), "an uncracked fetch must not be a mana source: {sources:?}");
}

#[test]
#[ignore = "engine audit: ai ranger captain offers silence for an oracle win, open"]
fn ai_ranger_captain_offers_silence_for_an_oracle_win() {
    let mut g = game_for("kraum-tymna-blue-breach-midrange");
    perm(&mut g, P, "Ranger-Captain of Eos");
    g.player_mut(P).hand.clear();
    lands(&mut g, P, "Command Tower", 4, false);
    hand(&mut g, P, &["Thassa's Oracle", "Demonic Consultation"]);
    hand(&mut g, Q, &["Counterspell"]);
    lands(&mut g, Q, "Island", 2, false);
    let opts = options(&mut g);
    assert!(
        opts.iter().any(|o| o.label.contains("Ranger-Captain") && !matches!(o.act, Some(Action::Cast { .. }))),
        "AI must offer Ranger-Captain's silence before its exposed win"
    );
}

#[test]
#[ignore = "engine audit: ai final fortune recognises a non godo lethal extra turn, open"]
fn ai_final_fortune_recognises_a_non_godo_lethal_extra_turn() {
    // A tapped 100-power flyer wins after an untap; only RR remains untapped now, no opposing blocker or answer.
    let mut g = game_for("kraum-tymna-blue-breach-midrange");
    let c = perm(&mut g, P, "Kraum, Ludevic's Opus");
    g.perm_mut(c).plus = 100;
    g.perm_mut(c).tapped = true;
    g.player_mut(Q).life = 1;
    lands(&mut g, P, "Mountain", 2, false);
    g.player_mut(P).cmd_in_zone = false;
    hand(&mut g, P, &["Final Fortune"]);
    assert!(
        options(&mut g).iter().any(|o| o.label == "Final Fortune"),
        "AI should offer a winning extra turn outside Godo lines"
    );
}

#[test]
#[ignore = "engine audit: ai infernal plunge can sacrifice rograkh for a winning spell, open"]
fn ai_infernal_plunge_can_sacrifice_rograkh_for_a_winning_spell() {
    let mut g = game_for("rograkh-silas-turbo-breach");
    let r = perm(&mut g, P, "Rograkh, Son of Rohgahh");
    g.perm_mut(r).is_cmd = true;
    lands(&mut g, P, "Mountain", 1, false);
    hand(&mut g, P, &["Infernal Plunge", "Underworld Breach"]);
    yard(&mut g, P, "Brain Freeze");
    yard(&mut g, P, "Lion's Eye Diamond");
    for _ in 0..7 {
        yard(&mut g, P, "Forest");
    } // enough escape fuel once Breach resolves.
    assert!(
        options(&mut g).iter().any(|o| o.label.contains("Infernal Plunge")),
        "Rograkh is legal sacrifice fodder for Plunge"
    );
}

#[test]
#[ignore = "engine audit: ai phyrexian tower can sacrifice rograkh for mana, open"]
fn ai_phyrexian_tower_can_sacrifice_rograkh_for_mana() {
    let mut g = game_for("rograkh-silas-turbo-breach");
    let r = perm(&mut g, P, "Rograkh, Son of Rohgahh");
    g.perm_mut(r).is_cmd = true;
    lands(&mut g, P, "Phyrexian Tower", 1, false);
    lands(&mut g, P, "Swamp", 1, false);
    hand(&mut g, P, &["Necropotence"]);
    assert!(
        options(&mut g).iter().any(|o| o.label.contains("Phyrexian Tower")),
        "Tower's BB must be available from a free commander when it enables Necropotence"
    );
}

#[test]
#[ignore = "engine audit: ai sevinnes reclamation returns rhystic study, open"]
fn ai_sevinnes_reclamation_returns_rhystic_study() {
    let mut g = game_for("kraum-tymna-blue-breach-midrange");
    lands(&mut g, P, "Plains", 3, false);
    yard(&mut g, P, "Rhystic Study");
    hand(&mut g, P, &["Sevinne's Reclamation"]);
    assert!(
        options(&mut g).iter().any(|o| o.label.contains("Sevinne's Reclamation")),
        "AI must offer a paid Reclamation with a strong legal target"
    );
}

#[test]
#[ignore = "engine audit: person sevinnes reclamation chooses the returned card, open"]
fn person_sevinnes_reclamation_chooses_the_returned_card() {
    let mut g = game();
    yard(&mut g, P, "Llanowar Elves");
    yard(&mut g, P, "Rhystic Study");
    let h = person(&mut g, P);
    resolve(&mut g, P, "Sevinne's Reclamation");
    assert!(
        h.asked().iter().any(|r| r.choices.iter().any(|c| c.contains("Rhystic Study"))),
        "person must be offered each legal graveyard target"
    );
}

// Attack previously all-ok cards. These are edge positions, not an endorsement of untested clauses.
macro_rules! dork_attack {
    ($test:ident, $name:literal, $colours:literal) => {
        #[test]
        fn $test() {
            let mut g = game();
            let m = perm(&mut g, P, $name);
            g.perm_mut(m).sick = true;
            assert_eq!(mana::total_mana(&g, P, false), 0, "a summoning-sick dork cannot tap");
            g.perm_mut(m).sick = false;
            for colour in "WUBRG".chars() {
                assert_eq!(
                    mana::can_pay(&g, P, 0, &colour.to_string(), false),
                    $colours.contains(colour),
                    "{}: {colour}",
                    $name
                );
            }
            assert!(!mana::can_pay(&g, P, 0, "C", false), "coloured mana is not colourless");
            assert!(mana::pay(&mut g, P, 0, &$colours[..1], false).unwrap());
            assert!(g.perm(m).tapped);
            assert_eq!(mana::total_mana(&g, P, false), 0, "cannot tap twice");
        }
    };
}
dork_attack!(clean_birds_of_paradise_sickness_and_colours, "Birds of Paradise", "WUBRG");
dork_attack!(clean_elvish_mystic_sickness_and_colours, "Elvish Mystic", "G");
dork_attack!(clean_fyndhorn_elves_sickness_and_colours, "Fyndhorn Elves", "G");
dork_attack!(clean_llanowar_elves_sickness_and_colours, "Llanowar Elves", "G");

fn exalted_attack(name: &str) {
    let mut g = game();
    let h = perm(&mut g, P, name);
    let attacker = token(&mut g, P, 2);
    let before = sim_core::engine::values::epow(&g, attacker);
    // Exalted works while its source is tapped and is not conditional on the source attacking.
    g.perm_mut(h).tapped = true;
    sim_core::engine::combat::attack_triggers(&mut g, P, &[attacker], Q).unwrap();
    assert_eq!(sim_core::engine::values::epow(&g, attacker), before + 1, "{name}'s exalted must pump a lone attacker");
}

#[test]
fn clean_ignoble_hierarch_exalted_while_tapped() {
    exalted_attack("Ignoble Hierarch");
}

#[test]
fn clean_noble_hierarch_exalted_while_tapped() {
    exalted_attack("Noble Hierarch");
}

#[test]
fn clean_kraum_only_opponents_second_spell_each_turn() {
    let mut g = game();
    perm(&mut g, P, "Kraum, Ludevic's Opus");
    let n = g.player(P).hand.len();
    for expected in [n, n + 1, n + 1] {
        resolve(&mut g, Q, "Lotus Petal");
        assert_eq!(g.player(P).hand.len(), expected);
    }
    // Its controller's second cast must not trigger Kraum.
    for _ in 0..2 {
        resolve(&mut g, P, "Lotus Petal");
    }
    assert_eq!(g.player(P).hand.len(), n + 1);
}

#[test]
fn clean_lotho_counts_both_players_second_but_not_third_spell() {
    let mut g = game();
    perm(&mut g, P, "Lotho, Corrupt Shirriff");
    assert_eq!(g.player(P).treasures, 0, "no Treasure simply for entering");
    for caster in [P, Q] {
        let before = g.player(P).treasures;
        for extra in [0, 1, 1] {
            resolve(&mut g, caster, "Lotus Petal");
            assert_eq!(g.player(P).treasures, before + extra);
        }
    }
    assert_eq!(g.player(P).life, 38);
}

#[test]
fn clean_spellseeker_rejects_three_mana_and_nonspell_cards() {
    let mut g = game();
    library(&mut g, P, &["Demonic Tutor", "Ad Nauseam", "Sol Ring"]);
    let chosen = card(&g, "Demonic Tutor");
    perm(&mut g, P, "Spellseeker");
    assert_eq!(g.player(P).hand, [chosen], "only the instant/sorcery with MV <= 2 is legal");
}

#[test]
fn clean_trophy_mage_requires_exactly_three_mana_artifact() {
    let mut g = game();
    library(&mut g, P, &["Sol Ring", "Basalt Monolith", "Rhystic Study"]);
    let chosen = card(&g, "Basalt Monolith");
    perm(&mut g, P, "Trophy Mage");
    assert_eq!(g.player(P).hand, [chosen], "exactly MV 3 and artifact");
}

#[test]
fn clean_thassas_oracle_wins_at_devotion_equals_library_size() {
    let mut g = game();
    library(&mut g, P, &["Forest", "Island"]);
    perm(&mut g, P, "Thassa's Oracle");
    assert_eq!(g.winner, Some(P), "Oracle's own UU gives devotion two; equality wins");
}

#[test]
fn clean_diabolic_intent_can_sacrifice_a_commander() {
    // Challenge whether the commander-fodder exclusion also affects this all-ok card; ai/brain.rs:559.
    let mut g = game();
    let r = perm(&mut g, P, "Rograkh, Son of Rohgahh");
    g.perm_mut(r).is_cmd = true;
    lands(&mut g, P, "Swamp", 2, false);
    let c = hand(&mut g, P, &["Diabolic Intent"])[0];
    assert!(
        brain::do_cast(&mut g, P, c, None).unwrap(),
        "commander status does not forbid sacrificing Rograkh to Intent"
    );
    assert!(!g.perm(r).on_bf);
}

#[test]
#[ignore = "engine audit: clean gamble only card tutored is discarded, open"]
fn clean_gamble_only_card_tutored_is_discarded() {
    let mut g = game();
    library(&mut g, P, &["Forest"]);
    let forest = card(&g, "Forest");
    resolve(&mut g, P, "Gamble");
    assert!(g.player(P).hand.is_empty());
    assert!(g.player(P).gy.contains(&forest), "with no other hand card the tutored card is the random discard");
}

fn empty_seal(name: &str) {
    let mut g = game();
    library(&mut g, P, &[]);
    resolve(&mut g, P, name);
    assert_eq!(g.player(P).life, 38, "life is lost even when the search finds no card");
    assert!(g.player(P).hand.is_empty());
}

#[test]
fn clean_imperial_seal_empty_library_still_loses_life() {
    empty_seal("Imperial Seal");
}

#[test]
fn clean_vampiric_tutor_empty_library_still_loses_life() {
    empty_seal("Vampiric Tutor");
}

#[test]
#[ignore = "engine audit: clean intuition can find three copies of a basic land, open"]
fn clean_intuition_can_find_three_copies_of_a_basic_land() {
    // Oracle has no different-names condition; engine/tutors.rs:310 deduplicates CardId.
    let mut g = game();
    library(&mut g, P, &["Forest", "Forest", "Forest"]);
    let forest = card(&g, "Forest");
    resolve(&mut g, P, "Intuition");
    assert_eq!(g.player(P).hand, [forest]);
    assert_eq!(
        g.player(P).gy.iter().filter(|&&c| c == forest).count(),
        2,
        "the other two basic lands go to the graveyard"
    );
    assert!(g.player(P).library.is_empty());
}

#[test]
fn clean_mystical_tutor_cannot_take_a_creature() {
    let mut g = game();
    library(&mut g, P, &["Thassa's Oracle"]);
    resolve(&mut g, P, "Mystical Tutor");
    assert_eq!(g.player(P).library, [card(&g, "Thassa's Oracle")]);
    assert!(g.player(P).hand.is_empty());
}

#[test]
fn clean_worldly_tutor_cannot_take_a_noncreature() {
    let mut g = game();
    library(&mut g, P, &["Demonic Tutor"]);
    resolve(&mut g, P, "Worldly Tutor");
    assert_eq!(g.player(P).library, [card(&g, "Demonic Tutor")]);
    assert!(g.player(P).hand.is_empty());
}

#[test]
fn clean_sylvan_scrying_can_find_a_basic_land() {
    let mut g = game();
    library(&mut g, P, &["Forest", "Sol Ring"]);
    resolve(&mut g, P, "Sylvan Scrying");
    assert_eq!(g.player(P).hand, [card(&g, "Forest")], "land includes basics as well as nonbasics");
}

#[test]
fn clean_swords_to_plowshares_counts_modified_power() {
    let mut g = game();
    let m = token(&mut g, Q, 2);
    g.perm_mut(m).plus = 3;
    let c = hand(&mut g, P, &["Swords to Plowshares"])[0];
    cast::cast_card(&mut g, P, c, "hand", Ctx { target: Some(m), ..Ctx::default() }).unwrap();
    assert!(!g.perm(m).on_bf);
    assert_eq!(g.player(Q).life, 45, "gain uses last known modified power, not printed power");
}

#[test]
fn clean_timetwister_does_not_shuffle_itself_in() {
    let mut g = game();
    let yard_card = yard(&mut g, Q, "Forest");
    let c = resolve(&mut g, P, "Timetwister");
    assert_eq!(g.player(P).hand.len(), 7);
    assert_eq!(g.player(Q).hand.len(), 7);
    assert_eq!(g.player(P).gy, [c]);
    assert!(g.player(Q).gy.is_empty());
    assert!(g.player(Q).library.contains(&yard_card) || g.player(Q).hand.contains(&yard_card));
    assert!(!g.player(P).library.contains(&c) && !g.player(P).hand.contains(&c));
}

#[test]
#[ignore = "engine audit: clean windfall discards an opponents copy of windfall, open"]
fn clean_windfall_discards_an_opponents_copy_of_windfall() {
    // Distinct physical spells may share a CardId across players; impls/t5.rs:342 excludes both.
    let mut g = game();
    let copy = hand(&mut g, Q, &["Windfall", "Forest"])[0];
    resolve(&mut g, P, "Windfall");
    assert!(g.player(Q).gy.contains(&copy), "opponent's copy is a hand card and must be discarded");
    assert_eq!(g.player(Q).hand.len(), 2, "all players draw the largest number actually discarded");
    assert_eq!(g.player(P).hand.len(), 2);
}

#[test]
fn clean_rite_of_flame_counts_both_graveyards() {
    let mut g = game();
    yard(&mut g, P, "Rite of Flame");
    yard(&mut g, Q, "Rite of Flame");
    resolve(&mut g, P, "Rite of Flame");
    assert_eq!(g.player(P).mana.get(sim_core::engine::pool::Kind::R), 4, "RR plus one R for each graveyard copy");
}

#[test]
fn clean_cabal_ritual_threshold_checked_before_spell_enters_graveyard() {
    for (count, expected) in [(6, 3), (7, 5)] {
        let mut g = game();
        for _ in 0..count {
            yard(&mut g, P, "Forest");
        }
        resolve(&mut g, P, "Cabal Ritual");
        assert_eq!(
            g.player(P).mana.get(sim_core::engine::pool::Kind::B),
            expected,
            "threshold with {count} cards before resolving"
        );
    }
}

#[test]
fn clean_dark_ritual_adds_black_not_any_colour_or_colourless() {
    let mut g = game();
    resolve(&mut g, P, "Dark Ritual");
    assert!(mana::can_pay(&g, P, 0, "BBB", false));
    assert!(!mana::can_pay(&g, P, 0, "R", false));
    assert!(!mana::can_pay(&g, P, 0, "C", false));
    assert_eq!(mana::total_mana(&g, P, false), 3);
}

#[test]
#[ignore = "engine audit: dryad arbor is a creature on the battlefield, open"]
fn dryad_arbor_is_a_creature_on_the_battlefield() {
    // Land-creature representation cause; state.rs:add_land, impls/common.rs:3518.
    let mut g = game();
    let a = lands(&mut g, P, "Dryad Arbor", 1, false)[0];
    assert!(g.is_creature(a), "Arbor must count for combat, removal, sacrifice and creature counts");
    assert!(
        g.player(P).perms.contains(&a),
        "a land creature must appear in the creature/permanent traversal used by combat and sacrifice"
    );
}

#[test]
#[ignore = "engine audit: dryad arbor has its green colour indicator, open"]
fn dryad_arbor_has_its_green_colour_indicator() {
    let g = game();
    let c = card(&g, "Dryad Arbor");
    assert!(g.db.get(c).colors.has('G'), "Arbor has a green colour indicator and is a legal green creature search hit");
}

#[test]
#[ignore = "engine audit: badgermole cub earthbends a land on entry, open"]
fn badgermole_cub_earthbends_a_land_on_entry() {
    let mut g = game();
    let land = lands(&mut g, P, "Forest", 1, false)[0];
    perm(&mut g, P, "Badgermole Cub");
    assert!(g.is_creature(land), "earthbend must animate the only legal land");
    assert_eq!(g.perm(land).plus, 1);
}

#[test]
#[ignore = "engine audit: copies can copy tokens, open"]
fn copies_can_copy_tokens() {
    // One shared copyable() filter, impls/t6_copies.rs:65, used by these five cards.
    let mut failures = vec![];
    for (copier, original) in [
        ("Clever Impersonator", "Sol Ring"),
        ("Copy Artifact", "Sol Ring"),
        ("Mirrormade", "Sol Ring"),
        ("Flesh Duplicate", "Llanowar Elves"),
        ("Phantasmal Image", "Llanowar Elves"),
    ] {
        let mut g = game();
        let cd = card(&g, original);
        let target = zones::enter_token_copy(&mut g, Q, cd).unwrap().unwrap();
        assert!(g.perm(target).token);
        let copy = perm(&mut g, P, copier);
        if g.perm(copy).name != original {
            failures.push(copier);
        }
    }
    assert!(failures.is_empty(), "these copies failed to copy a legal token: {failures:?}");
}

#[test]
#[ignore = "engine audit: consecrated sphinx triggers for each card in a multicard draw, open"]
fn consecrated_sphinx_triggers_for_each_card_in_a_multicard_draw() {
    let mut g = game();
    perm(&mut g, P, "Consecrated Sphinx");
    let before = g.player(P).hand.len();
    // draw-three during a spell's resolution: its three triggers wait until that spell is done.
    resolve(&mut g, Q, "Brainstorm");
    assert_eq!(g.player(P).hand.len(), before + 6, "three opponent draws mean three independent draw-two triggers");
}

#[test]
fn enduring_vitality_returns_as_only_an_enchantment() {
    let mut g = game();
    let v = perm(&mut g, P, "Enduring Vitality");
    zones::die(&mut g, v, "destroy").unwrap();
    let returned = *g.player(P).perms.last().unwrap();
    assert_eq!(g.perm(returned).name, "Enduring Vitality");
    assert!(!g.is_creature(returned), "returned Vitality is explicitly not a creature");
}

#[test]
#[ignore = "engine audit: gene pollinator needs a second untapped permanent, open"]
fn gene_pollinator_needs_a_second_untapped_permanent() {
    let mut g = game();
    perm(&mut g, P, "Gene Pollinator");
    assert_eq!(
        mana::total_mana(&g, P, false),
        0,
        "Pollinator's two tap costs require two distinct untapped permanents"
    );
}

#[test]
#[ignore = "engine audit: shang chi makes two coloured mana for creature abilities, open"]
fn shang_chi_makes_two_coloured_mana_for_creature_abilities() {
    let mut g = game();
    perm(&mut g, P, "Shang-Chi, Master of Kung Fu");
    // Ability payment, not spell payment; no other source exists.
    assert!(mana::can_pay(&g, P, 0, "GG", false), "Shang-Chi produces two mana of one chosen colour for abilities");
    let ring = card(&g, "Sol Ring");
    assert!(!mana::can_pay_spell(&g, P, ring, 1, "", false), "Shang-Chi mana cannot cast a spell");
}

#[test]
#[ignore = "engine audit: sowing mycospawn fetched land runs its entry ability, open"]
fn sowing_mycospawn_fetched_land_runs_its_entry_ability() {
    let mut g = game();
    library(&mut g, P, &["Talon Gates of Madara"]);
    let t = token(&mut g, Q, 5);
    resolve(&mut g, P, "Sowing Mycospawn");
    assert_eq!(g.player(P).lands.len(), 1);
    assert!(g.perm(t).phased, "Talon Gates must offer/resolve its entry trigger when fetched");
}

#[test]
#[ignore = "engine audit: springheart nantuko offers bestow, open"]
fn springheart_nantuko_offers_bestow() {
    let mut g = game();
    person(&mut g, P);
    token(&mut g, P, 2);
    g.player_mut(P).pool.add('G', 2);
    let c = hand(&mut g, P, &["Springheart Nantuko"])[0];
    let alts = sim_core::human::alt::hand_alts(&mut g, P, c).unwrap();
    assert!(
        alts.iter().any(|(label, _)| label.to_lowercase().contains("bestow")),
        "Nantuko has a legal bestow cast onto the controlled creature"
    );
}

#[test]
#[ignore = "engine audit: wan shi tong normal cast receives x counters and draws, open"]
fn wan_shi_tong_normal_cast_receives_x_counters_and_draws() {
    let mut g = game();
    let c = hand(&mut g, P, &["Wan Shi Tong, Librarian"])[0];
    cast::cast_card(&mut g, P, c, "hand", Ctx { x: 4, ..Ctx::default() }).unwrap();
    let m = *g.player(P).perms.last().unwrap();
    assert_eq!(g.perm(m).plus, 4, "normal paid X must reach the entry trigger");
    assert_eq!(g.player(P).hand.len(), 2);
}

#[test]
#[ignore = "engine audit: cauldron can exile a noncreature card from own graveyard, open"]
fn cauldron_can_exile_a_noncreature_card_from_own_graveyard() {
    let mut g = game();
    let c = perm(&mut g, P, "Agatha's Soul Cauldron");
    yard(&mut g, P, "Forest");
    person(&mut g, P);
    assert!(
        !human::abilities_of(&mut g, P, c).unwrap().is_empty(),
        "Cauldron targets any card in any graveyard and needs no creature on board"
    );
}

#[test]
#[ignore = "engine audit: relic of legends can tap a ready legend before combat, open"]
fn relic_of_legends_can_tap_a_ready_legend_before_combat() {
    let mut g = game();
    perm(&mut g, P, "Relic of Legends");
    perm(&mut g, P, "Rograkh, Son of Rohgahh");
    assert_eq!(g.step, Step::Main1);
    assert!(mana::can_pay(&g, P, 0, "GG", false), "Relic plus the untapped legend can make two mana precombat");
}

#[test]
#[ignore = "engine audit: springleaf drum and one dork cannot produce two mana, open"]
fn springleaf_drum_and_one_dork_cannot_produce_two_mana() {
    let mut g = game();
    perm(&mut g, P, "Springleaf Drum");
    perm(&mut g, P, "Llanowar Elves");
    assert!(
        !mana::can_pay(&g, P, 0, "GG", false),
        "one creature cannot tap for its own mana and also pay Drum's tap cost"
    );
}

#[test]
#[ignore = "engine audit: sylvan library does not trigger from an upkeep draw, open"]
fn sylvan_library_does_not_trigger_from_an_upkeep_draw() {
    let mut g = game();
    perm(&mut g, P, "Sylvan Library");
    g.step = Step::Start;
    let n = g.player(P).library.len();
    zones::draw(&mut g, P, 1, false).unwrap();
    assert_eq!(g.player(P).library.len(), n - 1, "Library's ability triggers at the beginning of the draw step only");
}

#[test]
#[ignore = "engine audit: teferi time raveler stops instants during opponents own upkeep, open"]
fn teferi_time_raveler_stops_instants_during_opponents_own_upkeep() {
    let mut g = game();
    perm(&mut g, Q, "Teferi, Time Raveler");
    g.step = Step::Start;
    let c = hand(&mut g, P, &["Brainstorm"])[0];
    g.player_mut(P).pool.add('U', 1);
    person(&mut g, P);
    assert!(
        legal::check_cast(&mut g, P, c, "hand").is_some(),
        "own turn is insufficient: Teferi requires sorcery timing"
    );
}

#[test]
#[ignore = "engine audit: crop rotation sacrifices a land even if countered, open"]
fn crop_rotation_sacrifices_a_land_even_if_countered() {
    let mut g = game();
    let land = lands(&mut g, P, "Forest", 1, false)[0];
    hand(&mut g, Q, &["Counterspell"]);
    g.player_mut(Q).pool.add('U', 2);
    let c = hand(&mut g, P, &["Crop Rotation"])[0];
    let mut first = true;
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" && first {
            first = false;
            Answer::Action(serde_json::json!({"do":"cast", "card":0}))
        } else if r.kind == "priority" {
            Answer::Action(serde_json::json!({"do":"pass"}))
        } else if r.choices.is_empty() {
            Answer::Yes
        } else {
            Answer::Pick(0)
        }
    }));
    g.humans.add(Q, h);
    assert!(brain::do_cast(&mut g, P, c, None).unwrap());
    assert!(g.player(Q).gy.contains(&card(&g, "Counterspell")), "setup: opponent actually cast the counterspell");
    assert!(g.player(P).gy.contains(&c), "setup: Rotation was countered");
    assert!(!g.perm(land).on_bf, "the land sacrifice is part of casting, not conditional on resolution");
}

#[test]
#[ignore = "engine audit: crop rotation can find an ordinary basic land, open"]
fn crop_rotation_can_find_an_ordinary_basic_land() {
    let mut g = game();
    lands(&mut g, P, "Island", 1, false);
    library(&mut g, P, &["Forest"]);
    resolve(&mut g, P, "Crop Rotation");
    assert!(g.player(P).lands.iter().any(|&l| g.perm(l).name == "Forest"), "Rotation is an unrestricted land search");
}

#[test]
#[ignore = "engine audit: merchant scroll cannot find a red sorcery, open"]
fn merchant_scroll_cannot_find_a_red_sorcery() {
    let mut g = game();
    library(&mut g, P, &["Gamble"]);
    let gamble = card(&g, "Gamble");
    resolve(&mut g, P, "Merchant Scroll");
    assert!(!g.player(P).hand.contains(&gamble), "Merchant Scroll finds only blue instants");
}

#[test]
#[ignore = "engine audit: sandstone needle is sacrificed after second use, open"]
fn sandstone_needle_is_sacrificed_after_second_use() {
    let mut g = game();
    let l = lands(&mut g, P, "Sandstone Needle", 1, false)[0];
    for _ in 0..2 {
        g.perm_mut(l).tapped = false;
        assert!(mana::pay(&mut g, P, 0, "RR", false).unwrap());
    }
    assert!(!g.player(P).lands.contains(&l), "after two depletion counters are removed, Needle must be sacrificed");
}

#[test]
#[ignore = "engine audit: person pyroblast can use destroy mode without a counter window, open"]
fn person_pyroblast_can_use_destroy_mode_without_a_counter_window() {
    // Shared ctr-person gate also hits REB and Ertai; human/legal.rs:207.
    let mut g = game();
    person(&mut g, P);
    perm(&mut g, Q, "Rhystic Study");
    g.player_mut(P).pool.add('R', 1);
    let c = hand(&mut g, P, &["Pyroblast"])[0];
    assert_eq!(
        legal::check_cast(&mut g, P, c, "hand"),
        None,
        "Pyroblast may destroy a blue permanent with the stack empty"
    );
}

#[test]
#[ignore = "engine audit: person activated abilities are not gated by ai value, open"]
fn person_activated_abilities_are_not_gated_by_ai_value() {
    // Shared human/human.rs:902 fallback reuses options() gates. Collect all misses before failing.
    let mut missing = vec![];
    for name in ["Candelabra of Tawnos", "Earthcraft", "Deadpool, Trading Card", "The One Ring"] {
        let mut g = game();
        person(&mut g, P);
        lands(&mut g, P, "Forest", 1, true);
        token(&mut g, P, 1);
        g.player_mut(P).pool.add('G', 3);
        let src = perm(&mut g, P, name);
        if name == "The One Ring" {
            g.player_mut(P).life = 3;
            g.perm_mut(src).data.set(DataKey::Burden, Val::Int(2));
        }
        let offered = human::abilities_of(&mut g, P, src).unwrap();
        if offered.is_empty() {
            missing.push(name);
        }
    }
    assert!(missing.is_empty(), "person has legal activations but AI value gates hide: {missing:?}");
}

#[test]
#[ignore = "engine audit: person derevi is asked for target and tap or untap, open"]
fn person_derevi_is_asked_for_target_and_tap_or_untap() {
    let mut g = game();
    lands(&mut g, P, "Forest", 1, true);
    let h = person(&mut g, P);
    perm(&mut g, P, "Derevi, Empyrial Tactician");
    assert!(
        h.asked().iter().any(|r| r.kind == "target" || r.choices.iter().any(|s| s.contains("Forest"))),
        "Derevi's target and tap/untap choice belongs to its controller"
    );
}

#[test]
#[ignore = "engine audit: person chrome mox chooses imprint, open"]
fn person_chrome_mox_chooses_imprint() {
    let mut g = game();
    hand(&mut g, P, &["Brainstorm", "Demonic Tutor"]);
    let h = person(&mut g, P);
    resolve(&mut g, P, "Chrome Mox");
    assert!(
        h.asked().iter().any(|r| r.choices.iter().any(|s| s.contains("Brainstorm"))),
        "imprint is optional and the person chooses the exiled card"
    );
}

fn on_stack(g: &mut Game, p: PlayerId, name: &str, ctx: Ctx) -> u32 {
    let c = take(g, p, name);
    let it = stack::spell_item(g, p, c, ctx, 5.0);
    let id = it.id;
    g.stack.push(it);
    id
}

#[test]
#[ignore = "engine audit: misdirection can change a counterspells single stack target, open"]
fn misdirection_can_change_a_counterspells_single_stack_target() {
    let mut g = game();
    let target = on_stack(&mut g, P, "Demonic Tutor", Ctx::default());
    on_stack(&mut g, Q, "Brainstorm", Ctx::default());
    let counter = on_stack(&mut g, Q, "Counterspell", Ctx { counter: Some(target), ..Ctx::default() });
    assert!(
        sim_core::impls::t6_counters::misdirect(&mut g, P, counter).unwrap(),
        "a counterspell has a single target and can be redirected to the other spell"
    );
    assert_ne!(g.stack.iter().find(|i| i.id == counter).unwrap().ctx.counter, Some(target));
}

#[test]
#[ignore = "engine audit: commandeer normal resolution changes control of target spell, open"]
fn commandeer_normal_resolution_changes_control_of_target_spell() {
    let mut g = game();
    let id = on_stack(&mut g, Q, "Sol Ring", Ctx::default());
    let c = hand(&mut g, P, &["Commandeer"])[0];
    cast::cast_card(&mut g, P, c, "hand", Ctx { counter: Some(id), ..Ctx::default() }).unwrap();
    // The target may already have resolved during the window. Either representation must retain the new controller.
    let controlled = g.stack.iter().any(|i| i.id == id && i.controller == P)
        || g.player(P).perms.iter().any(|&m| g.perm(m).name == "Sol Ring");
    assert!(controlled, "normal Commandeer must take the targeted noncreature spell");
}

#[test]
#[ignore = "engine audit: sink into stupor can be played as its land face, open"]
fn sink_into_stupor_can_be_played_as_its_land_face() {
    let mut g = game();
    let c = hand(&mut g, P, &["Sink into Stupor // Soporific Springs"])[0];
    person(&mut g, P);
    assert_eq!(legal::check_land(&g, P, c), None, "Soporific Springs is a playable land face");
}

#[test]
#[ignore = "engine audit: curiosity triggers on noncombat damage from enchanted creature, open"]
fn curiosity_triggers_on_noncombat_damage_from_enchanted_creature() {
    let mut g = game();
    let source = perm(&mut g, P, "Orcish Bowmasters");
    let aura = perm(&mut g, P, "Curiosity");
    g.perm_mut(aura).attached = Some(source); // a legal attachment, independent of the AI's host selection.
    assert_eq!(g.perm(aura).attached, Some(source), "setup: Curiosity is attached to the damage source");
    let n = g.player(P).hand.len();
    zones::draw(&mut g, Q, 1, false).unwrap(); // Bowmasters actually deals noncombat damage to the drawer.
    assert_eq!(g.player(P).hand.len(), n + 1, "Curiosity sees damage, including noncombat damage");
}

#[test]
#[ignore = "engine audit: finale person can choose graveyard over a legal library creature, open"]
fn finale_person_can_choose_graveyard_over_a_legal_library_creature() {
    let mut g = game();
    library(&mut g, P, &["Llanowar Elves"]);
    yard(&mut g, P, "Thassa's Oracle");
    let h = person(&mut g, P);
    let c = hand(&mut g, P, &["Finale of Devastation"])[0];
    cast::cast_card(&mut g, P, c, "hand", Ctx { x: 2, ..Ctx::default() }).unwrap();
    assert!(
        h.asked().iter().any(|r| r.choices.iter().any(|x| x.contains("Thassa's Oracle"))),
        "a legal library hit must not hide the graveyard choices"
    );
}

#[test]
#[ignore = "engine audit: person cavern of souls offers its restricted coloured ability, open"]
fn person_cavern_of_souls_offers_its_restricted_coloured_ability() {
    let mut g = game();
    lands(&mut g, P, "Cavern of Souls", 1, false);
    person(&mut g, P);
    let sources = sim_core::human::mana::sources(&g, P);
    assert!(
        sources.iter().any(|s| s.colours.contains('U') && s.restricted.is_some()),
        "Cavern must offer coloured mana carrying its creature-type restriction: {sources:?}"
    );
}

#[test]
#[ignore = "engine audit: gemstone caverns opening exile is the persons choice, open"]
fn gemstone_caverns_opening_exile_is_the_persons_choice() {
    let mut g = game();
    hand(&mut g, Q, &["Gemstone Caverns", "Brainstorm", "Demonic Tutor"]);
    let h = person(&mut g, Q);
    sim_core::impls::card_models::caverns_opening(&mut g, Q);
    assert!(
        h.asked().iter().any(|r| r.choices.iter().any(|s| s.contains("Brainstorm"))),
        "opening Caverns is optional and its exiled hand card is chosen"
    );
}

fn choice_fixture() -> Game {
    let mut g = game();
    lands(&mut g, P, "Forest", 1, true);
    lands(&mut g, P, "Island", 1, true);
    for p in [P, Q] {
        perm(&mut g, p, "Llanowar Elves");
        perm(&mut g, p, "Birds of Paradise");
        perm(&mut g, p, "Sol Ring");
        if p == P {
            perm(&mut g, p, "Mystic Remora");
            perm(&mut g, p, "Rhystic Study");
        }
        for n in ["Forest", "Demonic Tutor", "Llanowar Elves", "Sol Ring"] {
            yard(&mut g, p, n);
        }
    }
    library(
        &mut g,
        P,
        &["Forest", "Llanowar Elves", "Birds of Paradise", "Noble Hierarch", "Sol Ring", "Rhystic Study"],
    );
    for c in "WUBRGC".chars() {
        g.player_mut(P).pool.add(c, 10);
    }
    g
}

#[test]
#[ignore = "engine audit: person entry copy channel and search choices are not automatic, open"]
fn person_entry_copy_channel_and_search_choices_are_not_automatic() {
    // A single shared failure class: AI-only selectors reached by a person's normal cast or entry.
    // Each case is evaluated before the final assertion, so every missing choice is independently observed.
    let mut missing = vec![];
    for name in [
        "Cloud of Faeries",
        "Endurance",
        "Eternal Witness",
        "Clever Impersonator",
        "Flesh Duplicate",
        "Phantasmal Image",
        "Copy Artifact",
        "Copy Enchantment",
        "Mirrormade",
        "Growing Rites of Itlimoc // Itlimoc, Cradle of the Sun",
        "Touch the Spirit Realm",
        "Loki's Scepter",
        "Flash Photography",
        "Hidden Strings",
        "Noxious Revival",
        "Legolas's Quick Reflexes",
        "Transmute Artifact",
        "Whir of Invention",
        "Invasion of Ikoria // Zilortha, Apex of Ikoria",
    ] {
        let mut g = choice_fixture();
        let h = Arc::new(ScriptHuman::from_fn(|r| {
            if r.kind == "priority" {
                return Answer::Action(serde_json::json!({"do":"pass"}));
            }
            if r.prompt.contains("choose X") {
                return Answer::Pick(r.choices.iter().position(|x| x == "X = 3").unwrap_or(0));
            }
            if r.choices.is_empty() { Answer::Yes } else { Answer::Pick(0) }
        }));
        g.humans.add(P, h.clone());
        let c = hand(&mut g, P, &[name])[0];
        let why = human::cast(&mut g, P, c, "hand").unwrap();
        assert_eq!(why, None, "setup: {name} has its printed mana cost funded");
        let requests = h.asked();
        let choices: Vec<_> = requests
            .iter()
            .filter(|r| r.kind != "priority" && !r.prompt.contains("choose X") && !r.prompt.contains("pay {G/P}"))
            .collect();
        println!("Person {name}: {:?}", choices.iter().map(|r| (&r.prompt, &r.choices)).collect::<Vec<_>>());
        if choices.is_empty() {
            missing.push(name);
        }
    }
    assert!(missing.is_empty(), "legal choices were silently made by the AI for: {missing:?}");
}

#[test]
#[ignore = "engine audit: person channel targets are not chosen by the ai, open"]
fn person_channel_targets_are_not_chosen_by_the_ai() {
    let mut missing = vec![];
    for name in ["Boseiju, Who Endures", "Otawara, Soaring City", "Colossal Skyturtle", "Drift of Phantasms"] {
        let mut g = choice_fixture();
        let c = hand(&mut g, P, &[name])[0];
        let h = person(&mut g, P);
        let alts = sim_core::human::alt::hand_alts(&mut g, P, c).unwrap();
        let Some((_, opt)) = alts.first() else {
            missing.push(name);
            continue;
        };
        sim_core::human::alt::run(&mut g, P, c, opt).unwrap();
        if h.asked().iter().all(|r| r.kind == "priority") {
            missing.push(name);
        }
    }
    assert!(missing.is_empty(), "channel/transmute failed to offer its legal target or search choice: {missing:?}");
}

#[test]
#[ignore = "engine audit: medium kinnan bonus applies to vitality granted mana, open"]
fn medium_kinnan_bonus_applies_to_vitality_granted_mana() {
    let mut g = game();
    let k = perm(&mut g, P, "Kinnan, Bonder Prodigy");
    let v = perm(&mut g, P, "Enduring Vitality");
    let r = perm(&mut g, P, "Rograkh, Son of Rohgahh");
    g.perm_mut(k).tapped = true;
    g.perm_mut(v).tapped = true;
    let units = mana::mana_units(&g, P, false);
    let amount: u32 = units.iter().filter(|u| u.src == mana::Source::Perm(r)).map(|u| u.amt).sum();
    assert_eq!(amount, 2, "Kinnan adds mana whenever Rograkh taps via Vitality's granted ability");
}

#[test]
#[ignore = "engine audit: medium talon gates filter requires an input mana, open"]
fn medium_talon_gates_filter_requires_an_input_mana() {
    let mut g = game();
    lands(&mut g, P, "Talon Gates of Madara", 1, false);
    lands(&mut g, P, "Forest", 1, false);
    assert!(!mana::can_pay(&g, P, 0, "GU", false), "Forest's mana pays the filter input; only U remains");
}

#[test]
#[ignore = "engine audit: medium wishclaw cannot be activated on an opponents turn, open"]
fn medium_wishclaw_cannot_be_activated_on_an_opponents_turn() {
    let mut g = game();
    let m = perm(&mut g, P, "Wishclaw Talisman");
    person(&mut g, P);
    g.active = Some(Q);
    g.player_mut(P).pool.add('C', 1);
    assert!(
        human::abilities_of(&mut g, P, m).unwrap().is_empty(),
        "Wishclaw explicitly permits activation only during your turn"
    );
}

#[test]
fn person_emiel_is_asked_whether_to_pay_for_an_entry_counter() {
    // Adversarial check of the claimed missing person branch; may_window_ask already supplies it.
    let mut g = game();
    perm(&mut g, P, "Emiel the Blessed");
    let h = person(&mut g, P);
    g.player_mut(P).pool.add('W', 1);
    perm(&mut g, P, "Llanowar Elves");
    assert!(
        h.asked().iter().any(|r| r.prompt.contains("Emiel") && r.prompt.contains("pay")),
        "person chooses Emiel's optional payment"
    );
}

#[test]
fn person_sisay_chooses_a_legendary_permanent_to_search_for() {
    let mut g = game();
    let s = perm(&mut g, P, "Sisay, Weatherlight Captain");
    perm(&mut g, P, "Kraum, Ludevic's Opus");
    library(&mut g, P, &["Rograkh, Son of Rohgahh", "Kinnan, Bonder Prodigy"]);
    for c in "WUBRG".chars() {
        g.player_mut(P).pool.add(c, 1);
    }
    let h = Arc::new(ScriptHuman::from_fn(|r| {
        if r.kind == "priority" { Answer::Action(serde_json::json!({"do":"pass"})) } else { Answer::Pick(0) }
    }));
    g.humans.add(P, h.clone());
    let index = g.player(P).perms.iter().position(|&m| m == s).unwrap();
    assert_eq!(human::apply(&mut g, P, &serde_json::json!({"do":"use", "perm":index})).unwrap(), None);
    assert!(
        h.asked().iter().any(|r| r.choices.iter().any(|s| s.contains("Kinnan, Bonder Prodigy"))),
        "person chooses Sisay's search card"
    );
}

#[test]
#[ignore = "engine audit: person silas chooses the artifact from the graveyard, open"]
fn person_silas_chooses_the_artifact_from_the_graveyard() {
    let mut g = game();
    let s = perm(&mut g, P, "Silas Renn, Seeker Adept");
    yard(&mut g, P, "Sol Ring");
    yard(&mut g, P, "Basalt Monolith");
    let h = person(&mut g, P);
    let hook = g.registry.get(g.perm(s).card()).unwrap().combat_damage.unwrap();
    hook(&mut g, s, P, s, Q, 2).unwrap();
    assert!(
        h.asked().iter().any(|r| r.choices.iter().any(|s| s.contains("Basalt Monolith"))),
        "Silas's combat trigger must offer its legal artifact targets"
    );
}

#[test]
#[ignore = "engine audit: person talon gates chooses whether and which creature to phase, open"]
fn person_talon_gates_chooses_whether_and_which_creature_to_phase() {
    let mut g = game();
    perm(&mut g, Q, "Llanowar Elves");
    perm(&mut g, Q, "Birds of Paradise");
    let c = hand(&mut g, P, &["Talon Gates of Madara"])[0];
    let h = person(&mut g, P);
    turn::play_land_card(&mut g, P, c, "plays").unwrap();
    assert!(
        h.asked().iter().any(|r| r.choices.iter().any(|s| s.contains("Llanowar Elves"))),
        "up to one phase-out target is the person's choice"
    );
}

#[test]
#[ignore = "engine audit: person mount doom offers its ping during own turn, open"]
fn person_mount_doom_offers_its_ping_during_own_turn() {
    let mut g = game();
    let l = lands(&mut g, P, "Mount Doom", 1, false)[0];
    person(&mut g, P);
    for c in "CBR".chars() {
        g.player_mut(P).pool.add(c, 1);
    }
    let alts = sim_core::human::alt::land_alts(&mut g, P, l).unwrap();
    assert!(
        alts.iter().any(|(s, _)| s.contains("1 damage")),
        "Mount Doom's funded ping is legal during its controller's turn too"
    );
}

#[test]
#[ignore = "engine audit: person shifting woodland chooses its graveyard copy, open"]
fn person_shifting_woodland_chooses_its_graveyard_copy() {
    let mut g = choice_fixture();
    let l = lands(&mut g, P, "Shifting Woodland", 1, false)[0];
    let h = person(&mut g, P);
    let alts = sim_core::human::alt::land_alts(&mut g, P, l).unwrap();
    let Some((_, opt)) = alts.first() else { panic!("delirium and funded Woodland must offer its copy ability") };
    let c = g.perm(l).card();
    sim_core::human::alt::run(&mut g, P, c, opt).unwrap();
    assert!(
        h.asked().iter().any(|r| r.choices.iter().any(|s| s.contains("Llanowar Elves"))),
        "Woodland's graveyard permanent target is chosen"
    );
}

#[test]
#[ignore = "engine audit: cauldron grants the activated ability of its exiled creature, open"]
fn cauldron_grants_the_activated_ability_of_its_exiled_creature() {
    let mut g = game();
    let c = perm(&mut g, P, "Agatha's Soul Cauldron");
    let t = token(&mut g, P, 2);
    yard(&mut g, Q, "Llanowar Elves");
    let f = g.registry.get(g.perm(c).card()).unwrap().options.unwrap();
    let opt = f(&mut g, c, P, Some(true)).unwrap().remove(0);
    assert!(act::perform(&mut g, P, opt.act.as_ref().unwrap()).unwrap());
    assert_eq!(g.perm(t).plus, 1, "setup: Cauldron gave this creature its counter");
    assert!(mana::can_pay(&g, P, 0, "G", false), "creature with the counter gains the exiled Elves' mana ability");
}

#[test]
#[ignore = "engine audit: noxious revival can return a land card, open"]
fn noxious_revival_can_return_a_land_card() {
    let mut g = game();
    let forest = yard(&mut g, P, "Forest");
    resolve(&mut g, P, "Noxious Revival");
    assert_eq!(g.player(P).library.last(), Some(&forest), "target card includes lands");
    assert!(!g.player(P).gy.contains(&forest));
}

#[test]
#[ignore = "engine audit: person hullbreaker chooses the bounce mode and own nonland target, open"]
fn person_hullbreaker_chooses_the_bounce_mode_and_own_nonland_target() {
    let mut g = game();
    perm(&mut g, P, "Hullbreaker Horror");
    perm(&mut g, P, "Sol Ring");
    perm(&mut g, P, "Basalt Monolith");
    let h = person(&mut g, P);
    resolve(&mut g, P, "Lotus Petal");
    assert!(
        h.asked().iter().any(|r| r.choices.iter().any(|s| s.contains("Sol Ring"))),
        "Hullbreaker may target its controller's nonland permanent"
    );
}

#[test]
#[ignore = "engine audit: brain freeze storm copies survive countering the original, open"]
fn brain_freeze_storm_copies_survive_countering_the_original() {
    let mut g = game();
    resolve(&mut g, P, "Lotus Petal");
    resolve(&mut g, P, "Lotus Petal");
    let n = g.player(Q).library.len();
    let ctr = hand(&mut g, Q, &["Counterspell"])[0];
    g.player_mut(Q).pool.add('U', 2);
    let mut first = true;
    g.humans.add(
        Q,
        Arc::new(ScriptHuman::from_fn(move |r| {
            if r.kind == "priority" {
                if first {
                    first = false;
                    Answer::Action(serde_json::json!({"do":"cast", "card":0}))
                } else {
                    Answer::Action(serde_json::json!({"do":"pass"}))
                }
            } else {
                Answer::Pick(0)
            }
        })),
    );
    let c = hand(&mut g, P, &["Brain Freeze"])[0];
    assert!(
        !cast::cast_card(&mut g, P, c, "hand", Ctx { storm: Some(2), mill: vec![Q; 3], ..Ctx::default() }).unwrap(),
        "setup: original spell is countered"
    );
    assert!(g.player(Q).gy.contains(&ctr));
    assert_eq!(g.player(Q).library.len(), n - 6, "two storm copies must still mill three each");
}

#[test]
#[ignore = "engine audit: person walkers choose their untap targets, open"]
fn person_walkers_choose_their_untap_targets() {
    let mut missing = vec![];
    for name in ["Teferi, Who Slows the Sunset", "Tyvar, Jubilant Brawler"] {
        let mut g = game();
        lands(&mut g, P, "Forest", 1, true);
        let a = perm(&mut g, P, "Llanowar Elves");
        let b = perm(&mut g, P, "Sol Ring");
        g.perm_mut(a).tapped = true;
        g.perm_mut(b).tapped = true;
        let m = perm(&mut g, P, name);
        let h = person(&mut g, P);
        let index = g.player(P).perms.iter().position(|&x| x == m).unwrap();
        assert_eq!(human::apply(&mut g, P, &serde_json::json!({"do":"use", "perm":index})).unwrap(), None);
        if !h.asked().iter().any(|r| r.choices.iter().any(|s| s.contains("Llanowar Elves"))) {
            missing.push(name);
        }
    }
    assert!(missing.is_empty(), "loyalty target choices were made automatically: {missing:?}");
}

#[test]
#[ignore = "engine audit: person beseech may decline bargain, open"]
fn person_beseech_may_decline_bargain() {
    let mut g = game();
    token(&mut g, P, 1);
    library(&mut g, P, &["Sol Ring", "Demonic Tutor"]);
    let h = person(&mut g, P);
    g.player_mut(P).pool.add('B', 4);
    let c = hand(&mut g, P, &["Beseech the Mirror"])[0];
    assert_eq!(human::cast(&mut g, P, c, "hand").unwrap(), None);
    assert!(
        h.asked().iter().any(|r| r.prompt.to_lowercase().contains("bargain")),
        "Bargain is an optional additional cost chosen while casting"
    );
}

#[test]
#[ignore = "engine audit: person chord can convoke with summoning sick creatures, open"]
fn person_chord_can_convoke_with_summoning_sick_creatures() {
    let mut g = game();
    for name in ["Llanowar Elves", "Fyndhorn Elves", "Elvish Mystic"] {
        let m = perm(&mut g, P, name);
        g.perm_mut(m).sick = true;
    }
    let c = hand(&mut g, P, &["Chord of Calling"])[0];
    person(&mut g, P);
    assert_eq!(
        human::cast(&mut g, P, c, "hand").unwrap(),
        None,
        "three green creatures may convoke GGG at X=0 despite summoning sickness"
    );
    assert!(g.player(P).gy.contains(&c));
}

#[test]
#[ignore = "engine audit: person louisoix can target an activated ability, open"]
fn person_louisoix_can_target_an_activated_ability() {
    let mut g = game();
    let source = perm(&mut g, Q, "Thrasios, Triton Hero");
    let id = stack::hold_ability(&mut g, Q, source, "draw a card", 5.0);
    let c = hand(&mut g, P, &["Louisoix's Sacrifice"])[0];
    assert!(
        human::counter_cands(&g, P, c).iter().any(|i| i.id == id),
        "Louisoix explicitly counters activated and triggered abilities"
    );
}

#[test]
#[ignore = "engine audit: person flare of duplication copies a spell, open"]
fn person_flare_of_duplication_copies_a_spell() {
    let mut g = game();
    on_stack(&mut g, P, "Brainstorm", Ctx::default());
    let c = hand(&mut g, P, &["Flare of Duplication"])[0];
    person(&mut g, P);
    g.player_mut(P).pool.add('R', 3);
    assert_eq!(human::cast(&mut g, P, c, "hand").unwrap(), None);
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.player(P).hand.len(), 2, "original and copied Brainstorm each yield a net card");
}

#[test]
#[ignore = "engine audit: person deflecting swat can target a counterspell, open"]
fn person_deflecting_swat_can_target_a_counterspell() {
    let mut g = game();
    let spell = on_stack(&mut g, P, "Demonic Tutor", Ctx::default());
    on_stack(&mut g, P, "Brainstorm", Ctx::default());
    on_stack(&mut g, Q, "Counterspell", Ctx { counter: Some(spell), ..Ctx::default() });
    let c = hand(&mut g, P, &["Deflecting Swat"])[0];
    person(&mut g, P);
    g.player_mut(P).pool.add('R', 3);
    assert_eq!(
        sim_core::human::protect::deflecting_swat(&mut g, P, c).unwrap(),
        None,
        "a counterspell is a spell with a target, even though that target is on the stack"
    );
}

#[test]
#[ignore = "engine audit: person redirect lightning can pay its printed additional cost, open"]
fn person_redirect_lightning_can_pay_its_printed_additional_cost() {
    let mut g = game();
    let spell = on_stack(&mut g, P, "Demonic Tutor", Ctx::default());
    on_stack(&mut g, P, "Brainstorm", Ctx::default());
    on_stack(&mut g, Q, "Counterspell", Ctx { counter: Some(spell), ..Ctx::default() });
    let c = hand(&mut g, P, &["Redirect Lightning"])[0];
    let h = person(&mut g, P);
    g.player_mut(P).pool.add('R', 3);
    assert_eq!(
        human::cast(&mut g, P, c, "hand").unwrap(),
        None,
        "R plus two generic mana pays Redirect Lightning without paying five life"
    );
    assert!(
        h.asked().iter().any(|r| r.choices.iter().any(|s| s.contains("Counterspell") || s.contains("Brainstorm"))),
        "person chooses both a single-target spell/ability and its new target"
    );
}

#[test]
#[ignore = "engine audit: person pyrokinesis chooses which red card to exile, open"]
fn person_pyrokinesis_chooses_which_red_card_to_exile() {
    let mut g = game();
    token(&mut g, Q, 2);
    let c = hand(&mut g, P, &["Pyrokinesis", "Rite of Flame", "Final Fortune"])[0];
    let h = Arc::new(ScriptHuman::from_fn(|r| {
        if r.kind == "priority" {
            Answer::Action(serde_json::json!({"do":"pass"}))
        } else if r.prompt.contains("how do you pay") {
            Answer::Pick(1)
        } else {
            Answer::Pick(0)
        }
    }));
    g.humans.add(P, h.clone());
    assert_eq!(human::cast(&mut g, P, c, "hand").unwrap(), None);
    assert!(
        h.asked().iter().any(|r| r.choices.iter().any(|s| s.contains("Rite of Flame"))),
        "the person chooses the red card pitched for the alternative cost"
    );
}

#[test]
#[ignore = "engine audit: person shatterskull smashing chooses x on a normal cast, open"]
fn person_shatterskull_smashing_chooses_x_on_a_normal_cast() {
    let mut g = game();
    token(&mut g, Q, 2);
    let c = hand(&mut g, P, &["Shatterskull Smashing // Shatterskull, the Hammer Pass"])[0];
    let h = person(&mut g, P);
    g.player_mut(P).pool.add('R', 8);
    assert_eq!(human::cast(&mut g, P, c, "hand").unwrap(), None);
    assert!(h.asked().iter().any(|r| r.prompt.contains("choose X")), "a normal cast of XRR asks for X before payment");
}

#[test]
#[ignore = "engine audit: person sowing mycospawn offers its kicker, open"]
fn person_sowing_mycospawn_offers_its_kicker() {
    let mut g = game();
    lands(&mut g, Q, "Forest", 1, false);
    for c in "GCCCCC".chars() {
        g.player_mut(P).pool.add(c, 1);
    }
    let c = hand(&mut g, P, &["Sowing Mycospawn"])[0];
    let h = person(&mut g, P);
    assert_eq!(human::cast(&mut g, P, c, "hand").unwrap(), None);
    assert!(
        h.asked().iter().any(|r| r.prompt.to_lowercase().contains("kick")),
        "Mycospawn has an affordable optional kicker and a legal land target"
    );
}

#[test]
#[ignore = "engine audit: lions eye diamond cannot pay for a wheel still in hand, open"]
fn lions_eye_diamond_cannot_pay_for_a_wheel_still_in_hand() {
    // Oracle "Activate only as an instant" forbids activation during spell payment; impls/mine.rs:1419.
    let mut g = game_for("rograkh-silas-turbo-breach");
    perm(&mut g, P, "Lion's Eye Diamond");
    hand(&mut g, P, &["Windfall"]);
    hand(&mut g, Q, &["Forest", "Island", "Mountain", "Swamp"]);
    let opts = options(&mut g);
    assert!(
        !opts.iter().any(|o| o.label == "Windfall (Lion's Eye Diamond)"),
        "LED may be used in response to a wheel already paid for, not to pay for that wheel"
    );
}

#[test]
fn clean_diabolic_intent_ai_considers_sacrificing_its_zero_cost_commander() {
    let mut g = game_for("rograkh-silas-turbo-breach");
    perm(&mut g, P, "Rograkh, Son of Rohgahh");
    lands(&mut g, P, "Swamp", 2, false);
    hand(&mut g, P, &["Diabolic Intent"]);
    assert!(
        options(&mut g).iter().any(|o| o.label == "Diabolic Intent"),
        "the normal AI menu must offer Intent when its only fodder is a replayable zero-cost commander"
    );
}

#[test]
#[ignore = "engine audit: boseiju channel can target a nonbasic land, open"]
fn boseiju_channel_can_target_a_nonbasic_land() {
    let mut g = game();
    person(&mut g, P);
    lands(&mut g, Q, "Command Tower", 1, false);
    g.player_mut(P).pool.add('G', 2);
    let c = hand(&mut g, P, &["Boseiju, Who Endures"])[0];
    assert!(
        !sim_core::human::alt::hand_alts(&mut g, P, c).unwrap().is_empty(),
        "a nonbasic land an opponent controls is a legal channel target"
    );
}
