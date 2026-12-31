//! Historical lists for card-behaviour tests; owned deck updates must not change these positions.
#![allow(dead_code)]
use sim_core::engine::turn::{Seat, run_rounds, setup_game};
use sim_core::export::RawDeck;
use sim_core::format::{Rules, TableAi};
use sim_core::ids::PlayerId;
use sim_core::rng::Rng;
use sim_core::settings::{AiMode, Profile, Settings};
use sim_core::state::{Game, Player};
use sim_core::sym::intern;
use sim_core::testkit;
use std::sync::Arc;

pub fn table(keys: &[&str]) -> Game {
    table_with(keys, 1, 40)
}

pub fn table_with(keys: &[&str], seed: u64, life: i32) -> Game {
    let original = testkit::table_with(keys, seed, life);
    let players = keys
        .iter()
        .enumerate()
        .map(|(i, &key)| {
            let text = match key {
                "tymna_esior" => include_str!("arzakon.json"),
                "scion_dragons_retired" => include_str!("scion.json"),
                _ => return testkit::seat(&original.db, i, key, seed),
            };
            let d: RawDeck = serde_json::from_str(text).unwrap();
            let cards = d.cards.iter().map(|n| original.db.id(n).unwrap()).collect::<Arc<[_]>>();
            let mut p = Player::new(
                PlayerId(i as u8),
                intern(key),
                intern(&d.name),
                testkit::ident(&original.db, &d),
                original.db.id(&d.commander).unwrap(),
                cards,
            );
            Rng::named(&format!("lib:{seed}:{key}")).shuffle(&mut p.library);
            p
        })
        .collect();
    let mut g = Game::new(original.db, original.registry, original.settings, players, original.rng);
    g.round = original.round;
    g.turn_round = original.turn_round; // (testkit's table stands in the first seat's turn of this round)
    g.active = original.active;
    g.step = original.step;
    for p in &mut g.players {
        p.turns = 1;
        p.life = life;
    }
    g
}

/// the frozen list for a key the fixture overrides, else None
fn frozen(key: &str) -> Option<RawDeck> {
    let text = match key {
        "tymna_esior" => include_str!("arzakon.json"),
        "scion_dragons_retired" => include_str!("scion.json"),
        _ => return None,
    };
    Some(serde_json::from_str(text).unwrap())
}

/// `testkit::seat_spec` with the frozen lists for the keys the fixture overrides
pub fn seat_spec(key: &str) -> Seat {
    let Some(d) = frozen(key) else { return testkit::seat_spec(key) };
    let db = testkit::db();
    Seat {
        key: intern(key),
        name: intern(&d.name),
        commander: db.id(&d.commander).unwrap(),
        commander2: d.commander2.as_ref().map(|n| db.id(n).unwrap()),
        ident: testkit::ident(&db, &d),
        cards: d.cards.iter().map(|n| db.id(n).unwrap()).collect(),
    }
}

/// `testkit::play_in` (a whole game, up to 20 rounds) with the frozen lists for the keys the fixture overrides
pub fn play_in(keys: &[&str], seed: u64, trace: bool, ai: AiMode, rules: Rules) -> Game {
    let seats: Vec<_> = keys.iter().map(|k| seat_spec(k)).collect();
    let mut settings = Settings::new(Profile::Loose, ai, 1.0);
    settings.rules = rules;
    settings.table = TableAi::COMMANDER;
    let mut g = setup_game(testkit::db(), testkit::registry(), Arc::new(settings), seed, &seats, trace);
    run_rounds(&mut g, 20);
    g
}
