//! Independent lifecycle attacks. Ignored cases describe open defects and must fail until those defects are fixed.
#[path = "session_common/mod.rs"]
mod sess;

use practice::images::Images;
use practice::server::api::{Info, NoSessions, SessionApi, SessionFactory};
use practice::server::http::Request;
use practice::server::hub::{AUTOSAVE, Hub};
use practice::server::routes::{Reply, Site, dispatch};
use practice::server::sse;
use practice::session::api_impl::SessionHandle;
use practice::session::{Options, Session};
use practice::shadow::{Entry, Shadow};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(20);
const BUSY: &str = "The game is busy; try again in a moment.";

fn until(what: &str, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + WAIT;
    while !f() {
        assert!(Instant::now() < end, "timed out: {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[derive(Default)]
struct Gate(Mutex<Option<Rendezvous>>);
type Rendezvous = (Sender<()>, Receiver<()>);
impl Gate {
    fn arm(&self) -> (Receiver<()>, Sender<()>) {
        let (there, at) = channel();
        let (go, wait) = channel();
        *self.0.lock().unwrap() = Some((there, wait));
        (at, go)
    }
    fn pass(&self) {
        let g = self.0.lock().unwrap().take();
        if let Some((there, go)) = g {
            there.send(()).unwrap();
            go.recv_timeout(WAIT).unwrap();
        }
    }
}

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        static N: AtomicUsize = AtomicUsize::new(0);
        let d = std::env::temp_dir().join(format!(
            "practice-server-independent-{}-{}",
            std::process::id(),
            N.fetch_add(1, SeqCst)
        ));
        std::fs::create_dir_all(d.join("images")).unwrap();
        Self(d)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[derive(Default)]
struct Fake {
    events: Mutex<Vec<Value>>,
    cv: Condvar,
    close: Gate,
    undo: Gate,
    answer: Gate,
    busy_read: Gate,
    busy_flag: AtomicBool,
    panic_undo: AtomicBool,
    undo_error: AtomicBool,
    panic_answer: AtomicBool,
    refuse_answer: AtomicBool,
    next_on_answer: AtomicBool,
    started: AtomicBool,
    calls: AtomicUsize,
    marker: u64,
    two: bool,
}
impl Fake {
    fn push(&self, ev: Value) {
        self.events.lock().unwrap().push(ev);
        self.cv.notify_all();
    }
}
impl SessionApi for Fake {
    fn info(&self) -> Info {
        Info {
            deck: "a".into(),
            humans: if self.two { vec!["a".into(), "b".into()] } else { vec!["a".into()] },
            partner: self.two.then(|| "b".into()),
            seed: self.marker,
            waiting: true,
            ..Default::default()
        }
    }
    fn autopass_of(&self, _: &str) -> String {
        "respond".into()
    }
    fn events_after(&self, cursor: u64, timeout: Duration) -> (u64, Vec<Value>) {
        let mut evs = self.events.lock().unwrap();
        if evs.len() as u64 <= cursor {
            evs = self.cv.wait_timeout(evs, timeout).unwrap().0;
        }
        (evs.len() as u64, evs.iter().skip(cursor as usize).cloned().collect())
    }
    fn start(&self) {
        self.started.store(true, SeqCst);
        self.push(json!({"kind":"request", "seat":"a", "ask":1,
            "request":{"kind":"mulligan","data":{},"choices":["Keep"]}}));
    }
    fn answer(&self, _: &str, _: Value) {
        if self.next_on_answer.swap(false, SeqCst) {
            self.push(json!({"kind":"request", "seat":"a", "ask":2,
                "request":{"kind":"mulligan","data":{},"choices":["Keep"]}}));
        }
        self.answer.pass();
        assert!(!self.panic_answer.swap(false, SeqCst), "injected answer panic");
    }
    fn answer_ask(&self, seat: &str, _: u64, value: Value) -> bool {
        self.answer(seat, value);
        !self.refuse_answer.swap(false, SeqCst)
    }
    fn undo(&self, _: i64, _: &str) -> Option<String> {
        self.undo.pass();
        assert!(!self.panic_undo.swap(false, SeqCst), "injected undo panic");
        self.calls.fetch_add(1, SeqCst);
        if self.undo_error.swap(false, SeqCst) {
            return Some("There is no game running.".into());
        }
        None
    }
    fn try_it(&self, _: &Value, _: &str) -> Option<String> {
        self.calls.fetch_add(1, SeqCst);
        None
    }
    fn undo_point(&self, _: i64, _: &str) -> Option<usize> {
        Some(0)
    }
    fn answer_seats(&self) -> Vec<String> {
        vec!["a".into(), "b".into()]
    }
    fn has_try_entry(&self, _: &Value, _: &str) -> bool {
        true
    }
    fn set_autopass(&self, _: &str, _: &Value) -> Option<String> {
        self.calls.fetch_add(1, SeqCst);
        None
    }
    fn busy(&self) -> bool {
        let busy = self.busy_flag.load(SeqCst);
        self.busy_read.pass();
        busy
    }
    fn hint(&self, _: &str) -> Result<Value, String> {
        Ok(json!({"text":"fixture"}))
    }
    fn review(&self, _: &str) -> Result<Value, String> {
        Err("fixture".into())
    }
    fn saved(&self, _: Option<Duration>) -> Result<Value, String> {
        Ok(json!({"deck":"a", "seed":self.marker}))
    }
    fn close(&self, _: Duration) {
        self.close.pass();
    }
}

struct Rig {
    h: Arc<Hub>,
    dir: Temp,
}
impl Rig {
    fn new() -> Self {
        let dir = Temp::new();
        let h = Hub::new(true, false, dir.0.join("saves"), Images::new(dir.0.join("images")), Arc::new(NoSessions));
        Self { h, dir }
    }
    fn install(&self, s: Arc<dyn SessionApi>) {
        let deck = s.info().deck;
        self.h.new_game(&json!({"images":false}), Some(s), HashMap::from([("tok".into(), "a".into())])).unwrap();
        until("a request", || self.h.pending_of(&deck).is_some());
    }
    fn site(&self) -> Site {
        Site::new(self.h.clone(), self.dir.0.clone(), self.dir.0.clone())
    }
}
impl Drop for Rig {
    fn drop(&mut self) {
        self.h.shutdown();
    }
}

fn request(path: &str, body: Value) -> Request {
    Request {
        method: "POST".into(),
        path: path.into(),
        query: String::new(),
        headers: vec![("Cookie".into(), "practice_seat=tok".into())],
        body: body.to_string().into_bytes(),
        peer: Some("127.0.0.1:12345".parse().unwrap()),
    }
}
fn status(site: &Site, req: &Request) -> u16 {
    match dispatch(site, req) {
        Reply::Respond(r) => r.status,
        Reply::Events { .. } => panic!("unexpected stream"),
    }
}

fn options(two: bool) -> Options {
    let mut o = if two {
        let mut o = Options::new(sess::cali_engine(), "tymna_esior", "");
        o.partner = Some("molecule_man".into());
        o
    } else {
        Options::new(sess::engine(), "molecule_man", "t1")
    };
    o.ai = "adaptive".into();
    o.seed = Some(4242);
    o.max_rounds = 2;
    o.views = true;
    o.compare = false;
    o
}
struct Live(Arc<Session>);
impl Drop for Live {
    fn drop(&mut self) {
        self.0.close(WAIT);
    }
}
fn next(s: &Arc<Session>, cursor: &mut u64) -> Value {
    let mut got = None;
    until("a request, end or error", || {
        let (c, evs) = s.events_after(*cursor, Duration::from_millis(50));
        *cursor = c;
        got = evs.into_iter().find(|e| matches!(e["kind"].as_str(), Some("request" | "over" | "error")));
        got.is_some()
    });
    got.unwrap()
}
fn started(two: bool) -> (Live, u64, Value) {
    let s = Live(Session::new(options(two)).unwrap());
    s.0.start();
    let mut cursor = 0;
    let ev = next(&s.0, &mut cursor);
    (s, cursor, ev)
}
fn answer_next(s: &Arc<Session>, cursor: &mut u64, ev: Value) -> Value {
    assert_eq!(ev["kind"], "request", "{ev}");
    assert!(s.answer_ask(ev["seat"].as_str().unwrap(), ev["ask"].as_u64(), &sess::simple_answer(&ev["request"])));
    next(s, cursor)
}

#[test]
fn quit_keeps_the_autosave_of_a_game_started_while_close_waited() {
    let r = Rig::new();
    let old = Arc::new(Fake::default());
    r.install(old.clone());
    let (at, go) = old.close.arm();
    let site = r.site();
    let quitting = std::thread::spawn(move || status(&site, &request("/api/quit", json!({}))));
    at.recv_timeout(WAIT).unwrap();
    r.install(Arc::new(Fake { marker: 2, ..Default::default() }));
    let path = r.h.saves.join(AUTOSAVE);
    until("new autosave", || {
        std::fs::read(&path).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).is_some_and(|v| v["seed"] == 2)
    });
    go.send(()).unwrap();
    assert_eq!(quitting.join().unwrap(), 200);
    assert!(path.is_file(), "Quit removed the new game's autosave");
}

fn stale_command(path: &str, body: Value) {
    let r = Rig::new();
    r.install(Arc::new(Fake::default()));
    let delayed = request(path, body); // prepared in the first game's page
    let newer = Arc::new(Fake::default());
    r.install(newer.clone());
    let code = status(&r.site(), &delayed);
    assert_eq!((code, newer.calls.load(SeqCst)), (409, 0), "an old page changed the replacement game");
}
#[test]
fn old_page_cannot_undo_a_new_game() {
    stale_command("/api/undo", json!({"n":1}));
}
#[test]
fn old_page_cannot_try_it_in_a_new_game() {
    stale_command("/api/tryit", json!({"n":0}));
}
#[test]
fn old_page_cannot_change_auto_pass_in_a_new_game() {
    stale_command("/api/autopass", json!({"mode":"all"}));
}

#[test]
fn approved_undo_goes_to_the_decision_the_proposal_described() {
    let (s, mut cursor, first) = started(true);
    let asker = first["seat"].as_str().unwrap().to_string();
    let other = s.0.humans.iter().find(|k| **k != asker).unwrap().clone();
    let mut ev = answer_next(&s.0, &mut cursor, first);
    let r = Rig::new();
    r.install(Arc::new(SessionHandle(s.0.clone())));
    let target = s.0.undo_point(1, &asker).unwrap();
    assert_eq!(r.h.request_rewind(&asker, "undo", &json!(1)).0, None);
    let proposal = r.h.state(Some(&other), false)["proposal"].clone();
    while s.0.undo_point(1, &asker) == Some(target) {
        ev = answer_next(&s.0, &mut cursor, ev);
    }
    let before_approval = s.0.answers_len();
    if r.h.approve(Some(&other), &proposal["id"], true).is_some() {
        assert_eq!(s.0.answers_len(), before_approval, "a refused stale proposal leaves play intact");
        return;
    }
    let after = next(&s.0, &mut cursor);
    assert_eq!(after["kind"], "request");
    assert_eq!(s.0.answers_len(), target, "the approved request undid a newer decision instead");
}

#[test]
fn hub_recovers_its_lock_after_an_answer_panics() {
    let r = Rig::new();
    let s = Arc::new(Fake::default());
    r.install(s.clone());
    let id = r.h.pending_of("a").unwrap()["id"].clone();
    s.panic_answer.store(true, SeqCst);
    assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| r.h.answer(Some("a"), &id, json!(0)))).is_err());
    assert!(r.h.state(Some("a"), false)["game"].is_object());
    r.h.quit();
    assert!(r.h.state(Some("a"), false)["game"].is_null());
}

