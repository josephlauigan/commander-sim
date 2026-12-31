//! Repairs after the third review of the Vivi list's branch.

use sim_core::ai::{act, brain, guards, lethal, search};
use sim_core::dsl::{self, DslCtx};
use sim_core::engine::{cast, combat, life, removal, stack, turn, zones};
use sim_core::flow::Res;
use sim_core::hooks::Action;
use sim_core::human::legal;
use sim_core::ids::{PermId, PlayerId};
use sim_core::impls::faces;
use sim_core::state::{Ctx, Game, Step};
use sim_core::tag::Tag;
use sim_core::testkit::*;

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

fn creature(g: &mut Game, p: PlayerId, pow: i32, tgh: i32) -> PermId {
    let t = token(g, p, pow);
    g.perm_mut(t).tgh = tgh;
    t
}

fn fill(g: &mut Game, p: PlayerId, name: &str, n: usize) {
    g.player_mut(p).library = vec![card(g, name); n];
}

fn tags_of(g: &Game, name: &str) -> (Option<String>, Option<String>) {
    let d = g.db.get(card(g, name));
    (d.tags.str(Tag::Rem).map(str::to_string), d.tags.str(Tag::Tgt).map(str::to_string))
}

// ================================================================== 2. Eldrazi Confluence's tags
#[test]
fn a_tag_an_override_writes_is_not_replaced_by_the_one_its_abilities_suggest() {
    let g = table(&["cloud", "yshtola"]);
    assert_eq!(tags_of(&g, "Eldrazi Confluence"), (Some("shrink3".into()), Some("c".into())));
}

// ================================================================== 5 and 10. the cards a library must keep
#[test]
fn the_reserve_is_what_the_next_draws_need() {
    let reserve = |board: &[(PlayerId, &str)]| {
        let mut g = seat3("arzakon_retired");
        fill(&mut g, P, "Island", 1); // (a hand: Solitary Confinement is sacrificed without a card to discard)
        let c = g.player_mut(P).library.pop().unwrap();
        g.player_mut(P).hand.push(c);
        for &(p, name) in board {
            perm(&mut g, p, name);
        }
        guards::library_reserve(&g, P)
    };
    assert_eq!(reserve(&[]), 1, "the draw step");
    assert_eq!(reserve(&[(Q, "Howling Mine")]), 2);
    assert_eq!(reserve(&[(P, "Phyrexian Arena")]), 2);
    assert_eq!(reserve(&[(P, "Necropotence")]), 0);
    assert_eq!(reserve(&[(P, "Solitary Confinement")]), 0);
    assert_eq!(reserve(&[(P, "Necropotence"), (Q, "Howling Mine")]), 0, "a skipped step has no Howling Mine");
    assert_eq!(reserve(&[(P, "Platinum Angel"), (Q, "Howling Mine")]), 0);
    assert_eq!(reserve(&[(P, "Laboratory Maniac")]), 0);
}

#[test]
fn a_skipped_draw_step_has_no_howling_mine_draw() {
    for (board, drawn) in [(None, 2), (Some("Necropotence"), 0)] {
        let mut g = seat3("arzakon_retired");
        perm(&mut g, Q, "Howling Mine");
        if let Some(b) = board {
            perm(&mut g, P, b);
        }
        fill(&mut g, P, "Island", 20);
        g.player_mut(P).lands_played = 1;
        g.player_mut(P).life = 1; // Necropotence's own cards cost life: none are taken
        turn::take_turn(&mut g, P).unwrap();
        assert_eq!(20 - g.player(P).library.len(), drawn, "{board:?}");
    }
}

#[test]
fn a_draw_from_an_empty_library_still_takes_out_a_player_who_can_lose() {
    let mut g = seat3("arzakon_retired");
    g.player_mut(P).library.clear();
    zones::draw(&mut g, P, 1, false).unwrap();
    life::check_state(&mut g).unwrap();
    assert!(!g.player(P).alive);
}

// ================================================================== 15. a person's last life
#[test]
fn the_ai_at_one_life_keeps_its_last_life() {
    let mut g = seat3("arzakon_retired");
    g.player_mut(P).life = 1;
    let c = hand(&mut g, P, &["Force of Will", "Ponder"])[0];
    let spell = card(&g, "Serra Angel");
    assert!(!stack::pay_counter(&mut g, P, c, Some(spell)).unwrap());
    assert_eq!(g.player(P).life, 1);
}

