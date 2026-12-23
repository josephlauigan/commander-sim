//! Open Oracle coverage regressions. Expectations are checked against data/scryfall_cache.json, never accepted
//! limits. Each ignored case asserts the rules-correct outcome and must fail when run with --ignored.

use sim_core::ai::{act, brain};
use sim_core::control::Answer;
use sim_core::engine::{mana, stack, zones};
use sim_core::hooks::Action;
use sim_core::human::{human, mana as human_mana, script::ScriptHuman};
use sim_core::ids::PlayerId;
use sim_core::settings::Profile;
use sim_core::state::Game;
use sim_core::testkit::*;
use std::sync::{Arc, OnceLock};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);

fn game() -> Game {
    let mut g = table(&["arzakon", "kraum-tymna-blue-breach-midrange"]);
    let mut settings = (*g.settings).clone();
    settings.profile = Profile::Loose;
    g.settings = Arc::new(settings);
    let lib = card(&g, "Island");
    g.player_mut(P).library = vec![lib; 20];
    g
}

fn oracle(name: &str) -> &'static serde_json::Value {
    static CACHE: OnceLock<serde_json::Value> = OnceLock::new();
    &CACHE.get_or_init(|| {
        serde_json::from_str(&std::fs::read_to_string(data_dir().join("scryfall_cache.json")).unwrap()).unwrap()
    })[name.to_lowercase()]
}

fn fund(g: &mut Game) {
    use sim_core::engine::pool::Kind;
    for (c, k) in "WUBRGC".chars().zip([Kind::W, Kind::U, Kind::B, Kind::R, Kind::G, Kind::C]) {
        g.player_mut(P).pool.add(c, 20);
        g.player_mut(P).mana.add(k, 20);
    }
}

fn person(g: &mut Game, want: &'static str) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" || r.kind == "respond" {
            Answer::Action(serde_json::json!({"do":"pass"}))
        } else if r.choices.is_empty() {
            Answer::Yes
        } else {
            Answer::Pick(
                r.choices
                    .iter()
                    .position(|s| !want.is_empty() && s.replace('−', "-").to_lowercase().contains(&want.to_lowercase()))
                    .unwrap_or(0),
            )
        }
    }));
    g.humans.add(P, h.clone());
    h
}

fn cast(g: &mut Game, name: &str, human: bool) {
    let c = hand(g, P, &[name])[0];
    if human {
        assert_eq!(human::cast(g, P, c, "hand").unwrap(), None);
    } else {
        assert!(brain::do_cast(g, P, c, None).unwrap(), "AI can cast {name}");
    }
    stack::settle_stack(g).unwrap();
}

fn whisper(human: bool) {
    assert!(oracle("Night's Whisper")["oracle_text"].as_str().unwrap().contains("lose 2 life"));
    let mut g = game();
    fund(&mut g);
    if human {
        person(&mut g, "");
    }
    cast(&mut g, "Night's Whisper", human);
    assert_eq!(g.player(P).hand.len(), 2, "the draw resolved");
    assert_eq!(g.player(P).life, 38, "the same spell loses two life");
}

fn cut_down(human: bool) {
    assert!(oracle("Cut Down")["oracle_text"].as_str().unwrap().contains("total power and toughness 5 or less"));
    let mut g = game();
    fund(&mut g);
    let big = perm(&mut g, Q, "Serra Angel");
    let c = hand(&mut g, P, &["Cut Down"])[0];
    if human {
        person(&mut g, "Serra Angel");
        // A rules-correct implementation may refuse the cast with no legal target.
        let _ = human::cast(&mut g, P, c, "hand").unwrap();
    } else {
        let opts = brain::main_options(&mut g, P, false).unwrap();
        if let Some(a) = opts.into_iter().find(|o| o.label.contains("Cut Down")).and_then(|o| o.act) {
            act::perform(&mut g, P, &a).unwrap();
        }
    }
    stack::settle_stack(&mut g).unwrap();
    assert!(g.perm(big).on_bf, "4 + 4 exceeds five, so Cut Down cannot destroy Serra Angel");
}