#[test]
fn a_panicking_approved_rewind_clears_the_hub_busy_guard() {
    let r = Rig::new();
    let s = Arc::new(Fake { two: true, ..Default::default() });
    r.install(s.clone());
    assert_eq!(r.h.request_rewind("a", "undo", &json!(1)).0, None);
    let id = r.h.state(Some("b"), false)["proposal"]["id"].clone();
    s.panic_undo.store(true, SeqCst);
    assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| r.h.approve(Some("b"), &id, true))).is_err());
    assert_eq!(r.h.request_rewind("a", "undo", &json!(1)).0, None);
}

#[test]
fn a_declined_proposal_is_not_resurrected_by_a_late_reset() {
    let r = Rig::new();
    let s = Arc::new(Fake { two: true, ..Default::default() });
    r.install(s.clone());
    assert_eq!(r.h.request_rewind("a", "undo", &json!(1)).0, None);
    let id = r.h.state(Some("b"), false)["proposal"]["id"].clone();
    assert_eq!(r.h.approve(Some("b"), &id, false), None);
    s.push(json!({"kind":"reset"}));
    until("reset in hub", || r.h.events_after(0, Duration::from_millis(5)).iter().any(|e| e["kind"] == "reset"));
    assert!(r.h.state(Some("b"), false)["proposal"].is_null());
    assert!(!r.h.events_after(0, Duration::from_millis(1)).iter().any(|e| e["kind"] == "proposal"));
}

