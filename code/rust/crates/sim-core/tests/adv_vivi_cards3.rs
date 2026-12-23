//! Third adversarial pass over the Vivi list's branch: the second repair round. A test marked `advv3: ..., open` fails
//! because of a real defect; every other test is an attack that holds.

use sim_core::ai::{act, brain, guards, lethal, rules};
use sim_core::control::Answer;
use sim_core::engine::{cast, combat, life, stack, turn, zones};
use sim_core::hooks::{Action, Opt};
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::rng::Rng;
use sim_core::state::{Ctx, Game, Step};
use sim_core::testkit::*;
use std::sync::Arc;

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);

/// P plays deck `key` in main 1 against two others, all hands empty
fn seat3(key: &str) -> Game {
    let mut g = table(&[key, "yshtola", "cloud"]);
    g.active = Some(P);
    g.step = Step::Main1;
    g.round = 6;
    for q in [P, Q, R] {
        g.player_mut(q).hand.clear();
    }
    g
}

/// three of each basic for P
fn mana(g: &mut Game) {
    for l in ["Plains", "Island", "Swamp", "Mountain", "Forest", "Wastes"] {
        lands(g, P, l, 3, false);
    }
}

fn creature(g: &mut Game, p: PlayerId, pow: i32, tgh: i32) -> PermId {
    let m = perm(g, p, "Armored Warhorse");
    let x = g.perm_mut(m);
    (x.pow, x.tgh, x.sick) = (pow, tgh, false);
    m
}

/// p's library is `n` copies of a card
fn fill(g: &mut Game, p: PlayerId, name: &str, n: usize) {
    g.player_mut(p).library = vec![card(g, name); n];
}

fn person(g: &mut Game) {
    g.humans.add(P, Arc::new(ScriptHuman::from_fn(|_| Answer::Decline)));
}

fn options(g: &mut Game) -> Vec<Opt> {
    brain::main_options(g, P, false).unwrap().into_iter().filter(|o| o.act.is_some()).collect()
}

fn play(g: &mut Game, o: &Opt) -> bool {
    let done = act::perform(g, P, o.act.as_ref().unwrap()).unwrap();
    life::check_state(g).unwrap();
    done
}

fn still_in(g: &Game) -> bool {
    g.player(P).alive || g.winner == Some(P)
}

fn has_card(g: &Game, zone: &[CardId], name: &str) -> bool {
    zone.contains(&card(g, name))
}

/// ten lands, Ad Nauseam alone in hand, `library` cards left, the turn before P's own is ending
fn ad_nauseam_at_end_of_turn(key: &str, board: &[&str], library: usize) -> Game {
    let mut g = seat3(key);
    for (l, n) in [("Swamp", 4), ("Island", 3), ("Mountain", 3)] {
        lands(&mut g, P, l, n, false);
    }
    for b in board {
        perm(&mut g, P, b);
    }
    hand(&mut g, P, &["Ad Nauseam"]);
    g.player_mut(P).library.truncate(library);
    g.active = Some(R);
    g.step = Step::End;
    brain::end_of_turn_window(&mut g, P).unwrap();
    g
}

// ================================================================== 1. the trial cast at a low life total
#[test]
#[ignore = "advv3: a painful land pays a coloured pip though painless lands could, so at 1 life the cast is refused, open"]
fn a_play_that_painless_lands_can_pay_is_made_at_one_life() {
    let mut refused = vec![];
    for (key, land_names, spell) in [
        ("kinnan-bonder-mana-combo", ["City of Brass", "Tropical Island", "Command Tower"], "Kinnan, Bonder Prodigy"),
        ("tymna_esior", ["Caves of Koilos", "Morphic Pool", "Island"], "Demonic Tutor"),
        ("noctis", ["Underground River", "Morphic Pool", "Island"], "Kitesail Freebooter"),
    ] {
        let run = |tap_the_painful_one: bool| {
            let mut g = seat3(key);
            let ls: Vec<PermId> = land_names.iter().map(|l| lands(&mut g, P, l, 1, false)[0]).collect();
            g.perm_mut(ls[0]).tapped = tap_the_painful_one;
            g.player_mut(P).life = 1;
            let c = hand(&mut g, P, &[spell])[0];
            brain::do_cast(&mut g, P, c, None).unwrap() && still_in(&g)
        };
        assert!(run(true), "{spell}: the other two lands pay for it");
        if !run(false) {
            refused.push(spell);
        }
    }
    assert!(refused.is_empty(), "refused with an untapped painful land beside them: {refused:?}");
}

