//! Nothing asked of a game that a rewind, a Quit or a new game has replaced reaches what took its place: an answer, a
//! hint, a proposal. The hub is driven with real sessions behind a factory that holds them where the test wants (the
//! pump before it reads, a call on its way in or out), so each order is made to happen rather than hoped for.

mod common;
#[path = "session_common/mod.rs"]
mod sess;

use practice::images::Images;
use practice::server::api::{Info, SessionApi, SessionFactory};
use practice::server::hub::Hub;
use practice::session::api_impl::SessionHandle;
use practice::session::{MY_DECKS, Options, Session};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(120);
const ANSWERED: &str = "That decision has already been answered.";
const BUSY: &str = "The game is busy; try again in a moment.";

// ------------------------------------------------------------------------------------------------ the gates

/// one call waits: it says it is there, and goes on when the test lets it
struct Gate {
    there: Sender<()>,
    go: Receiver<()>,
}

type Slot = Mutex<Option<Gate>>;

fn pass(g: &Slot) {
    let waiting = g.lock().unwrap().take(); // (the lock is not held while waiting)
    if let Some(g) = waiting {
        g.there.send(()).unwrap();
        g.go.recv_timeout(WAIT).unwrap();
    }
}

fn gate(g: &Slot) -> (Receiver<()>, Sender<()>) {
    let (there, at) = channel();
    let (go, wait) = channel();
    *g.lock().unwrap() = Some(Gate { there, go: wait });
    (at, go)
}

#[derive(Default)]
struct Gates {
    /// while set, the pump gets nothing more from the session
    held: Mutex<bool>,
    released: Condvar,
    answer: Slot,
    undo: Slot,
    hint: Slot,
}

impl Gates {
    fn hold_pump(&self) {
        *self.held.lock().unwrap() = true;
    }
    fn release_pump(&self) {
        *self.held.lock().unwrap() = false;
        self.released.notify_all();
    }
}

/// a real session, with the gates in front of it
struct Gated {
    inner: SessionHandle,
    gates: Arc<Gates>,
}

impl SessionApi for Gated {
    fn info(&self) -> Info {
        self.inner.info()
    }
    fn autopass_of(&self, seat: &str) -> String {
        self.inner.autopass_of(seat)
    }
    fn events_after(&self, cursor: u64, timeout: Duration) -> (u64, Vec<Value>) {
        let r = self.inner.events_after(cursor, timeout);
        let mut held = self.gates.held.lock().unwrap();
        while *held {
            held = self.gates.released.wait(held).unwrap();
        }
        r
    }
    fn start(&self) {
        self.inner.start();
    }
    fn answer(&self, seat: &str, value: Value) {
        pass(&self.gates.answer);
        self.inner.answer(seat, value);
    }
    fn answer_ask(&self, seat: &str, ask: u64, value: Value) -> bool {
        pass(&self.gates.answer);
        self.inner.answer_ask(seat, ask, value)
    }
    fn generation(&self) -> u64 {
        self.inner.generation()
    }
    fn busy(&self) -> bool {
        self.inner.busy()
    }
    fn undo(&self, n: i64, seat: &str) -> Option<String> {
        pass(&self.gates.undo);
        self.inner.undo(n, seat)
    }
    fn try_it(&self, n: &Value, seat: &str) -> Option<String> {
        self.inner.try_it(n, seat)
    }
    fn undo_point(&self, n: i64, seat: &str) -> Option<usize> {
        self.inner.undo_point(n, seat)
    }
    fn answer_seats(&self) -> Vec<String> {
        self.inner.answer_seats()
    }
    fn has_try_entry(&self, n: &Value, seat: &str) -> bool {
        self.inner.has_try_entry(n, seat)
    }
    fn set_autopass(&self, seat: &str, mode: &Value) -> Option<String> {
        self.inner.set_autopass(seat, mode)
    }
    fn hint(&self, seat: &str) -> Result<Value, String> {
        let r = self.inner.hint(seat);
        pass(&self.gates.hint);
        r
    }
    fn review(&self, seat: &str) -> Result<Value, String> {
        self.inner.review(seat)
    }
    fn saved(&self, wait: Option<Duration>) -> Result<Value, String> {
        self.inner.saved(wait)
    }
    fn close(&self, join: Duration) {
        self.inner.close(join);
    }
}

