//! Independent review of the second and third repair rounds. Each ignored case is an open defect.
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

/// a session that asks one decision and can refuse its answer
#[derive(Default)]
struct Refusing {
    events: Mutex<Vec<Value>>,
    refuse: AtomicBool,
}
impl SessionApi for Refusing {
    fn info(&self) -> Info {
        Info { deck: "a".into(), humans: vec!["a".into()], waiting: true, ..Default::default() }
    }
    fn autopass_of(&self, _: &str) -> String {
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
#[ignore = "open: the page never restores the prompt after a refused answer (every refusal is a 409)"]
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
#[ignore = "open: after a server restart the page ignores every state it is given"]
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
#[ignore = "open: the reset after an approved Undo understates how many of the asker's answers were taken back"]
fn the_undo_message_counts_what_an_approved_undo_took_back() {
    let mut o = Options::new(sess::cali_engine(), "tymna_esior", "");
    o.partner = Some("jin_gitaxias".into());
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
