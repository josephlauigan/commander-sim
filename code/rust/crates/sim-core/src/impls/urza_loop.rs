//! Urza, Lord High Artificer with unlimited colourless mana and no certain finisher. His {5} ("shuffle your library,
//! then exile the top card; until end of turn you may play it without paying its mana cost") is then a random loop: the
//! cards come out one at a time in a random order. Walking Ballista exiled this way is cast with X = 0 and dies, so the
//! loop wins only when something that gets at the Ballista while it is still in the library comes out first:
//!
//! - an engine that fetches it: Staff of Domination (draws to it), Fabricate, Trinket Mage, Inventors' Fair, Tezzeret,
//!   Cruel Captain (−3), Tezzeret the Seeker (−X for the Staff);
//! - a draw that may find it: The One Ring, Endless Atlas, War Room, Sensei's Divining Top, Thought Monitor,
//!   Thoughtcast, Brainstorm, Ponder;
//! - Mystic Forge: the new top card is seen after each activation, and the Ballista there is cast from the top.
//!
//! [`chance`] gives the probability of that from the counts of those cards in the library (the order is not read), and
//! [`run`] carries the loop out card by card in the library's actual order. Both follow one policy: a card that fetches
//! or draws is used as soon as p has it, the Forge casts what it can from the top, and no other card that moves cards in
//! the library is cast before the Ballista is found or gone. Once it is gone the loop goes on for the free permanents,
//! down to [`KEEP`] cards in the library. A coloured card in the hand is paid from the blue mana p has when the loop
//! starts (what the loop puts out later is left alone), a Brainstorm puts back first what the loop has no use for, and a
//! Ponder that shows nothing to take shuffles.
//!
//! Not used (the offer and the play-out both leave them out): Windfall, Karn's and Ugin's exiling draws, Skullclamp,
//! Reshape and Whir of Invention (X is 0 when cast free), and the untappers that would draw twice with one engine.

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

use crate::cards::Types;
use crate::engine::cast::{cast_allowed, cast_held};
use crate::engine::cost::Paid;
use crate::engine::mana::{cost_of, pay_price};
use crate::engine::pool::Kind;
use crate::engine::stack::ability_run;
use crate::engine::zones::{self, Enter};
use crate::flow::Res;
use crate::ids::{CardId, PermId, PlayerId};
use crate::impls::combos::{casts_in_a_row, draws_freely, paid_by_colourless, stopped_once_out};
use crate::impls::line_check as check;
use crate::state::{Ctx, DataKey, Game, Val};

/// cards left in the library once the Ballista is gone and the loop goes on for permanents only
pub const KEEP: usize = 10;

const BALLISTA: &str = "Walking Ballista";
const URZA: &str = "Urza, Lord High Artificer";
/// permanents that move cards of the library as they come in: not cast while the Ballista may still be found
const MOVES_LIBRARY: [&str; 8] = [
    "Solemn Simulacrum",
    "Emry, Lurker of the Loch",
    "Tribute Mage",
    "Trophy Mage",
    "Sculpting Steel",
    "Trinket Mage",
    "Thought Monitor",
    "Tezzeret the Seeker",
];

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Engine {
    Staff,
    Fabricate,
    Trinket,
    Fair,
    Captain,
    Seeker,
    Forge,
    Ring,
    Atlas,
    WarRoom,
    Top,
    Monitor,
    Thoughtcast,
    Brainstorm,
    Ponder,
}

const ENGINES: [(Engine, &str); 15] = [
    (Engine::Staff, "Staff of Domination"),
    (Engine::Fabricate, "Fabricate"),
    (Engine::Trinket, "Trinket Mage"),
    (Engine::Fair, "Inventors' Fair"),
    (Engine::Captain, "Tezzeret, Cruel Captain"),
    (Engine::Seeker, "Tezzeret the Seeker"),
    (Engine::Forge, "Mystic Forge"),
    (Engine::Ring, "The One Ring"),
    (Engine::Atlas, "Endless Atlas"),
    (Engine::WarRoom, "War Room"),
    (Engine::Top, "Sensei's Divining Top"),
    (Engine::Monitor, "Thought Monitor"),
    (Engine::Thoughtcast, "Thoughtcast"),
    (Engine::Brainstorm, "Brainstorm"),
    (Engine::Ponder, "Ponder"),
];

impl Engine {
    /// fetches the Ballista for certain
    fn wins(self) -> bool {
        matches!(
            self,
            Engine::Staff | Engine::Fabricate | Engine::Trinket | Engine::Fair | Engine::Captain | Engine::Seeker
        )
    }

    /// cards it draws, once
    fn draws(self) -> u8 {
        match self {
            Engine::Ring | Engine::Atlas | Engine::WarRoom | Engine::Top => 1,
            Engine::Monitor | Engine::Thoughtcast => 2,
            Engine::Brainstorm => 3,
            _ => 0,
        }
    }
}

fn name(g: &Game, c: CardId) -> &str {
    &g.db.get(c).name
}

fn engine_of(g: &Game, c: CardId) -> Option<Engine> {
    let n = name(g, c);
    ENGINES.iter().find(|x| x.1 == n).map(|x| x.0)
}

fn in_library(g: &Game, p: PlayerId, n: &str) -> Option<CardId> {
    g.player(p).library.iter().copied().find(|&c| name(g, c) == n)
}

fn in_hand(g: &Game, p: PlayerId, n: &str) -> Option<CardId> {
    g.player(p).hand.iter().copied().find(|&c| name(g, c) == n)
}

fn live(g: &Game, m: PermId) -> bool {
    let x = g.perm(m);
    x.on_bf && !x.phased
}

fn permanent(g: &Game, p: PlayerId, n: &str) -> Option<PermId> {
    g.player(p).perms.iter().copied().find(|&m| live(g, m) && g.perm(m).cd.is_some_and(|c| name(g, c) == n))
}

fn land(g: &Game, p: PlayerId, n: &str) -> Option<PermId> {
    g.player(p).lands.iter().copied().find(|&l| !g.perm(l).tapped && g.perm(l).cd.is_some_and(|c| name(g, c) == n))
}

/// p's abilities of this card are not stopped
fn usable(g: &Game, p: PlayerId, c: CardId) -> bool {
    !stopped_once_out(g, p, name(g, c), g.db.get(c).creature)
}

