//! Shared helpers for the session tests: the engine, and a driver that plays a person's side with simple answers.

#![allow(dead_code)]

use practice::session::{Options, Session};
use serde_json::{Value, json};
use sim_core::run::Engine;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

pub fn engine() -> Arc<Engine> {
    static E: OnceLock<Arc<Engine>> = OnceLock::new();
    E.get_or_init(|| {
        let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        Arc::new(Engine::load(&data).expect("load the card data"))
    })
    .clone()
}

/// Explicit two-seat metadata for the Cali regression tests, independent of the owned deck formats.
pub fn cali_engine() -> Arc<Engine> {
    static E: OnceLock<Arc<Engine>> = OnceLock::new();
    E.get_or_init(|| {
        let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let mut e = Engine::load(&data).expect("load the card data");
        e.decks.get_mut("tymna_esior").unwrap().format = Some("cali".into());
        Arc::new(e)
    })
    .clone()
}

pub fn opts(ai: &str) -> Options {
    let mut o = Options::new(engine(), "molecule_man", "t1");
    o.seed = Some(4242);
    o.ai = ai.into();
    o.views = true;
    o.compare = true;
    o.max_rounds = 6;
    o
}

/// the answer a simple player gives to a request: keep, pass, no attack, the first choice
pub fn simple_answer(req: &Value) -> Value {
    match req["kind"].as_str().unwrap_or("") {
        "priority" => json!({"do": "pass"}),
        "attack" => json!([]),
        "mulligan" => json!(0),
        _ => json!(0),
    }
}

/// Play the session's event stream until the game is over (or an error): answers each request with `policy`.
/// Returns every event seen. Panics after `limit`.
pub fn drive(
    s: &Arc<Session>,
    mut cursor: u64,
    limit: Duration,
    policy: &dyn Fn(&Value, usize) -> Option<Value>,
) -> (u64, Vec<Value>) {
    let end = Instant::now() + limit;
    let mut all = vec![];
    let mut asked = 0;
    loop {
        assert!(
            Instant::now() < end,
            "the game didn't finish in time; last events: {:?}",
            &all[all.len().saturating_sub(5)..]
        );
        let (c, evs) = s.events_after(cursor, Duration::from_millis(200));
        cursor = c;
        for ev in evs {
            match ev["kind"].as_str().unwrap_or("") {
                "request" => {
                    let seat = ev["seat"].as_str().unwrap().to_string();
                    asked += 1;
                    let a = policy(&ev["request"], asked).unwrap_or_else(|| simple_answer(&ev["request"]));
                    all.push(ev);
                    s.answer(&seat, &a);
                }
                "over" | "error" => {
                    let done = true;
                    all.push(ev);
                    if done {
                        return (cursor, all);
                    }
                }
                _ => all.push(ev),
            }
        }
    }
}

pub fn over(evs: &[Value]) -> &Value {
    evs.last().filter(|e| e["kind"] == "over").unwrap_or_else(|| panic!("no over event; last: {:?}", evs.last()))
}

pub fn kinds(evs: &[Value]) -> Vec<String> {
    evs.iter().map(|e| e["kind"].as_str().unwrap_or("?").to_string()).collect()
}

/// Hold the real game thread in an existing card-code extension point, after its opening answers are on record.
/// Unlike holding the tape, reaching this gate proves the engine cannot exit before the test releases it.
pub fn blocked_thread(mut o: Options) -> (Arc<Session>, std::sync::mpsc::Sender<()>) {
    use sim_core::hooks::Registry;
    use std::sync::mpsc::{Receiver, Sender, channel};
    use std::sync::{Mutex, Weak};
    struct Gate {
        session: Weak<Session>,
        at: Sender<()>,
        go: Receiver<()>,
    }
    static GATES: OnceLock<Mutex<std::collections::HashMap<usize, Gate>>> = OnceLock::new();
    fn options_gate(
        g: &mut sim_core::state::Game,
        _: sim_core::ids::CardId,
        _: sim_core::ids::PlayerId,
        _: Option<bool>,
    ) -> sim_core::flow::Res<Vec<sim_core::hooks::Opt>> {
        let key = Arc::as_ptr(&g.registry) as usize;
        let gate = {
            let mut gates = GATES.get().unwrap().lock().unwrap();
            if gates.get(&key).and_then(|gate| gate.session.upgrade()).is_some_and(|s| s.answers_len() > 0) {
                gates.remove(&key)
            } else {
                None
            }
        };
        if let Some(gate) = gate {
            gate.at.send(()).unwrap();
            gate.go.recv_timeout(Duration::from_secs(120)).unwrap();
        }
        Ok(vec![])
    }
    let base = o.engine.clone();
    let mut registry = Registry::new(&base.db);
    registry.token_pt = base.registry.token_pt.clone();
    registry.creature_pt = base.registry.creature_pt.clone();
    for card in base.db.iter() {
        if let Some(imp) = base.registry.get(card.id) {
            registry.on(&base.db, &card.name, *imp).unwrap();
        }
        registry.card(&base.db, &card.name).unwrap().hand_options = Some(options_gate);
    }
    let registry = Arc::new(registry);
    let key = Arc::as_ptr(&registry) as usize;
    o.engine =
        Arc::new(Engine { db: base.db.clone(), registry, decks: base.decks.clone(), formats: base.formats.clone() });
    o.compare = false;
    let s = Session::new(o).unwrap();
    let (at, reached) = channel();
    let (go, release) = channel();
    GATES
        .get_or_init(Default::default)
        .lock()
        .unwrap()
        .insert(key, Gate { session: Arc::downgrade(&s), at, go: release });
    s.start();
    let mut cursor = 0;
    let mut tries = 0;
    let end = Instant::now() + Duration::from_secs(30);
    loop {
        if reached.try_recv().is_ok() {
            break;
        }
        assert!(Instant::now() < end, "the game never reached its thread gate");
        let (next, evs) = s.events_after(cursor, Duration::from_millis(5));
        cursor = next;
        for ev in evs {
            assert!(!matches!(ev["kind"].as_str(), Some("over" | "error")), "{ev}");
            if ev["kind"] == "request" {
                let req = &ev["request"];
                // A hand-action attempt reaches the installed callback even at a table without AI seats.
                // The callback returns no action after release; the cancelled engine then exits normally.
                let hand = req["data"]["view"]["players"]
                    .as_array()
                    .and_then(|ps| ps.iter().find(|p| p["you"] == true))
                    .and_then(|p| p["hand_land"].as_array());
                // A land with its own hand ability (Otawara's channel) is refused before the callback: try each land in turn.
                let lands: Vec<usize> =
                    hand.into_iter().flatten().enumerate().filter(|(_, v)| *v == true).map(|(i, _)| i).collect();
                let answer = if req["kind"] == "priority" && !lands.is_empty() {
                    tries += 1;
                    json!({"do":"cast", "card":lands[(tries - 1) % lands.len()]})
                } else {
                    simple_answer(req)
                };
                s.answer(ev["seat"].as_str().unwrap(), &answer);
            }
        }
    }
    assert!(s.answers_len() > 0);
    (s, go)
}