#[test]
fn an_old_stream_cursor_and_a_changed_seat_see_only_the_new_game() {
    let r = Rig::new();
    let old = Arc::new(Fake::default());
    r.install(old);
    let before = r.h.state(Some("a"), false)["last_event"].as_u64().unwrap();
    let new = Arc::new(Fake::default());
    r.h.new_game(&json!({"images":false}), Some(new.clone()), HashMap::from([("tok".into(), "b".into())])).unwrap();
    until("new request", || r.h.pending_of("a").is_some());
    new.push(json!({"kind":"log", "seat":"a", "text":"private"}));
    new.push(json!({"kind":"log", "seat":"b", "text":"new seat"}));
    until("new log", || r.h.events_after(0, Duration::from_millis(5)).iter().any(|e| e["text"] == "new seat"));
    let (evs, seat) = r.h.events_for(before, Duration::from_millis(1), "tok", false);
    assert_eq!(seat.as_deref(), Some("b"));
    assert!(evs.iter().all(|e| e["id"].as_u64().unwrap() > before));
    let visible: Vec<_> = evs.iter().filter_map(|e| sse::for_seat(e, seat.as_deref().unwrap())).collect();
    assert!(!visible.iter().any(|e| e["text"] == "private"));
    assert!(visible.iter().any(|e| e["text"] == "new seat"));
}

#[test]
fn a_save_during_two_player_replay_round_trips_with_and_without_seat_metadata() {
    let (s, mut cursor, mut ev) = started(true);
    let opening = ev.clone();
    for _ in 0..8 {
        ev = answer_next(&s.0, &mut cursor, ev);
    }
    let original = s.0.saved();
    for old in [false, true] {
        let mut data = original.clone();
        if old {
            data.as_object_mut().unwrap().remove("answer_seats");
        }
        let loaded = Live(Session::load(sess::cali_engine(), &data, true, false).unwrap());
        // Execute one real replay callback before saving: the old format now has a known seat on record and
        // unknown seats still in its replay queue. Its second save must continue to omit the incomplete metadata.
        let (g, _) = practice::session::setup::build_game(
            &loaded.0.engine,
            loaded.0.game_settings(),
            loaded.0.seed,
            &loaded.0.seats,
            &loaded.0.humans,
        )
        .unwrap();
        let who = opening["seat"].as_str().unwrap();
        let p = g.players.iter().find(|p| p.key == who).unwrap().id;
        let (_tx, rx) = channel();
        let human =
            practice::session::human::SessionHuman { session: loaded.0.clone(), seat: who.into(), rx: Mutex::new(rx) };
        let req = sim_core::control::Request {
            kind: sim_core::sym::intern("mulligan"),
            prompt: String::new(),
            choices: vec![],
            data: json!({}),
        };
        let answer = sim_core::control::Human::ask(&human, &g, p, req);
        assert_eq!(practice::session::human::answer_to_json(&answer), data["answers"][0]);
        assert_eq!(loaded.0.answers_len(), 1);
        assert!(loaded.0.busy());
        let midway = loaded.0.saved();
        assert_eq!(midway["answers"], data["answers"]);
        assert_eq!(midway["answer_seats"], data["answer_seats"]);
        let twice = Live(Session::load(sess::cali_engine(), &midway, true, false).unwrap());
        twice.0.start();
        let mut c = 0;
        let at = next(&twice.0, &mut c);
        assert_eq!(at["kind"], "request");
        assert_eq!(at["seat"], ev["seat"]);
        assert_eq!(at["request"], ev["request"], "same decision and table after saving mid-replay (old={old})");
        assert_eq!(twice.0.saved()["answer_seats"], original["answer_seats"]);
        assert!(!twice.0.busy());
    }
}

#[test]
fn replay_divergence_releases_busy_and_keeps_auto_pass_change() {
    let (s, mut c, first) = started(true);
    answer_next(&s.0, &mut c, first);
    let mut data = s.0.saved();
    let wrong = s.0.humans.iter().find(|k| **k != data["answer_seats"][0]).unwrap();
    data["answer_seats"][0] = json!(wrong);
    let loaded = Live(Session::load(sess::cali_engine(), &data, true, false).unwrap());
    assert!(loaded.0.busy());
    assert_eq!(loaded.0.set_autopass(&loaded.0.deck, "all"), None);
    loaded.0.start();
    let at = next(&loaded.0, &mut 0);
    assert_eq!(at["kind"], "request");
    assert!(!loaded.0.busy());
    assert_eq!(loaded.0.autopass_at(&loaded.0.deck, Some(1)), "all");
}

#[test]
fn a_game_ending_with_replay_answers_left_releases_busy() {
    let (s, _, _) = started(true);
    let mut data = s.0.saved();
    data["max_rounds"] = json!(0);
    data["answers"] = json!([0, 0, 0]);
    data.as_object_mut().unwrap().remove("answer_seats");
    let loaded = Live(Session::load(sess::cali_engine(), &data, true, false).unwrap());
    loaded.0.start();
    let at = next(&loaded.0, &mut 0);
    assert_eq!(at["kind"], "over");
    until("thread ends", || !loaded.0.threads_running());
    assert!(!loaded.0.busy());
    assert_eq!(loaded.0.answers_len(), 2);
    assert_eq!(loaded.0.undo(1, &loaded.0.humans[0]), None);
}

#[test]
fn close_twice_before_start_cannot_start_a_game() {
    let s = Live(Session::new(options(true)).unwrap());
    s.0.close(WAIT);
    s.0.close(WAIT);
    s.0.start();
    assert!(!s.0.threads_running());
    assert!(s.0.events_after(0, Duration::from_millis(5)).1.is_empty());
}