fn tirel(human: bool) {
    assert!(oracle("Elspeth Tirel")["oracle_text"].as_str().unwrap().contains("except for lands and tokens"));
    let mut g = game();
    let e = perm(&mut g, P, "Elspeth Tirel");
    g.perm_mut(e).loyalty = Some(5);
    let ring = perm(&mut g, Q, "Sol Ring");
    let keep = token(&mut g, Q, 2);
    let land = lands(&mut g, Q, "Island", 1, false)[0];
    if human {
        person(&mut g, "-5");
        let choices = human::abilities_of(&mut g, P, e).unwrap();
        assert!(!choices.is_empty(), "person is offered no loyalty ability at all (not +2, not -2, not -5)");
        assert!(
            choices.iter().any(|(s, _)| s.replace('−', "-").contains("-5")),
            "person must be offered -5: {:?}",
            choices.iter().map(|c| &c.0).collect::<Vec<_>>()
        );
        let i = g.player(P).perms.iter().position(|m| *m == e).unwrap();
        assert_eq!(human::apply(&mut g, P, &serde_json::json!({"do":"use","perm":i})).unwrap(), None);
    } else {
        // Choose the specific legal loyalty action; AI valuation of this board is a separate question.
        assert!(act::perform(&mut g, P, &Action::Loyalty { src: e, idx: 2 }).unwrap());
    }
    assert!(!g.perm(ring).on_bf, "-5 destroys the opposing nonland nontoken permanent");
    assert!(g.perm(keep).on_bf && g.player(Q).lands.contains(&land));
}

fn filter_land(name: &str, human: bool) {
    assert!(oracle(name)["oracle_text"].as_str().unwrap().contains("{1}, {T}: Add one mana of any color"));
    let mut g = game();
    let l = lands(&mut g, P, name, 1, false)[0];
    lands(&mut g, P, "Wastes", 1, false);
    if human {
        person(&mut g, "");
        let sources = human_mana::sources(&g, P);
        assert!(
            sources.iter().any(|s| s.name.contains(name) && s.colours.contains('U')),
            "filter must offer blue when another source pays the generic input: {sources:?}"
        );
    } else {
        assert!(mana::can_pay(&g, P, 0, "U", false), "filter and input land can pay one blue");
        mana::pay(&mut g, P, 0, "U", false).unwrap();
        assert!(g.perm(l).tapped);
    }
}

fn sanctum(human: bool) {
    assert!(oracle("Sanctum of Ugin")["oracle_text"].as_str().unwrap().contains("you may sacrifice this land"));
    let mut g = game();
    fund(&mut g);
    let s = lands(&mut g, P, "Sanctum of Ugin", 1, false)[0];
    let hit = card(&g, "Walking Ballista");
    g.player_mut(P).library = vec![hit];
    if human {
        person(&mut g, "Walking Ballista");
    }
    cast(&mut g, "All Is Dust", human);
    assert!(g.player(P).hand.contains(&hit), "a seven-mana colourless spell triggers the chosen search");
    assert!(!g.player(P).lands.contains(&s), "the land is sacrificed for the search");
}

fn snuff(human: bool) {
    assert!(oracle("Snuff Out")["oracle_text"].as_str().unwrap().contains("can't be regenerated"));
    let mut g = game();
    fund(&mut g);
    let victim = perm(&mut g, Q, "Serra Angel");
    g.player_mut(Q).regen_turn = Some(g.turn_stamp());
    if human {
        person(&mut g, "Serra Angel");
    }
    let c = hand(&mut g, P, &["Snuff Out"])[0];
    if human {
        assert_eq!(human::cast(&mut g, P, c, "hand").unwrap(), None);
    } else {
        assert!(brain::cast_removal(&mut g, P, c, &[victim], 0, Some("destroy")).unwrap());
    }
    assert!(!g.perm(victim).on_bf, "a regeneration shield cannot save Snuff Out's target");
}

fn atsushi(human: bool) {
    let mut g = game();
    assert!(oracle("Atsushi, the Blazing Sky")["oracle_text"].as_str().unwrap().contains("Exile the top two cards"));
    let a = perm(&mut g, P, "Atsushi, the Blazing Sky");
    if human {
        person(&mut g, "exile");
    }
    let cards = [card(&g, "Island"), card(&g, "Mountain")];
    g.player_mut(P).library = cards.to_vec();
    let before = g.player(P).hand.len();
    let treasure = g.player(P).treasures;
    zones::die(&mut g, a, "sac").unwrap();
    stack::settle_stack(&mut g).unwrap();
    // the other mode is legal for the AI, but then this test has seen nothing of the exile mode: it must not pass
    assert_eq!(g.player(P).treasures, treasure, "the Treasure mode was taken: the exile mode was not exercised");
    // a playable exiled card is in exile, or held in the hand marked in `impulse_long` until a later turn (the engine's
    // way; an `impulse` mark ends with this turn, too soon for "until the end of your next turn")
    let pl = g.player(P);
    let held: Vec<_> = cards
        .iter()
        .filter(|&&c| {
            pl.hand.contains(&c) && pl.impulse_long.iter().any(|&(x, u)| x == c && u > pl.turns && u < u32::MAX / 2)
        })
        .collect();
    assert_eq!(pl.hand.len(), before + held.len(), "impulse exile does not draw cards");
    assert!(
        cards.iter().all(|c| pl.exile.contains(c) || held.contains(&c)),
        "chosen exile mode exiles both cards, playable until the end of your next turn"
    );
}