fn artifacts(g: &Game, p: PlayerId) -> i32 {
    crate::engine::values::artifact_count(g, p) as i32
}

/// the card can be got at for free (from exile), and does its work once it is out
fn works_from_exile(g: &Game, p: PlayerId, e: Engine, c: CardId) -> bool {
    match e {
        Engine::Fair => {
            g.player(p).lands_played < 1 && artifacts(g, p) >= 3 && check::search_ok(g, p) && usable(g, p, c)
        }
        // (the land drop goes to Inventors' Fair while one may still turn up)
        Engine::WarRoom => {
            g.player(p).lands_played < 1
                && in_library(g, p, "Inventors' Fair").is_none()
                && draws_freely(g, p)
                && g.player(p).life > g.player(p).ident.count() as i32
        }
        _ if !check::free_cast_ok(g, p, c, "exile") => false,
        Engine::Staff | Engine::Ring | Engine::Atlas | Engine::Top => {
            draws_freely(g, p)
                && usable(g, p, c)
                && (e != Engine::Atlas || crate::impls::karn_engines::atlas_ready(g, p))
                // (the Staff untaps itself; the others tap the turn they enter)
                && (e == Engine::Staff || !crate::engine::repl::would_enter_tapped(g, p, true))
        }
        Engine::Fabricate => check::search_ok(g, p),
        Engine::Trinket => check::search_ok(g, p) && check::enters_work(g, p, true),
        Engine::Captain => check::search_ok(g, p) && usable(g, p, c),
        Engine::Seeker => {
            usable(g, p, c)
                && check::search_ok(g, p)
                && in_library(g, p, "Staff of Domination")
                    .is_some_and(|s| usable(g, p, s) && draws_freely(g, p) && check::enters_work(g, p, false))
        }
        Engine::Forge => {
            !stopped_once_out(g, p, "Mystic Forge", false)
                && in_library(g, p, BALLISTA).is_some_and(|b| cast_allowed(g, p, b, "lib"))
        }
        Engine::Monitor => draws_freely(g, p) && check::enters_work(g, p, true),
        Engine::Thoughtcast | Engine::Brainstorm | Engine::Ponder => draws_freely(g, p),
    }
}

/// ... and from the hand: a land needs the land drop, a coloured spell its colours
fn works_from_hand(g: &Game, p: PlayerId, e: Engine, c: CardId) -> bool {
    match e {
        Engine::Fair | Engine::WarRoom => works_from_exile(g, p, e, c),
        _ => {
            cast_allowed(g, p, c, "hand")
                && !paid_by_colourless(g, p, std::iter::once(c)).is_empty()
                && works_from_exile(g, p, e, c)
        }
    }
}

/// a card the Forge casts from the top of the library with this loop's mana
fn from_top(g: &Game, p: PlayerId, c: CardId) -> bool {
    let d = g.db.get(c);
    !d.land
        && (d.types.has(Types::ARTIFACT) || crate::impls::colourless::colourless_spell(d))
        && !cost_of(g, p, c).pips().chars().any(|x| "WUBRG".contains(x))
        && cast_allowed(g, p, c, "lib")
}

/// a card with nothing to find that the loop casts when it meets it: a permanent that stays
fn filler_permanent(g: &Game, c: CardId) -> bool {
    let d = g.db.get(c);
    d.perm && !d.land && d.xcount == 0 && !MOVES_LIBRARY.contains(&&*d.name)
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Special {
    engine: Engine,
    /// usable when drawn into the hand
    hand: bool,
    /// the Forge casts it from the top
    top: bool,
    /// cards it draws (The One Ring already out draws one more for each burden counter)
    draws: u8,
    /// blue mana it costs from the hand
    pips: u8,
}

/// no Top on its way back to the library
const NONE: u8 = 255;

/// the Forge is not found yet: how many of the cards left it can cast from the top doesn't matter until it is
const UNREAD: u16 = 127;

/// a card whose place p knows that the loop has no use for (`State::back`; 0: none, 2 + i: special `i`)
const JUNK: u8 = 1;

/// the loop between two cards moving
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct State {
    /// cards in the library whose order p doesn't know, the Ballista among them
    n: u16,
    /// those of them that do nothing for the loop but that the Forge casts from the top (`UNREAD` without the Forge)
    c: u16,
    /// the specials still among them
    unseen: u32,
    /// the specials drawn or had, not yet used
    held: u32,
    forge: bool,
    /// draws the effect now resolving still makes
    pending: u8,
    /// those draws are a Brainstorm's: two cards go back on top after them
    brainstorm: bool,
    /// the cards a Brainstorm put on top of the library: [the deeper, the top one]
    back: [u8; 2],
    /// Sensei's Divining Top, on its way back (index of its special) or already on top (`top_placed`)
    top_back: u8,
    top_placed: bool,
    /// cards in the hand the loop has no use for, as many as a Brainstorm asks for at most
    junk: u8,
    /// blue mana left for cards in the hand (0 and no `pips` when there is enough for all of them)
    blue: u8,
    /// specials in the hand that the loop can't cast from there: a Brainstorm puts them back first (they are cast free
    /// if Urza exiles them again). Kept only with a Brainstorm among the specials.
    idle: u32,
}

impl State {
    /// the whole state in one word (n and c under 128, at most 16 specials, blue under 8)
    fn key(&self) -> u128 {
        let top = if self.top_back == NONE { 31 } else { u128::from(self.top_back) };
        u128::from(self.n)
            | u128::from(self.c) << 7
            | u128::from(self.unseen) << 14
            | u128::from(self.held) << 30
            | u128::from(self.forge) << 46
            | u128::from(self.pending) << 47
            | u128::from(self.brainstorm) << 50
            | u128::from(self.back[0]) << 51
            | u128::from(self.back[1]) << 56
            | top << 61
            | u128::from(self.top_placed) << 66
            | u128::from(self.junk) << 67
            | u128::from(self.blue) << 69
            | u128::from(self.idle) << 72
    }

    fn known(&self) -> u16 {
        u16::from(self.back[0] != 0) + u16::from(self.back[1] != 0)
    }

    /// the cards in the library: those in no known place, a Brainstorm's and the Top
    fn cards(&self) -> u16 {
        self.n + self.known() + u16::from(self.top_placed)
    }

    /// the top known card leaves the library
    fn take_top(&mut self) -> u8 {
        let top = self.back[1];
        self.back = [0, self.back[0]];
        top
    }

    /// the library is shuffled: what p knew the place of is among the unknown cards again
    fn shuffle(&mut self) {
        for x in std::mem::take(&mut self.back) {
            if x != 0 {
                self.n += 1;
                if x > JUNK {
                    self.unseen |= 1 << (x - 2);
                }
            }
        }
        if self.top_placed {
            self.unseen |= 1 << self.top_back;
            self.n += 1;
            self.top_placed = false;
        }
        self.top_back = NONE;
    }
}

/// a multiplying hash for the one-word keys
#[derive(Default)]
struct Mix(u64);

impl Hasher for Mix {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write_u64(u64::from(b));
        }
    }

    fn write_u64(&mut self, x: u64) {
        let h = (self.0 ^ x).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        self.0 = h ^ (h >> 32);
    }

    fn write_u128(&mut self, x: u128) {
        self.write_u64(x as u64);
        self.write_u64((x >> 64) as u64);
    }
}

