//! Independent review of the second and third repair rounds, with the races their repair fixed.
//! The page cases run the served `static/app.js` in `node` against responses taken from the real dispatcher.
#[path = "session_common/mod.rs"]
mod sess;

use practice::images::Images;
use practice::server::api::{Info, NoSessions, SessionApi};
use practice::server::http::Request;
use practice::server::hub::Hub;
use practice::server::routes::{Reply, Site, dispatch};
use practice::session::api_impl::SessionHandle;
use practice::session::{Options, Session};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(20);

fn until(what: &str, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + WAIT;
    while !f() {
        assert!(Instant::now() < end, "timed out: {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        static N: AtomicUsize = AtomicUsize::new(0);
        let d =
            std::env::temp_dir().join(format!("practice-review2-{}-{}", std::process::id(), N.fetch_add(1, SeqCst)));
        std::fs::create_dir_all(d.join("images")).unwrap();
        Self(d)
    }
    fn hub(&self) -> Arc<Hub> {
        Hub::new(true, false, self.0.join("saves"), Images::new(self.0.join("images")), Arc::new(NoSessions))
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// holds the next caller that passes it until the test lets it go
#[derive(Default)]
struct Gate(Mutex<Option<(Sender<()>, Receiver<()>)>>);
impl Gate {
    fn arm(&self) -> (Receiver<()>, Sender<()>) {
        let ((at, reached), (go, wait)) = (channel(), channel());
        *self.0.lock().unwrap() = Some((at, wait));
        (reached, go)
    }
    fn pass(&self) {
        let armed = self.0.lock().unwrap().take();
        if let Some((at, wait)) = armed {
            at.send(()).unwrap();
            wait.recv_timeout(WAIT).unwrap();
        }
    }
}

/// a session that asks one decision and can refuse its answer
#[derive(Default)]
struct Refusing {
    events: Mutex<Vec<Value>>,
    refuse: AtomicBool,
    /// a second person, "b", plays too
    two: bool,
    answers: Mutex<Vec<String>>,
    at_answers: Gate,
    at_autopass: Gate,
}
impl SessionApi for Refusing {
    fn info(&self) -> Info {
        let mut humans = vec!["a".to_string()];
        if self.two {
            humans.push("b".into());
        }
        Info { deck: "a".into(), humans, waiting: true, ..Default::default() }
    }
    fn autopass_of(&self, _: &str) -> String {
        self.at_autopass.pass();
        "respond".into()
    }
    fn events_after(&self, cursor: u64, _: Duration) -> (u64, Vec<Value>) {
        std::thread::sleep(Duration::from_millis(2));
        let evs = self.events.lock().unwrap();
        (evs.len() as u64, evs.iter().skip(cursor as usize).cloned().collect())
    }
    fn start(&self) {
        self.events.lock().unwrap().push(json!({"kind":"request", "seat":"a", "ask":1,
            "request":{"kind":"mulligan","data":{},"choices":["Keep"]}}));
    }
    fn answer(&self, _: &str, _: Value) {}
    fn answer_ask(&self, _: &str, _: u64, _: Value) -> bool {
        !self.refuse.load(SeqCst)
    }
    fn undo(&self, _: i64, _: &str) -> Option<String> {
        None
    }
    fn try_it(&self, _: &Value, _: &str) -> Option<String> {
        None
    }
    fn undo_point(&self, _: i64, seat: &str) -> Option<usize> {
        self.answers.lock().unwrap().iter().rposition(|s| s == seat)
    }
    fn answer_seats(&self) -> Vec<String> {
        let seats = self.answers.lock().unwrap().clone();
        self.at_answers.pass(); // what was read is now old
        seats
    }
    fn has_try_entry(&self, _: &Value, _: &str) -> bool {
        false
    }
    fn set_autopass(&self, _: &str, _: &Value) -> Option<String> {
        None
    }
    fn hint(&self, _: &str) -> Result<Value, String> {
        Err("fixture".into())
    }
    fn review(&self, _: &str) -> Result<Value, String> {
        Err("fixture".into())
    }
    fn saved(&self, _: Option<Duration>) -> Result<Value, String> {
        Ok(json!({}))
    }
    fn close(&self, _: Duration) {}
}

fn call(site: &Site, method: &str, path: &str, body: Value) -> (u16, Value) {
    let req = Request {
        method: method.into(),
        path: path.into(),
        query: String::new(),
        headers: vec![("Cookie".into(), "practice_seat=tok".into())],
        body: if method == "POST" { body.to_string().into_bytes() } else { vec![] },
        peer: Some("127.0.0.1:12345".parse().unwrap()),
    };
    match dispatch(site, &req) {
        Reply::Respond(r) => (r.status, serde_json::from_slice(&r.body).unwrap()),
        Reply::Events { .. } => panic!("unexpected stream"),
    }
}

/// run `body` in node with the served page's `api` and `answer` functions; `body` throws when the page is wrong
fn page(body: &str) {
    let app = Path::new(env!("CARGO_MANIFEST_DIR")).join("static/app.js");
    let script = format!(
        r#"
import {{ readFileSync }} from 'node:fs';
import vm from 'node:vm';
import assert from 'node:assert/strict';
const script = readFileSync({app}, 'utf8');
const cut = (a, b) => script.slice(script.indexOf(a), script.indexOf(b));
const response = (status, data) => ({{ ok: status === 200, status, json: async () => data }});
function load(fetch) {{
  const context = vm.createContext({{ fetch }});
  vm.runInContext(`
    let pending = null, lastId = 0, lastView = null, recentTaps = [];
    function renderPrompt() {{}} function markChoices() {{}} function logLine() {{}}
    function onEvent(ev) {{ pending = ev; }}
    ${{cut('let gameNo =', '// ------------------------------------------------------------------ the table')}}
    ${{cut('async function answer(', 'const btn =')}}
  `, context);
  return (code) => vm.runInContext(code, context);
}}
{body}
"#,
        app = serde_json::to_string(app.to_str().unwrap()).unwrap(),
    );
    let out = std::process::Command::new("node").args(["--input-type=module", "-e", &script]).output().expect("node");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}

/// The server answers every refused `/api/answer` with 409 and keeps the decision pending. The page restores the
/// prompt only when the status is not 409, so it never does: the page is left with no prompt.
#[test]
fn a_refused_answer_leaves_the_page_prompt_restored() {
    let dir = Temp::new();
    let h = dir.hub();
    let s = Arc::new(Refusing::default());
    h.new_game(&json!({"images":false}), Some(s.clone()), HashMap::from([("tok".into(), "a".into())])).unwrap();
    until("a request", || h.pending_of("a").is_some());
    let site = Site::new(h.clone(), dir.0.clone(), dir.0.clone());
    let (_, before) = call(&site, "GET", "/api/state", json!({}));
    s.refuse.store(true, SeqCst);
    let (code, refusal) = call(
        &site,
        "POST",
        "/api/answer",
        json!({"game_no": before["game_no"], "id": before["pending"]["id"], "answer": "keep"}),
    );
    let (_, after) = call(&site, "GET", "/api/state", json!({}));
    assert_eq!(after["pending"], before["pending"], "the server still waits on this decision");
    h.shutdown();
    page(&format!(
        r#"
const before = {before}, after = {after}, refusal = {refusal};
let states = 0;
const run = load(async (path) => path === '/api/answer' ? response({code}, refusal) : response(200, states++ ? after : before));
await run("api('/api/state')");
run('pending = latestState.pending; lastId = latestState.last_event');
await run("answer('keep')");
assert.equal(run('pending?.id'), before.pending.id, 'the server still waits, but the page dropped the prompt (status {code})');
"#
    ));
}

/// The page keeps the highest game number it has seen. A restarted server counts from 0 again, so a page waiting on
/// the join or lobby screen then reads its own stale state for ever. Before this round the next poll recovered.
#[test]
fn a_waiting_page_recovers_after_the_server_restarts() {
    let dir = Temp::new();
    let state = |h: &Arc<Hub>| {
        let site = Site::new(h.clone(), dir.0.clone(), dir.0.clone());
        call(&site, "GET", "/api/state", json!({})).1
    };
    let first = dir.hub();
    // a lobby advances the number too; NoSessions makes none, so a game stands in
    first.new_game(&json!({"images":false}), Some(Arc::new(Refusing::default())), HashMap::new()).unwrap();
    let old = state(&first);
    first.shutdown();
    let restarted = dir.hub();
    let new = state(&restarted);
    assert!(new["game_no"].as_u64() < old["game_no"].as_u64());
    restarted.shutdown();
    page(&format!(
        r#"
const states = [{old}, {new}];
const run = load(async () => response(200, states.shift()));
await run("api('/api/state')");
const r = await run("api('/api/state')");
assert.equal(r.data.game_no, {no}, 'the restarted server\'s state was thrown away');
"#,
        no = new["game_no"],
    ));
}

/// The host clicks Cancel after the friend has joined and before the lobby's next poll: the quit is refused, and the
/// page must show the running game rather than the setup screen.
#[test]
fn a_cancel_that_loses_to_a_join_shows_the_running_game() {
    let dir = Temp::new();
    let h = dir.hub();
    let code = h.open_lobby(&json!({"deck":"noctis","images":false}), "tok", Some(Arc::new(Refusing::default())));
    let code = code.unwrap();
    let site = Site::new(h.clone(), dir.0.clone(), dir.0.clone());
    let (_, lobby) = call(&site, "GET", "/api/state", json!({}));
    assert!(lobby["lobby"].is_object(), "{lobby}");
    assert_eq!(h.join("guest", &json!(code), &json!("korvold")), None);
    let (status, refusal) = call(&site, "POST", "/api/quit", json!({"game_no": lobby["game_no"]}));
    assert_eq!(status, 409, "{refusal}");
    let (_, running) = call(&site, "GET", "/api/state", json!({}));
    assert!(running["game"].is_object(), "{running}");
    h.shutdown();
    page(&format!(
        r#"
const states = [{lobby}, {running}];
const nodes = {{}}, screens = [];
let entered = 0;
const context = vm.createContext({{
  fetch: async (path) => path === '/api/quit' ? response({status}, {refusal}) : response(200, states.shift()),
  location: {{ port: '8000' }}, catalog: {{ decks: [] }}, inFormat: () => '', toast: () => {{}},
  el: (tag, attrs = {{}}, ...kids) => ({{ tag, attrs, kids }}),
  $: (sel) => nodes[sel] ||= {{ replaceChildren(...kids) {{ this.kids = kids; }} }},
  screen: (name) => screens.push(name), enterGame: async () => {{ entered++; }},
  setTimeout: () => 0, clearTimeout: () => {{}},
}});
vm.runInContext(cut('let gameNo =', '// ------------------------------------------------------------------ the table')
  + cut('let pollTimer =', 'let joinDeck ='), context);
await vm.runInContext('showLobby()', context);
const find = (n) => Array.isArray(n) ? n.map(find).find(Boolean)
  : n?.kids && (n.kids.includes('Cancel') ? n : find(n.kids));
await find(nodes['#lobby'].kids).attrs.onclick();
assert.deepEqual(screens, ['lobby'], 'the page left the lobby for the wrong screen');
assert.equal(entered, 1, 'the running game is not shown');
"#
    ));
}

/// Two refreshes of the proposal's text, the one that read first applying last.
#[test]
fn a_late_refresh_never_puts_an_older_count_back() {
    let dir = Temp::new();
    let h = dir.hub();
    let s = Arc::new(Refusing { two: true, answers: Mutex::new(vec!["a".into()]), ..Default::default() });
    h.new_game(&json!({"images":false}), Some(s.clone()), HashMap::new()).unwrap();
    until("a request", || h.pending_of("a").is_some());
    assert_eq!(h.request_rewind("a", "undo", &json!(1)).0, None);
    let (reached, go) = s.at_answers.arm();
    let early = h.clone();
    let early = std::thread::spawn(move || early.state(Some("b"), false));
    reached.recv_timeout(WAIT).unwrap();
    s.answers.lock().unwrap().push("a".into());
    h.state(Some("b"), false);
    go.send(()).unwrap();
    early.join().unwrap();
    let events = h.events_after(0, Duration::ZERO);
    let last = events.iter().rfind(|e| e["kind"] == "proposal").unwrap();
    let text = last["proposal"]["text"].as_str().unwrap();
    assert!(text.contains("take back 2 of their answers"), "{text}");
    h.shutdown();
}

/// A refresh that read the history just before an Undo cut it, and applies after the next request was made: the longer
/// history it saw is gone, and must neither be shown nor keep the right count out.
#[test]
fn a_refresh_from_before_an_undo_never_reaches_the_next_request() {
    let dir = Temp::new();
    let h = dir.hub();
    let s = Arc::new(Refusing { two: true, answers: Mutex::new(vec!["a".into(); 4]), ..Default::default() });
    h.new_game(&json!({"images":false}), Some(s.clone()), HashMap::new()).unwrap();
    until("a request", || h.pending_of("a").is_some());
    assert_eq!(h.request_rewind("a", "undo", &json!(1)).0, None);
    let (reached, go) = s.at_answers.arm();
    let early = h.clone();
    let early = std::thread::spawn(move || early.state(Some("b"), false));
    reached.recv_timeout(WAIT).unwrap();
    let first = h.state(Some("b"), false)["proposal"]["id"].clone();
    assert_eq!(h.approve(Some("b"), &first, false), None);
    s.answers.lock().unwrap().truncate(2);
    assert_eq!(h.request_rewind("a", "undo", &json!(1)).0, None);
    go.send(()).unwrap();
    early.join().unwrap();
    let events = h.events_after(0, Duration::ZERO);
    let shown = events.iter().rfind(|e| e["kind"] == "proposal").unwrap()["proposal"]["text"].as_str().unwrap();
    assert!(shown.contains("take back 1 of their answers"), "{shown}");
    let text = h.state(Some("b"), false)["proposal"]["text"].as_str().unwrap().to_string();
    assert!(text.contains("take back 1 of their answers"), "{text}");
    h.shutdown();
}

/// An answer recorded, and refreshed, between a request's read of the history and its appearance is in its text.
#[test]
fn a_request_counts_an_answer_recorded_while_it_was_made() {
    let dir = Temp::new();
    let h = dir.hub();
    let s = Arc::new(Refusing { two: true, answers: Mutex::new(vec!["a".into()]), ..Default::default() });
    h.new_game(&json!({"images":false}), Some(s.clone()), HashMap::new()).unwrap();
    until("a request", || h.pending_of("a").is_some());
    let (reached, go) = s.at_answers.arm();
    let hub = h.clone();
    let asking = std::thread::spawn(move || hub.request_rewind("a", "undo", &json!(1)).0);
    reached.recv_timeout(WAIT).unwrap();
    s.answers.lock().unwrap().push("a".into());
    h.state(Some("b"), false); // the answer's own refresh: no request to correct yet
    go.send(()).unwrap();
    assert_eq!(asking.join().unwrap(), None);
    let events = h.events_after(0, Duration::ZERO);
    let shown = events.iter().rfind(|e| e["kind"] == "proposal").unwrap()["proposal"]["text"].as_str().unwrap();
    assert!(shown.contains("take back 2 of their answers"), "{shown}");
    h.shutdown();
}

/// A new game replaces the running one while a state request is being answered.
#[test]
fn a_state_request_spanning_a_new_game_takes_its_seat_from_that_game() {
    let dir = Temp::new();
    let h = dir.hub();
    let s = Arc::new(Refusing::default());
    h.new_game(&json!({"images":false}), Some(s.clone()), HashMap::from([("tok".into(), "a".into())])).unwrap();
    let (reached, go) = s.at_autopass.arm();
    let (hub, root) = (h.clone(), dir.0.clone());
    let asking = std::thread::spawn(move || {
        let site = Site::new(hub, root.clone(), root);
        call(&site, "GET", "/api/state", json!({})).1
    });
    reached.recv_timeout(WAIT).unwrap();
    let next = Some(Arc::new(Refusing::default()) as Arc<dyn SessionApi>);
    h.new_game(&json!({"images":false}), next, HashMap::from([("tok".into(), "b".into())])).unwrap();
    go.send(()).unwrap();
    let state = asking.join().unwrap();
    assert_eq!(state["game"]["you"], "b", "the new game was rendered for the old game's seat");
    h.shutdown();
}

/// A restarted server counts its games from 0 again, so an old page's number can name one of its games.
#[test]
fn a_command_from_before_a_restart_is_refused_though_the_numbers_match() {
    let dir = Temp::new();
    let run = || {
        let h = dir.hub();
        h.new_game(&json!({"images":false}), Some(Arc::new(Refusing::default())), HashMap::new()).unwrap();
        let site = Site::new(h.clone(), dir.0.clone(), dir.0.clone());
        let (_, state) = call(&site, "GET", "/api/state", json!({}));
        (h, site, state)
    };
    let (first, _, old) = run();
    first.shutdown();
    let (restarted, site, new) = run();
    assert_eq!(old["game_no"], new["game_no"]);
    let (status, refusal) = call(&site, "POST", "/api/quit", json!({"game_no": old["game_no"], "run": old["run"]}));
    assert_eq!((status, &refusal["old_game"]), (409, &json!(true)), "{refusal}");
    assert!(call(&site, "GET", "/api/state", json!({})).1["game"].is_object(), "the old page ended the new game");
    let (status, ok) = call(&site, "POST", "/api/quit", json!({"game_no": new["game_no"], "run": new["run"]}));
    assert_eq!(status, 200, "{ok}");
    restarted.shutdown();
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
fn answer_next(s: &Arc<Session>, cursor: &mut u64, ev: Value) -> Value {
    assert_eq!(ev["kind"], "request", "{ev}");
    assert!(s.answer_ask(ev["seat"].as_str().unwrap(), ev["ask"].as_u64(), &sess::simple_answer(&ev["request"])));
    next(s, cursor)
}

/// Both pages log "Undo: N actions taken back" from the reset's `undone`. An approved Undo now goes back to the pinned
/// decision, taking later answers of the asker too, but still reports the count asked for.
#[test]
fn the_undo_message_counts_what_an_approved_undo_took_back() {
    let mut o = Options::new(sess::cali_engine(), "tymna_esior", "");
    o.partner = Some("molecule_man".into());
    o.ai = "adaptive".into();
    o.seed = Some(4242);
    o.max_rounds = 2;
    o.compare = false;
    let s = Live(Session::new(o).unwrap());
    s.0.start();
    let mut cursor = 0;
    let first = next(&s.0, &mut cursor);
    let asker = first["seat"].as_str().unwrap().to_string();
    let other = s.0.humans.iter().find(|k| **k != asker).unwrap().clone();
    let mut ev = answer_next(&s.0, &mut cursor, first);
    let dir = Temp::new();
    let h = dir.hub();
    h.new_game(&json!({"images":false}), Some(Arc::new(SessionHandle(s.0.clone()))), HashMap::new()).unwrap();
    let target = s.0.undo_point(1, &asker).unwrap();
    assert_eq!(h.request_rewind(&asker, "undo", &json!(1)).0, None);
    let id = h.state(Some(&other), false)["proposal"]["id"].clone();
    while s.0.undo_point(1, &asker) == Some(target) {
        ev = answer_next(&s.0, &mut cursor, ev);
    }
    let taken = SessionHandle(s.0.clone()).answer_seats()[target..].iter().filter(|k| **k == asker).count();
    assert!(taken > 1);
    assert_eq!(h.approve(Some(&other), &id, true), None);
    let (_, evs) = s.0.events_after(cursor, WAIT);
    let reset = evs.iter().find(|e| e["kind"] == "reset").expect("a reset");
    assert_eq!(reset["undone"], json!(taken), "the pages log this as the number of actions taken back");
    h.shutdown();
}