// ================================================================== 7. removal is aimed only where the card allows
/// every removal card of the pool whose text limits its target beyond a permanent type, and what holds it to that
const LIMITED: &[(&str, &str)] = &[
    ("Abrupt Decay", "compiled filter"),
    ("Bloodchief's Thirst", "legal_targets"),
    ("Carnivorous Canopy", "tgt=fae"),
    ("Clear a Path", "text_ok"),
    ("Crushing Canopy", "tgt=fe"),
    ("Cut Down", "text_ok"),
    ("Dark Withering", "nonblack tag"),
    ("Despark", "compiled filter"),
    ("Destroy Evil", "text_ok"),
    ("Disembowel", "open: X is not paid or read"),
    ("Divine Verdict", "text_ok (attackers only)"),
    ("Emerald Charm", "open: a non-Aura enchantment"),
    ("Exorcise", "compiled filter"),
    ("Fatal Push", "legal_targets"),
    ("Glorious Decay", "tgt=fa"),
    ("Go for the Throat", "tgt=cna"),
    ("Heartless Act", "text_ok"),
    ("Kozilek's Command", "its resolve reads X"),
    ("Lay Down Arms", "legal_targets"),
    ("Make Your Move", "compiled filter"),
    ("March of Otherworldly Light", "open: X is not paid or read"),
    ("Methods of the Mighty", "compiled filter"),
    ("Nekrataal", "tgt=cna, nonblack tag"),
    ("Plummet", "compiled filter"),
    ("Power Word Kill", "text_ok"),
    ("Premature Burial", "text_ok"),
    ("Prismatic Ending", "open: the colours paid are not read"),
    ("Puncturing Light", "text_ok (attackers only)"),
    ("Pyroblast", "tgt=blue"),
    ("Red Elemental Blast", "tgt=blue"),
    ("Rending Vines", "text_ok"),
    ("Repel Calamity", "text_ok"),
    ("Shriekmaw", "tgt=cna, nonblack tag"),
    ("Skyclave Apparition", "mv4 tag, text_ok"),
    ("Slaughter Pact", "nonblack tag"),
    ("Smite", "text_ok (attackers only)"),
    ("Snuff Out", "nonblack tag"),
    ("Stand Up for Yourself", "compiled filter"),
    ("Surgical Precision", "text_ok"),
    ("Terror", "nonblack tag"),
    ("Valorous Stance", "text_ok"),
    ("Vanquish the Weak", "compiled filter"),
    ("Warping Wail", "text_ok"),
    ("Your Fate Ends Here", "compiled filter"),
];

/// a sentence that limits what may be targeted
fn limits_its_target(line: &str) -> bool {
    let Some(at) = line.find("target ") else { return false };
    let after = &line[at..];
    let after = &after[..after.find('.').unwrap_or(after.len())];
    let qualified = [
        " with mana value",
        " with power",
        " with toughness",
        " with total",
        " with flying",
        " with defender",
        " with no counters",
        " if it has mana",
        " if its mana",
        " that entered",
        " if it's blue",
    ];
    let before = [
        "nonartifact",
        "nonblack",
        "non-angel",
        "non-aura",
        "attacking",
        "blocking",
        "blocked creature",
        "tapped creature",
        "blue permanent",
    ];
    qualified.iter().any(|w| after.contains(w)) || before.iter().any(|w| after.contains(w))
}

#[test]
fn every_removal_with_a_limit_on_its_target_is_held_to_it() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let read = |f: &str| -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(path.join(f)).unwrap()).unwrap()
    };
    let (cards, cache) = (read("cards.json"), read("scryfall_cache.json"));
    let mut found = vec![];
    for c in cards["cards"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let tags = &c["tags"];
        if tags.get("rem").is_none() {
            continue;
        }
        let rec = &cache[name.to_lowercase()];
        let mut text = rec["oracle_text"].as_str().unwrap_or("").to_lowercase();
        for f in rec["card_faces"].as_array().into_iter().flatten() {
            text = format!("{text}\n{}", f["oracle_text"].as_str().unwrap_or("").to_lowercase());
        }
        if text.lines().any(limits_its_target) {
            found.push(name.to_string());
        }
    }
    let listed: Vec<&str> = LIMITED.iter().map(|&(n, _)| n).collect();
    let new: Vec<&String> = found.iter().filter(|n| !listed.contains(&n.as_str())).collect();
    assert!(new.is_empty(), "NEW limited removal: {new:?}");
}