macro_rules! open {
    ($test:ident, $reason:literal, $body:expr) => {
        #[test]
        #[ignore = $reason]
        fn $test() {
            $body
        }
    };
}

open!(whisper_ai, "card-text: Night's Whisper loses no life for AI, open", whisper(false));
open!(whisper_person, "card-text: Night's Whisper loses no life for a person, open", whisper(true));
open!(cut_down_ai, "card-text: Cut Down ignores total P/T for AI, open", cut_down(false));
open!(cut_down_person, "card-text: Cut Down offers an illegal target to a person, open", cut_down(true));
open!(tirel_ai, "card-text: Elspeth Tirel -5 destroys nothing, open", tirel(false));
open!(tirel_person, "card-text: a person is offered none of Elspeth Tirel's loyalty abilities, open", tirel(true));
open!(pylons_ai, "card-text: Conduit Pylons cannot filter for AI, open", filter_land("Conduit Pylons", false));
open!(pylons_person, "card-text: Conduit Pylons cannot filter for a person, open", filter_land("Conduit Pylons", true));
open!(crystal_grotto_ai, "card-text: Crystal Grotto cannot filter for AI, open", filter_land("Crystal Grotto", false));
open!(
    crystal_grotto_person,
    "card-text: Crystal Grotto cannot filter for a person, open",
    filter_land("Crystal Grotto", true)
);
open!(hidden_grotto_ai, "card-text: Hidden Grotto cannot filter for AI, open", filter_land("Hidden Grotto", false));
open!(
    hidden_grotto_person,
    "card-text: Hidden Grotto cannot filter for a person, open",
    filter_land("Hidden Grotto", true)
);
open!(
    surveillance_ai,
    "card-text: Surveillance Room cannot filter for AI, open",
    filter_land("Surveillance Room", false)
);
open!(
    surveillance_person,
    "card-text: Surveillance Room cannot filter for a person, open",
    filter_land("Surveillance Room", true)
);
open!(sanctum_ai, "card-text: Sanctum of Ugin does not search for AI, open", sanctum(false));
open!(sanctum_person, "card-text: Sanctum of Ugin does not offer its trigger to a person, open", sanctum(true));
open!(snuff_ai, "card-text: Snuff Out permits regeneration for AI, open", snuff(false));
open!(snuff_person, "card-text: Snuff Out permits regeneration for a person, open", snuff(true));
open!(atsushi_ai, "card-text: Atsushi draws rather than exiles for AI, open", atsushi(false));
open!(atsushi_person, "card-text: Atsushi draws rather than exiles for a person, open", atsushi(true));

fn printed_toughness(name: &str) {
    let g = game();
    let expected: i32 = oracle(name)["toughness"].as_str().unwrap().parse().unwrap();
    assert_eq!(g.db.get(card(&g, name)).tgh, expected, "{name}: printed toughness");
}

open!(
    eternal_witness_toughness,
    "card-text: Eternal Witness has wrong printed toughness, open",
    printed_toughness("Eternal Witness")
);
open!(
    merchant_toughness,
    "card-text: Gray Merchant has wrong printed toughness, open",
    printed_toughness("Gray Merchant of Asphodel")
);
open!(
    restoration_angel_toughness,
    "card-text: Restoration Angel has wrong printed toughness, open",
    printed_toughness("Restoration Angel")
);
open!(
    metamorph_toughness,
    "card-text: Phyrexian Metamorph has wrong printed toughness, open",
    printed_toughness("Phyrexian Metamorph")
);
open!(solitude_toughness, "card-text: Solitude has wrong printed toughness, open", printed_toughness("Solitude"));

fn printed_colour(name: &str, color: char) {
    assert!(oracle(name)["colors"].as_array().unwrap().iter().any(|v| v.as_str() == Some(&color.to_string())));
    let g = game();
    assert!(g.db.get(card(&g, name)).colors.has(color), "{name}: colour indicator / characteristic colour");
}
open!(pact_colour, "card-text: Pact of Negation has no blue colour, open", printed_colour("Pact of Negation", 'U'));
open!(profane_colour, "card-text: Profane Tutor has no black colour, open", printed_colour("Profane Tutor", 'B'));
open!(
    resurgent_colour,
    "card-text: Resurgent Belief has no white colour, open",
    printed_colour("Resurgent Belief", 'W')
);