#[test]
fn terminal_style_answer_before_a_request_is_dropped_but_the_live_answer_works() {
    let s = Live(Session::new(options(true)).unwrap());
    s.0.answer(&s.0.deck, &json!(0));
    s.0.start();
    let mut c = 0;
    let first = next(&s.0, &mut c);
    assert_eq!(s.0.answers_len(), 0);
    s.0.answer(first["seat"].as_str().unwrap(), &json!(0));
    assert_eq!(next(&s.0, &mut c)["kind"], "request");
    assert_eq!(s.0.answers_len(), 1);
}

struct ImageFactory;
impl SessionFactory for ImageFactory {
    fn new_session(&self, _: &Value) -> Result<Arc<dyn SessionApi>, String> {
        Ok(Arc::new(Fake::default()))
    }
    fn check_two(&self, _: &Value, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn load_session(&self, _: &Value, _: bool) -> Result<Arc<dyn SessionApi>, String> {
        Err("unused".into())
    }
    fn card_names(&self, _: &Info) -> Vec<String> {
        vec!["image-a".into(), "image-b".into()]
    }
}

#[test]
fn quit_cancels_the_remaining_game_image_downloads() {
    let dir = Temp::new();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let addr = listener.local_addr().unwrap();
    let mut idx = serde_json::Map::new();
    for name in ["image-a", "image-b"] {
        idx.insert(
            name.into(),
            json!({"name":name,"urls":[format!("http://{addr}/{name}")],"files":[format!("{name}.jpg")]}),
        );
    }
    let images = Images::new(dir.0.join("images"));
    images.save_index(&idx).unwrap();
    let h = Hub::new(false, false, dir.0.join("saves"), images, Arc::new(ImageFactory));
    let (entered, at) = channel();
    let (go, released) = channel();
    let server = std::thread::spawn(move || {
        let end = Instant::now() + WAIT;
        let (mut first, _) = loop {
            match listener.accept() {
                Ok(c) => break c,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    assert!(Instant::now() < end);
                    std::thread::sleep(Duration::from_millis(2));
                }
                Err(e) => panic!("{e}"),
            }
        };
        first.set_read_timeout(Some(WAIT)).unwrap();
        let mut buf = [0; 2048];
        let _ = first.read(&mut buf).unwrap();
        entered.send(()).unwrap();
        released.recv_timeout(WAIT).unwrap();
        let _ = first.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1\r\nConnection: close\r\n\r\nx");
        drop(first);
        let end = Instant::now() + Duration::from_secs(1);
        while Instant::now() < end {
            if let Ok((mut s, _)) = listener.accept() {
                let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1\r\nConnection: close\r\n\r\nx");
                return true;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        false
    });
    h.new_game(&json!({"images":true}), None, HashMap::new()).unwrap();
    at.recv_timeout(WAIT).unwrap();
    h.quit();
    go.send(()).unwrap();
    let downloaded_after_quit = server.join().unwrap();
    until("image and pump threads exit", || Arc::strong_count(&h) == 1);
    h.shutdown();
    assert!(!downloaded_after_quit, "a second download started after Quit had returned");
}

#[test]
fn a_loaded_game_is_busy_until_started_and_caught_up() {
    let (s, mut cursor, ev) = started(true);
    answer_next(&s.0, &mut cursor, ev);
    let loaded = Live(Session::load(sess::cali_engine(), &s.0.saved(), true, false).unwrap());
    loaded.0.shadows[&loaded.0.deck].load(vec![Entry {
        n: 0,
        kind: "mulligan".into(),
        scored: true,
        ai: Some("keep".into()),
        ..Default::default()
    }]);
    assert_eq!(loaded.0.undo(1, &loaded.0.deck).as_deref(), Some(BUSY));
    assert_eq!(loaded.0.try_it(&json!(0), &loaded.0.deck).as_deref(), Some(BUSY));
    loaded.0.start();
    assert_eq!(next(&loaded.0, &mut 0)["kind"], "request");
    assert!(!loaded.0.busy());
}

#[test]
fn a_replay_thread_panic_releases_busy() {
    let (s, mut c, ev) = started(true);
    answer_next(&s.0, &mut c, ev);
    let loaded = Live(Session::load(sess::cali_engine(), &s.0.saved(), true, false).unwrap());
    let tape = loaded.0.tape.clone();
    assert!(
        std::thread::spawn(move || {
            let _held = tape.lock().unwrap();
            panic!("injected tape panic");
        })
        .join()
        .is_err()
    );
    loaded.0.start();
    assert_eq!(next(&loaded.0, &mut 0)["kind"], "error");
    until("panicked game exits", || !loaded.0.threads_running());
    assert!(!loaded.0.busy());
}

#[test]
fn two_closes_both_wait_for_the_same_game_thread() {
    let (session, release) = sess::blocked_thread(options(true));
    let s = Live(session);
    let first = s.0.clone();
    let closing = std::thread::spawn(move || first.close(WAIT));
    until("first close owns the thread", || SessionHandle(s.0.clone()).generation() > 0);
    assert!(s.0.threads_running(), "joining a live thread must still count it");
    let (done, rx) = channel();
    let second = s.0.clone();
    let closing_again = std::thread::spawn(move || {
        second.close(WAIT);
        done.send(()).unwrap();
    });
    let returned_early = rx.recv_timeout(Duration::from_millis(200)).is_ok();
    release.send(()).unwrap();
    closing.join().unwrap();
    closing_again.join().unwrap();
    assert!(!s.0.threads_running());
    assert!(!returned_early, "the second close returned while the first still held the live game thread");
}

// Existing card-code extension points gate the comparison workers; no production hook or sleep is added.
static COMPARISON_GATES: OnceLock<Vec<Gate>> = OnceLock::new();
fn comparison_gate(
    g: &mut sim_core::state::Game,
    _: sim_core::ids::CardId,
    _: sim_core::ids::PlayerId,
    _: Option<bool>,
) -> sim_core::flow::Res<Vec<sim_core::hooks::Opt>> {
    COMPARISON_GATES.get().unwrap()[g.round as usize].pass();
    Err(sim_core::flow::Stop::OutOfWork)
}

#[test]
fn an_old_comparison_cannot_complete_the_replacement_entry() {
    use sim_core::control::{Answer, Request as Choice};
    use sim_core::hooks::Registry;
    use sim_core::ids::PlayerId;
    use sim_core::state::Step;
    use sim_core::sym::intern;
    let gates = COMPARISON_GATES.get_or_init(|| (0..8).map(|_| Gate::default()).collect());
    let e = sess::engine();
    let seats = ["molecule_man", "noctis", "korvold", "tymna_esior"].map(String::from);
    let (mut g, _) = practice::session::setup::build_game(
        &e,
        sim_core::run::settings("loose", "adaptive", 1.0).unwrap(),
        77,
        &seats,
        &[],
    )
    .unwrap();
    let p = PlayerId(0);
    g.active = Some(p);
    g.step = Step::Main1;
    let card = g.player(p).hand[0];
    let mut registry = Registry::new(&g.db);
    registry.card(&g.db, &g.db.get(card).name).unwrap().hand_options = Some(comparison_gate);
    g.registry = Arc::new(registry);
    let request =
        Choice { kind: intern("priority"), prompt: String::new(), choices: vec![], data: json!({"stack":[]}) };
    let ans = Answer::Action(json!({"do":"pass"}));
    let sh = Arc::new(Shadow::new());
    let workers = std::thread::available_parallelism().unwrap().get().saturating_sub(1).clamp(1, 4);
    assert!(workers >= 2, "this attack requires two comparison workers");
    let mut releases = Vec::new();
    for (i, gate) in gates.iter().take(workers).enumerate() {
        let (at, go) = gate.arm();
        g.round = i as u32;
        sh.record(&g, p, &request, &ans, i);
        at.recv_timeout(WAIT).unwrap();
        releases.push(go);
    }
    sh.forget_from(0);
    let (new_at, new_go) = gates[4].arm();
    g.round = 4;
    sh.record(&g, p, &request, &ans, 0);
    let (sentinel_at, sentinel_go) = gates[5].arm();
    g.round = 5;
    sh.record(&g, p, &request, &ans, 1);
    // Free one worker for the replacement, then free the old worker. The sentinel can run only after the old
    // worker has applied (or discarded) its result: all other workers remain behind their gates.
    releases[1].send(()).unwrap();
    new_at.recv_timeout(WAIT).unwrap();
    releases[0].send(()).unwrap();
    sentinel_at.recv_timeout(WAIT).unwrap();
    let note_before_new_comparison_finished = sh.entry(0).unwrap().note;
    new_go.send(()).unwrap();
    sentinel_go.send(()).unwrap();
    for go in releases.iter().skip(2) {
        go.send(()).unwrap();
    }
    sh.shutdown();
    assert!(
        note_before_new_comparison_finished.is_empty(),
        "old comparison changed the new entry: {note_before_new_comparison_finished}"
    );
}

#[test]
fn ask_numbers_are_not_reused_by_a_rewind() {
    let (s, mut cursor, first) = started(true);
    let who = first["seat"].as_str().unwrap();
    answer_next(&s.0, &mut cursor, first.clone());
    assert_eq!(s.0.undo(1, who), None);
    let after = next(&s.0, &mut cursor);
    assert_eq!(after["kind"], "request");
    assert_ne!(after["ask"], first["ask"]);
    assert!(!s.0.answer_ask(who, first["ask"].as_u64(), &json!(0)));
    assert_eq!(s.0.answers_len(), 0);
}

#[test]
fn a_poisoned_tape_does_not_disable_session_cleanup() {
    use sim_core::ai::tape::{TapeEntry, Taped, taped};
    let s = Session::new(options(true)).unwrap();
    let (mut g, _) = practice::session::setup::build_game(&s.engine, s.game_settings(), s.seed, &s.seats, &[]).unwrap();
    g.search_tape.0 = Some(s.tape.clone());
    s.tape.lock().unwrap().entries.push(TapeEntry { result: Taped::Attack(None), work: 0 });
    assert!(
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| taped(&mut g, "main", |_| Taped::Main(None))))
            .is_err()
    );
    // A malformed saved tape causes the first panic under the tape lock. Saving is a normal public operation
    // after an engine error; it currently carries the poison into the session lock as well.
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| s.saved()));
    assert!(
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| s.close(WAIT))).is_ok(),
        "close panicked on the poisoned session lock"
    );
}