type Seen = HashMap<u128, f64, BuildHasherDefault<Mix>>;

/// what was worked out before: the specials, the start, the fillers, those of them the Forge casts and the junk that
/// counts
type Asked = (Vec<Special>, u128, u16, u16, u8);

thread_local! {
    static WORKED: RefCell<HashMap<Asked, f64>> = RefCell::new(HashMap::new());
}

/// a card of the library picked by chance (`Odds::pick`)
enum Pick {
    Ballista,
    Special(usize),
    Other(u32),
}

struct Odds {
    specials: Vec<Special>,
    /// the cards that do nothing for the loop as it starts, and those of them the Forge casts from the top
    fillers: u16,
    castable: u16,
    /// the junk a Brainstorm still asks for (0 without one)
    junk_cap: u8,
    seen: Seen,
    /// more states came up than are worked out exactly (`STATES`)
    over: bool,
    /// Some: one way through is played by chance at each branch instead of all of them (the seed's state)
    dice: Option<u64>,
}

/// the states worked out exactly (about a tenth of a second); a start with more is played out `TRIALS` times instead
const STATES: usize = 150_000;
/// the odds are then within 0.004 (one standard error)
const TRIALS: u32 = 20_000;

impl Odds {
    /// the Forge is found: how many of the filler cards still in the library it casts is read off what was there at the
    /// start (every set of them is as likely: nothing has told them apart)
    fn forged(&mut self, mut s: State) -> f64 {
        s.forge = true;
        if s.c != UNREAD {
            return self.next(s);
        }
        let left = u32::from(s.n).saturating_sub(1 + s.unseen.count_ones()).min(u32::from(self.fillers));
        let (all, good) = (u32::from(self.fillers), u32::from(self.castable));
        if self.dice.is_some() {
            let mut c = 0;
            for drawn in 0..left {
                c += u32::from(self.roll(all - drawn) < good - c);
            }
            s.c = c as u16;
            return self.next(s);
        }
        // hypergeometric: `left` of `all` fillers remain, c of them among the `good`
        let low = left.saturating_sub(all - good);
        let mut weight = 1.0;
        let mut total = 0.0;
        let mut x = 0.0;
        for c in low..=left.min(good) {
            if c > low {
                weight *= f64::from(good - c + 1) * f64::from(left - c + 1)
                    / (f64::from(c) * f64::from(all - good + c - left));
            }
            s.c = c as u16;
            total += weight;
            x += weight * self.next(s);
        }
        if total > 0.0 { x / total } else { 0.0 }
    }

    /// a number under `n`, by chance (only while playing out)
    fn roll(&mut self, n: u32) -> u32 {
        let d = self.dice.as_mut().expect("playing out");
        // splitmix64
        *d = d.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = *d;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((u64::from((z >> 32) as u32) * u64::from(n)) >> 32) as u32
    }

    /// one card of the library by chance: the Ballista, a special still among them, or the how-manyeth other card
    fn pick(&mut self, s: State) -> Pick {
        let r = self.roll(u32::from(s.n));
        if r == 0 {
            return Pick::Ballista;
        }
        let mut left = r - 1;
        for i in 0..self.specials.len() {
            if s.unseen & (1 << i) != 0 {
                if left == 0 {
                    return Pick::Special(i);
                }
                left -= 1;
            }
        }
        Pick::Other(left)
    }

    fn without(&self, mut s: State, i: usize) -> State {
        s.unseen &= !(1 << i);
        s.n -= 1;
        s
    }

    /// a card of no use comes into the hand
    fn junked(&self, mut s: State) -> State {
        s.junk = (s.junk + 1).min(self.junk_cap);
        s
    }

    /// special `i` sits in the hand, not to be cast from there
    fn idled(&self, mut s: State, i: usize) -> State {
        if self.junk_cap > 0 {
            s.idle |= 1 << i;
        }
        s
    }

    /// what follows: the next draw, the next engine in hand, the Forge's look or Urza's next activation
    fn next(&mut self, s: State) -> f64 {
        let key = s.key();
        if self.dice.is_none() {
            if let Some(&x) = self.seen.get(&key) {
                return x;
            }
            if self.over || self.seen.len() >= STATES {
                self.over = true;
                return 0.0;
            }
        }
        let x = if s.pending > 0 {
            self.draw(s)
        } else if s.brainstorm {
            self.put_back(s)
        } else if s.held != 0 {
            let i = s.held.trailing_zeros() as usize;
            let mut t = s;
            t.held &= !(1 << i);
            let pips = self.specials[i].pips;
            if pips > t.blue {
                let t = self.idled(t, i);
                self.next(t)
            } else {
                t.blue -= pips;
                self.have(t, i)
            }
        } else if s.forge && s.top_placed {
            1.0 // the Forge casts Top from the top: it draws until the Ballista
        } else if s.forge && s.back[1] == 0 {
            self.look(s)
        } else if s.forge && s.back[1] > JUNK && self.specials[usize::from(s.back[1] - 2)].top {
            let mut t = s;
            let i = usize::from(t.take_top() - 2);
            self.have(t, i)
        } else {
            self.activate(s)
        };
        if self.dice.is_none() {
            self.seen.insert(key, x);
        }
        x
    }

