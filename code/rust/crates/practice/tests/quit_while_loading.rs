//! A Quit that comes while a game is being made ends it: the game does not start, and nothing is left waiting for a
//! player who has gone. The hub is driven with a factory that holds the loading where the test wants it, so each
//! order is made to happen rather than hoped for; a real session covers a start that comes after the close.

#[path = "session_common/mod.rs"]
mod sess;

use practice::images::Images;
use practice::server::api::{Info, SessionApi, SessionFactory};
use practice::server::hub::Hub;
use practice::session::{MY_DECKS, Options, Session};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(20);

#[derive(Default)]
struct Counts {
    made: AtomicUsize,
    started: AtomicUsize,
    closed: AtomicUsize,
}

struct Fake(Arc<Counts>);

impl SessionApi for Fake {
    fn info(&self) -> Info {
        Info { deck: "molecule_man".into(), format: "commander".into(), waiting: true, ..Info::default() }
    }
    fn autopass_of(&self, _: &str) -> String {
        "respond".into()
    }
    fn events_after(&self, cursor: u64, timeout: Duration) -> (u64, Vec<Value>) {
        std::thread::sleep(timeout.min(Duration::from_millis(20)));
        (cursor, vec![])
    }
    fn start(&self) {
        self.0.started.fetch_add(1, Ordering::SeqCst);
    }
    fn answer(&self, _: &str, _: Value) {}
    fn undo(&self, _: i64, _: &str) -> Option<String> {
        None
    }
    fn try_it(&self, _: &Value, _: &str) -> Option<String> {
        None
    }
    fn undo_point(&self, _: i64, _: &str) -> Option<usize> {
        None
    }
    fn answer_seats(&self) -> Vec<String> {
        vec![]
    }
    fn has_try_entry(&self, _: &Value, _: &str) -> bool {
        false
    }
    fn set_autopass(&self, _: &str, _: &Value) -> Option<String> {
        None
    }
    fn hint(&self, _: &str) -> Result<Value, String> {
        Err("no".into())
    }
    fn review(&self, _: &str) -> Result<Value, String> {
        Err("no".into())
    }
    fn saved(&self, _: Option<Duration>) -> Result<Value, String> {
        Err("no".into())
    }
    fn close(&self, _: Duration) {
        self.0.closed.fetch_add(1, Ordering::SeqCst);
    }
}

/// one point where the factory waits: it says it is there, and goes on when the test lets it
struct Gate {
    there: Sender<()>,
    go: Receiver<()>,
}

struct Factory {
    counts: Arc<Counts>,
    making: Mutex<Option<Gate>>,
    loading: Mutex<Option<Gate>>,
}

fn pass(g: &Mutex<Option<Gate>>) {
    let waiting = g.lock().unwrap().take(); // (the lock is not held while waiting)
    if let Some(g) = waiting {
        g.there.send(()).unwrap();
        g.go.recv_timeout(WAIT).unwrap();
    }
}

fn gate(g: &Mutex<Option<Gate>>) -> (Receiver<()>, Sender<()>) {
    let (there, at) = channel();
    let (go, wait) = channel();
    *g.lock().unwrap() = Some(Gate { there, go: wait });
    (at, go)
}