open!(inventors_fair_legend_rule, "card-text: Inventors' Fair lacks legendary supertype tag, open", {
    assert!(oracle("Inventors' Fair")["type_line"].as_str().unwrap().contains("Legendary"));
    let mut g = game();
    lands(&mut g, P, "Inventors' Fair", 2, false);
    sim_core::engine::life::check_state(&mut g).unwrap();
    assert_eq!(g.player(P).lands.iter().filter(|&&m| g.perm(m).name == "Inventors' Fair").count(), 1);
});

fn hall_token(human: bool) {
    assert!(oracle("Hall of Echoes")["oracle_text"].as_str().unwrap().contains("target creature you control"));
    let mut g = game();
    fund(&mut g);
    let hall = lands(&mut g, P, "Hall of Echoes", 1, false)[0];
    let target = token(&mut g, P, 4);
    if human {
        person(&mut g, "");
    }
    assert!(
        sim_core::impls::hall_echoes::activate(&mut g, P, hall, target).unwrap(),
        "a creature token is a legal chosen target"
    );
    assert!(g.is_creature(hall));
}
open!(hall_token_ai, "card-text: Hall of Echoes rejects creature tokens for AI, open", hall_token(false));
open!(hall_token_person, "card-text: Hall of Echoes rejects a persons chosen creature token, open", hall_token(true));

open!(golem_incubator_affinity, "card-text: Mycosynth Golem affinity ignores an Incubator artifact, open", {
    assert!(oracle("Mycosynth Golem")["oracle_text"].as_str().unwrap().contains("Affinity for artifacts"));
    let mut g = game();
    g.player_mut(P).incubator = 1;
    let c = hand(&mut g, P, &["Mycosynth Golem"])[0];
    assert_eq!(mana::cost_of(&g, P, c).0, 10, "the existing untransformed Incubator is an artifact");
});

#[test]
fn confluence_at_one_life_person_is_legal() {
    assert!(oracle("Mana Confluence")["oracle_text"].as_str().unwrap().contains("Pay 1 life"));
    let mut g = game();
    g.player_mut(P).life = 1;
    lands(&mut g, P, "Mana Confluence", 1, false);
    person(&mut g, "");
    let sources = human_mana::sources(&g, P);
    assert!(
        sources.iter().any(|s| s.name.contains("Mana Confluence")),
        "paying your last life is legal even though state-based actions then make you lose: {sources:?}"
    );
    let source = sources.iter().find(|s| s.name.contains("Mana Confluence")).unwrap();
    assert_eq!(human_mana::tap(&mut g, P, source.id as i64, Some('U')).unwrap(), None);
    assert_eq!(g.player(P).life, 0, "the mana ability pays the last life");
}

fn sculpting_steel_token(human: bool) {
    assert!(oracle("Sculpting Steel")["oracle_text"].as_str().unwrap().contains("copy of any artifact"));
    let mut g = game();
    fund(&mut g);
    zones::make_tokens(&mut g, P, zones::Tokens { types: vec!["artifact"], ..zones::Tokens::new(1, 3) }).unwrap();
    if human {
        person(&mut g, "Token");
    }
    cast(&mut g, "Sculpting Steel", human);
    let c = card(&g, "Sculpting Steel");
    let copy = g
        .player(P)
        .perms
        .iter()
        .copied()
        .find(|&m| !g.perm(m).token && g.perm(m).phys.or(g.perm(m).cd) == Some(c))
        .expect("Sculpting Steel entered");
    assert!(g.is_creature(copy), "the only other artifact is a creature token and can be copied");
    assert_eq!(sim_core::engine::values::epow(&g, copy), 3);
}
open!(
    sculpting_steel_token_ai,
    "card-text: Sculpting Steel cannot copy artifact tokens for AI, open",
    sculpting_steel_token(false)
);
open!(
    sculpting_steel_token_person,
    "card-text: Sculpting Steel cannot copy a persons artifact token, open",
    sculpting_steel_token(true)
);

#[test]
fn cavern_note_is_stale_the_uncounterable_clause_is_modelled() {
    assert!(oracle("Cavern of Souls")["oracle_text"].as_str().unwrap().contains("that spell can't be countered"));
    let mut g = game();
    let cavern = lands(&mut g, P, "Cavern of Souls", 1, false)[0];
    g.perm_mut(cavern).data.set(sim_core::state::DataKey::Ctype, sim_core::state::Val::Str("human"));
    let c = card(&g, "Mother of Runes");
    assert!(g.db.get(c).has_subtype("human"));
    g.pay_for = Some(c);
    assert!(mana::pay(&mut g, P, 0, "W", false).unwrap());
    g.pay_for = None;
    assert!(stack::mistrised(&g, c), "Cavern's own coloured mana grants uncounterability");
}