#[test]
fn a_slow_answer_does_not_hold_the_hub_lock() {
    let r = Rig::new();
    let s = Arc::new(Fake::default());
    r.install(s.clone());
    let id = r.h.pending_of("a").unwrap()["id"].clone();
    let (at, go) = s.answer.arm();
    let h = r.h.clone();
    let answering = std::thread::spawn(move || h.answer(Some("a"), &id, json!(0)));
    at.recv_timeout(WAIT).unwrap();
    let (done, rx) = channel();
    let h = r.h.clone();
    let reading = std::thread::spawn(move || {
        done.send(h.state(Some("a"), false)).unwrap();
    });
    // A session can be slow without blocking unrelated hub reads.
    let state = rx.recv_timeout(Duration::from_secs(1));
    let blocked = state.is_err();
    go.send(()).unwrap();
    assert_eq!(answering.join().unwrap(), None);
    assert!(state.or_else(|_| rx.recv_timeout(WAIT)).unwrap()["game"].is_object());
    reading.join().unwrap();
    assert!(!blocked);
}

#[test]
fn a_rewind_join_timeout_keeps_the_thread_and_allows_a_retry() {
    let (session, release) = sess::blocked_thread(options(true));
    let s = Live(session);
    // The actual game thread is in the gate, forcing the real 30 s timeout even after cancellation.
    assert_eq!(s.0.undo(1, &s.0.deck).as_deref(), Some(BUSY));
    assert!(s.0.threads_running(), "the timed-out join handle was restored");
    assert!(!s.0.busy());
    release.send(()).unwrap();
    until("aborted game ends", || !s.0.threads_running());
    let mut cursor = s.0.events_after(0, Duration::from_millis(1)).0;
    assert_eq!(s.0.undo(1, &s.0.deck), None);
    assert_eq!(next(&s.0, &mut cursor)["kind"], "request");
}

