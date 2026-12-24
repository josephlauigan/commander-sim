//! Second adversarial review of the unread-text check, the engine side: what held. By a reviewer who wrote none of it.
//! The open faults it found are in `card_text_second.rs`.
use sim_core::ai::brain;
use sim_core::control::Answer;
use sim_core::dsl;
use sim_core::engine::{life, stack, turn, values, zones};
use sim_core::human::{human, script::ScriptHuman};
use sim_core::ids::{PermId, PlayerId};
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
    for s in [P, Q] {
        let lib = card(&g, "Island");
        g.player_mut(s).library = vec![lib; 30];
        g.player_mut(s).hand.clear();
    }
    g.active = Some(P);
    g
}

fn says(name: &str, clause: &str) {
    static CACHE: OnceLock<serde_json::Value> = OnceLock::new();
    let c = CACHE.get_or_init(|| {
        serde_json::from_str(&std::fs::read_to_string(data_dir().join("scryfall_cache.json")).unwrap()).unwrap()
    });
    let text = c[name.to_lowercase()]["oracle_text"].as_str().unwrap_or_else(|| panic!("no text for {name}"));
    assert!(text.contains(clause), "{name} prints {text:?}, not {clause:?}");
}

/// a person at seat s who passes priority, says yes and picks the first choice holding `want` (else the first)
fn person(g: &mut Game, s: PlayerId, want: &'static str) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" || r.kind == "respond" {
            Answer::Action(serde_json::json!({"do":"pass"}))
        } else if r.choices.is_empty() {
            Answer::Yes
        } else {
            Answer::Pick(r.choices.iter().position(|c| !want.is_empty() && c.contains(want)).unwrap_or(0))
        }
    }));
    g.humans.add(s, h.clone());
    h
}

fn pool(g: &mut Game, p: PlayerId, mana: &str) {
    for c in mana.chars() {
        g.player_mut(p).pool.add(c, 1);
    }
}

fn library(g: &mut Game, p: PlayerId, names: &[&str]) {
    g.player_mut(p).library = names.iter().map(|n| card(g, n)).collect(); // the last is the top
}

fn cast_person(g: &mut Game, name: &str) {
    let c = hand(g, P, &[name])[0];
    assert_eq!(human::cast(g, P, c, "hand").unwrap(), None, "the person casts {name}");
    stack::settle_stack(g).unwrap();
}

fn names(g: &Game, ps: &[PermId]) -> Vec<String> {
    ps.iter().map(|&m| g.perm(m).name.to_string()).collect()
}

// ================================================================== reasons of the new "faulty" cards that are wrong
/// what a person's return spell brings back: (the choices asked, name, +1/+1 counters, tokens)
fn returned(spell: &str, want: &'static str) -> (usize, String, i32, usize) {
    let mut g = game();
    let h = person(&mut g, P, want);
    for n in ["Llanowar Elves", "Serra Angel", "Captain America, Living Legend"] {
        let c = card(&g, n);
        g.player_mut(P).gy.push(c);
    }
    pool(&mut g, P, "BBBBBWWWWW");
    cast_person(&mut g, spell);
    let (tokens, cards): (Vec<PermId>, Vec<PermId>) = g.player(P).perms.iter().partition(|&&m| g.perm(m).token);
    assert_eq!(cards.len(), 1, "{:?}", names(&g, &cards));
    (h.asked_kind("target").len(), g.perm(cards[0]).name.to_string(), g.perm(cards[0]).plus, tokens.len())
}

#[test]
fn lyra_gives_other_angels_her_bonus_and_loses_it_with_her_abilities() {
    says("Lyra Dawnbringer", "Other Angels you control get +1/+1 and have lifelink");
    let mut g = game();
    let lyra = perm(&mut g, P, "Lyra Dawnbringer");
    let (mine, theirs) = (perm(&mut g, P, "Serra Angel"), perm(&mut g, Q, "Serra Angel"));
    let made =
        zones::make_tokens(&mut g, P, zones::Tokens { types: vec!["angel"], ..zones::Tokens::new(1, 4) }).unwrap();
    let size = |g: &Game, m| (values::epow(g, m), values::etgh(g, m), dsl::has_kw(g, m, "lifelink"));
    let all = |g: &Game| [lyra, mine, theirs, made[0]].map(|m| size(g, m));
    assert_eq!(all(&g), [(5, 5, true), (5, 5, true), (4, 4, false), (5, 5, true)]);
    assert!(["flying", "first strike"].iter().all(|k| dsl::has_kw(&g, lyra, k)));
    sim_core::impls::rules::transform_away(&mut g, lyra, "elk").unwrap();
    assert_eq!(all(&g), [(3, 3, false), (4, 4, false), (4, 4, false), (4, 4, false)]);
}

/// "the card is picked for the person": Heroic Return's only reason, and one of Return Upon the Tide's two
#[test]
fn a_person_does_pick_the_creature_these_two_return() {
    for spell in ["Heroic Return", "Return Upon the Tide"] {
        says(spell, "Return target creature card from your graveyard to the battlefield");
        for want in ["Llanowar Elves", "Serra Angel"] {
            let (asked, name, ..) = returned(spell, want);
            assert_eq!((asked, name.as_str()), (1, want), "{spell}");
        }
    }
}

/// "the AI is offered it in neither main phase" (Demon), "the AI never activates it" (Behemoth): both are offered, at a
/// low value, as soon as the other enchantment is one the AI would give up
#[test]
fn the_ai_is_offered_the_demons_and_the_behemoths_sacrifice() {
    for name in ["Demon of Fate's Design", "Nyxborn Behemoth"] {
        let mut g = game();
        lands(&mut g, P, "Swamp", 4, false);
        lands(&mut g, P, "Forest", 4, false);
        perm(&mut g, P, name);
        perm(&mut g, P, "Ajani's Welcome");
        g.player_mut(P).hand.clear();
        for post in [false, true] {
            let labels: Vec<String> =
                brain::main_options(&mut g, P, post).unwrap().into_iter().map(|o| o.label).collect();
            assert!(labels.contains(&format!("{name} ability")), "after combat: {post}: {labels:?}");
        }
    }
}

/// control for the witness `a_person_may_use_every_planeswalker`: set up its way, a planeswalker with an entry in
/// `human::walkers` does offer all three, so the witness passes once its three planeswalkers have theirs
#[test]
fn a_listed_planeswalker_offers_a_person_each_ability() {
    for name in ["Karn Liberated", "Wrenn and Six"] {
        let mut g = game();
        person(&mut g, P, "");
        perm(&mut g, Q, "Wurmcoil Engine");
        let land = card(&g, "Forest");
        g.player_mut(P).gy.push(land);
        token(&mut g, P, 1);
        let m = perm(&mut g, P, name);
        g.perm_mut(m).loyalty = Some(20);
        assert_eq!(human::abilities_of(&mut g, P, m).unwrap().len(), 3, "{name}");
    }
}
