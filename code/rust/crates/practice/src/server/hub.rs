//! `Hub` (Python's `server.Hub`): the current game and its event history, seats by browser cookie, the two-player
//! lobby, Undo/Try it approval, saved games and the autosave. Shared by the request handlers as an `Arc<Hub>`; the
//! lock is never held across a wait on the session.

use super::api::{Info, SessionApi, SessionFactory};
use super::http::safe_join;
use super::lan::lan_addresses;
use crate::catalog::MY_DECKS;
use crate::images::{Images, load_printings};
use crate::session::BUSY;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub const AUTOSAVE: &str = "autosave.json";
/// an Undo or Try it the other person hasn't answered: a new one may replace it
const PROPOSAL_WAIT: Duration = Duration::from_secs(60);
/// a game (or a waiting game) that was still being made when Quit came
const ENDED: &str = "The game was ended before it started.";

pub(crate) const OLD_GAME: &str = "This page belongs to another game. Reload the page.";

/// Resolve the browser's seat and its game in one hub critical section. Direct Rust callers already name a seat.
#[derive(Clone, Copy)]
pub enum Actor<'a> {
    Seat(Option<&'a str>),
    Browser { game: Option<u64>, token: &'a str, local: bool },
}
impl Actor<'_> {
    fn seat(self, st: &State) -> Result<Option<String>, String> {
        match self {
            Self::Seat(s) => Ok(s.map(String::from)),
            Self::Browser { game, token, local } => {
                if game.is_some_and(|g| g != st.game_no) {
                    return Err(OLD_GAME.into());
                }
                Ok(Hub::seat_in(st, token, local))
            }
        }
    }
}

#[derive(Clone)]
pub struct Lobby {
    pub opts: Value,
    pub code: String,
    pub host: String,
    pub session: Option<Arc<dyn SessionApi>>,
    pub deck: String,
    pub partner: Option<String>,
    pub tier: Option<String>,
    /// the table's format key (None: Commander)
    pub format: Option<String>,
}

struct Proposal {
    id: u64,
    by: String,
    to: String,
    what: &'static str,
    n: Value,
    at: Instant,
    text: String,
    target: usize,
    generation: u64,
    /// the `Hub::history_read` its text was last made from
    read: u64,
}

impl Proposal {
    fn description(&self, name: &str, seats: &[String], generation: u64) -> String {
        if self.generation != generation || self.target >= seats.len() {
            return "That decision no longer exists; decline this request and ask again.".into();
        }
        let mine = seats[self.target..].iter().filter(|s| **s == self.by).count();
        let theirs = seats[self.target..].iter().filter(|s| **s == self.to).count();
        format!(
            "{name} asks to take back {mine} of their answers and {theirs} of yours, including all answers given since the request. Return to answer {}.{}",
            self.target + 1,
            if self.what == "tryit" { " Then try the AI's choice." } else { "" }
        )
    }

    /// the event that asks the other person
    fn event(&self) -> Value {
        json!({"kind": "proposal", "seat": self.to, "proposal": {"id": self.id, "text": self.text}})
    }
}

/// marks an approved Undo or Try it of game `.1` as under way, until it goes out of scope (a panic included)
struct Rewinding<'a>(&'a Hub, u64);

impl Drop for Rewinding<'_> {
    fn drop(&mut self) {
        let mut st = self.0.lock();
        if st.rewinding == Some(self.1) {
            st.rewinding = None;
        }
    }
}

struct Answering<'a>(&'a Hub, u64);
impl Drop for Answering<'_> {
    fn drop(&mut self) {
        let mut st = self.0.lock();
        if st.answering == Some(self.1) {
            st.answering = None;
            self.0.cond.notify_all();
        }
    }
}

#[derive(Default)]
pub struct State {
    session: Option<Arc<dyn SessionApi>>,
    info: Option<Info>,
    /// the history of the current game, each event with its routing (see `sse::for_seat`)
    events: Vec<Value>,
    /// seat -> the request waiting for its answer: its event, and the session's number for the decision (`ask`)
    pending: HashMap<String, (Value, u64)>,
    /// seat -> the latest view of the table from that seat
    views: HashMap<String, Value>,
    images: Value,
    /// deck key -> card name -> the image files of each copy (the decks with data/printings/<key>.txt)
    printed: Value,
    tools: Map<String, Value>,
    /// browser cookie -> the seat it plays in this game
    tokens: HashMap<String, String>,
    lobby: Option<Lobby>,
    proposal: Option<Proposal>,
    /// the game whose approved Undo or Try it is being done
    rewinding: Option<u64>,
    /// request being delivered outside the hub lock; the pump waits for its result
    answering: Option<u64>,
    next_proposal: u64,
    next_id: u64,
    game_no: u64,
    /// how many times Quit (or the shutdown) has ended things: a game asked for before the last one does not start
    quits: u64,
}

pub struct Hub {
    pub lan: bool,
    pub app: bool,
    pub saves: PathBuf,
    pub images: Images,
    pub factory: Arc<dyn SessionFactory>,
    /// this run of the server: game numbers start from 0 again in the next one
    pub run: String,
    /// numbers the reads of a game's history, each taken before the read begins: a read begun after a change has a later
    /// number than any begun before it
    history_reads: AtomicU64,
    st: Mutex<State>,
    cond: Condvar,
    stopped: AtomicBool,
    #[cfg(test)]
    events_snapshot: crate::TestHook,
    #[cfg(test)]
    over_added: crate::TestHook,
    image_cancel: Mutex<Option<Arc<crate::images::Cancellation>>>,
}

/// `str(x)` as Python prints a JSON value
fn pystr(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "None".into(),
        Value::Bool(b) => if *b { "True" } else { "False" }.into(),
        other => other.to_string(),
    }
}