#[test]
#[ignore = "advv3: harm from an opponent's draw punisher is tried only at 6 life or less, open"]
fn a_draw_spell_is_not_cast_to_death_into_an_opposing_sheoldred() {
    let mut dead = vec![];
    for (key, spell) in [
        ("jin_gitaxias", "Stroke of Genius"),
        ("rograkh-silas-turbo-breach", "Timetwister"),
        ("rograkh-silas-turbo-breach", "Windfall"),
        ("urza-mono-blue-artifacts", "Windfall"),
    ] {
        for at in [7, 10, 14] {
            let mut g = seat3(key);
            mana(&mut g);
            perm(&mut g, Q, "Sheoldred, the Apocalypse");
            g.player_mut(P).life = at;
            g.player_mut(R).hand = vec![card(&g, "Island"); 7];
            hand(&mut g, P, &[spell]);
            for o in options(&mut g).iter().filter(|o| o.label.contains(spell)) {
                let mut h = g.clone();
                if play(&mut h, o) && !still_in(&h) {
                    dead.push(format!("{spell} at {at} life"));
                }
            }
        }
    }
    assert!(dead.is_empty(), "{dead:?}");
}

#[test]
#[ignore = "advv3: inside a trial no free cast is declined, so a cascade that could be declined refuses the spell, open"]
fn a_cascade_into_a_harmful_card_does_not_stop_the_spell() {
    // the cascade itself declines the card and P lives
    let mut g = seat3("stella-lee-quick-draw");
    g.player_mut(P).life = 2;
    fill(&mut g, P, "Sign in Blood", 40);
    sim_core::impls::legends::cascade(&mut g, P, 8, "test").unwrap();
    assert!(g.player(P).alive && g.player(P).life == 2);
    // so the spell that cascades is safe
    let mut g = seat3("stella-lee-quick-draw");
    mana(&mut g);
    g.player_mut(P).life = 2;
    fill(&mut g, P, "Sign in Blood", 40);
    let c = hand(&mut g, P, &["Maelstrom Wanderer"])[0];
    assert!(brain::do_cast(&mut g, P, c, None).unwrap());
}

#[test]
#[ignore = "advv3: the trial runs on the game's own random numbers and so sees the real coin flips, open"]
fn a_trial_does_not_see_the_real_random_numbers() {
    let mut g = seat3("cloud");
    let seen = std::cell::Cell::new(0);
    guards::toll(&g, P, |h| {
        seen.set(h.rng.below(1_000_000));
        Ok(true)
    });
    assert_ne!(seen.get(), g.rng.below(1_000_000));
}

const MINE: [&str; 9] =
    ["arzakon", "captain_sisay", "jin_gitaxias", "lurrus", "mikaeus", "molecule_man", "noctis", "tymna_esior", "zirda"];

/// P's deck against two others: 3 to 8 of its own lands, up to 4 of its own permanents and 7 spells in every hand
fn random_board(key: &str, opps: [&str; 2], seed: u64, life_: i32) -> Game {
    let mut rng = Rng::from_u64(seed * 7919 + 13);
    let mut g = table_with(&[key, opps[0], opps[1]], seed, 40);
    for p in [P, Q, R] {
        g.player_mut(p).hand.clear();
        let lib = g.player(p).library.clone();
        let (land, rest): (Vec<CardId>, Vec<CardId>) = lib.iter().copied().partition(|&c| g.db.get(c).land);
        for &c in land.iter().take(3 + rng.below(6) as usize) {
            let n = g.db.get(c).name.to_string();
            lands(&mut g, p, &n, 1, false);
        }
        let n = rng.below(5) as usize;
        let perms: Vec<CardId> = rest.iter().copied().filter(|&c| g.db.get(c).perm).take(n).collect();
        for c in perms {
            let n = g.db.get(c).name.to_string();
            let m = perm(&mut g, p, &n);
            g.perm_mut(m).sick = false;
        }
        let spells: Vec<CardId> =
            g.player(p).library.iter().rev().copied().filter(|&c| !g.db.get(c).land).take(7).collect();
        for c in spells {
            let n = g.db.get(c).name.to_string();
            hand(&mut g, p, &[&n]);
        }
    }
    for (p, l) in [(P, life_), (Q, 23), (R, 26)] {
        g.player_mut(p).life = l;
    }
    g.active = Some(P);
    g.step = Step::Main1;
    g.round = 6;
    g
}