#[test]
fn a_limit_read_from_the_text_holds_the_ai_and_a_person() {
    let mut g = seat3("cloud");
    let titan = perm(&mut g, Q, "Grave Titan");
    let thalia = perm(&mut g, Q, "Thalia, Guardian of Thraben");
    // (a person's cast: Valorous Stance has another mode that takes any creature, so any creature may be named. Warping
    // Wail's other modes take a sorcery spell or nothing: a creature named is its exile mode's, CR 601.2c)
    for (spell, on_titan, on_thalia, person) in [
        ("Cut Down", false, true, None),
        ("Destroy Evil", true, false, None),
        ("Valorous Stance", true, false, Some(true)),
        ("Repel Calamity", true, false, None),
        ("Warping Wail", false, true, None),
        ("Heartless Act", true, true, None),
        ("Divine Verdict", false, false, None),
    ] {
        let c = card(&g, spell);
        for (m, want) in [(titan, on_titan), (thalia, on_thalia)] {
            let tgt = g.db.get(c).tags.str(Tag::Tgt).unwrap_or("c").to_string();
            let ai = removal::legal_targets(&g, P, "destroy", &tgt, false, Some(c));
            let ai =
                if spell == "Warping Wail" { removal::legal_targets(&g, P, "exile", &tgt, false, Some(c)) } else { ai };
            assert_eq!(ai.contains(&m), want, "AI: {spell} at {}", g.perm(m).name);
            let want = person.unwrap_or(want);
            assert_eq!(legal::perm_allowed(&g, P, c, m), want, "person: {spell} at {}", g.perm(m).name);
        }
    }
    g.perm_mut(titan).plus = 1;
    let act = card(&g, "Heartless Act");
    assert!(!removal::legal_targets(&g, P, "destroy", "c", false, Some(act)).contains(&titan));
}

#[test]
fn get_lost_may_take_an_enchantment_or_a_planeswalker() {
    let mut g = seat3("cloud");
    let lost = card(&g, "Get Lost");
    let on = [perm(&mut g, Q, "Rhystic Study"), perm(&mut g, Q, "Jace, the Mind Sculptor"), creature(&mut g, Q, 2, 2)];
    let may = removal::legal_targets(&g, P, "destroy", "cep", false, Some(lost));
    assert!(on.iter().all(|m| may.contains(m) && legal::perm_allowed(&g, P, lost, *m)), "{may:?}");
}

// ================================================================== Kambal, and the life a death gives
#[test]
fn a_burn_spell_is_not_judged_lethal_past_the_life_its_casting_gives() {
    let mut g = seat3("cloud");
    let bolt = card(&g, "Lightning Bolt");
    g.player_mut(Q).life = 3;
    assert_eq!(guards::lethal_face(&g, P, bolt), Some(Q));
    g.player_mut(R).life = 40;
    perm(&mut g, Q, "Kambal, Consul of Allocation");
    assert_eq!(guards::lethal_face(&g, P, bolt), None);
    g.player_mut(Q).life = 1;
    assert_eq!(guards::lethal_face(&g, P, bolt), Some(Q));
}

/// the permanents of the pool that give life on a cast or a death, by their text, are all counted
#[test]
fn every_gain_on_a_cast_or_a_death_in_the_pool_is_counted() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let read = |f: &str| -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(path.join(f)).unwrap()).unwrap()
    };
    let (cards, cache) = (read("cards.json"), read("scryfall_cache.json"));
    let (mut casts, mut deaths) = (vec![], vec![]);
    for c in cards["cards"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let rec = &cache[name.to_lowercase()];
        let mut text = rec["oracle_text"].as_str().unwrap_or("").to_lowercase();
        for f in rec["card_faces"].as_array().into_iter().flatten() {
            text = format!("{text}\n{}", f["oracle_text"].as_str().unwrap_or("").to_lowercase());
        }
        for line in text.lines() {
            let gains = line.contains("you gain") || line.contains("you may gain");
            let cast = line.starts_with("whenever a player casts") || line.starts_with("whenever an opponent casts");
            if cast && gains && !line.contains("create") {
                casts.push(name.to_string());
            }
            let dies = line.starts_with("when") && line.contains("dies");
            if dies && gains && !line.contains("create") {
                deaths.push(name.to_string());
            }
        }
    }
    let new: Vec<&String> = casts.iter().filter(|n| !lethal::CAST_GAINS.iter().any(|g| g.0 == n.as_str())).collect();
    assert!(new.is_empty(), "NEW gain on a cast: {new:?}");
    let new: Vec<&String> = deaths.iter().filter(|n| !lethal::DEATH_GAINS.iter().any(|g| g.0 == n.as_str())).collect();
    assert!(new.is_empty(), "NEW gain on a death: {new:?}");
}

