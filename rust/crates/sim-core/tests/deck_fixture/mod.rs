//! Historical lists for card-behaviour tests; owned deck updates must not change these positions.
#![allow(dead_code)]
use sim_core::export::RawDeck;
use sim_core::ids::PlayerId;
use sim_core::rng::Rng;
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
                "tymna_thrasios" => include_str!("arzakon.json"),
                "urdragon" => include_str!("urdragon.json"),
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
    g.active = original.active;
    g.step = original.step;
    for p in &mut g.players {
        p.turns = 1;
        p.life = life;
    }
    g
}