    /// p has engine `i` (cast from exile, from the top, or from the hand)
    fn have(&mut self, mut s: State, i: usize) -> f64 {
        let e = self.specials[i].engine;
        if e.wins() {
            return 1.0;
        }
        match e {
            Engine::Forge => {
                if s.top_back != NONE {
                    return 1.0; // Top sits on the library: the Forge casts it, and it draws until the Ballista
                }
                self.forged(s)
            }
            Engine::Top => {
                if s.forge {
                    return 1.0;
                }
                if s.cards() == 0 {
                    return self.next(s);
                }
                s.pending = 1;
                s.top_back = i as u8;
                s.top_placed = false;
                self.next(s)
            }
            Engine::Ponder => self.ponder(s),
            _ => {
                // an engine that would draw from an empty library is left alone
                let k = self.specials[i].draws;
                if s.cards() < u16::from(k) {
                    return self.next(s);
                }
                s.pending = k;
                s.brainstorm = e == Engine::Brainstorm;
                self.next(s)
            }
        }
    }

    /// Brainstorm's two cards go back: first the engines that can't be cast from the hand (they are good in the
    /// library), then what the loop has no use for, then the engines it wants least. The first goes deeper.
    fn put_back(&mut self, mut s: State) -> f64 {
        s.brainstorm = false;
        let mut picks = [0u8; 2];
        for pick in &mut picks {
            // (one still held that there is no blue mana for is as one that can't be cast)
            let short = (0..self.specials.len())
                .filter(|&i| s.held & (1 << i) != 0 && self.specials[i].pips > s.blue)
                .fold(0u32, |m, i| m | 1 << i);
            let idle = s.idle | short;
            let from = if idle != 0 {
                idle
            } else if s.junk > 0 {
                s.junk -= 1;
                *pick = JUNK;
                continue;
            } else {
                s.held
            };
            if from != 0 {
                let i = 31 - from.leading_zeros();
                s.idle &= !(1 << i);
                s.held &= !(1 << i);
                *pick = 2 + i as u8;
            }
        }
        s.back = if picks[1] == 0 { [0, picks[0]] } else { picks };
        self.next(s)
    }

    /// Ponder: the Ballista or a fetcher among the top three is taken; else shuffle and draw
    fn ponder(&mut self, mut s: State) -> f64 {
        let known = s.known() + u16::from(s.top_placed);
        if s.cards() == 0 {
            return self.next(s);
        }
        let hits = 1
            + (0..self.specials.len())
                .filter(|&k| {
                    let sp = self.specials[k];
                    sp.engine.wins() && sp.hand && sp.pips <= s.blue && s.unseen & (1 << k) != 0
                })
                .count();
        let n = usize::from(s.n);
        let mut miss = 1.0;
        for k in 0..usize::from(3u16.saturating_sub(known)).min(n) {
            miss *= (n.saturating_sub(hits + k)) as f64 / (n - k) as f64;
        }
        s.shuffle();
        s.pending = 1;
        if self.dice.is_some() {
            let hit = f64::from(self.roll(1 << 30)) >= miss * f64::from(1u32 << 30);
            return if hit { 1.0 } else { self.next(s) };
        }
        (1.0 - miss) + miss * self.next(s)
    }

    /// special `i` comes into the hand
    fn drawn_card(&mut self, mut s: State, i: usize) -> f64 {
        let sp = self.specials[i];
        if !sp.hand || sp.pips > s.blue {
            let t = self.idled(s, i);
            return self.next(t);
        }
        if sp.engine.wins() || sp.engine == Engine::Forge && s.top_back != NONE {
            return 1.0;
        }
        s.held |= 1 << i;
        self.next(s)
    }

    /// one card drawn
    fn draw(&mut self, mut s: State) -> f64 {
        s.pending -= 1;
        // Top on top of the library comes first: it is cast again and draws again
        if s.top_placed {
            let i = usize::from(s.top_back);
            s.top_placed = false;
            s.top_back = NONE;
            s.held |= 1 << i;
            return self.next(s);
        }
        s.top_placed = s.top_back != NONE; // (this draw is Top's own: Top goes on top once it is made)
        if s.back[1] != 0 {
            let x = s.take_top();
            if x > JUNK {
                return self.drawn_card(s, usize::from(x - 2));
            }
            let t = self.junked(s);
            return self.next(t);
        }
        if s.n == 0 {
            return 0.0;
        }
        if self.dice.is_some() {
            return match self.pick(s) {
                Pick::Ballista => 1.0,
                Pick::Special(i) => {
                    let t = self.without(s, i);
                    self.drawn_card(t, i)
                }
                Pick::Other(k) => {
                    let t = self.junked(s);
                    self.other(t, k)
                }
            };
        }
        let n = f64::from(s.n);
        let mut x = 1.0 / n; // the Ballista, into the hand
        let mut rest = usize::from(s.n) - 1;
        for i in 0..self.specials.len() {
            if s.unseen & (1 << i) == 0 {
                continue;
            }
            rest -= 1;
            let t = self.without(s, i);
            x += self.drawn_card(t, i) / n;
        }
        let t = self.junked(s);
        x + self.fillers(t, rest, n)
    }

    /// the `k`th of the other cards leaves the library, the ones the Forge casts counted first
    fn other(&mut self, mut s: State, k: u32) -> f64 {
        if s.c != UNREAD && k < u32::from(s.c) {
            s.c -= 1;
        }
        s.n -= 1;
        self.next(s)
    }

    /// a card of no use to the loop leaves the library
    fn fillers(&mut self, s: State, rest: usize, n: f64) -> f64 {
        let c = if s.c == UNREAD { 0 } else { usize::from(s.c).min(rest) };
        let mut x = 0.0;
        if c > 0 {
            let mut t = s;
            t.n -= 1;
            t.c -= 1;
            x += c as f64 * self.next(t) / n;
        }
        if rest > c {
            let mut t = s;
            t.n -= 1;
            x += (rest - c) as f64 * self.next(t) / n;
        }
        x
    }

    /// Urza's {5}: the library is shuffled, one card at random goes into exile
    fn activate(&mut self, mut s: State) -> f64 {
        s.shuffle();
        if s.n == 0 {
            return 0.0;
        }
        if self.dice.is_some() {
            return match self.pick(s) {
                Pick::Ballista => 0.0,
                Pick::Special(i) => {
                    let t = self.without(s, i);
                    self.have(t, i)
                }
                Pick::Other(k) => self.other(s, k),
            };
        }
        let n = f64::from(s.n);
        let mut x = 0.0; // (the Ballista exiled: lost)
        let mut rest = usize::from(s.n) - 1;
        for i in 0..self.specials.len() {
            if s.unseen & (1 << i) == 0 {
                continue;
            }
            rest -= 1;
            let t = self.without(s, i);
            x += self.have(t, i) / n;
        }
        x + self.fillers(s, rest, n)
    }