// ================================================================== the open questions: a copy of the game
#[test]
fn a_copy_settles_a_waiting_enter_trigger_as_the_game_does() {
    let mut g = seat3("cloud");
    g.player_mut(P).library = vec![card(&g, "Forest"); 10];
    let uro = card(&g, "Uro, Titan of Nature's Wrath");
    zones::enter(&mut g, P, uro, zones::Enter { was_cast: true, escaped: true, ..Default::default() }).unwrap();
    assert!(g.player(P).perms.iter().any(|&m| g.perm(m).cd == Some(uro)), "it escaped, so it stays");
}

#[test]
fn a_copy_keeps_that_a_waiting_enter_trigger_came_from_a_cast() {
    let mut g = seat3("cloud");
    let bear = creature(&mut g, Q, 2, 2);
    g.resolving = 1; // the trigger waits
    let vibrance = card(&g, "Vibrance");
    zones::enter(&mut g, P, vibrance, zones::Enter { was_cast: true, ..Default::default() }).unwrap();
    assert!(!g.trig_queue.is_empty(), "the enter trigger waits");
    g.resolving = 0;
    let mut copy = search::copy_of(&g);
    stack::settle_stack(&mut copy).unwrap();
    stack::settle_stack(&mut g).unwrap();
    let after = |g: &Game| (g.perm(bear).on_bf, g.player(Q).life, g.player(R).life);
    assert_ne!(after(&g), (true, 40, 40), "the 3 damage happens");
    assert_eq!(after(&copy), after(&g), "and it does in the copy");
}

// ================================================================== the open questions: faces countered or commandeered
#[test]
fn a_countered_or_commandeered_face_moves_its_card_to_its_owner() {
    for (name, mode) in [
        ("Invert // Invent", None),
        ("Invert // Invent", Some("invent")),
        ("Wear // Tear", None),
        ("Wear // Tear", Some("tear")),
        ("Spite // Malice", None),
        ("Spite // Malice", Some("malice")),
        ("Expansion // Explosion", None),
        ("Expansion // Explosion", Some("explosion")),
        ("Virtue of Courage // Embereth Blaze", Some("adventure")),
        ("Brazen Borrower // Petty Theft", Some("adventure")),
        ("Beanstalk Giant // Fertile Footsteps", Some("adventure")),
    ] {
        let mut g = seat3("cloud");
        let real = card(&g, name);
        let ctx = Ctx { mode, ..Ctx::default() };
        let spell = faces::cast_as(&g, real, &ctx);
        assert_ne!(spell, real, "{name} {mode:?} is a face on the stack");
        cast::countered_to_zone(&mut g, Q, spell, "hand", &ctx, None).unwrap();
        assert_eq!(g.player(Q).gy, [real], "{name} {mode:?} countered");

        let mut g = seat3("cloud");
        let ctx = Ctx { mode, owner: Some(Q), ..Ctx::default() };
        cast::resolve(&mut g, P, spell, &ctx, "hand").unwrap();
        let q = g.player(Q);
        assert!(q.gy.contains(&real) || q.exile.contains(&real), "{name} {mode:?} commandeered");
        let p = g.player(P);
        for c in [real, spell] {
            assert!(!p.gy.contains(&c) && !p.exile.contains(&c) && !p.hand.contains(&c), "{name} {mode:?}");
        }
    }
}

/// an unblocked attack by P's creature a on Q, with the tricks of P's hand, through combat damage
fn unblocked(g: &mut Game, a: PermId) {
    combat::resolve_combat(g, P, &[a], Q, &[a]).unwrap();
    life::check_state(g).unwrap();
}

#[test]
fn a_blaze_or_a_pump_is_not_judged_lethal_past_the_life_its_casting_gives() {
    let kambal = |g: &mut Game| {
        let k = perm(g, Q, "Kambal, Consul of Allocation");
        g.perm_mut(k).tapped = true; // no blocker
    };
    let labels = |g: &mut Game| -> Vec<String> {
        brain::main_options(g, P, false).unwrap().into_iter().map(|o| o.label).collect()
    };
    for watched in [false, true] {
        // Embereth Blaze's 2 damage
        let mut g = seat3("sisay-legends-toolbox");
        lands(&mut g, P, "Mountain", 3, false);
        g.player_mut(Q).life = 2;
        g.player_mut(R).life = 40;
        hand(&mut g, P, &["Virtue of Courage // Embereth Blaze"]);
        if watched {
            kambal(&mut g);
        }
        assert_eq!(labels(&mut g).iter().any(|l| l.contains("Blaze: 2")), !watched, "Blaze");

        // Wild Ride's +3 on a creature that can attack
        let mut g = seat3("sisay-legends-toolbox");
        lands(&mut g, P, "Mountain", 1, false);
        creature(&mut g, P, 2, 2);
        g.player_mut(Q).life = 5;
        hand(&mut g, P, &["Wild Ride"]);
        if watched {
            kambal(&mut g);
        }
        assert_eq!(labels(&mut g).iter().any(|l| l.contains("Wild Ride")), !watched, "Ride");
    }
    // the combat tricks: the gain is 2 more damage needed
    for (name, extra, life, dies) in [
        ("Blazing Shoal", Some("Virtue of Courage // Embereth Blaze"), 6, false),
        ("Blazing Shoal", Some("Virtue of Courage // Embereth Blaze"), 4, true),
        ("Secret Identity", None, 3, false),
    ] {
        let mut g = seat3("sisay-legends-toolbox");
        let m = creature(&mut g, P, 1, 1);
        g.player_mut(Q).life = life;
        lands(&mut g, P, "Island", 1, false);
        let c = hand(&mut g, P, &[name])[0];
        if let Some(x) = extra {
            hand(&mut g, P, &[x]);
        }
        kambal(&mut g);
        unblocked(&mut g, m);
        assert_eq!(!g.player(Q).alive, dies, "{name} at {life}");
        if !dies {
            assert!(g.player(P).hand.contains(&c), "{name} is kept");
        }
    }
}