#[test]
fn an_approved_proposal_is_not_resurrected_by_a_late_reset() {
    let r = Rig::new();
    let s = Arc::new(Fake { two: true, ..Default::default() });
    r.install(s.clone());
    assert_eq!(r.h.request_rewind("a", "undo", &json!(1)).0, None);
    let id = r.h.state(Some("b"), false)["proposal"]["id"].clone();
    assert_eq!(r.h.approve(Some("b"), &id, true), None);
    s.push(json!({"kind":"reset"}));
    until("late reset", || r.h.events_after(0, Duration::from_millis(5)).iter().any(|e| e["kind"] == "reset"));
    assert!(r.h.state(Some("b"), false)["proposal"].is_null());
    assert!(!r.h.events_after(0, Duration::from_millis(1)).iter().any(|e| e["kind"] == "proposal"));
}

#[test]
fn old_page_number_is_checked_with_the_seat_for_every_game_command() {
    let r = Rig::new();
    r.install(Arc::new(Fake::default()));
    let old = r.h.state(Some("a"), true)["game_no"].clone();
    let newer = Arc::new(Fake::default());
    r.install(newer.clone());
    for (path, extra) in [
        ("/api/undo", json!({"n":1})),
        ("/api/tryit", json!({"n":0})),
        ("/api/autopass", json!({"mode":"all"})),
        ("/api/quit", json!({})),
        ("/api/answer", json!({"id":r.h.pending_of("a").unwrap()["id"],"answer":0})),
        ("/api/approve", json!({"id":1,"yes":true})),
        ("/api/hint", json!({})),
        ("/api/save", json!({})),
        ("/api/load", json!({"name":"absent"})),
        ("/api/new", json!({"deck":"noctis","tier":"t1","images":false})),
        ("/api/join", json!({"code":"123456","deck":"noctis"})),
    ] {
        let mut body = extra;
        body["game_no"] = old.clone();
        assert_eq!(status(&r.site(), &request(path, body)), 409, "{path}");
        assert!(r.h.state(Some("a"), true)["game"].is_object(), "{path} ended the replacement");
    }
    assert_eq!(newer.calls.load(SeqCst), 0);
}

#[test]
fn undo_quit_and_new_game_leave_only_the_new_game() {
    let r = Rig::new();
    let old = Arc::new(Fake { two: true, ..Default::default() });
    r.install(old.clone());
    assert_eq!(r.h.request_rewind("a", "undo", &json!(1)).0, None);
    let id = r.h.state(Some("b"), false)["proposal"]["id"].clone();
    old.undo_error.store(true, SeqCst);
    let (at_undo, undo_go) = old.undo.arm();
    let h = r.h.clone();
    let undoing = std::thread::spawn(move || h.approve(Some("b"), &id, true));
    at_undo.recv_timeout(WAIT).unwrap();
    let (at_close, close_go) = old.close.arm();
    let h = r.h.clone();
    let quitting = std::thread::spawn(move || h.quit());
    at_close.recv_timeout(WAIT).unwrap();
    let new = Arc::new(Fake { marker: 3, ..Default::default() });
    r.install(new.clone());
    undo_go.send(()).unwrap();
    close_go.send(()).unwrap();
    undoing.join().unwrap();
    quitting.join().unwrap();
    assert_eq!(r.h.state(Some("a"), true)["game"]["seed"], 3);
    assert!(!r.h.events_after(0, Duration::from_millis(1)).iter().any(|e| e["kind"] == "declined"));
    assert_eq!(new.calls.load(SeqCst), 0);
}

#[test]
fn invalid_tape_is_reported_saved_and_refused_on_load_without_poisoning_hub() {
    let r = Rig::new();
    let (s, _, _) = started(true);
    r.install(Arc::new(SessionHandle(s.0.clone())));
    let tape = s.0.tape.clone();
    assert!(
        std::thread::spawn(move || {
            let _held = tape.lock().unwrap();
            panic!("invalid tape");
        })
        .join()
        .is_err()
    );
    let saved = s.0.saved();
    assert_eq!(saved["invalid_tape"], true);
    assert!(Session::load(sess::cali_engine(), &saved, true, false).is_err());
    assert!(r.h.state(Some(&s.0.deck), true)["game"].is_object());
    assert_eq!(s.0.undo(1, &s.0.deck).as_deref(), Some("The search tape failed; start a new game."));
    assert!(s.0.events_after(0, Duration::ZERO).1.iter().any(|e| e["kind"] == "error"));
    r.h.quit();
    until("game exits after tape error", || !s.0.threads_running());
    assert!(r.h.state(Some(&s.0.deck), true)["game"].is_null());
}

#[test]
fn served_page_numbers_all_post_requests() {
    let r = Rig::new();
    let site = Site::new(r.h.clone(), r.dir.0.clone(), PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("static"));
    let mut req = request("/static/app.js", json!({}));
    req.method = "GET".into();
    let Reply::Respond(response) = dispatch(&site, &req) else { panic!("script response") };
    assert_eq!(response.status, 200);
    let script = String::from_utf8(response.body).unwrap();
    assert!(script.contains("if (body !== undefined) body = { ...body, game_no: gameNo };"));
    assert!(script.contains("gameNo = data.game_no"));
    // Every API request uses the common function; no direct POST can bypass numbering.
    assert_eq!(script.matches("method: 'POST'").count(), 1);
    for route in ["undo", "tryit", "autopass", "quit", "new", "join", "save", "load", "hint", "approve", "answer"] {
        assert!(script.contains(&format!("api('/api/{route}'")), "missing {route}");
    }
}

#[test]
fn hint_started_during_rewind_cannot_escape_when_rewind_finishes() {
    let r = Rig::new();
    let s = Arc::new(Fake::default());
    r.install(s.clone());
    s.busy_flag.store(true, SeqCst);
    let (at, go) = s.busy_read.arm();
    let h = r.h.clone();
    let hinting = std::thread::spawn(move || h.hint(Some("a")));
    at.recv_timeout(WAIT).unwrap();
    // A rewind increments generation at its start, not at completion: finishing cannot validate a hint begun in it.
    s.busy_flag.store(false, SeqCst);
    go.send(()).unwrap();
    assert_eq!(hinting.join().unwrap().unwrap_err(), BUSY);
}