#[test]
fn at_one_to_six_life_no_play_on_offer_kills_and_every_refused_cast_would_have() {
    let opps: Vec<&str> = [tier("t3"), tier("t4"), tier("t5"), tier("t6")].concat();
    let (mut tried, mut refused) = (0, 0);
    for key in MINE.into_iter().chain(tier("t6")) {
        for seed in 0..60u64 {
            let at = 1 + (seed % 6) as i32;
            let o = [opps[(seed as usize * 3) % opps.len()], opps[(seed as usize * 7 + 1) % opps.len()]];
            if o[0] == o[1] || o.contains(&key) {
                continue;
            }
            let g = random_board(key, o, seed, at);
            if g.over || !g.player(P).alive {
                continue;
            }
            for x in options(&mut g.clone()) {
                tried += 1;
                let mut h = g.clone();
                if act::perform(&mut h, P, x.act.as_ref().unwrap()).unwrap_or(false) {
                    let _ = life::check_state(&mut h);
                    assert!(still_in(&h), "{key} seed {seed} at {at}: {} killed its player", x.label);
                    continue;
                }
                // the same play with the check off: done, it is P's death (paid as the engine pays: see the test above)
                let mut h = g.clone();
                h.tolling = true;
                if act::perform(&mut h, P, x.act.as_ref().unwrap()).unwrap_or(false) {
                    let _ = life::check_state(&mut h);
                    refused += 1;
                    assert!(!still_in(&h), "{key} seed {seed} at {at}: {} refused for nothing", x.label);
                }
            }
        }
    }
    println!("{tried} plays, {refused} refused");
    assert!(tried > 2000 && refused > 10, "{tried} {refused}");
}

#[test]
fn phyrexian_delver_leaves_its_player_alive() {
    for at in 1..=16 {
        for creature_card in ["Archon of Cruelty", "Grave Titan", "Serra Angel"] {
            let mut g = seat3("lurrus");
            mana(&mut g);
            g.player_mut(P).life = at;
            let c = card(&g, creature_card);
            g.player_mut(P).gy.push(c);
            hand(&mut g, P, &["Phyrexian Delver"]);
            for o in options(&mut g).iter().filter(|o| o.label.contains("Delver")) {
                let mut h = g.clone();
                play(&mut h, o);
                assert!(still_in(&h), "{creature_card} at {at}");
            }
        }
    }
}

#[test]
fn a_tax_on_casting_stops_only_the_plays_it_kills() {
    // Kambal takes 2 for each noncreature spell
    for (at, spells) in [(1, false), (2, false), (3, true)] {
        let mut g = seat3("zirda");
        mana(&mut g);
        perm(&mut g, Q, "Kambal, Consul of Allocation");
        g.player_mut(P).life = at;
        for (name, want) in [("Sol Ring", spells), ("Goblin Guide", true)] {
            let mut h = g.clone();
            let c = hand(&mut h, P, &[name])[0];
            assert_eq!(brain::do_cast(&mut h, P, c, None).unwrap(), want, "{name} at {at}");
            assert!(h.player(P).alive);
        }
    }
}