impl SessionFactory for Factory {
    fn new_session(&self, _: &Value) -> Result<Arc<dyn SessionApi>, String> {
        pass(&self.making);
        self.counts.made.fetch_add(1, Ordering::SeqCst);
        Ok(Arc::new(Fake(self.counts.clone())))
    }
    fn check_two(&self, _: &Value, _: &str) -> Result<(), String> {
        pass(&self.making);
        Ok(())
    }
    fn load_session(&self, _: &Value, _: bool) -> Result<Arc<dyn SessionApi>, String> {
        Err("not used".into())
    }
    /// the loading screen's first step: the game starts after it
    fn card_names(&self, _: &Info) -> Vec<String> {
        pass(&self.loading);
        vec![]
    }
}

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn hub() -> (Arc<Hub>, Arc<Factory>, Scratch) {
    static N: AtomicUsize = AtomicUsize::new(0);
    let f = Arc::new(Factory { counts: Arc::default(), making: Mutex::new(None), loading: Mutex::new(None) });
    let dir =
        std::env::temp_dir().join(format!("practice-quit-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("images")).unwrap();
    let h = Hub::new(true, false, dir.join("saves"), Images::new(dir.join("images")), f.clone());
    (h, f, Scratch(dir))
}

fn until(what: &str, cond: impl Fn() -> bool) {
    let end = Instant::now() + WAIT;
    while !cond() {
        assert!(Instant::now() < end, "{what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn opts() -> Value {
    json!({"deck": "molecule_man", "tier": "t2"})
}

/// the threads that hold the hub are gone when its only owners are the test's: the loading thread has returned
fn loading_done(h: &Arc<Hub>) {
    until("the loading thread ends", || Arc::strong_count(h) == 1);
}

#[test]
fn a_quit_on_the_loading_screen_ends_the_game_before_it_starts() {
    let (h, f, _dir) = hub();
    let (at, go) = gate(&f.loading);
    h.new_game(&opts(), None, Default::default()).unwrap();
    at.recv_timeout(WAIT).unwrap();
    h.quit();
    go.send(()).unwrap();
    loading_done(&h);
    let c = &f.counts;
    assert_eq!((c.started.load(Ordering::SeqCst), c.closed.load(Ordering::SeqCst)), (0, 1));
}

#[test]
fn a_game_replaced_on_the_loading_screen_does_not_start() {
    let (h, f, _dir) = hub();
    let (at, go) = gate(&f.loading);
    h.new_game(&opts(), None, Default::default()).unwrap();
    at.recv_timeout(WAIT).unwrap();
    h.new_game(&json!({"deck": "molecule_man", "tier": "t2", "images": false}), None, Default::default()).unwrap();
    go.send(()).unwrap();
    let c = &f.counts;
    until("the second game starts", || c.started.load(Ordering::SeqCst) == 1);
    h.quit();
    loading_done(&h);
    assert_eq!((c.made.load(Ordering::SeqCst), c.started.load(Ordering::SeqCst)), (2, 1));
    assert_eq!(c.closed.load(Ordering::SeqCst), 2, "each game is closed once");
}

#[test]
fn a_quit_while_the_game_is_being_made_ends_it() {
    let (h, f, _dir) = hub();
    let (at, go) = gate(&f.making);
    let h2 = h.clone();
    let t = std::thread::spawn(move || h2.new_game(&opts(), None, Default::default()).map(|_| ()));
    at.recv_timeout(WAIT).unwrap();
    h.quit();
    go.send(()).unwrap();
    assert!(t.join().unwrap().is_err(), "the request is told the game did not start");
    loading_done(&h);
    let c = &f.counts;
    assert_eq!((c.started.load(Ordering::SeqCst), c.closed.load(Ordering::SeqCst)), (0, 1));
    assert!(h.state(Some("molecule_man"), true)["game"].is_null());
}

#[test]
fn a_game_made_while_another_request_made_one_ends_the_other() {
    let (h, f, _dir) = hub();
    let (at, go) = gate(&f.making);
    let h2 = h.clone();
    let o = json!({"deck": "molecule_man", "tier": "t2", "images": false});
    let (first, second) = (o.clone(), o);
    let t = std::thread::spawn(move || h2.new_game(&first, None, Default::default()).map(|_| ()));
    at.recv_timeout(WAIT).unwrap();
    h.new_game(&second, None, Default::default()).unwrap();
    let c = &f.counts;
    until("the second request's game starts", || c.started.load(Ordering::SeqCst) == 1);
    go.send(()).unwrap();
    t.join().unwrap().unwrap();
    until("the first request's game starts", || c.started.load(Ordering::SeqCst) == 2);
    assert_eq!(c.closed.load(Ordering::SeqCst), 1, "the game it replaced is ended, not left waiting");
    h.quit();
    loading_done(&h);
    assert_eq!(c.closed.load(Ordering::SeqCst), 2);
}

#[test]
fn a_quit_while_the_waiting_game_is_checked_leaves_no_lobby() {
    let (h, f, _dir) = hub();
    let (at, go) = gate(&f.making);
    let h2 = h.clone();
    let t = std::thread::spawn(move || h2.open_lobby(&opts(), "host", None).map(|_| ()));
    at.recv_timeout(WAIT).unwrap();
    h.quit();
    go.send(()).unwrap();
    assert!(t.join().unwrap().is_err());
    assert!(h.state(Some("host"), true)["lobby"].is_null());
}

/// a rewind or a start that was on its way when the game was closed starts nothing
#[test]
fn a_closed_session_does_not_start() {
    let e = sess::cali_engine();
    let deck = MY_DECKS.iter().find(|k| e.format_of(k).seats == 2).expect("a 2-seat deck").to_string();
    let tier = e.decks[deck.as_str()].tiers[0].clone();
    let mut o = Options::new(Arc::clone(&e), &deck, &tier);
    o.seed = Some(7);
    o.compare = false;
    let s = Session::new(o).unwrap();
    s.close(WAIT);
    s.start();
    assert!(!s.threads_running());
}