#[test]
fn waiting_proposal_updates_the_scope_of_later_answers() {
    let (s, mut cursor, first) = started(true);
    let asker = first["seat"].as_str().unwrap().to_string();
    let other = s.0.humans.iter().find(|k| **k != asker).unwrap().clone();
    let mut ev = answer_next(&s.0, &mut cursor, first);
    let r = Rig::new();
    r.install(Arc::new(SessionHandle(s.0.clone())));
    let target = s.0.undo_point(1, &asker).unwrap();
    assert_eq!(r.h.request_rewind(&asker, "undo", &json!(1)).0, None);
    let before = r.h.state(Some(&other), false)["proposal"].clone();
    for _ in 0..3 {
        ev = answer_next(&s.0, &mut cursor, ev);
    }
    let seats = SessionHandle(s.0.clone()).answer_seats();
    let theirs = seats[target..].iter().filter(|k| **k == other).count();
    // The pump must update the stream, without relying on a state GET to refresh it.
    until("proposal scope event", || {
        r.h.events_after(0, Duration::from_millis(5)).iter().any(|e| {
            e["kind"] == "proposal"
                && e["proposal"]["text"].as_str().is_some_and(|t| t.contains(&format!("{theirs} of yours")))
        })
    });
    let after = r.h.state(Some(&other), false)["proposal"].clone();
    assert_eq!(before["id"], after["id"]);
    assert_ne!(before["text"], after["text"]);
    assert!(after["text"].as_str().unwrap().contains("including all answers given since the request"));
}