#[test]
fn beseech_the_mirror_is_cast_at_any_life_and_its_player_lives() {
    for key in ["arzakon", "kraum-tymna-blue-breach-midrange", "rograkh-silas-turbo-breach"] {
        for at in [1, 2, 3, 6, 7] {
            for seed in 0..10 {
                let mut g = table_with(&[key, "yshtola", "cloud"], seed, at);
                g.active = Some(P);
                g.step = Step::Main1;
                for q in [P, Q, R] {
                    g.player_mut(q).hand.clear();
                }
                mana(&mut g);
                token(&mut g, P, 1);
                let c = hand(&mut g, P, &["Beseech the Mirror"])[0];
                cast::cast_card(&mut g, P, c, "hand", Ctx::default()).unwrap();
                life::check_state(&mut g).unwrap();
                assert!(still_in(&g) && !g.player(P).hand.contains(&c), "{key} at {at}, seed {seed}");
            }
        }
    }
}

// ================================================================== 2. a card that is then not cast
#[test]
#[ignore = "advv3: Mardu Charm is checked after it left the hand and was paid for: refused, it is exiled, open"]
fn mardu_charm_stays_in_hand_when_casting_it_would_kill() {
    let mut g = seat3("edgar-markov-mardu-vampires");
    mana(&mut g);
    g.player_mut(P).life = 4;
    perm(&mut g, Q, "Painful Quandary"); // 5 life for a spell cast with an empty hand
    hand(&mut g, P, &["Mardu Charm"]);
    g.active = Some(R);
    g.step = Step::End;
    brain::end_of_turn_window(&mut g, P).unwrap();
    assert!(g.player(P).alive);
    assert!(has_card(&g, &g.player(P).hand, "Mardu Charm"), "exile: {}", g.player(P).exile.len());
    assert!(g.player(P).lands.iter().all(|&m| !g.perm(m).tapped), "nothing is paid");
}

#[test]
#[ignore = "advv3: a free cast from hand that is refused exiles the card, open"]
fn a_card_not_cast_free_from_the_hand_stays_there() {
    // Buster Sword: "you may cast a spell from your hand"
    let mut g = seat3("stella-lee-quick-draw");
    g.player_mut(P).life = 2;
    let a = creature(&mut g, P, 3, 3);
    let s = perm(&mut g, P, "Buster Sword");
    g.perm_mut(s).attached = Some(a);
    fill(&mut g, P, "Island", 20);
    hand(&mut g, P, &["Night's Whisper"]);
    g.step = Step::Combat;
    combat::resolve_blocks(&mut g, P, vec![a], Q, vec![], &mut 0).unwrap();
    assert!(g.player(P).alive);
    assert!(has_card(&g, &g.player(P).hand, "Night's Whisper"), "exile: {}", g.player(P).exile.len());
}

// ================================================================== 3. drawing out: Ad Nauseam and the draw guard
#[test]
#[ignore = "advv3: Ad Nauseam takes the last card although the next draw step happens, open"]
fn ad_nauseam_leaves_a_card_for_a_draw_step_that_comes() {
    for library in [3, 5, 8] {
        let mut g = ad_nauseam_at_end_of_turn("arzakon", &[], library);
        assert!(g.player(P).hand.len() > 1, "it was cast");
        turn::take_turn(&mut g, P).unwrap();
        assert!(still_in(&g), "{library} cards: drew from an empty library in its own draw step");
    }
}

#[test]
fn with_the_draw_step_skipped_or_no_way_to_lose_ad_nauseam_may_take_the_whole_library() {
    for board in ["Necropotence", "Platinum Angel"] {
        let mut g = ad_nauseam_at_end_of_turn("arzakon", &[board], 8);
        assert_eq!(g.player(P).library.len(), 0, "{board}: no card is held back");
        turn::take_turn(&mut g, P).unwrap();
        assert!(still_in(&g), "{board}");
    }
}

#[test]
#[ignore = "advv3: the combo guard holds Ad Nauseam as a spell that finds nothing, open"]
fn the_tier_six_lists_cast_ad_nauseam_at_end_of_turn() {
    for key in ["rograkh-silas-turbo-breach", "kraum-tymna-blue-breach-midrange"] {
        let g = ad_nauseam_at_end_of_turn(key, &[], 60);
        let c = card(&g, "Ad Nauseam");
        assert!(rules::combo_ok(&g, P, c), "{key}: held by the combo guard");
        assert!(g.player(P).hand.len() > 1, "{key}");
    }
}