    /// the Forge: the top card (unread until now) is cast if it can be, else Urza shuffles it away
    fn look(&mut self, s: State) -> f64 {
        if s.n == 0 {
            return 0.0;
        }
        if self.dice.is_some() {
            return match self.pick(s) {
                Pick::Ballista => 1.0,
                Pick::Special(i) if self.specials[i].top => {
                    let t = self.without(s, i);
                    self.have(t, i)
                }
                Pick::Other(k) if s.c != UNREAD && k < u32::from(s.c) => self.other(s, k),
                _ => self.activate(s),
            };
        }
        let n = f64::from(s.n);
        let mut x = 1.0 / n; // the Ballista on top
        let mut rest = usize::from(s.n) - 1;
        let mut shuffle = 0usize;
        for i in 0..self.specials.len() {
            if s.unseen & (1 << i) == 0 {
                continue;
            }
            rest -= 1;
            if self.specials[i].top {
                let t = self.without(s, i);
                x += self.have(t, i) / n;
            } else {
                shuffle += 1;
            }
        }
        let c = usize::from(s.c).min(rest);
        if c > 0 {
            let mut t = s;
            t.n -= 1;
            t.c -= 1;
            x += c as f64 * self.next(t) / n;
        }
        shuffle += rest - c;
        if shuffle > 0 {
            x += shuffle as f64 * self.activate(s) / n;
        }
        x
    }
}