#[derive(Default)]
struct Factory {
    gates: Arc<Gates>,
    made: Mutex<Vec<Arc<Session>>>,
}

/// two people at a two-seat table (nobody else plays)
fn pair() -> (String, String) {
    let e = sess::cali_engine();
    let deck = MY_DECKS.iter().find(|k| e.format_of(k).seats == 2).expect("a 2-seat deck").to_string();
    let fmt = e.format_of(&deck).key.clone();
    let guest = MY_DECKS.iter().find(|k| **k != deck && e.admits(k, &fmt).is_ok()).expect("a guest").to_string();
    (deck, guest)
}

fn options(two: bool, compare: bool) -> Options {
    let mut o = if two {
        let (deck, guest) = pair();
        let mut o = Options::new(sess::cali_engine(), &deck, "");
        o.partner = Some(guest);
        o
    } else {
        Options::new(sess::engine(), "jin_gitaxias", "t1")
    };
    o.seed = Some(4242);
    o.ai = "adaptive".into();
    o.views = true;
    o.compare = compare;
    o.max_rounds = 6;
    o
}

impl SessionFactory for Factory {
    fn new_session(&self, opts: &Value) -> Result<Arc<dyn SessionApi>, String> {
        let s = Session::new(options(opts["two_people"] == true, opts["tools"]["compare"] == true))?;
        self.made.lock().unwrap().push(s.clone());
        Ok(Arc::new(Gated { inner: SessionHandle(s), gates: self.gates.clone() }))
    }
    fn check_two(&self, _: &Value, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn load_session(&self, data: &Value, compare: bool) -> Result<Arc<dyn SessionApi>, String> {
        let s = Session::load(sess::engine(), data, true, compare)?;
        self.made.lock().unwrap().push(s.clone());
        Ok(Arc::new(Gated { inner: SessionHandle(s), gates: self.gates.clone() }))
    }
    fn card_names(&self, _: &Info) -> Vec<String> {
        vec![]
    }
}

// ------------------------------------------------------------------------------------------------ a table

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn until(what: &str, mut cond: impl FnMut() -> bool) {
    let end = Instant::now() + WAIT;
    while !cond() {
        assert!(Instant::now() < end, "timed out: {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

struct Table {
    h: Arc<Hub>,
    f: Arc<Factory>,
    seats: Vec<String>,
    played: Vec<(String, i64)>,
    _dir: Scratch,
}

impl Drop for Table {
    fn drop(&mut self) {
        self.f.gates.release_pump();
        self.h.shutdown();
    }
}

fn hub() -> Table {
    static N: AtomicUsize = AtomicUsize::new(0);
    let f = Arc::new(Factory::default());
    let dir = std::env::temp_dir().join(format!(
        "practice-stale-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("images")).unwrap();
    let h = Hub::new(true, false, dir.join("saves"), Images::new(dir.join("images")), f.clone());
    Table { h, f, seats: vec![], played: vec![], _dir: Scratch(dir) }
}

fn table(two: bool, compare: bool) -> Table {
    let mut t = hub();
    let opts = json!({"two_people": two, "images": false, "tools": {"compare": compare}});
    let (seats, tokens) = if two {
        let (a, b) = pair();
        (vec![a.clone(), b.clone()], HashMap::from([("a".to_string(), a), ("b".to_string(), b)]))
    } else {
        (vec!["jin_gitaxias".to_string()], HashMap::from([("a".to_string(), "jin_gitaxias".to_string())]))
    };
    t.seats = seats;
    t.h.new_game(&opts, None, tokens).unwrap();
    t
}

impl Table {
    fn session(&self) -> Arc<Session> {
        self.f.made.lock().unwrap().last().unwrap().clone()
    }
    fn other(&self, seat: &str) -> String {
        self.seats.iter().find(|s| *s != seat).unwrap().clone()
    }
    /// the seat asked now and its request event, once one with an id after `after` is waiting
    fn asked_after(&self, after: u64) -> (String, Value) {
        let mut got = None;
        until("a decision is waiting", || {
            got = self.seats.iter().find_map(|s| {
                self.h.pending_of(s).filter(|p| p["id"].as_u64().unwrap() > after).map(|p| (s.clone(), p))
            });
            got.is_some()
        });
        got.unwrap()
    }
    fn asked(&self) -> (String, Value) {
        self.asked_after(0)
    }
    /// answer the waiting decision as the test bot would; the next one
    fn play_one(&mut self) -> (String, Value) {
        let (seat, p) = self.asked();
        let mut ev = p.clone();
        ev["view"] = p["views"][&seat].clone();
        let a = common::bot(&ev, &mut self.played);
        assert_eq!(self.h.answer(Some(&seat), &p["id"], a), None);
        self.asked_after(p["id"].as_u64().unwrap())
    }
    fn history(&self) -> Vec<Value> {
        self.h.events_after(0, Duration::from_millis(1))
    }
    /// the reset of a rewind has been read by the pump, and a decision is waiting after it
    fn after_reset(&self) -> (String, Value) {
        let mut reset = 0;
        until("the pump reads the reset", || {
            reset = self.history().iter().find(|e| e["kind"] == "reset").map_or(0, |e| e["id"].as_u64().unwrap());
            reset > 0
        });
        self.asked_after(reset)
    }
}

/// the answer given to a decision that a rewind has taken back is refused, and the game that replaced it still waits
/// for its own
fn refused_and_still_waiting(t: &Table, seat: &str, stale: &Value) {
    let answer = if stale["request"]["kind"] == "priority" { json!({"do": "pass"}) } else { json!(0) };
    assert_eq!(t.h.answer(Some(seat), &stale["id"], answer).as_deref(), Some(ANSWERED));
    let s = t.session();
    t.f.gates.release_pump();
    let (asked, p) = t.after_reset();
    assert!(!t.history().iter().any(|e| e["kind"] == "decided"), "nothing was answered since the rewind");
    let before = s.answers_len();
    // the decision it waits on takes an answer as ever
    let mut ev = p.clone();
    ev["view"] = p["views"][&asked].clone();
    let a = common::bot(&ev, &mut vec![]);
    assert_eq!(t.h.answer(Some(&asked), &p["id"], a), None);
    t.asked_after(p["id"].as_u64().unwrap());
    assert_eq!(s.answers_len(), before + 1, "one answer, the one just given");
}

// ------------------------------------------------------------------------------------------------ answers

#[test]
fn a_stale_answer_after_a_one_person_undo_is_refused() {
    let mut t = table(false, false);
    let (seat, _) = t.asked();
    let (_, stale) = t.play_one();
    t.f.gates.hold_pump();
    assert_eq!(t.h.undo(1, Some(&seat)), None);
    refused_and_still_waiting(&t, &seat, &stale);
}

#[test]
fn a_stale_answer_after_an_approved_undo_is_refused() {
    let mut t = table(true, false);
    // both keep their hands: each has something on record
    t.play_one();
    let (seat, stale) = t.play_one();
    let asker = t.other(&seat);
    assert_eq!(t.h.request_rewind(&asker, "undo", &json!(1)).0, None);
    let proposal = t.h.state(Some(&seat), false)["proposal"].clone();
    t.f.gates.hold_pump();
    assert_eq!(t.h.approve(Some(&seat), &proposal["id"], true), None);
    refused_and_still_waiting(&t, &seat, &stale);
}

#[test]
fn a_stale_answer_after_a_try_it_is_refused() {
    let mut t = table(false, true);
    let (seat, _) = t.asked();
    let mut n = None;
    for _ in 0..400 {
        t.play_one();
        let s = t.session();
        until("the comparisons so far", || s.shadows[&seat].pending() == 0);
        n = (0..s.answers_len()).find(|&i| s.try_entry(&json!(i), &seat).is_some());
        if n.is_some() {
            break;
        }
    }
    let n = n.expect("a decision the AI compared");
    let (_, stale) = t.asked();
    t.f.gates.hold_pump();
    assert_eq!(t.h.request_rewind(&seat, "tryit", &json!(n)).0, None);
    refused_and_still_waiting(&t, &seat, &stale);
}

/// the hub has accepted the answer (the decision was the waiting one) and it reaches the session after the rewind
#[test]
fn an_answer_on_its_way_when_the_game_is_rewound_reaches_no_other_decision() {
    let mut t = table(false, false);
    let (seat, _) = t.asked();
    let (_, p) = t.play_one();
    let s = t.session();
    let (at, go) = gate(&t.f.gates.answer);
    let (h, id, who) = (t.h.clone(), p["id"].clone(), seat.clone());
    let answering = std::thread::spawn(move || h.answer(Some(&who), &id, json!({"do": "pass"})));
    at.recv_timeout(WAIT).unwrap();
    assert_eq!(s.undo(1, &seat), None);
    go.send(()).unwrap();
    assert_eq!(answering.join().unwrap().as_deref(), Some(ANSWERED));
    t.after_reset();
    assert_eq!(s.answers_len(), 0, "the game before the undone answer still waits for its own");
}

/// a session takes one answer for a decision: a second is not held back for the next one
#[test]
fn a_session_answers_only_the_decision_that_is_waiting() {
    let s = Session::new(options(false, false)).unwrap();
    s.start();
    let mut cursor = 0;
    let mut next = || {
        let end = Instant::now() + WAIT;
        loop {
            assert!(Instant::now() < end, "a decision");
            let (c, evs) = s.events_after(cursor, Duration::from_millis(100));
            cursor = c;
            if let Some(e) = evs.into_iter().find(|e| e["kind"] == "request") {
                return e;
            }
        }
    };
    next();
    s.answer("jin_gitaxias", &json!(0));
    s.answer("jin_gitaxias", &json!(0));
    s.answer("jin_gitaxias", &json!(0));
    next();
    s.close(WAIT);
    assert_eq!(s.answers_len(), 1);
}

// ------------------------------------------------------------------------------------------------ hint and proposal

#[test]
fn a_hint_worked_out_for_a_game_since_rewound_is_not_given() {
    let mut t = table(false, false);
    let (seat, _) = t.asked();
    t.play_one();
    let s = t.session();
    let (at, go) = gate(&t.f.gates.hint);
    let (h, who) = (t.h.clone(), seat.clone());
    let hinting = std::thread::spawn(move || h.hint(Some(&who)));
    at.recv_timeout(WAIT).unwrap();
    assert_eq!(s.undo(1, &seat), None);
    go.send(()).unwrap();
    assert_eq!(hinting.join().unwrap(), Err("There is no decision waiting for you.".into()));
}

/// a hint that arrives after its decision was answered in the ordinary way is given as before
#[test]
fn a_hint_overtaken_by_its_own_answer_is_still_given() {
    let mut t = table(false, false);
    let (seat, _) = t.asked();
    t.play_one();
    let (at, go) = gate(&t.f.gates.hint);
    let (h, who) = (t.h.clone(), seat.clone());
    let hinting = std::thread::spawn(move || h.hint(Some(&who)));
    at.recv_timeout(WAIT).unwrap();
    t.play_one();
    go.send(()).unwrap();
    assert!(hinting.join().unwrap().is_ok());
}

#[test]
fn a_request_made_after_an_undo_outlives_the_late_read_of_its_reset() {
    let mut t = table(true, false);
    t.play_one();
    let (seat, _) = t.play_one();
    let asker = t.other(&seat);
    assert_eq!(t.h.request_rewind(&asker, "undo", &json!(1)).0, None);
    let first = t.h.state(Some(&seat), false)["proposal"].clone();
    t.f.gates.hold_pump();
    assert_eq!(t.h.approve(Some(&seat), &first["id"], true), None);
    until("the replay is over", || t.h.request_rewind(&seat, "undo", &json!(1)).0.as_deref() != Some(BUSY));
    let second = t.h.state(Some(&asker), false)["proposal"].clone();
    assert!(second.is_object(), "the other person is asked");
    t.f.gates.release_pump();
    t.after_reset();
    assert_eq!(t.h.state(Some(&asker), false)["proposal"], second, "the request still stands");
    let shown = t.history().iter().any(|e| e["kind"] == "proposal" && e["proposal"]["id"] == second["id"]);
    assert!(shown, "and the page that was not yet told is told after the reset");
}

#[test]
fn no_request_is_taken_while_an_approved_undo_is_under_way() {
    let mut t = table(true, false);
    t.play_one();
    let (seat, _) = t.play_one();
    let asker = t.other(&seat);
    assert_eq!(t.h.request_rewind(&asker, "undo", &json!(1)).0, None);
    let first = t.h.state(Some(&seat), false)["proposal"].clone();
    let (at, go) = gate(&t.f.gates.undo);
    let (h, who, id) = (t.h.clone(), seat.clone(), first["id"].clone());
    let approving = std::thread::spawn(move || h.approve(Some(&who), &id, true));
    at.recv_timeout(WAIT).unwrap();
    let (why, asked) = t.h.request_rewind(&seat, "undo", &json!(1));
    go.send(()).unwrap();
    assert_eq!(approving.join().unwrap(), None);
    assert_eq!((why.as_deref(), asked), (Some(BUSY), None));
}

#[test]
fn an_approval_overtaken_by_a_new_game_says_so_and_nothing_in_the_new_game() {
    let mut t = table(true, false);
    t.play_one();
    let (seat, _) = t.play_one();
    let asker = t.other(&seat);
    assert_eq!(t.h.request_rewind(&asker, "undo", &json!(1)).0, None);
    let first = t.h.state(Some(&seat), false)["proposal"].clone();
    let (at, go) = gate(&t.f.gates.undo);
    let (h, who, id) = (t.h.clone(), seat.clone(), first["id"].clone());
    let approving = std::thread::spawn(move || h.approve(Some(&who), &id, true));
    at.recv_timeout(WAIT).unwrap();
    t.h.new_game(&json!({"two_people": true, "images": false}), None, HashMap::new()).unwrap();
    go.send(()).unwrap();
    assert_eq!(approving.join().unwrap().as_deref(), Some("There is no game running."));
    assert!(!t.history().iter().any(|e| e["kind"] == "declined"));
}

// ------------------------------------------------------------------------------------------------ while answers replay

/// a saved game of one person with `n` answers on record
fn a_save(n: usize) -> Value {
    let mut t = table(false, false);
    for _ in 0..n {
        t.play_one();
    }
    let v = t.session().saved();
    assert_eq!(v["answers"].as_array().unwrap().len(), n);
    v
}

fn loaded(v: &Value) -> Arc<Session> {
    Session::load(sess::engine(), v, true, false).unwrap()
}

/// run a loaded game until it has asked for a decision; returns its events
fn run(s: &Arc<Session>) -> Vec<Value> {
    s.start();
    let (mut cursor, mut all) = (0, vec![]);
    until("the replay catches up", || {
        let (c, evs) = s.events_after(cursor, Duration::from_millis(100));
        cursor = c;
        all.extend(evs);
        all.iter().any(|e| e["kind"] == "request")
    });
    all
}

#[test]
fn a_save_made_while_answers_replay_keeps_them_all() {
    let v = a_save(3);
    let s = loaded(&v);
    assert_eq!(s.saved()["answers"], v["answers"]);
}

#[test]
fn auto_pass_changed_while_answers_replay_applies_after_them() {
    let v = a_save(3);
    let s = loaded(&v);
    assert_eq!(s.set_autopass("jin_gitaxias", "all"), None);
    run(&s);
    assert_eq!(s.autopass_at("jin_gitaxias", Some(3)), "respond", "the replayed decisions had the old setting");
    assert_eq!(s.autopass_at("jin_gitaxias", Some(4)), "all");
    s.close(WAIT);
}

#[test]
fn auto_pass_changed_before_a_replay_that_goes_another_way_applies_where_it_did() {
    // two people, the save's answers said to be the other one's: the replay stops at the first and the game goes on live
    let mut t = table(true, false);
    for _ in 0..4 {
        t.play_one();
    }
    let (deck, guest) = pair();
    let mut v = t.session().saved();
    for x in v["answer_seats"].as_array_mut().unwrap() {
        *x = if *x == json!(deck) { json!(guest) } else { json!(deck) };
    }
    let s = Session::load(sess::cali_engine(), &v, true, false).unwrap();
    assert_eq!(s.set_autopass(&deck, "all"), None);
    let evs = run(&s);
    assert!(evs.iter().any(|e| e["kind"] == "warn"), "the replay went another way");
    assert_eq!(s.autopass_at(&deck, Some(s.answers_len() + 1)), "all", "from the decision after this one");
    s.close(WAIT);
}

#[test]
fn no_undo_while_answers_replay() {
    let v = a_save(3);
    let s = loaded(&v);
    assert_eq!(s.undo(1, "jin_gitaxias").as_deref(), Some(BUSY));
    run(&s);
    assert_eq!(s.answers_len(), 3, "the replay was left whole");
    assert_eq!(s.undo(1, "jin_gitaxias"), None);
    s.close(WAIT);
}

// ------------------------------------------------------------------------------------------------ threads

/// a Quit that comes while an Undo waits for the old game thread returns only when that thread has ended
#[test]
fn a_close_during_an_undo_waits_for_the_old_game_thread() {
    let s = Session::new(options(false, false)).unwrap();
    s.start();
    until("a decision", || s.events_after(0, Duration::from_millis(100)).1.iter().any(|e| e["kind"] == "request"));
    // the game thread stops at the tape before its next decision, and stays there while the test holds it
    let tape = s.tape.lock().unwrap();
    s.answer("jin_gitaxias", &json!(0));
    until("the answer is on record", || s.answers_len() == 1);
    let u = s.clone();
    let undoing = std::thread::spawn(move || u.undo(1, "jin_gitaxias"));
    until("the undo has the old thread", || SessionHandle(s.clone()).generation() > 0);
    assert!(s.threads_running(), "a thread held by Undo is still running");
    let (tx, closed) = channel();
    let c = s.clone();
    let closing = std::thread::spawn(move || {
        c.close(WAIT);
        tx.send(()).unwrap();
    });
    let early = closed.recv_timeout(Duration::from_millis(500)).is_ok();
    drop(tape);
    undoing.join().unwrap();
    closing.join().unwrap();
    assert!(!early, "close returned while the old game thread was still running");
    assert!(!s.threads_running());
}

#[test]
fn no_try_it_before_the_game_has_started() {
    // a save with a comparison to try and no answers to replay, asked for while its images still load
    let mut v = a_save(0);
    v["shadow"] = json!([{"n": 0, "kind": "mulligan", "ai": "keep", "scored": true}]);
    let s = loaded(&v);
    assert_eq!(s.try_it(&json!(0), "jin_gitaxias").as_deref(), Some(BUSY));
    let evs = run(&s);
    assert_eq!(evs.iter().filter(|e| e["kind"] == "request").count(), 1, "one game");
    s.close(WAIT);
    assert!(!s.threads_running());
}

#[test]
fn a_second_start_starts_nothing() {
    let s = Session::new(options(false, false)).unwrap();
    s.start();
    until("a decision", || s.events_after(0, Duration::from_millis(100)).1.iter().any(|e| e["kind"] == "request"));
    s.start();
    s.answer("jin_gitaxias", &json!(0));
    until("the answer is taken", || s.answers_len() == 1);
    let evs = s.events_after(0, Duration::from_millis(1)).1;
    let asked = evs.iter().filter(|e| e["request"]["kind"] == "mulligan").count();
    assert_eq!(asked, 1, "one game asked for the opening hand");
    s.close(WAIT);
    assert!(!s.threads_running());
}