#[test]
fn the_draw_guard_counts_draws_the_same_with_necropotence_out() {
    for board in [&[][..], &["Necropotence"][..]] {
        for (library, out) in [(0, true), (1, true), (2, false), (5, false)] {
            let mut g = seat3("cloud");
            mana(&mut g);
            for b in board {
                perm(&mut g, P, b);
            }
            fill(&mut g, P, "Island", library);
            let card = hand(&mut g, P, &["Night's Whisper"])[0];
            let a = Action::Cast { card, zone: None };
            assert_eq!(guards::draws_out(&mut g, P, &a), out, "{board:?}, {library} cards");
        }
    }
}

#[test]
#[ignore = "advv3: the draw guard calls an empty draw a loss for a player who can't lose, open"]
fn a_player_who_cannot_lose_is_not_drawn_out() {
    let mut g = seat3("arzakon");
    mana(&mut g);
    perm(&mut g, P, "Platinum Angel");
    fill(&mut g, P, "Island", 1);
    let card = hand(&mut g, P, &["Night's Whisper"])[0];
    assert!(!guards::draws_out(&mut g, P, &Action::Cast { card, zone: None }));
}

/// a creature of P's wearing Curiosity: a point of damage to an opponent draws one card
fn curious(board: &[&str], library: usize) -> Game {
    let mut g = seat3("cloud");
    for b in board {
        perm(&mut g, P, b);
    }
    let host = creature(&mut g, P, 1, 1);
    let aura = perm(&mut g, P, "Curiosity");
    g.perm_mut(aura).attached = Some(host);
    fill(&mut g, P, "Island", library);
    g
}

#[test]
fn a_ping_that_draws_is_held_back_on_a_library_about_to_run_out() {
    for library in [0, 1] {
        assert!(guards::ping_runs_out(&curious(&[], library), P, false), "{library}");
    }
    assert!(
        guards::ping_runs_out(&curious(&["Necropotence"], 0), P, false),
        "a draw from an empty library still loses"
    );
    assert!(!guards::ping_runs_out(&curious(&[], 5), P, false));
}

#[test]
#[ignore = "advv3: the four cards a ping holds back ignore a skipped draw step and a player who can't lose, open"]
fn a_ping_is_not_held_back_where_an_empty_library_is_no_loss() {
    for board in ["Necropotence", "Platinum Angel"] {
        for library in 1..=4 {
            assert!(!guards::ping_runs_out(&curious(&[board], library), P, false), "{board}, {library} cards");
        }
    }
}

#[test]
#[ignore = "advv3: on the copy the known top card is shuffled away, so a cast from the library's top is not tried, open"]
fn the_draw_guard_sees_a_cast_from_the_top_of_the_library() {
    let mut missed = 0;
    for round in 1..=20 {
        let mut g = seat3("noctis");
        g.round = round;
        mana(&mut g);
        perm(&mut g, P, "Bolas's Citadel");
        let whisper = card(&g, "Night's Whisper");
        fill(&mut g, P, "Swamp", 20);
        g.player_mut(P).library.push(whisper);
        let o = options(&mut g).into_iter().find(|o| o.label.contains("Night's Whisper")).unwrap();
        g.player_mut(P).library = vec![card(&g, "Swamp"), whisper]; // two draws from one card
        let mut h = g.clone();
        play(&mut h, &o);
        assert!(!h.player(P).alive);
        missed += usize::from(!guards::draws_out(&mut g, P, o.act.as_ref().unwrap()));
    }
    assert_eq!(missed, 0, "of 20");
}

#[test]
#[ignore = "advv3: the mark of a draw from an empty library outlives the state check, open"]
fn a_draw_from_an_empty_library_is_forgotten_once_the_state_was_checked() {
    // CR 704.5b looks at draws since the last check; Platinum Angel kept P in at that one
    let mut g = seat3("arzakon");
    let angel = perm(&mut g, P, "Platinum Angel");
    g.player_mut(P).library.clear();
    zones::draw(&mut g, P, 1, false).unwrap();
    life::check_state(&mut g).unwrap();
    assert!(g.player(P).alive);
    fill(&mut g, P, "Island", 30);
    zones::die(&mut g, angel, "destroy").unwrap();
    life::check_state(&mut g).unwrap();
    assert!(g.player(P).alive, "30 cards in the library and none drawn since");
}