/// can the loop run at all: Urza's {5} works, the Ballista would do something once found, and no lock stops the casts
fn ready(g: &Game, p: PlayerId, line: &[(CardId, &'static str)]) -> Option<CardId> {
    let urza = permanent(g, p, URZA)?;
    let ballista = in_library(g, p, BALLISTA)?;
    let mut casts = line.to_vec();
    casts.extend([(ballista, "hand"); 3]);
    (check::works(g, p, urza)
        && !stopped_once_out(g, p, BALLISTA, true)
        && !crate::engine::repl::solemnity(g)
        && !check::pinged(g, p).is_empty()
        && casts_in_a_row(g, p, &casts))
    .then_some(ballista)
}

/// where an engine is as the loop starts (`chance`)
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Library,
    Held,
    Idle,
}

/// blue mana p could make now for cards cast from the hand
fn blue_now(g: &Game, p: PlayerId) -> u32 {
    crate::engine::mana::mana_units(g, p, false).iter().filter(|u| u.cols.has('U')).map(|u| u.amt).sum()
}

/// the coloured symbols card `c` costs from the hand
fn pips_of(g: &Game, p: PlayerId, c: CardId) -> u8 {
    if g.db.get(c).land {
        return 0;
    }
    cost_of(g, p, c).pips().chars().filter(|&x| "WUBRG".contains(x)).count().min(7) as u8
}

/// The probability that Urza's {5}, again and again, gets the Ballista, from what is in the library (not from its
/// order). None: the loop can't run or has no way at all.
pub fn chance(g: &Game, p: PlayerId, line: &[(CardId, &'static str)]) -> Option<f64> {
    ready(g, p, line)?;
    let pl = g.player(p);
    let ours = |c: CardId| line.iter().any(|x| x.0 == c);
    let paid: u32 = line.iter().filter(|x| x.1 == "hand").map(|x| u32::from(pips_of(g, p, x.0))).sum();
    let blue = blue_now(g, p).saturating_sub(paid).min(7) as u8;
    // each engine with where it is: in the library, in the hand or out to be used, or in the hand not to be cast
    let mut found: Vec<(Special, Place)> = vec![];
    let mut c = 0u16;
    for &x in &pl.library {
        if name(g, x) == BALLISTA {
            continue;
        }
        match engine_of(g, x) {
            Some(e) if found.len() < 16 && works_from_exile(g, p, e, x) => {
                let hand = works_from_hand(g, p, e, x) && e != Engine::Ponder;
                let top = from_top(g, p, x) && e != Engine::Fair;
                let sp = Special { engine: e, hand, top, draws: e.draws(), pips: pips_of(g, p, x) };
                found.push((sp, Place::Library));
            }
            _ => c += u16::from(filler_permanent(g, x) && from_top(g, p, x)),
        }
    }
    let in_library = found.len();
    let fillers = (pl.library.len().min(126) - in_library - 1) as u16;
    // what p already has: a fetcher ends it, an unused draw engine is used before Urza's next activation
    let mut forge = false;
    let mut junk = 0u8;
    let had = |engine, draws, pips| Special { engine, hand: true, top: true, draws, pips };
    for &x in pl.hand.iter().filter(|&&x| !ours(x) && name(g, x) != BALLISTA) {
        match engine_of(g, x) {
            Some(e) if e != Engine::Ponder && pips_of(g, p, x) <= blue && works_from_hand(g, p, e, x) => {
                if e.wins() {
                    return Some(1.0);
                }
                found.push((had(e, e.draws(), pips_of(g, p, x)), Place::Held));
            }
            Some(e) if works_from_exile(g, p, e, x) => {
                let top = from_top(g, p, x) && e != Engine::Fair;
                let sp = Special { engine: e, hand: false, top, draws: e.draws(), pips: pips_of(g, p, x) };
                found.push((sp, Place::Idle));
            }
            _ => junk += 1,
        }
    }
    for &m in &pl.perms {
        let x = g.perm(m);
        let Some(cd) = x.cd else { continue };
        let Some(e) = engine_of(g, cd) else { continue };
        if !live(g, m) || !usable(g, p, cd) {
            continue;
        }
        match e {
            Engine::Staff if draws_freely(g, p) => return Some(1.0),
            Engine::Forge => forge = true,
            Engine::Ring | Engine::Atlas | Engine::Top
                if !x.tapped
                    && draws_freely(g, p)
                    && (e != Engine::Atlas || crate::impls::karn_engines::atlas_ready(g, p)) =>
            {
                let burden = if e == Engine::Ring { crate::impls::partials::burden(g, m).max(0) as u8 } else { 0 };
                found.push((had(e, e.draws().saturating_add(burden), 0), Place::Held));
            }
            Engine::Captain | Engine::Seeker
                if x.loyalty.is_some_and(|l| l >= 3)
                    && check::search_ok(g, p)
                    && x.data.get(DataKey::Used) != Some(&Val::Stamp(g.turn_stamp()))
                    && (e == Engine::Captain || self::in_library(g, p, "Staff of Domination").is_some()) =>
            {
                return Some(1.0);
            }
            _ => {}
        }
    }
    if land(g, p, "Inventors' Fair").is_some() && artifacts(g, p) >= 3 && check::search_ok(g, p) {
        return Some(1.0);
    }
    if land(g, p, "War Room").is_some() && draws_freely(g, p) && pl.life > pl.ident.count() as i32 {
        found.push((had(Engine::WarRoom, 1, 0), Place::Held));
    }
    if forge && pl.library.last().is_some_and(|&t| name(g, t) == BALLISTA) {
        return Some(1.0); // (the Forge shows p the top card)
    }
    // (in the order wanted: the engines held are used in this order, and a Brainstorm puts the last of them back first)
    found.truncate(16);
    found.sort_by_key(|x| x.0.engine as u8);
    let at = |place: Place| found.iter().enumerate().filter(|x| x.1.1 == place).fold(0u32, |m, x| m | 1 << x.0);
    let (unseen, held, idle) = (at(Place::Library), at(Place::Held), at(Place::Idle));
    let mut specials: Vec<Special> = found.iter().map(|x| x.0).collect();
    // the blue mana matters only if there may not be enough, the junk in hand only to a Brainstorm
    let asked_blue: u32 = specials.iter().filter(|x| x.hand).map(|x| u32::from(x.pips)).sum();
    let blue = if asked_blue <= u32::from(blue) {
        specials.iter_mut().for_each(|x| x.pips = 0);
        0
    } else {
        blue
    };
    let junk_cap = if specials.iter().any(|x| x.engine == Engine::Brainstorm) { 2 } else { 0 };
    let mut s = State {
        n: pl.library.len().min(126) as u16,
        c: UNREAD,
        unseen,
        held,
        forge,
        pending: 0,
        brainstorm: false,
        back: [0, 0],
        top_back: NONE,
        top_placed: false,
        junk: junk.min(junk_cap),
        blue,
        idle: if junk_cap > 0 { idle } else { 0 },
    };
    let castable = c.min(fillers);
    // (a Forge in hand is one of the engines held: it reads its count as it is cast)
    let asked: Asked = (specials, s.key(), fillers, castable, junk_cap);
    let x = WORKED.with(|w| w.borrow().get(&asked).copied()).unwrap_or_else(|| {
        let specials = asked.0.clone();
        let (seen, over, dice) = (Seen::default(), false, None);
        let mut odds = Odds { specials, fillers, castable, junk_cap, seen, over, dice };
        if s.forge {
            s.c = castable;
        }
        let mut x = odds.next(s);
        if odds.over {
            // (seeded by the start, so that the same start is always read the same)
            odds.dice = Some(asked.1 as u64 ^ u64::from(fillers) << 32 ^ u64::from(castable) << 48);
            x = (0..TRIALS).map(|_| odds.next(s)).sum::<f64>() / f64::from(TRIALS);
        }
        WORKED.with(|w| {
            let mut w = w.borrow_mut();
            if w.len() > 4096 {
                w.clear();
            }
            w.insert(asked, x);
        });
        x
    });
    (x > 0.0).then_some(x.min(1.0))
}

/// the rank of an engine card: of those p can't cast from the hand, a Brainstorm puts the highest back first
pub(crate) fn rank(g: &Game, c: CardId) -> Option<u8> {
    engine_of(g, c).map(|e| e as u8)
}

/// how much the loop wants card `c` in p's hand, the least first: the Ballista, then an engine it can still cast from
/// there. None: no use for it (a Brainstorm puts such a card back first).
pub(crate) fn wanted(g: &Game, p: PlayerId, c: CardId) -> Option<u8> {
    if name(g, c) == BALLISTA {
        return Some(0);
    }
    engine_of(g, c)
        .filter(|&e| e != Engine::Ponder && pips_of(g, p, c) <= g.loop_blue && works_from_hand(g, p, e, c))
        .map(|e| 1 + e as u8)
}

/// how a card gets onto the battlefield or resolves in this loop
fn cast_from(g: &mut Game, p: PlayerId, c: CardId, zone: &'static str) -> Res<bool> {
    if g.db.get(c).land {
        if g.player(p).lands_played >= 1 {
            return Ok(false);
        }
        crate::engine::turn::play_land_card(g, p, c, "plays")?;
        return Ok(true);
    }
    let cost = cost_of(g, p, c);
    cast_out(g, p, c, zone, Ctx::default(), |h| Ok(zone == "exile" || pay_price(h, p, c, &cost, false)?.ok()))
}

/// p casts c from `zone` (taken off its library or out of its exile already), paying with `pay`. True: it resolved. Not
/// cast, nothing is paid; a card of the library or exile then stays exiled
fn cast_out(
    g: &mut Game,
    p: PlayerId,
    c: CardId,
    zone: &'static str,
    ctx: Ctx,
    pay: impl Fn(&mut Game) -> Res<bool>,
) -> Res<bool> {
    let exiled = g.player(p).exile.len();
    let cast = cast_held(g, p, c, zone, zone, ctx, pay)?;
    if !cast.was_cast() && zone != "hand" && g.player(p).exile.len() == exiled {
        g.player_mut(p).exile.push(c);
    }
    Ok(cast.resolved())
}

/// p takes `c` out of the zone it is cast from and casts or plays it; left there (or in exile) when it can't be
fn take_and_cast(g: &mut Game, p: PlayerId, c: CardId, zone: &'static str) -> Res<bool> {
    if zone == "hand" {
        let Some(i) = g.player(p).hand.iter().position(|&x| x == c) else { return Ok(false) };
        if g.db.get(c).land {
            if g.player(p).lands_played >= 1 {
                return Ok(false);
            }
            g.player_mut(p).hand.remove(i);
        }
        return cast_from(g, p, c, zone);
    }
    // (a land is played, not cast: what forbids casting it from exile doesn't stop that)
    let may = if g.db.get(c).land { g.player(p).lands_played < 1 } else { cast_allowed(g, p, c, zone) };
    if !may {
        g.player_mut(p).exile.push(c);
        return Ok(false);
    }
    cast_from(g, p, c, zone)
}

/// is there a Ballista p can still get at: in the library or the hand, or already out
fn ballista_live(g: &Game, p: PlayerId) -> bool {
    in_library(g, p, BALLISTA).is_some() || in_hand(g, p, BALLISTA).is_some() || permanent(g, p, BALLISTA).is_some()
}

/// search p's library for an artifact card (of mana value `max_mv` or less) and put it into the hand (a fetcher's
/// effect): the Ballista, unless an Opposition Agent searches
fn fetch(g: &mut Game, p: PlayerId, src: Option<PermId>, cd: Option<CardId>, what: &'static str, max_mv: u32) -> Res {
    ability_run(g, p, src, cd, "search for Walking Ballista", None, None, |g| {
        let legal = artifact_cards(g, p, max_mv);
        if zones::agent_search(g, p, &legal, 1, "search for an artifact card", false)? {
            return Ok(()); // Opposition Agent
        }
        let ballista = zones::searchable(g, p).into_iter().find(|&c| name(g, c) == BALLISTA);
        if let Some(c) = ballista.filter(|&c| zones::take_found(g, p, c)) {
            g.player_mut(p).hand.push(c);
            g.player_mut(p).seen.insert(c);
            crate::engine::tutors::log_found(g, p, c, "hand", what);
        }
        crate::engine::tutors::shuffle_library(g, p);
        Ok(())
    })?;
    Ok(())
}

/// the artifact cards of mana value `max_mv` or less that p can find
fn artifact_cards(g: &Game, p: PlayerId, max_mv: u32) -> Vec<CardId> {
    let fits = |&c: &CardId| g.db.get(c).types.has(Types::ARTIFACT) && g.db.get(c).cmc <= max_mv;
    zones::searchable(g, p).into_iter().filter(fits).collect()
}

/// draw with the Staff until the Ballista is in the hand
fn staff_draws(g: &mut Game, p: PlayerId, m: PermId) -> Res {
    g.perm_mut(m).tapped = true;
    ability_run(g, p, Some(m), None, "draw cards (infinite mana)", Some(8.0), None, |g| {
        let mut n = 0;
        while in_hand(g, p, BALLISTA).is_none() && !g.player(p).library.is_empty() && !g.over && n < 200 {
            let before = g.player(p).library.len();
            zones::draw(g, p, 1, false)?;
            n += 1;
            if g.player(p).library.len() >= before {
                break;
            }
        }
        crate::glog!(g, "    {} draws {n} cards with Staff of Domination and infinite mana", g.player(p).name);
        Ok(())
    })?;
    Ok(())
}

/// use an engine p has on the battlefield, among its lands or in the hand; false: there is none left to use
fn use_held(g: &mut Game, p: PlayerId, used: &mut Vec<CardId>) -> Res<bool> {
    // on the battlefield
    for m in g.player(p).perms.clone() {
        let x = g.perm(m);
        let Some(cd) = x.cd else { continue };
        let Some(e) = engine_of(g, cd) else { continue };
        if !live(g, m) || x.tapped || !usable(g, p, cd) {
            continue;
        }
        let (lib, loyalty) = (g.player(p).library.len(), x.loyalty);
        match e {
            Engine::Staff if draws_freely(g, p) => staff_draws(g, p, m)?,
            Engine::Ring if draws_freely(g, p) && lib > crate::impls::partials::burden(g, m) as usize => {
                crate::impls::partials::ring_go(g, m, p, 0)?;
            }
            Engine::Atlas if draws_freely(g, p) && lib > 0 && crate::impls::karn_engines::atlas_ready(g, p) => {
                if !crate::impls::karn_engines::atlas_go(g, m, p, 0)? {
                    continue;
                }
            }
            Engine::Top if draws_freely(g, p) && lib > 0 => {
                crate::impls::topdeck::top_go(g, m, p, 0)?;
            }
            Engine::Captain | Engine::Seeker
                if loyalty.is_some_and(|l| l >= 3)
                    && check::search_ok(g, p)
                    && g.perm(m).data.get(DataKey::Used) != Some(&Val::Stamp(g.turn_stamp())) =>
            {
                let st = g.turn_stamp();
                if e == Engine::Captain {
                    g.perm_mut(m).data.set(DataKey::Used, Val::Stamp(st));
                    g.perm_mut(m).loyalty = loyalty.map(|l| l - 3);
                    fetch(g, p, Some(m), None, "Tezzeret", 1)?;
                } else {
                    let Some(staff) = in_library(g, p, "Staff of Domination") else { continue };
                    g.perm_mut(m).data.set(DataKey::Used, Val::Stamp(st));
                    g.perm_mut(m).loyalty = loyalty.map(|l| l - 3);
                    ability_run(g, p, Some(m), None, "search for Staff of Domination", None, None, |g| {
                        let legal = artifact_cards(g, p, 3);
                        if zones::agent_search(g, p, &legal, 1, "search for an artifact card", false)? {
                            return Ok(()); // Opposition Agent
                        }
                        let found = zones::take_found(g, p, staff);
                        crate::engine::tutors::shuffle_library(g, p);
                        if found {
                            zones::enter(g, p, staff, Enter::default())?;
                        }
                        Ok(())
                    })?;
                }
                crate::engine::life::check_state(g)?;
            }
            _ => continue,
        }
        return Ok(true);
    }
    // lands
    if let Some(l) = land(g, p, "Inventors' Fair")
        && artifacts(g, p) >= 3
        && check::search_ok(g, p)
        && crate::impls::lands::pay_without(g, p, l, 4, "")?
    {
        let cd = g.perm(l).card();
        crate::impls::lands::sac_land(g, p, l)?;
        fetch(g, p, None, Some(cd), "Inventors' Fair", u32::MAX)?;
        return Ok(true);
    }
    if let Some(l) = land(g, p, "War Room")
        && draws_freely(g, p)
        && !g.player(p).library.is_empty()
        && g.player(p).life > g.player(p).ident.count() as i32
        && crate::impls::lands::war_room_go(g, p, i64::from(l.0))?
    {
        return Ok(true);
    }
    // in the hand, in the order wanted
    let mut held: Vec<(u8, CardId)> = g
        .player(p)
        .hand
        .iter()
        .filter(|&&c| name(g, c) != BALLISTA && !used.contains(&c))
        .filter_map(|&c| wanted(g, p, c).map(|w| (w, c)))
        .collect();
    held.sort_by_key(|x| x.0);
    for (_, c) in held {
        let Some(e) = engine_of(g, c) else { continue };
        if e.draws() > 0 && g.player(p).library.len() < usize::from(e.draws()) {
            used.push(c);
            continue;
        }
        g.loop_blue = g.loop_blue.saturating_sub(pips_of(g, p, c));
        take_and_cast(g, p, c, "hand")?;
        // (one that couldn't be cast is not tried again; a Top drawn a second time is)
        if g.player(p).hand.contains(&c) {
            used.push(c);
        }
        return Ok(true);
    }
    Ok(false)
}

/// Carry the loop out: true once a Walking Ballista with enough counters is on p's battlefield.
pub fn run(g: &mut Game, p: PlayerId) -> Res<bool> {
    // (under Phyrexian Unlife ten poison counters after the last life)
    let need: i64 = check::pinged(g, p)
        .who
        .iter()
        .map(|&q| {
            let poison =
                if crate::impls::tymna_cards::unlife(g, q) { 10u32.saturating_sub(g.player(q).poison) } else { 0 };
            i64::from(g.player(q).life.max(0)) + i64::from(poison)
        })
        .sum();
    let x = need.clamp(1, 10_000) as i32;
    // the loop's mana
    g.player_mut(p).mana.add(Kind::C, 100_000);
    // (what a search takes and a Ponder keeps: the Ballista before anything that only fetches it)
    let pl = g.player(p);
    let mut wants: Vec<CardId> = pl.library.iter().copied().filter(|&c| name(g, c) == BALLISTA).collect();
    wants.extend(pl.library.iter().copied().filter(|&c| engine_of(g, c).is_some_and(Engine::wins)));
    let before = std::mem::replace(&mut g.loop_wants, wants);
    let now = blue_now(g, p).min(7) as u8;
    let blue = std::mem::replace(&mut g.loop_blue, now);
    let r = run_loop(g, p, x);
    g.loop_wants = before;
    g.loop_blue = blue;
    g.player_mut(p).mana.take_kind(Kind::C, 100_000);
    r
}

fn run_loop(g: &mut Game, p: PlayerId, x: i32) -> Res<bool> {
    let mut used: Vec<CardId> = vec![];
    for _ in 0..600 {
        if g.over || !g.player(p).alive {
            return Ok(false);
        }
        if permanent(g, p, BALLISTA).is_some() {
            return Ok(true);
        }
        if let Some(b) = in_hand(g, p, BALLISTA) {
            return cast_ballista(g, p, b, "hand", x);
        }
        let found = ballista_live(g, p);
        if found {
            if use_held(g, p, &mut used)? {
                continue;
            }
            // the Forge: the top card is seen
            if permanent(g, p, "Mystic Forge").and_then(|m| g.perm(m).cd).is_some_and(|c| usable(g, p, c))
                && let Some(&top) = g.player(p).library.last()
            {
                if name(g, top) == BALLISTA && cast_allowed(g, p, top, "lib") {
                    g.player_mut(p).library.pop();
                    return cast_ballista(g, p, top, "lib", x);
                }
                let engine = engine_of(g, top).filter(|&e| e != Engine::Fair && works_from_exile(g, p, e, top));
                if from_top(g, p, top) && (engine.is_some() || filler_permanent(g, top)) {
                    g.player_mut(p).library.pop();
                    crate::glog!(g, "  {} casts {} from the top of the library", g.player(p).name, name(g, top));
                    take_and_cast(g, p, top, "lib")?;
                    continue;
                }
            }
        }
        // (the last card of the library is never exiled: it can only be the Ballista, and p's next draw would lose)
        let floor = if found { 1 } else { KEEP };
        if g.player(p).library.len() <= floor || !activate(g, p, found)? {
            return Ok(false);
        }
    }
    Ok(false)
}

fn cast_ballista(g: &mut Game, p: PlayerId, b: CardId, zone: &'static str, x: i32) -> Res<bool> {
    let cost = crate::engine::mana::cost_of_x(g, p, b, x);
    if zone == "hand" && in_hand(g, p, BALLISTA).is_none() {
        return Ok(false);
    }
    g.combo_spell = true;
    // {X}{X}: the Ballista enters with the X it was cast with
    let ctx = Ctx { x, ..Ctx::default() };
    let r = cast_out(g, p, b, zone, ctx, |h| pay_price(h, p, b, &cost, false).map(Paid::ok));
    g.combo_spell = false;
    Ok(r? && permanent(g, p, BALLISTA).is_some())
}

/// one activation of Urza's {5}; false when it can't be activated
fn activate(g: &mut Game, p: PlayerId, searching: bool) -> Res<bool> {
    let Some(urza) = permanent(g, p, URZA) else { return Ok(false) };
    if !check::works(g, p, urza)
        || g.player(p).library.is_empty()
        || !crate::engine::mana::pay(g, p, 5, "", false)?.ok()
    {
        return Ok(false);
    }
    let mut got = None;
    ability_run(g, p, Some(urza), None, "shuffle, play the top card free", None, None, |g| {
        if g.player(p).library.is_empty() {
            return Ok(());
        }
        crate::engine::tutors::shuffle_only(g, p); // not a search
        got = g.player_mut(p).library.pop();
        Ok(())
    })?;
    let Some(c) = got else { return Ok(true) };
    crate::glog!(g, "  Urza: {} off the top, free", name(g, c));
    let engine = engine_of(g, c).filter(|&e| searching && works_from_exile(g, p, e, c));
    let holds_land_drop =
        searching && g.player(p).library.iter().any(|&x| matches!(name(g, x), "Inventors' Fair" | "War Room"));
    let d = g.db.get(c);
    let cast = match engine {
        // an engine that draws more than the library holds stays in exile
        Some(e) => e.draws() == 0 || g.player(p).library.len() >= usize::from(e.draws()),
        None => (d.land && !holds_land_drop) || filler_permanent(g, c),
    };
    if cast {
        take_and_cast(g, p, c, "exile")?;
    } else {
        g.player_mut(p).exile.push(c);
    }
    crate::engine::life::check_state(g)?;
    Ok(true)
}