struct RefusingJoinFactory {
    joining: Gate,
    replacing: Gate,
}
impl SessionFactory for RefusingJoinFactory {
    fn new_session(&self, opts: &Value) -> Result<Arc<dyn SessionApi>, String> {
        if opts["seed"] == 1 {
            self.joining.pass();
            Err("fixture refusal".into())
        } else {
            self.replacing.pass();
            Ok(Arc::new(Fake { marker: 2, ..Default::default() }))
        }
    }
    fn check_two(&self, _: &Value, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn load_session(&self, _: &Value, _: bool) -> Result<Arc<dyn SessionApi>, String> {
        Err("fixture".into())
    }
    fn card_names(&self, _: &Info) -> Vec<String> {
        vec![]
    }
}

#[test]
fn refused_old_join_cannot_restore_its_lobby_over_a_replacement_being_made() {
    let dir = Temp::new();
    let f = Arc::new(RefusingJoinFactory { joining: Gate::default(), replacing: Gate::default() });
    let h = Hub::new(true, false, dir.0.join("saves"), Images::new(dir.0.join("images")), f.clone());
    let code = h.open_lobby(&json!({"deck":"noctis","tier":"t1","seed":1,"images":false}), "host", None).unwrap();
    let (joined_at, join_go) = f.joining.arm();
    let joining = {
        let h = h.clone();
        std::thread::spawn(move || h.join("guest", &json!(code), &json!("korvold")))
    };
    joined_at.recv_timeout(WAIT).unwrap();
    let (new_at, new_go) = f.replacing.arm();
    let replacing = {
        let h = h.clone();
        std::thread::spawn(move || h.new_game(&json!({"seed":2,"images":false}), None, HashMap::new()))
    };
    new_at.recv_timeout(WAIT).unwrap();
    join_go.send(()).unwrap();
    assert_eq!(joining.join().unwrap().as_deref(), Some("fixture refusal"));
    let restored = !h.state(None, true)["lobby"].is_null();
    new_go.send(()).unwrap();
    assert!(replacing.join().unwrap().is_ok());
    assert!(!restored, "a refused old join restored its lobby while a replacement was being made");
    assert!(h.state(Some("a"), true)["lobby"].is_null());
    h.shutdown();
}

#[derive(Default)]
struct RetryFactory {
    allow: AtomicBool,
}
impl SessionFactory for RetryFactory {
    fn new_session(&self, opts: &Value) -> Result<Arc<dyn SessionApi>, String> {
        if opts["refuse"] == true && !self.allow.load(SeqCst) {
            return Err("fixture refusal".into());
        }
        Ok(Arc::new(Fake::default()))
    }
    fn check_two(&self, opts: &Value, _: &str) -> Result<(), String> {
        if opts["bad_lobby"] == true { Err("fixture lobby refusal".into()) } else { Ok(()) }
    }
    fn load_session(&self, data: &Value, _: bool) -> Result<Arc<dyn SessionApi>, String> {
        self.new_session(data)
    }
    fn card_names(&self, _: &Info) -> Vec<String> {
        vec![]
    }
}

#[test]
fn refused_new_game_can_be_corrected_with_the_same_page_number() {
    let dir = Temp::new();
    let h = Hub::new(
        true,
        false,
        dir.0.join("saves"),
        Images::new(dir.0.join("images")),
        Arc::new(RetryFactory::default()),
    );
    let no = h.state(None, false)["game_no"].clone();
    assert!(h.new_game(&json!({"game_no":no,"refuse":true,"images":false}), None, HashMap::new()).is_err());
    let retry = h.new_game(&json!({"game_no":no,"images":false}), None, HashMap::new());
    h.shutdown();
    assert!(retry.is_ok(), "a refused new game locked out its page: {:?}", retry.err());
}

#[test]
fn refused_lobby_join_and_load_keep_their_page_number() {
    let dir = Temp::new();
    let factory = Arc::new(RetryFactory::default());
    let h = Hub::new(true, false, dir.0.join("saves"), Images::new(dir.0.join("images")), factory.clone());
    let no = h.state(None, false)["game_no"].clone();
    assert!(h.open_lobby(&json!({"game_no":no,"deck":"noctis","bad_lobby":true}), "host", None).is_err());
    assert_eq!(h.state(None, false)["game_no"], no);
    let code = h.open_lobby(&json!({"game_no":no,"deck":"noctis","refuse":true,"images":false}), "host", None).unwrap();
    let no = h.state(None, false)["game_no"].as_u64().unwrap();
    assert_eq!(h.join_from(Some(no), "guest", &json!(code), &json!("korvold")).as_deref(), Some("fixture refusal"));
    assert_eq!(h.state(None, false)["game_no"], no);
    factory.allow.store(true, SeqCst);
    assert_eq!(h.join_from(Some(no), "guest", &json!(code), &json!("korvold")), None);
    let no = h.state(None, false)["game_no"].as_u64().unwrap();
    factory.allow.store(false, SeqCst);
    std::fs::create_dir_all(&h.saves).unwrap();
    std::fs::write(h.saves.join("retry.json"), r#"{"refuse":true}"#).unwrap();
    assert!(h.load_from(Some(no), &json!("retry.json"), false, "host").is_err());
    assert_eq!(h.state(None, false)["game_no"], no);
    std::fs::write(h.saves.join("retry.json"), "{}").unwrap();
    assert_eq!(h.load_from(Some(no), &json!("retry.json"), false, "host"), Ok(None));
    assert!(h.open_lobby(&json!({"game_no":no,"deck":"noctis"}), "host", None).unwrap_err().contains("another game"));
    assert!(h.join_from(Some(no), "guest", &json!(code), &json!("korvold")).unwrap().contains("another game"));
    assert!(h.load_from(Some(no), &json!("retry.json"), false, "host").unwrap_err().contains("another game"));
    h.shutdown();
}

#[test]
fn unchanged_proposal_is_sent_once_with_the_askers_name() {
    for what in ["undo", "tryit"] {
        let r = Rig::new();
        r.install(Arc::new(Fake { two: true, ..Default::default() }));
        assert_eq!(r.h.request_rewind("a", what, &json!(if what == "undo" { 1 } else { 0 })).0, None);
        let initial = r.h.events_after(0, Duration::ZERO).into_iter().find(|e| e["kind"] == "proposal").unwrap();
        for _ in 0..3 {
            assert_eq!(r.h.state(Some("b"), false)["proposal"], initial["proposal"]);
        }
        let proposals: Vec<_> =
            r.h.events_after(0, Duration::ZERO).into_iter().filter(|e| e["kind"] == "proposal").collect();
        assert_eq!(proposals.len(), 1, "unchanged proposal was sent again");
        assert!(initial["proposal"]["text"].as_str().unwrap().starts_with("a asks"));
    }
}

#[test]
fn refused_answer_keeps_both_pages_waiting_and_can_be_retried() {
    let r = Rig::new();
    let s = Arc::new(Fake { two: true, ..Default::default() });
    r.install(s.clone());
    let pending = r.h.pending_of("a").unwrap();
    let cursor = r.h.state(Some("a"), false)["last_event"].as_u64().unwrap();
    s.refuse_answer.store(true, SeqCst);
    assert_eq!(
        r.h.answer(Some("a"), &pending["id"], json!(0)).as_deref(),
        Some("That decision has already been answered.")
    );
    assert_eq!(r.h.state(Some("a"), false)["pending"], pending, "asker's prompt vanished");
    for seat in ["a", "b"] {
        let evs: Vec<_> =
            r.h.events_after(cursor, Duration::ZERO).iter().filter_map(|e| sse::for_seat(e, seat)).collect();
        assert!(!evs.iter().any(|e| e["kind"] == "decided"), "{seat} was told a refused answer was accepted");
    }
    assert_eq!(r.h.answer(Some("a"), &pending["id"], json!(0)), None);
    assert!(r.h.pending_of("a").is_none());
    assert_eq!(r.h.events_after(cursor, Duration::ZERO).iter().filter(|e| e["kind"] == "decided").count(), 1);
}

#[test]
fn a_late_new_game_cannot_replace_the_game_that_won_the_race() {
    let dir = Temp::new();
    let f = Arc::new(RefusingJoinFactory { joining: Gate::default(), replacing: Gate::default() });
    let h = Hub::new(true, false, dir.0.join("saves"), Images::new(dir.0.join("images")), f.clone());
    let no = h.state(None, false)["game_no"].clone();
    let (at, go) = f.replacing.arm();
    let making = {
        let h = h.clone();
        let no = no.clone();
        std::thread::spawn(move || h.new_game(&json!({"game_no":no,"seed":2,"images":false}), None, HashMap::new()))
    };
    at.recv_timeout(WAIT).unwrap();
    let winning = h.new_game(
        &json!({"game_no":no,"images":false}),
        Some(Arc::new(Fake { marker: 3, ..Default::default() })),
        HashMap::new(),
    );
    go.send(()).unwrap();
    let late = making.join().unwrap();
    assert!(winning.is_ok(), "a construction attempt invalidated the page before installing a game");
    assert!(late.is_err());
    assert_eq!(h.state(Some("a"), true)["game"]["seed"], 3);
    assert!(h.new_game(&json!({"game_no":no,"images":false}), None, HashMap::new()).is_err());
    h.shutdown();
}

#[test]
fn accepted_answer_precedes_next_request_even_when_delivery_is_slow() {
    let r = Rig::new();
    let s = Arc::new(Fake { two: true, ..Default::default() });
    r.install(s.clone());
    let pending = r.h.pending_of("a").unwrap();
    s.next_on_answer.store(true, SeqCst);
    let (at, go) = s.answer.arm();
    let h = r.h.clone();
    let id = pending["id"].clone();
    let answering = std::thread::spawn(move || h.answer(Some("a"), &id, json!(0)));
    at.recv_timeout(WAIT).unwrap();
    let before = r.h.state(Some("a"), false);
    go.send(()).unwrap();
    assert_eq!(answering.join().unwrap(), None);
    assert_eq!(before["pending"], pending, "delivery was treated as accepted before it returned");
    until("next request", || r.h.pending_of("a").is_some_and(|p| p["id"] != pending["id"]));
    let events = r.h.events_after(pending["id"].as_u64().unwrap(), Duration::ZERO);
    let decided = events.iter().position(|e| e["kind"] == "decided").unwrap();
    let request = events.iter().position(|e| e["kind"] == "request").unwrap();
    assert!(decided < request, "next prompt overtook accepted answer: {events:?}");
}

#[test]
fn answer_result_for_replaced_game_does_not_clear_the_new_prompt() {
    let r = Rig::new();
    let old = Arc::new(Fake::default());
    r.install(old.clone());
    let id = r.h.pending_of("a").unwrap()["id"].clone();
    let (at, go) = old.answer.arm();
    let h = r.h.clone();
    let answering = std::thread::spawn(move || h.answer(Some("a"), &id, json!(0)));
    at.recv_timeout(WAIT).unwrap();
    r.install(Arc::new(Fake { marker: 2, ..Default::default() }));
    let pending = r.h.pending_of("a").unwrap();
    go.send(()).unwrap();
    answering.join().unwrap();
    assert_eq!(r.h.pending_of("a"), Some(pending));
    assert!(!r.h.events_after(0, Duration::ZERO).iter().any(|e| e["kind"] == "decided"));
}