// ================================================================== 4. removal and its targets
#[test]
#[ignore = "advv3: Eldrazi Confluence is tagged as removal of any nonland permanent and removes none, open"]
fn eldrazi_confluence_is_not_spent_on_a_permanent_it_does_not_remove() {
    for target in ["Necropotence", "Rhystic Study", "Smothering Tithe"] {
        let mut g = seat3("dack-fayden-white-stax");
        mana(&mut g);
        let m = perm(&mut g, Q, target);
        hand(&mut g, P, &["Eldrazi Confluence"]);
        g.active = Some(R);
        g.step = Step::End;
        brain::end_of_turn_window(&mut g, P).unwrap();
        let held = has_card(&g, &g.player(P).hand, "Eldrazi Confluence");
        assert!(held || !g.perm(m).on_bf, "{target}: cast at it, and it is still there");
    }
}

#[test]
#[ignore = "advv3: legal_targets reads the tag, not the card's own target filter, open"]
fn a_removal_spell_is_aimed_only_at_what_it_may_target() {
    let mut wrong = vec![];
    for (key, spell, target) in [
        ("sisay-legends-toolbox", "Abrupt Decay", "Grave Titan"), // mana value 3 or less
        ("isshin-mardu-attack-triggers", "Despark", "Necropotence"), // mana value 4 or greater
        ("tatyova-simic-landfall", "Broken Bond", "Grave Titan"), // artifact or enchantment
        ("giada-calling-all-angels", "Invoke the Divine", "Grave Titan"), // artifact or enchantment
        ("captain-america-avengers-assemble", "Dismantling Wave", "Grave Titan"),
    ] {
        let mut g = seat3(key);
        mana(&mut g);
        perm(&mut g, Q, target);
        hand(&mut g, P, &[spell]);
        if options(&mut g).iter().any(|o| o.label.contains(&format!("{spell} -> {target}"))) {
            wrong.push(format!("{spell} -> {target}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

// ================================================================== 5. "does this finish that player?" and the Oath
#[test]
#[ignore = "advv3: a defender's Blood Artist gains life between the two damage steps, open"]
fn a_predicted_kill_counts_the_life_a_death_gives_the_defender() {
    let mut g = seat3("cloud");
    g.player_mut(R).alive = false;
    g.step = Step::Combat;
    let (first, second) = (creature(&mut g, P, 3, 3), creature(&mut g, P, 3, 3));
    g.perm_mut(first).eot_kw.push("first strike");
    let artist = perm(&mut g, Q, "Blood Artist");
    g.perm_mut(artist).tapped = true;
    let blocker = creature(&mut g, Q, 1, 1);
    g.player_mut(Q).life = 3;
    let sure = lethal::finishes_through(&g, P, Q, &[first, second], None);
    combat::resolve_blocks(&mut g, P, vec![first, second], Q, vec![(first, blocker)], &mut 0).unwrap();
    life::check_state(&mut g).unwrap();
    assert!(!sure || !g.player(Q).alive, "predicted, and Q is at {}", g.player(Q).life);
}

#[test]
#[ignore = "advv3: an Oath nobody played out still makes its AI skip the main phase of the extra turn, open"]
fn an_oath_that_was_not_played_out_leaves_the_extra_turn_its_main_phase() {
    // P gets the turn from a copy; Goblin Guide wins it if it is cast
    let mut g = seat3("sisay-legends-toolbox");
    lands(&mut g, P, "Mountain", 2, false);
    g.player_mut(P).cmd_in_zone = false;
    fill(&mut g, P, "Mountain", 20);
    g.player_mut(Q).life = 1;
    g.player_mut(R).alive = false;
    let oath = card(&g, "Warrior's Oath");
    cast::copy_spell(&mut g, P, oath, None, false).unwrap();
    hand(&mut g, P, &["Goblin Guide"]);
    turn::run_extra_turns(&mut g).unwrap();
    assert_eq!(g.winner, Some(P));
}

#[test]
fn the_oath_against_opponents_with_cards_in_hand_rarely_loses() {
    // the play-out cannot know the hands; how often that costs the game is measured here
    let (mut casts, mut lost) = (0, vec![]);
    for seed in 0..1500u64 {
        let mut rng = Rng::from_u64(seed ^ 0x0A78);
        let mut g =
            table_with(&["sisay-legends-toolbox", "yuriko-dimir-ninjas", "edgar-markov-mardu-vampires"], seed, 40);
        g.active = Some(P);
        g.step = Step::Main1;
        for q in [P, Q, R] {
            g.player_mut(q).hand.clear();
        }
        if rng.below(3) == 0 {
            g.player_mut(R).alive = false;
        }
        lands(&mut g, P, "Mountain", 5, false);
        for q in [Q, R] {
            g.player_mut(q).life = 1 + rng.below(12) as i32;
            for l in ["Plains", "Island", "Swamp", "Mountain"] {
                lands(&mut g, q, l, 1, false);
            }
            for _ in 0..4 {
                let c = g.player_mut(q).library.pop().unwrap();
                g.player_mut(q).hand.push(c);
            }
        }
        for p in [P, Q, R] {
            for _ in 0..if p == P { 1 + rng.below(4) } else { rng.below(3) } {
                let (pow, tgh) = (rng.below(7) as i32, 1 + rng.below(6) as i32);
                creature(&mut g, p, pow, tgh);
            }
        }
        hand(&mut g, P, &["Warrior's Oath"]);
        let Some(o) = options(&mut g).into_iter().find(|o| o.label.contains("Oath")) else { continue };
        if !act::perform(&mut g, P, o.act.as_ref().unwrap()).unwrap() {
            continue;
        }
        casts += 1;
        turn::continue_turn(&mut g, P, Step::Main1).unwrap();
        if !g.over && g.player(P).alive {
            turn::run_extra_turns(&mut g).unwrap();
        }
        if g.winner != Some(P) {
            lost.push(seed);
        }
    }
    println!("cast {casts}, lost {}: {lost:?}", lost.len());
    assert!(casts > 100 && lost.len() * 6 < casts, "{} of {casts}", lost.len());
}

// ================================================================== 6. payments and card data
#[test]
#[ignore = "advv3: a person may pay their last life for Force of Will (CR 119.4), open"]
fn a_person_at_one_life_may_pay_it_for_force_of_will() {
    let mut g = seat3("arzakon");
    person(&mut g);
    g.player_mut(P).life = 1;
    let c = hand(&mut g, P, &["Force of Will", "Ponder"])[0];
    let spell = card(&g, "Serra Angel");
    assert!(stack::pay_counter(&mut g, P, c, Some(spell)).unwrap());
    assert_eq!(g.player(P).life, 0);
}

#[test]
#[ignore = "advv3: Painful Truths draws and takes 3 whatever colours paid for it, open"]
fn painful_truths_counts_the_colours_that_paid_for_it() {
    for (paid, x) in [(["Swamp", "Plains", "Mountain"], 3), (["Swamp", "Plains", "Swamp"], 2), (["Swamp"; 3], 1)] {
        let mut g = seat3("isshin-mardu-attack-triggers");
        for l in paid {
            lands(&mut g, P, l, 1, false);
        }
        let c = hand(&mut g, P, &["Painful Truths"])[0];
        assert!(brain::do_cast(&mut g, P, c, None).unwrap());
        assert_eq!((g.player(P).hand.len(), g.player(P).life), (x, 40 - x as i32), "{paid:?}");
    }
}

#[test]
fn nights_whisper_draws_two_and_takes_two_from_anyone() {
    for human in [false, true] {
        let mut g = seat3("noctis");
        if human {
            person(&mut g);
        }
        let c = hand(&mut g, P, &["Night's Whisper"])[0];
        cast::cast_card(&mut g, P, c, "hand", Ctx::default()).unwrap();
        assert_eq!((g.player(P).hand.len(), g.player(P).life), (2, 38), "a person: {human}");
    }
}