// ================================================================== 4. Thor's exile and Curiosity's draw
#[test]
fn thor_and_curiosity_keep_only_the_cards_the_next_draws_need() {
    for necro in [false, true] {
        for lib in [1usize, 2, 3] {
            let mut g = seat3("sisay-legends-toolbox");
            perm(&mut g, P, "Thor, Guardian of Midgard");
            if necro {
                perm(&mut g, P, "Necropotence");
            }
            fill(&mut g, P, "Island", lib);
            life::lose_life(&mut g, Q, 2, Some(P), "burn", None).unwrap();
            let taken = if necro || lib > 2 { lib.min(2) } else { 0 };
            assert_eq!(g.player(P).library.len(), lib - taken, "Thor: {lib} cards, Necropotence {necro}");

            let mut g = seat3("sisay-legends-toolbox");
            let m = creature(&mut g, P, 1, 1);
            let eye = perm(&mut g, P, "Ophidian Eye");
            g.perm_mut(eye).attached = Some(m);
            if necro {
                perm(&mut g, P, "Necropotence");
            }
            fill(&mut g, P, "Island", lib);
            combat::resolve_combat(&mut g, P, &[m], Q, &[m]).unwrap();
            let drawn = usize::from(necro || lib > 1);
            assert_eq!(g.player(P).library.len(), lib - drawn, "Curiosity: {lib} cards, Necropotence {necro}");
        }
    }
}

// ================================================================== 6. where the punishers' trial is asked
/// a card's own play that costs 10 life
fn ten_life(g: &mut Game, p: PlayerId, _arg: i64) -> Res<bool> {
    life::lose_life(g, p, 10, Some(p), "life", None)?;
    Ok(true)
}

#[test]
fn a_play_beside_a_punisher_is_tried_as_it_is_made_not_as_it_is_listed() {
    let mut g = seat3("arzakon_retired");
    perm(&mut g, Q, "Sheoldred, the Apocalypse");
    g.player_mut(P).life = 10;
    let a = Action::Plan { f: ten_life, arg: 0 };
    assert!(!guards::kills_player(&g, P, &a), "not tried for every option listed");
    assert!(!act::perform(&mut g, P, &a).unwrap(), "and not made");
    assert_eq!(g.player(P).life, 10);
}

#[test]
fn a_modal_spell_keeps_its_other_modes_and_its_removal_mode_keeps_its_limit() {
    let mut g = seat3("cloud");
    let thalia = perm(&mut g, Q, "Thalia, Guardian of Thraben");
    // Misery Charm and Heartless Act are cast for what their other mode takes
    for name in ["Misery Charm", "Heartless Act"] {
        let c = card(&g, name);
        g.perm_mut(thalia).plus = 1;
        assert!(legal::perm_allowed(&g, P, c, thalia), "{name}");
    }
    g.perm_mut(thalia).plus = 0;
    // Valorous Stance's destroy mode does nothing to a small creature, and takes a large one
    let titan = perm(&mut g, Q, "Grave Titan");
    let c = card(&g, "Valorous Stance");
    for (m, dies) in [(thalia, false), (titan, true)] {
        let ctx = DslCtx { target: Some(m), ..DslCtx::default() };
        let sel = dsl::model::Sel { sel: Some("target".into()), ..Default::default() };
        let got = dsl::choose_target(&g, P, &sel, true, &ctx, None, Some(c));
        assert_eq!(got == Some(m), dies, "{}", g.perm(m).name);
    }
}