/// local time formatted with strftime
pub fn now(fmt: &str) -> String {
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        let f = std::ffi::CString::new(fmt).unwrap_or_default();
        let mut buf = [0u8; 64];
        let n = libc::strftime(buf.as_mut_ptr() as *mut libc::c_char, buf.len(), f.as_ptr(), &tm);
        String::from_utf8_lossy(&buf[..n]).into_owned()
    }
}

/// `n` random bytes (the operating system's source, else the std hasher's keys)
pub fn random_bytes(n: usize) -> Vec<u8> {
    use std::io::Read;
    let mut b = vec![0u8; n];
    if std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).is_ok() {
        return b;
    }
    use std::hash::{BuildHasher, Hasher};
    for (i, x) in b.iter_mut().enumerate() {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_usize(i);
        h.write_u128(
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0),
        );
        *x = h.finish() as u8;
    }
    b
}

/// a new browser cookie value (url-safe, 22 characters)
pub fn new_token() -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    random_bytes(22).iter().map(|b| A[(*b & 63) as usize] as char).collect()
}

fn obj(v: &Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap_or_default()
}

impl Hub {
    pub fn new(lan: bool, app: bool, saves: PathBuf, images: Images, factory: Arc<dyn SessionFactory>) -> Arc<Hub> {
        let st = State { images: json!({}), printed: json!({}), next_proposal: 1, next_id: 1, ..Default::default() };
        Arc::new(Hub {
            lan,
            app,
            saves,
            images,
            factory,
            run: new_token(),
            history_reads: AtomicU64::new(0),
            st: Mutex::new(st),
            cond: Condvar::new(),
            stopped: AtomicBool::new(false),
            image_cancel: Mutex::new(None),
            #[cfg(test)]
            events_snapshot: Default::default(),
            #[cfg(test)]
            over_added: Default::default(),
        })
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.st.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// stop the background threads (the server is shutting down)
    pub fn shutdown(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        let _ = self.end_game(Actor::Seat(None), false);
    }

    // ------------------------------------------------------------------ games
    pub fn new_game(
        self: &Arc<Self>,
        opts: &Value,
        sess: Option<Arc<dyn SessionApi>>,
        tokens: HashMap<String, String>,
    ) -> Result<Arc<dyn SessionApi>, String> {
        let since = self.quits();
        self.new_game_since(opts, sess, tokens, since)
    }

    fn quits(&self) -> u64 {
        self.lock().quits
    }

    /// `new_game` asked for when Quit had come `since` times: another Quit since then, while the game was being made,
    /// means it does not start
    fn new_game_since(
        self: &Arc<Self>,
        opts: &Value,
        sess: Option<Arc<dyn SessionApi>>,
        tokens: HashMap<String, String>,
        since: u64,
    ) -> Result<Arc<dyn SessionApi>, String> {
        let epoch = self.end_checked(opts.get("game_no").and_then(Value::as_u64), since)?;
        let sess = match sess {
            Some(s) => s,
            None => self.factory.new_session(opts)?,
        };
        let info = sess.info();
        let cancel = Arc::new(crate::images::Cancellation::default());
        let (no, replaced);
        {
            let mut st = self.lock();
            if st.quits != since
                || (opts.get("game_no").is_some() && st.game_no != epoch)
                || self.stopped.load(Ordering::SeqCst)
            {
                drop(st);
                sess.close(Duration::from_secs(30));
                return Err(ENDED.into());
            }
            st.game_no += 1;
            if let Some(old) = self.image_cancel.lock().unwrap_or_else(|e| e.into_inner()).replace(cancel.clone()) {
                old.cancel();
            }
            // another request's game may have come in while this one was being made: it is ended below
            replaced = st.session.replace(sess.clone()).filter(|old| !Arc::ptr_eq(old, &sess));
            st.info = Some(info);
            st.events.clear();
            st.pending.clear();
            st.views.clear();
            st.images = json!({});
            st.printed = json!({});
            let t = &opts["tools"];
            st.tools = ["hint", "undo", "compare"]
                .iter()
                .map(|k| (k.to_string(), Value::Bool(t.get(*k).map(|v| truthy(v)).unwrap_or(true))))
                .collect();
            st.tokens = tokens;
            st.proposal = None;
            no = st.game_no;
        }
        if let Some(old) = replaced {
            old.close(Duration::from_secs(30));
        }
        let (h, s) = (self.clone(), sess.clone());
        std::thread::Builder::new()
            .name("practice-pump".into())
            .spawn(move || h.pump(s, no))
            .map_err(|e| e.to_string())?;
        let (h, s, want) = (self.clone(), sess.clone(), opts.get("images").map(truthy).unwrap_or(true));
        std::thread::Builder::new()
            .name("practice-images".into())
            .spawn(move || h.load_images(s, no, want, cancel))
            .map_err(|e| e.to_string())?;
        Ok(sess)
    }

    /// the loading screen: card images for this game's decks, then the game starts
    fn load_images(
        self: &Arc<Self>,
        sess: Arc<dyn SessionApi>,
        no: u64,
        want_images: bool,
        cancel: Arc<crate::images::Cancellation>,
    ) {
        let (mut found, mut printed) = Default::default();
        if want_images {
            let info = sess.info();
            let names = self.factory.card_names(&info);
            let mut prints = self.images.dir.parent().map(|d| load_printings(d, &info.seats)).unwrap_or_default();
            for m in prints.values_mut() {
                m.retain(|n, _| names.contains(n)); // only the cards in this game's lists
            }
            let mut progress =
                |d: usize, t: usize| self.feed(no, &sess, json!({"kind": "loading", "done": d, "total": t}));
            match self.images.prepare_online_cancellable(&names, &prints, &mut progress, &cancel) {
                Ok(f) => (found, printed) = f,
                Err(e) => {
                    // images are a nicety: the game starts without them, with the ones already on disk
                    found = self.images.cached(&names);
                    printed = self.images.cached_printed(&prints);
                    self.feed(no, &sess, json!({"kind": "log", "text": format!("(card images unavailable: {e})")}));
                }
            }
        }
        // `printed`: each deck's own printings (deck key -> card name -> files of each copy); `images` by name
        self.feed(no, &sess, json!({"kind": "images", "images": found, "printed": printed}));
        // Snapshot permission under the hub lock; Session::start checks its own closed state if Quit follows.
        let st = self.lock();
        if st.game_no != no || st.session.is_none() || self.stopped.load(Ordering::SeqCst) {
            return; // replaced or quit while loading
        }
        drop(st);
        sess.start();
    }

    /// an event of the hub's own into the history of game `no`
    fn feed(&self, no: u64, sess: &Arc<dyn SessionApi>, ev: Value) {
        let mut st = self.lock();
        if st.game_no == no && st.session.as_ref().is_some_and(|s| Arc::ptr_eq(s, sess)) {
            self.add(&mut st, ev);
        }
    }

    /// Quit: the running game and the waiting one end, and so does one still being made
    pub fn quit(&self) {
        let _ = self.quit_from(Actor::Seat(None));
    }

    pub fn quit_from(&self, actor: Actor<'_>) -> Option<String> {
        self.end_game(actor, true)
    }

    fn end_game(&self, actor: Actor<'_>, forget: bool) -> Option<String> {
        let sess = {
            let mut st = self.lock();
            if let Err(e) = actor.seat(&st) {
                return Some(e);
            }
            st.quits += 1;
            self.detach(&mut st, forget)
        };
        if let Some(s) = sess {
            s.close(Duration::from_secs(30));
        }
        None
    }

    /// Detach and remove only this game's autosave under the same lock as installation and autosave writes.
    fn detach(&self, st: &mut State, forget: bool) -> Option<Arc<dyn SessionApi>> {
        let s = st.session.take();
        if let Some(c) = self.image_cancel.lock().unwrap_or_else(|e| e.into_inner()).take() {
            c.cancel();
        }
        if forget {
            self.forget_autosave();
        }
        st.pending.clear();
        st.answering = None;
        st.lobby = None;
        st.proposal = None;
        self.cond.notify_all();
        s
    }

    fn end_checked(&self, expected: Option<u64>, since: u64) -> Result<u64, String> {
        let (sess, no) = {
            let mut st = self.lock();
            if expected.is_some_and(|n| n != st.game_no) {
                return Err(OLD_GAME.into());
            }
            if st.quits != since {
                return Err(ENDED.into());
            }
            let sess = self.detach(&mut st, false);
            (sess, st.game_no)
        };
        if let Some(s) = sess {
            s.close(Duration::from_secs(30));
        }
        Ok(no)
    }

    // ------------------------------------------------------------------ two players
    /// a two-player game waiting for the second person; returns the join code
    pub fn open_lobby(&self, opts: &Value, host: &str, sess: Option<Arc<dyn SessionApi>>) -> Result<String, String> {
        let since = self.quits();
        self.open_lobby_since(opts, host, sess, since)
    }

    fn open_lobby_since(
        &self,
        opts: &Value,
        host: &str,
        sess: Option<Arc<dyn SessionApi>>,
        since: u64,
    ) -> Result<String, String> {
        if sess.is_none() {
            // the settings are checked now, not when the second person arrives. A second deck stands in for the friend's:
            // the first of the other decks that passes (a format may refuse some), else the first one's refusal
            let deck = opts["deck"].as_str().unwrap_or("");
            let mut others: Vec<&str> = MY_DECKS.iter().filter(|k| **k != deck).copied().collect();
            if others.is_empty() {
                others.push(""); // no other deck at all: the factory says what is missing
            }
            let mut first_err = None;
            let mut passed = false;
            for partner in others {
                match self.factory.check_two(opts, partner) {
                    Ok(()) => {
                        passed = true;
                        break;
                    }
                    Err(e) => {
                        first_err.get_or_insert(e);
                    }
                }
            }
            if !passed {
                return Err(first_err.unwrap_or_default());
            }
        }
        let epoch = self.end_checked(opts.get("game_no").and_then(Value::as_u64), since)?;
        let code = format!("{:06}", u32::from_le_bytes(random_bytes(4).try_into().unwrap_or([0; 4])) % 1_000_000);
        let info = sess.as_ref().map(|s| s.info());
        let mut st = self.lock();
        if st.quits != since || st.game_no != epoch {
            return Err(ENDED.into());
        }
        st.game_no += 1;
        st.lobby = Some(Lobby {
            opts: opts.clone(),
            code: code.clone(),
            host: host.to_string(),
            deck: info
                .as_ref()
                .map(|i| i.deck.clone())
                .unwrap_or_else(|| opts["deck"].as_str().unwrap_or("").to_string()),
            partner: info.as_ref().and_then(|i| i.partner.clone()),
            format: opts["format"].as_str().map(String::from).or(info.as_ref().map(|i| i.format.clone())),
            tier: opts["tier"].as_str().map(String::from).or(info.and_then(|i| i.tier)),
            session: sess,
        });
        self.cond.notify_all();
        Ok(code)
    }

    /// the second person joins the waiting game with its code; `None`, or why not
    pub fn join(self: &Arc<Self>, token: &str, code: &Value, deck: &Value) -> Option<String> {
        self.join_from(None, token, code, deck)
    }
    pub fn join_from(
        self: &Arc<Self>,
        expected: Option<u64>,
        token: &str,
        code: &Value,
        deck: &Value,
    ) -> Option<String> {
        let since;
        let epoch;
        let lb = {
            let st = self.lock();
            if expected.is_some_and(|n| n != st.game_no) {
                return Some(OLD_GAME.into());
            }
            since = st.quits;
            epoch = st.game_no;
            let Some(lb) = st.lobby.as_ref() else {
                return Some("There is no game waiting for a second player.".into());
            };
            let given = match code {
                Value::Null => String::new(),
                v => pystr(v).trim().to_string(),
            };
            if given != lb.code {
                return Some("That code is not right: the host's screen shows it.".into());
            }
            let deck_s = deck.as_str();
            if let Some(p) = &lb.partner
                && deck_s != Some(p.as_str())
            {
                return Some(format!("This saved game goes on with the {p} deck."));
            }
            let Some(deck_s) = deck_s.filter(|d| MY_DECKS.contains(d)) else {
                return Some(format!("deck: one of {}", MY_DECKS.join(", ")));
            };
            if deck_s == lb.deck {
                return Some("The host plays that deck: pick another.".into());
            }
            if token == lb.host {
                return Some("This browser is the host's: join from the other computer.".into());
            }
            lb.clone()
        };
        let deck = deck.as_str().unwrap_or("").to_string();
        if lb.session.is_none() {
            if let Err(why) = self.factory.check_two(&lb.opts, &deck) {
                return Some(why);
            }
        }
        let mut opts = obj(&lb.opts);
        opts.insert("game_no".into(), json!(epoch));
        opts.insert("partner".into(), json!(deck));
        let opts = Value::Object(opts);
        // A refusal leaves the lobby in place. Build before claiming it, then recheck its identity atomically.
        let sess = match &lb.session {
            Some(s) => s.clone(),
            None => match self.factory.new_session(&opts) {
                Ok(s) => s,
                Err(why) => return Some(why),
            },
        };
        {
            let mut st = self.lock();
            if st.quits != since || st.game_no != epoch || st.lobby.as_ref().is_none_or(|l| l.code != lb.code) {
                drop(st);
                if lb.session.is_none() {
                    sess.close(Duration::from_secs(30));
                }
                return Some("There is no game waiting for a second player.".into());
            }
            st.lobby = None;
        }
        let tokens: HashMap<String, String> = [(lb.host, lb.deck), (token.to_string(), deck)].into();
        self.new_game_since(&opts, Some(sess), tokens, since).err()
    }

    /// the waiting game as a page sees it: the host also gets the code and the address to give
    fn lobby_info(&self, lb: Option<&Lobby>, local: bool, addresses: &[String]) -> Value {
        let Some(lb) = lb else { return Value::Null };
        let mut d = json!({"deck": lb.deck, "partner": lb.partner, "tier": lb.tier, "loaded": lb.session.is_some(),
            "format": lb.format.as_deref().unwrap_or("commander")});
        if local {
            d["code"] = json!(lb.code);
            d["addresses"] = json!(addresses);
        }
        d
    }

    /// the seat a browser plays in the current game (a page on the host computer without one plays the first seat),
    /// or None. A game the host has ended keeps its seats until the next starts
    pub fn seat_of(&self, token: &str, local: bool) -> Option<String> {
        Self::seat_in(&self.lock(), token, local)
    }

    fn seat_in(st: &State, token: &str, local: bool) -> Option<String> {
        if let Some(s) = st.tokens.get(token) {
            return Some(s.clone());
        }
        if local { st.session.as_ref().and(st.info.as_ref()).map(|i| i.deck.clone()) } else { None }
    }

    /// Undo (`what` "undo": seat's last n answers) or Try it ("tryit": seat's decision n). One person: done now.
    /// Two: the other person is asked first. Returns (why not, the name asked)
    pub fn request_rewind(&self, seat: &str, what: &'static str, n: &Value) -> (Option<String>, Option<String>) {
        self.request_rewind_from(Actor::Seat(Some(seat)), what, n)
    }

    pub fn request_rewind_from(
        &self,
        actor: Actor<'_>,
        what: &'static str,
        n: &Value,
    ) -> (Option<String>, Option<String>) {
        let (sess, seat, no) = {
            let st = self.lock();
            let seat = match actor.seat(&st) {
                Ok(Some(s)) => s,
                Ok(None) => return (Some("You have no seat in this game.".into()), None),
                Err(e) => return (Some(e), None),
            };
            let Some(sess) = st.session.clone() else { return (Some("There is no game running.".into()), None) };
            if st.rewinding == Some(st.game_no) {
                return (Some(BUSY.into()), None);
            }
            (sess, seat, st.game_no)
        };
        let info = sess.info();
        let read = self.history_read();
        let generation = sess.generation();
        let busy = sess.busy();
        let undo_target = sess.undo_point(n.as_i64().unwrap_or(1), &seat);
        let seats = sess.answer_seats();
        let has_try = what != "tryit" || sess.has_try_entry(n, &seat);
        if sess.generation() != generation {
            return (Some(BUSY.into()), None);
        }
        {
            let mut st = self.lock();
            if st.game_no != no || st.session.as_ref().is_none_or(|s| !Arc::ptr_eq(s, &sess)) {
                return (Some("There is no game running.".into()), None);
            }
            let seat = seat.as_str();
            if what == "undo" && !st.tools.get("undo").map(truthy).unwrap_or(true) {
                return (Some("Undo is switched off for this game.".into()), None);
            }
            let other = info.humans.iter().find(|k| k.as_str() != seat).cloned();
            if let Some(other) = other {
                // what is asked is read from the game: not while it is being taken back
                if st.rewinding == Some(st.game_no) || busy {
                    return (Some(BUSY.into()), None);
                }
                let target = if what == "undo" {
                    let Some(to) = undo_target else {
                        return (Some("Nothing to undo yet.".into()), None);
                    };
                    to
                } else {
                    if !has_try {
                        return (Some("That decision has no AI choice to try.".into()), None);
                    }
                    n.as_u64().unwrap_or(usize::MAX as u64) as usize
                };
                if let Some(p) = &st.proposal {
                    if p.at.elapsed() < PROPOSAL_WAIT {
                        return (
                            Some(format!("Still waiting for {} to answer the last request.", info.name_of(&p.to))),
                            None,
                        );
                    }
                    let id = p.id;
                    self.push(&mut st, json!({"kind": "proposal_done", "id": id}));
                }
                let name = info.name_of(seat);
                let id = st.next_proposal;
                st.next_proposal += 1;
                let mut p = Proposal {
                    id,
                    by: seat.into(),
                    to: other.clone(),
                    what,
                    n: n.clone(),
                    at: Instant::now(),
                    text: String::new(),
                    target,
                    generation,
                    read,
                };
                p.text = p.description(&name, &seats, generation);
                self.push(&mut st, p.event());
                st.proposal = Some(p);
                drop(st);
                self.refresh_proposal(&sess); // an answer recorded since the history was read found no request to refresh
                return (None, Some(info.name_of(&other)));
            }
        }
        (self.rewind(&sess, what, n, &seat), None)
    }

    fn rewind(&self, sess: &Arc<dyn SessionApi>, what: &str, n: &Value, seat: &str) -> Option<String> {
        if what == "undo" { sess.undo(n.as_i64().unwrap_or(1), seat) } else { sess.try_it(n, seat) }
    }

    /// the other person's answer to an Undo or Try it; `None`, or why not
    pub fn approve(&self, seat: Option<&str>, pid: &Value, yes: bool) -> Option<String> {
        self.approve_from(Actor::Seat(seat), pid, yes)
    }
    pub fn approve_from(&self, actor: Actor<'_>, pid: &Value, yes: bool) -> Option<String> {
        let (sess, what, n, by, no, target, generation);
        {
            let mut st = self.lock();
            let seat = match actor.seat(&st) {
                Ok(s) => s,
                Err(e) => return Some(e),
            };
            let seat = seat.as_deref();
            let ok = matches!((&st.session, &st.proposal), (Some(_), Some(p)) if pid.as_u64() == Some(p.id) && Some(p.to.as_str()) == seat);
            if !ok {
                return Some("That request is no longer open.".into());
            }
            let p = st.proposal.take()?;
            let s = st.session.clone()?;
            self.push(&mut st, json!({"kind": "proposal_done", "id": p.id}));
            if !yes {
                let who =
                    st.info.as_ref().map_or_else(|| seat.unwrap_or("").to_string(), |i| i.name_of(seat.unwrap_or("")));
                let text = format!("{who} said no to the {}.", if p.what == "undo" { "Undo" } else { "Try it" });
                self.push(&mut st, json!({"kind": "declined", "seat": p.by, "text": text}));
                return None;
            }
            (sess, what, n, by, no, target, generation) = (s, p.what, p.n, p.by, st.game_no, p.target, p.generation);
            st.rewinding = Some(no);
        }
        let rewinding = Rewinding(self, no);
        let why = sess.rewind_to(target, generation, what, &n, &by);
        drop(rewinding);
        if let Some(w) = &why {
            let mut st = self.lock();
            // nothing to say in a game that has taken this one's place
            if st.game_no == no && st.session.is_some() {
                self.push(&mut st, json!({"kind": "declined", "seat": by, "text": w}));
            }
        }
        why
    }

    // ------------------------------------------------------------------ events
    /// the session's events into the history, until a newer game replaces it
    fn pump(self: &Arc<Self>, sess: Arc<dyn SessionApi>, no: u64) {
        let mut cursor = 0;
        loop {
            let (c, evs) = sess.events_after(cursor, Duration::from_secs(1));
            cursor = c;
            if self.stopped.load(Ordering::SeqCst) {
                return;
            }
            for ev in evs {
                self.refresh_proposal(&sess);
                if !self.process_event(no, ev.clone()) {
                    return;
                }
                if ev["kind"] == "request" && sess.info().partner.is_none() {
                    self.autosave(&sess, no);
                }
            }
            let st = self.lock();
            if st.game_no != no || st.session.is_none() {
                return;
            }
        }
    }

    fn process_event(&self, no: u64, ev: Value) -> bool {
        let mut st = self.lock();
        while st.game_no == no && st.session.is_some() && st.answering.is_some() {
            st = self.cond.wait(st).unwrap_or_else(|e| e.into_inner());
        }
        if st.game_no != no || st.session.is_none() {
            return false;
        }
        self.add(&mut st, ev.clone());
        if ev["kind"] == "over" && ev["how"] != "closed" {
            #[cfg(test)]
            self.over_added.run();
            self.forget_autosave();
        }
        true
    }

    /// (holding the lock) record one session event
    fn add(&self, st: &mut State, ev: Value) {
        let Some(info) = st.info.clone() else { return };
        let kind = ev["kind"].as_str().unwrap_or("").to_string();
        if kind == "reset" {
            // Undo: the game restarts; what came before is replayed
            st.events.clear();
            st.pending.clear();
            st.views.clear();
        }
        let mut views: Option<Map<String, Value>> = ev.get("views").and_then(|v| v.as_object().cloned());
        if views.is_none() && !ev["view"].is_null() {
            views = Some([(info.deck.clone(), ev["view"].clone())].into_iter().collect());
        }
        let mut out;
        if kind == "request" {
            let req = &ev["request"];
            let seat = ev["seat"].as_str().filter(|s| !s.is_empty()).map(String::from).unwrap_or(info.deck.clone());
            let mut data = obj(&req["data"]);
            if let Some(v) = data.remove("view") {
                views = Some([(seat.clone(), v)].into_iter().collect());
            }
            out = obj(&json!({"kind": "request", "request": {"kind": req["kind"], "prompt": req["prompt"],
                "choices": req["choices"], "data": data}, "seat": seat, "who": info.name_of(&seat)}));
        } else {
            out = obj(&ev);
            out.remove("view");
            out.remove("views");
            if kind == "images" {
                st.images = ev["images"].clone();
                st.printed = ev["printed"].clone();
            }
        }
        if let Some(views) = views.filter(|v| !v.is_empty()) {
            for (k, v) in &views {
                if !v.is_null() {
                    st.views.insert(k.clone(), v.clone());
                }
            }
            out.insert(
                "views".into(),
                Value::Object(
                    views.keys().map(|k| (k.clone(), st.views.get(k).cloned().unwrap_or(Value::Null))).collect(),
                ),
            );
        }
        let out = self.push(st, Value::Object(out));
        if kind == "request" {
            let ask = ev["ask"].as_u64().unwrap_or(0);
            st.pending.insert(out["seat"].as_str().unwrap_or("").to_string(), (out, ask));
        } else if kind == "reset"
            && let Some(ev) = st.proposal.as_ref().map(Proposal::event)
        {
            // a request standing now was made after the rewind (an approved one is taken first, and none is made while
            // it is done): the history it was in has been cleared, so it is asked again
            self.push(st, ev);
        }
    }

    /// (holding the lock) one event into the history, numbered; returns it
    fn push(&self, st: &mut State, mut out: Value) -> Value {
        out["id"] = json!(st.next_id);
        st.next_id += 1;
        st.events.push(out.clone());
        self.cond.notify_all();
        out
    }

    pub fn answer(&self, seat: Option<&str>, rid: &Value, value: Value) -> Option<String> {
        self.answer_from(Actor::Seat(seat), rid, value)
    }
    pub fn answer_from(&self, actor: Actor<'_>, rid: &Value, value: Value) -> Option<String> {
        const ANSWERED: &str = "That decision has already been answered.";
        let mut st = self.lock();
        let seat = match actor.seat(&st) {
            Ok(s) => s,
            Err(e) => return Some(e),
        };
        let seat = seat.as_deref();
        let Some(s) = st.session.clone() else { return Some("There is no game running.".into()) };
        let p = seat.and_then(|k| st.pending.get(k));
        let Some(&(_, ask)) = p.filter(|(p, _)| p["id"] == *rid && !rid.is_null()) else {
            return Some(ANSWERED.into());
        };
        if st.answering.is_some() {
            return Some(ANSWERED.into());
        }
        let seat_s = seat?.to_string();
        let request_id = rid.as_u64()?;
        st.answering = Some(request_id);
        let answering = Answering(self, request_id);
        drop(st);
        if !s.answer_ask(&seat_s, ask, value) {
            return Some(ANSWERED.into());
        }
        let mut st = self.lock();
        if st.session.as_ref().is_some_and(|current| Arc::ptr_eq(current, &s))
            && st.pending.get(&seat_s).is_some_and(|(p, _)| p["id"] == *rid)
        {
            st.pending.remove(&seat_s);
            let who = st.info.as_ref().map_or_else(|| seat_s.clone(), |i| i.name_of(&seat_s));
            self.push(&mut st, json!({"kind": "decided", "by": seat_s, "who": who}));
        }
        drop(st);
        drop(answering);
        self.refresh_proposal(&s);
        None
    }

    fn history_read(&self) -> u64 {
        self.history_reads.fetch_add(1, Ordering::SeqCst)
    }

    fn refresh_proposal(&self, sess: &Arc<dyn SessionApi>) {
        let read = self.history_read();
        let seats = sess.answer_seats();
        let generation = sess.generation();
        let mut st = self.lock();
        if st.session.as_ref().is_none_or(|s| !Arc::ptr_eq(s, sess)) {
            return;
        }
        let name = st.proposal.as_ref().map(|p| st.info.as_ref().map_or_else(|| p.by.clone(), |i| i.name_of(&p.by)));
        let Some(p) = st.proposal.as_mut() else {
            return;
        };
        // The session was read before the hub was locked: a refresher that read later may have been here first. (Every
        // change of the history is followed by a refresh, so the last one always gets through.)
        if read < p.read {
            return;
        }
        p.read = read;
        let text = p.description(name.as_deref().unwrap_or(""), &seats, generation);
        if text != p.text {
            p.text = text;
            let ev = p.event();
            self.push(&mut st, ev);
        }
    }

    pub fn undo(&self, n: i64, seat: Option<&str>) -> Option<String> {
        let sess = self.lock().session.clone();
        let Some(sess) = sess else { return Some("There is no game running.".into()) };
        let seat = seat.map(String::from).unwrap_or_else(|| sess.info().deck);
        self.request_rewind(&seat, "undo", &json!(n)).0
    }

    // ------------------------------------------------------------------ saved games
    /// the file's name, or why not
    pub fn save(&self) -> Result<String, String> {
        self.save_from(Actor::Seat(None))
    }
    pub fn save_from(&self, actor: Actor<'_>) -> Result<String, String> {
        let (sess, tools) = {
            let st = self.lock();
            actor.seat(&st)?;
            (st.session.clone(), st.tools.clone())
        };
        let Some(sess) = sess else { return Err("There is no game to save.".into()) };
        let info = sess.info();
        if !info.waiting && !info.finished && !info.failed {
            return Err("Save when the game is waiting on a decision (not while the AI players play).".into());
        }
        let mut data = sess.saved(None)?;
        data["tools"] = Value::Object(tools);
        data["saved_at"] = json!(now("%Y-%m-%d %H:%M"));
        let partner = info.partner.as_ref().map(|p| format!("+{p}")).unwrap_or_default();
        // the format is in the name unless it is Commander (whose names are as they always were)
        let format = if info.format.is_empty() || info.format == "commander" {
            String::new()
        } else {
            format!("-{}", info.format)
        };
        // the tier is in the name when there is one (a table of people only has none)
        let tier = info.tier.as_ref().map(|t| format!("-{t}")).unwrap_or_default();
        let name = format!("{}-{}{}{}{}-{}.json", now("%Y%m%d-%H%M%S"), info.deck, partner, format, tier, info.seed);
        std::fs::create_dir_all(&self.saves).map_err(|e| e.to_string())?;
        std::fs::write(self.saves.join(&name), data.to_string()).map_err(|e| e.to_string())?;
        Ok(name)
    }

    /// the game, waiting on your decision, into autosave.json (a failure only skips this one)
    fn autosave(&self, sess: &Arc<dyn SessionApi>, no: u64) {
        let Ok(mut data) = sess.saved(Some(Duration::from_millis(500))) else { return };
        data["saved_at"] = json!(now("%Y-%m-%d %H:%M"));
        // Serialize and write without the hub lock. Only publication is coupled to this game's identity.
        data["tools"] = {
            let st = self.lock();
            if st.game_no != no || st.session.is_none() {
                return;
            }
            Value::Object(st.tools.clone())
        };
        if std::fs::create_dir_all(&self.saves).is_err() {
            return;
        }
        let tmp = self.saves.join(format!("{AUTOSAVE}.{no}.tmp"));
        if std::fs::write(&tmp, data.to_string()).is_ok() {
            let st = self.lock();
            if st.game_no == no && st.session.is_some() {
                let _ = std::fs::rename(&tmp, self.saves.join(AUTOSAVE));
            }
        }
        let _ = std::fs::remove_file(tmp);
    }

    pub fn forget_autosave(&self) {
        let _ = std::fs::remove_file(self.saves.join(AUTOSAVE));
    }

    /// the game saved by itself, as the saves list shows a game, or null
    pub fn autosaved(&self) -> Value {
        self.saves_list(true).into_iter().next().unwrap_or(Value::Null)
    }

    pub fn saves_list(&self, autosave: bool) -> Vec<Value> {
        let mut names: Vec<String> = std::fs::read_dir(&self.saves)
            .map(|rd| rd.flatten().filter_map(|e| e.file_name().into_string().ok()).collect())
            .unwrap_or_default();
        names.sort();
        names.reverse();
        let mut out = vec![];
        for name in names {
            if !name.ends_with(".json") || (name == AUTOSAVE) != autosave {
                continue;
            }
            let Some(d) = std::fs::read_to_string(self.saves.join(&name))
                .ok()
                .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            else {
                continue;
            };
            out.push(
                json!({"name": name, "deck": d["deck"], "partner": d["partner"], "format": d["format"].as_str().unwrap_or("commander"),
                "tier": d["tier"], "seed": d["seed"], "round": d["round"], "finished": d["finished"], "saved_at": d["saved_at"]}),
            );
        }
        out
    }

    /// `Ok(None)`, `Ok(Some(code))` for a two-player game (it waits for the second person), or the reason it can't
    pub fn load(self: &Arc<Self>, name: &Value, images: bool, host: &str) -> Result<Option<String>, String> {
        self.load_from(None, name, images, host)
    }
    pub fn load_from(
        self: &Arc<Self>,
        expected: Option<u64>,
        name: &Value,
        images: bool,
        host: &str,
    ) -> Result<Option<String>, String> {
        let (epoch, since) = {
            let st = self.lock();
            if expected.is_some_and(|n| n != st.game_no) {
                return Err(OLD_GAME.into());
            }
            (st.game_no, st.quits)
        };
        let no_save = || "No such saved game.".to_string();
        let path = safe_join(&self.saves, &pystr(name)).filter(|p| p.is_file()).ok_or_else(no_save)?;
        let load = || -> Result<(Value, Arc<dyn SessionApi>), String> {
            let data: Value = serde_json::from_str(&std::fs::read_to_string(&path).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
            let tools = data
                .get("tools")
                .cloned()
                .filter(|t| t.as_object().is_some_and(|o| !o.is_empty()))
                .unwrap_or(json!({}));
            let compare = tools.get("compare").map(truthy).unwrap_or(true);
            Ok((tools, self.factory.load_session(&data, compare)?))
        };
        let (tools, sess) = load().map_err(|e| format!("That saved game can't be loaded: {e}"))?;
        let info = sess.info();
        if info.partner.is_some() {
            if !self.lan {
                return Err("A two-player game: start the server with --lan to play it with your friend.".into());
            }
            return self
                .open_lobby_since(
                    &json!({"tools": tools, "images": images, "tier": info.tier, "game_no": epoch}),
                    host,
                    Some(sess),
                    since,
                )
                .map(Some);
        }
        self.new_game_since(
            &json!({"tools": tools, "images": images, "game_no": epoch}),
            Some(sess),
            HashMap::new(),
            since,
        )?;
        Ok(None)
    }

    pub fn review(&self, seat: Option<&str>) -> Result<Value, String> {
        let sess = self.lock().session.clone();
        let Some(sess) = sess else { return Err("There is no game.".into()) };
        let Some(seat) = seat else { return Err("You have no seat in this game.".into()) };
        sess.review(seat)
    }

    pub fn set_autopass(&self, seat: Option<&str>, mode: &Value) -> Option<String> {
        self.set_autopass_from(Actor::Seat(seat), mode)
    }
    pub fn set_autopass_from(&self, actor: Actor<'_>, mode: &Value) -> Option<String> {
        let (sess, seat, no) = {
            let st = self.lock();
            let seat = match actor.seat(&st) {
                Ok(Some(s)) => s,
                Ok(None) => return Some("You have no seat in this game.".into()),
                Err(e) => return Some(e),
            };
            let Some(sess) = st.session.clone() else { return Some("There is no game running.".into()) };
            (sess, seat, st.game_no)
        };
        let why = sess.set_autopass(&seat, mode);
        let st = self.lock();
        if st.game_no != no || st.session.is_none() {
            return Some("There is no game running.".into());
        }
        why
    }

    pub fn hint(&self, seat: Option<&str>) -> Result<Value, String> {
        self.hint_from(Actor::Seat(seat))
    }
    pub fn hint_from(&self, actor: Actor<'_>) -> Result<Value, String> {
        let seat;
        let sess = {
            let st = self.lock();
            let Some(sess) = st.session.clone() else { return Err("There is no game running.".into()) };
            seat = actor.seat(&st)?;
            if st.rewinding == Some(st.game_no) {
                return Err(BUSY.into());
            }
            if seat.is_none() {
                return Err("You have no seat in this game.".into());
            }
            if !st.tools.get("hint").map(truthy).unwrap_or(true) {
                return Err("Hint is switched off for this game.".into());
            }
            sess
        };
        if sess.busy() {
            return Err(BUSY.into());
        }
        let before = sess.generation();
        let hint = sess.hint(seat.as_deref().unwrap_or(""));
        // worked out for a game that a rewind or a Quit has since taken away
        if sess.generation() != before {
            return Err("There is no decision waiting for you.".into());
        }
        hint
    }

    pub fn state(&self, seat: Option<&str>, local: bool) -> Value {
        self.state_of(Actor::Seat(seat), local)
    }

    /// `state` for a browser: its seat is that of the game rendered, though a new one may come in meanwhile
    pub fn state_for(&self, token: &str, local: bool) -> Value {
        self.state_of(Actor::Browser { game: None, token, local }, local)
    }

    fn state_of(&self, actor: Actor<'_>, local: bool) -> Value {
        let addresses = if local && self.lan { lan_addresses() } else { vec![] };
        let (st, seat, autopass) = loop {
            let (sess, no, seat) = {
                let st = self.lock();
                // no game number to refuse, so this can't fail
                (st.session.clone(), st.game_no, actor.seat(&st).unwrap_or_default())
            };
            let autopass = match (&sess, &seat) {
                (Some(s), Some(seat)) => s.autopass_of(seat),
                _ => "respond".into(),
            };
            if let Some(s) = &sess {
                self.refresh_proposal(s);
            }
            let st = self.lock();
            if st.game_no == no && st.session.is_some() == sess.is_some() {
                break (st, seat, autopass);
            }
        };
        let (sess, seat) = (st.session.as_ref(), seat.as_deref());
        let game = match (sess, seat) {
            (Some(_), Some(seat)) => {
                let i = st.info.as_ref().expect("installed session metadata");
                json!({"deck": i.deck, "tier": i.tier, "format": i.format, "seed": i.seed, "seats": i.seats, "profile": i.profile, "ai": i.ai,
                    "tools": st.tools, "you": seat, "humans": i.humans,
                    "names": i.names.iter().cloned().collect::<HashMap<_, _>>(), "autopass": autopass})
            }
            _ => Value::Null,
        };
        let p =
            st.proposal.as_ref().filter(|p| Some(p.to.as_str()) == seat).map(|p| json!({"id": p.id, "text": p.text}));
        let pending = seat.and_then(|k| st.pending.get(k)).map(|p| p.0.clone());
        json!({"run": self.run, "game_no": st.game_no, "game": game, "busy": sess.is_some() && seat.is_none(), "host": local, "lan": self.lan,
            "lobby": self.lobby_info(st.lobby.as_ref(), local, &addresses), "view": seat.and_then(|k| st.views.get(k)).cloned(),
            "pending": pending, "images": st.images, "printed": st.printed,
            "last_event": st.events.last().map(|e| e["id"].clone()).unwrap_or(json!(0)),
            "proposal": p})
    }

    /// events with id > since (waits up to `timeout` for one); empty on timeout
    pub fn events_after(&self, since: u64, timeout: Duration) -> Vec<Value> {
        self.events_locked(since, timeout).1
    }

    /// `events_after`, with the seat the browser has in the game those events are of (`seat_of`, read with them: a new
    /// game may give the browser another seat, which must not see the old game as that seat)
    pub fn events_for(&self, since: u64, timeout: Duration, token: &str, local: bool) -> (Vec<Value>, Option<String>) {
        let (st, evs) = self.events_locked(since, timeout);
        #[cfg(test)]
        self.events_snapshot.run();
        let seat = Self::seat_in(&st, token, local);
        (evs, seat)
    }

    fn events_locked(&self, since: u64, timeout: Duration) -> (MutexGuard<'_, State>, Vec<Value>) {
        let mut st = self.lock();
        if !st.events.last().is_some_and(|e| e["id"].as_u64().unwrap_or(0) > since)
            && !self.stopped.load(Ordering::SeqCst)
        {
            st = self.cond.wait_timeout(st, timeout).unwrap_or_else(|e| e.into_inner()).0;
        }
        let evs = st.events.iter().filter(|e| e["id"].as_u64().unwrap_or(0) > since).cloned().collect();
        (st, evs)
    }

    /// the seat's waiting request event, if any
    pub fn pending_of(&self, seat: &str) -> Option<Value> {
        self.lock().pending.get(seat).map(|p| p.0.clone())
    }

    pub fn stopped(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
    }

    /// wake the event streams (shutdown)
    pub fn wake(&self) {
        self.cond.notify_all();
    }
}

/// Python truthiness of a JSON value
pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

#[cfg(test)]
#[path = "../hub_race_tests.rs"]
mod race_tests;
