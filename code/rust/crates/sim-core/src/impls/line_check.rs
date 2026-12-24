//! The one checklist every combo line in the crate is read against. A line's `ready` asks the questions that apply to it:
//!
//! a. deaths work (`deaths_work`), and the graveyard holds what a loop takes back from it (`graveyard_works`);
//! b. enters triggers work (`enters_work`);
//! c. life can be gained (`can_gain`);
//! d. each activated or mana ability it uses works (`works`, `mana_works`; `combos::stopped_once_out` for a card still
//!    to be cast);
//! e. the spells it casts, recasts and copies get through (`combos::casts_in_a_row`, `recasts`, `free_cast_ok`,
//!    `instant_speed_ok`);
//! f. mana and colours are left after its own costs (`combos::Supply`);
//! g. which opponents it takes out (`Takes`);
//! h. a finisher exists where it needs one (with each line);
//! i. its searches are its own (`search_ok`).

use crate::engine::cast::cast_allowed;
use crate::engine::hooks::{enter_blanked, would_be_cast_countered};
use crate::engine::repl;
use crate::engine::values::{chasm, has_type, stopped};
use crate::ids::{CardId, PermId, PlayerId};
use crate::impls::combos::{Kill, can_kill, casts_in_a_row, targets};
use crate::state::{Game, Step};
use crate::tag::Tag;

// ------------------------------------------------------------------ a, b, c
/// a: a creature of p's that dies goes to a graveyard and its death triggers (no Rest in Peace, no Hushbringer)
pub(crate) fn deaths_work(g: &Game, p: PlayerId) -> bool {
    !repl::no_graveyard(g, p) && !repl::hushed(g)
}

/// b: a permanent entering under p's control sets off its triggers (no opposing Elesh Norn; for a creature no
/// Hushbringer). No Torpor Orb is in the engine's pool.
pub(crate) fn enters_work(g: &Game, p: PlayerId, creature: bool) -> bool {
    !enter_blanked(g, p, None) && !(creature && repl::hushed(g))
}

/// c: p can gain life (Erebos, Archfiend of Despair and their kin; a locked life total)
pub(crate) fn can_gain(g: &Game, p: PlayerId) -> bool {
    !g.player(p).life_locked && repl::life_gain(g, p, 1).is_some_and(|n| n > 0)
}

/// a: a card of p's that leaves the stack or the battlefield is in their graveyard to be used again (no Rest in Peace):
/// for a loop that returns, escapes or recurs it
pub(crate) fn graveyard_works(g: &Game, p: PlayerId) -> bool {
    !repl::no_graveyard(g, p)
}

/// A permanent still on the battlefield with its abilities. `owner` is the current controller in this engine.
pub(crate) fn live(g: &Game, m: PermId) -> bool {
    let x = g.perm(m);
    x.on_bf && !x.phased && !x.neutered
}

/// A working piece controlled by p, read through the same predicate as mana and payoffs.
pub(crate) fn bf(g: &Game, p: PlayerId, name: &str) -> Option<PermId> {
    g.player(p).perms.iter().copied().find(|&m| live(g, m) && g.perm(m).owner == p && g.perm(m).name == name)
}

// ------------------------------------------------------------------ d
/// d: the activated abilities of m (that are not mana abilities) can be used
pub(crate) fn works(g: &Game, p: PlayerId, m: PermId) -> bool {
    let x = g.perm(m);
    live(g, m) && x.owner == p && !crate::cardcode::ability_locked(g, m, p) && !stopped(g, x.name)
}

/// d: the mana abilities of m can be used (a Pithing Needle and a Disruptor Flute leave them; Phyrexian Revoker,
/// Collector Ouphe, Karn, Cursed Totem and an Arrest do not)
pub(crate) fn mana_works(g: &Game, p: PlayerId, m: PermId) -> bool {
    let x = g.perm(m);
    live(g, m)
        && x.owner == p
        && !(!g.auras.is_empty() && crate::cardcode::locked(g, m, "noact"))
        && !mana_locked(g, p, x.name, crate::impls::t5::is_artifact(g, m), g.is_creature(m))
}

/// the same for a card still to be cast: its mana abilities will work once it is out
pub(crate) fn mana_works_once_out(g: &Game, p: PlayerId, c: CardId) -> bool {
    let d = g.db.get(c);
    !mana_locked(g, p, &d.name, d.types.has(crate::cards::Types::ARTIFACT), d.creature)
}

fn mana_locked(g: &Game, p: PlayerId, name: &str, artifact: bool, creature: bool) -> bool {
    crate::impls::rules::revoker_names(g, name)
        || g.players.iter().filter(|q| q.alive).any(|q| {
            q.perms.iter().any(|&y| {
                let y = g.perm(y);
                !y.phased
                    && !y.neutered
                    && y.cd.is_some_and(|c| match &*g.db.get(c).name {
                        "Collector Ouphe" | "Null Rod" | "Stony Silence" => artifact,
                        "Karn, the Great Creator" => artifact && q.id != p,
                        "Cursed Totem" => creature,
                        _ => false,
                    })
            })
        })
}

// ------------------------------------------------------------------ e
/// e: c can be cast twice over from `zone` (a loop that recasts it: a one-spell-a-turn lock stops it)
pub(crate) fn recasts(g: &Game, p: PlayerId, c: CardId, zone: &'static str) -> bool {
    casts_in_a_row(g, p, &[(c, zone); 2])
}

/// e: p can cast c from `zone` for no mana, and it is not countered for that (Boromir, Void Mirror, Lavinia, a Vexing
/// Bauble; the Chalice by its mana value)
pub(crate) fn free_cast_ok(g: &Game, p: PlayerId, c: CardId, zone: &'static str) -> bool {
    cast_allowed(g, p, c, zone) && !would_be_cast_countered(g, p, c, 0, false)
}

/// e: p can cast a spell while something is on the stack or resolving (an opponent's Teferi, Time Raveler: only when a
/// sorcery could be cast)
pub(crate) fn instant_speed_ok(g: &Game, p: PlayerId) -> bool {
    !g.opps(p).any(|q| {
        g.player(q).perms.iter().any(|&m| {
            let x = g.perm(m);
            !x.phased && !x.neutered && x.name == "Teferi, Time Raveler"
        })
    })
}

// ------------------------------------------------------------------ i
/// i: p's search of their own library is their own (no Opposition Agent)
pub(crate) fn search_ok(g: &Game, p: PlayerId) -> bool {
    crate::engine::zones::agent_for(g, p).is_none() && crate::engine::hooks::min_search_limit(g, p).is_none()
}

// ------------------------------------------------------------------ g
/// g: the opponents a line takes out, as the board stands
#[derive(Clone, Default, Debug)]
pub struct Takes {
    pub who: Vec<PlayerId>,
    /// by an alternate win or an emptied library, which a life total that can't change does not stop
    pub alt: bool,
    pub alt_who: Vec<PlayerId>,
    /// None: certain. Some: the line is a random loop and takes them only with this probability
    /// (`urza_loop::chance`)
    pub chance: Option<f64>,
    /// the ways each seat is taken, a byte of `Way` bits a seat, read once more when the line finishes (`stopped`): a
    /// seat with none is `Way::Open`
    pub(crate) ways: u64,
}

/// how a line takes a seat out, by what can still be put in its way once the line runs
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Way {
    /// damage aimed at them: hexproof, shroud, protection and prevented damage stop it
    Ping,
    /// damage to each of them: prevented damage stops it
    Burn,
    /// an attack: prevented damage and a fog stop it
    Attack,
    /// aimed at them and no damage: hexproof, shroud and protection stop it
    Aimed,
    /// none of those (a drain of each opponent)
    Open,
}

impl Way {
    const ALL: [Way; 5] = [Way::Ping, Way::Burn, Way::Attack, Way::Aimed, Way::Open];

    /// this way's bit in q's byte of `Takes::ways` (a table seats eight at most)
    fn of(self, q: PlayerId) -> u64 {
        1 << (u32::from(q.0 % 8) * 8 + self as u32)
    }

    /// `ways` names one for q
    fn named(ways: u64, q: PlayerId) -> bool {
        Way::ALL.into_iter().any(|w| ways & w.of(q) != 0)
    }
}

pub type TakesFn = fn(&Game, PlayerId) -> Takes;

impl Takes {
    pub(crate) fn life(who: Vec<PlayerId>) -> Takes {
        Takes { who, alt: false, alt_who: vec![], chance: None, ways: 0 }
    }

    fn by(who: Vec<PlayerId>, way: Way) -> Takes {
        Takes::life(vec![]).with(who, way)
    }

    fn with(mut self, who: Vec<PlayerId>, way: Way) -> Takes {
        self.ways = who.iter().fold(self.ways, |w, &q| w | way.of(q));
        self.who = who;
        self
    }

    /// an alternate win that targets them (a mill, a draw)
    pub(crate) fn aimed(mut self, who: Vec<PlayerId>) -> Takes {
        self.alt_who = who.clone();
        self.with(who, Way::Aimed)
    }

    /// q put something up against every way the line had to take them (cast in one of its windows)
    pub(crate) fn stopped(&self, g: &Game, p: PlayerId, q: PlayerId) -> bool {
        let fogged = g.fog == Some(g.turn_stamp()) && !g.unpreventable();
        let shields = |g: &Game, p: PlayerId, q: PlayerId| crate::engine::life::prevents_damage(g, q, Some(p));
        let open = |way: Way| match way {
            Way::Ping => targets(g, p, q) && !shields(g, p, q),
            Way::Burn => !shields(g, p, q),
            Way::Attack => !shields(g, p, q) && !fogged,
            Way::Aimed => targets(g, p, q),
            Way::Open => true,
        };
        let mut ways = Way::ALL.into_iter().filter(|&w| self.ways & w.of(q) != 0).peekable();
        ways.peek().is_some() && !ways.any(open)
    }

    pub(crate) fn alt(who: Vec<PlayerId>) -> Takes {
        Takes { alt_who: who.clone(), who, alt: true, chance: None, ways: 0 }
    }

    pub fn none() -> Takes {
        Takes::default()
    }

    pub fn is_empty(&self) -> bool {
        self.who.is_empty()
    }

    /// every opponent still in the game is taken out: a win
    pub fn full(&self, g: &Game, p: PlayerId) -> bool {
        g.opps(p).all(|q| !g.player(q).alive || self.who.contains(&q))
    }

    /// and those of `other`
    pub(crate) fn and(mut self, other: Takes) -> Takes {
        // (what is certain is not added to a random loop: it is offered alone)
        if other.who.is_empty() || other.chance.is_some() && !self.who.is_empty() {
            return self;
        }
        if self.chance.is_some() {
            return other;
        }
        for &q in &other.alt_who {
            if !self.alt_who.contains(&q) {
                self.alt_who.push(q);
            }
        }
        self.alt = if self.who.is_empty() { other.alt } else { self.alt && other.alt };
        // (a seat one of the two takes by no named way stays open whatever the other's way is)
        let unnamed =
            |t: &Takes| t.who.iter().filter(|&&q| !Way::named(t.ways, q)).fold(0, |w, &q| w | Way::Open.of(q));
        self.ways |= unnamed(&self) | unnamed(&other) | other.ways;
        for q in other.who {
            if !self.who.contains(&q) {
                self.who.push(q);
            }
        }
        self
    }
}

/// the living opponents of p for whom `f` holds
pub(crate) fn opps_where(g: &Game, p: PlayerId, f: impl Fn(PlayerId) -> bool) -> Vec<PlayerId> {
    g.opps(p).filter(|&q| g.player(q).alive && f(q)).collect()
}

/// q can lose the game (no Platinum Angel kin, no Angel's Grace)
fn can_lose(g: &Game, q: PlayerId) -> bool {
    g.player(q).alive && !crate::impls::t0_giada::cant_lose(g, q) && !crate::impls::t6_stax::grace_active(g, q)
}

/// however much damage one step or one spell deals q, q lives: Phyrexian Unlife with life still left (the poison comes
/// only with damage dealt at 0 or less)
fn outlasts_one_hit(g: &Game, q: PlayerId) -> bool {
    g.player(q).life > 0 && crate::impls::tymna_cards::unlife(g, q)
}

/// unlimited damage aimed at one player at a time
pub(crate) fn pinged(g: &Game, p: PlayerId) -> Takes {
    let who = opps_where(g, p, |q| targets(g, p, q) && can_kill(g, p, q, Kill::Damage));
    Takes::by(who, Way::Ping)
}

/// unlimited damage to each opponent
pub(crate) fn burned(g: &Game, p: PlayerId) -> Takes {
    Takes::by(opps_where(g, p, |q| can_kill(g, p, q, Kill::Damage)), Way::Burn)
}

/// unlimited life loss, of each opponent or of a target at a time
pub(crate) fn drained(g: &Game, p: PlayerId, each: bool) -> Takes {
    let who = opps_where(g, p, |q| (each || targets(g, p, q)) && can_kill(g, p, q, Kill::LifeLoss));
    Takes::by(who, if each { Way::Open } else { Way::Aimed })
}

/// each opponent's library emptied by a spell or ability that targets them
pub(crate) fn milled(g: &Game, p: PlayerId) -> Takes {
    let who = opps_where(g, p, |q| can_lose(g, q) && targets(g, p, q));
    Takes::alt(vec![]).aimed(who)
}

/// every player told to draw until their library is empty
pub(crate) fn decked(g: &Game, p: PlayerId) -> Takes {
    Takes::alt(opps_where(g, p, |q| can_lose(g, q) && can_kill(g, p, q, Kill::Draw)))
}

/// "you win the game": every opponent, or nobody while one of them says p can't win
pub(crate) fn outright(g: &Game, p: PlayerId) -> Takes {
    if g.opps(p).any(|q| g.player(q).alive && !can_lose(g, q)) {
        return Takes::none();
    }
    Takes::alt(opps_where(g, p, |_| true))
}

/// an attack that grows without bound, with a combat still to come: `one_swing`, one attack step with any number of
/// creatures (an attack limit stops it); else any number of combats
pub(crate) fn attacked(g: &Game, p: PlayerId, one_swing: bool) -> Takes {
    if g.active != Some(p) || !matches!(g.step, Step::Start | Step::Main1) || chasm(g, p) {
        return Takes::none();
    }
    let who = opps_where(g, p, |q| {
        let (tax, cap) = crate::engine::combat::attack_restrictions(g, p, q);
        tax == 0
            && cap.is_none_or(|n| !one_swing && n > 0)
            && !chasm(g, q)
            && can_kill(g, p, q, Kill::Damage)
            && !(one_swing && outlasts_one_hit(g, q))
    });
    Takes::by(who, Way::Attack)
}

/// an attack with hasty creatures the line has yet to make, as many as it likes: none where they would enter tapped
pub(crate) fn token_attack(g: &Game, p: PlayerId, one_swing: bool) -> Takes {
    if repl::would_enter_tapped(g, p, false) {
        return Takes::none();
    }
    attacked(g, p, one_swing)
}

/// an attack with creatures that are pumped and hasted as large as the mana allows, any attack tax paid with it: an
/// attack limit or an empty attack step stops it
pub(crate) fn swung(g: &Game, p: PlayerId) -> Takes {
    if chasm(g, p) {
        return Takes::none();
    }
    let who = opps_where(g, p, |q| {
        crate::engine::combat::attack_restrictions(g, p, q).1.is_none()
            && !chasm(g, q)
            && can_kill(g, p, q, Kill::Damage)
            && !outlasts_one_hit(g, q)
    });
    Takes::by(who, Way::Attack)
}

// ------------------------------------------------------------------ death payoffs
/// what a death payoff does at each creature death it sees: [life each opponent loses, damage to each, life one target
/// loses, damage to one target, life p gains]
pub(crate) fn payoff_of(g: &Game, p: PlayerId, m: PermId) -> Option<[i64; 5]> {
    let x = g.perm(m);
    let cd = x.cd.filter(|_| !x.phased && !x.neutered)?;
    let d = g.db.get(cd);
    let mut per = match &*d.name {
        "Blood Artist" | "Falkenrath Noble" => [0, 0, 1, 0, 1],
        "Zulaport Cutthroat" | "Cruel Celebrant" | "Bastion of Remembrance" => [1, 0, 0, 0, 1],
        "Vindictive Vampire" => [0, 1, 0, 0, 1],
        "Mayhem Devil" => [0, 0, 0, 1, 0],
        "Syr Konrad, the Grim" => [0, 1, 0, 0, 0],
        // Elas's life is for the creature that comes back (each death of a loop is followed by one)
        "Elas il-Kor, Sadistic Pilgrim" => [1, 0, 0, 0, i64::from(enters_work(g, p, true))],
        "Sephiroth, Fabled SOLDIER // Sephiroth, One-Winged Angel" => [0, 0, 1, 0, 1],
        "Poison-Tip Archer" | "The Meathook Massacre" | "Marionette Apprentice" => [1, 0, 0, 0, 0],
        _ if d.tag(Tag::Bartist) => [0, 0, 1, 0, 1],
        _ if d.tag(Tag::Drain) => [1, 0, 0, 0, 1],
        _ => return None,
    };
    if !can_gain(g, p) {
        per[4] = 0;
    }
    Some(per)
}

/// the opponents unlimited creature deaths take out through p's death payoffs (and a Goblin Bombardment that is the
/// loop's outlet: `bombardment`)
pub(crate) fn death_takes(g: &Game, p: PlayerId, bombardment: bool) -> Takes {
    let mut out = if bombardment { pinged(g, p) } else { Takes::none() };
    for &m in &g.player(p).perms {
        let Some([each, each_dmg, one, one_dmg, _]) = payoff_of(g, p, m) else { continue };
        if each > 0 {
            out = out.and(drained(g, p, true));
        }
        if each_dmg > 0 {
            out = out.and(burned(g, p));
        }
        if one > 0 {
            out = out.and(drained(g, p, false));
        }
        if one_dmg > 0 {
            out = out.and(pinged(g, p));
        }
    }
    Takes { alt: false, alt_who: vec![], chance: None, ..out }
}

/// a creature of p's of this type, live
pub(crate) fn has_creature_type(g: &Game, p: PlayerId, kind: &str, not: &str) -> bool {
    g.player(p).perms.iter().any(|&m| {
        let x = g.perm(m);
        x.on_bf && !x.phased && x.name != not && has_type(g, m, kind)
    })
}
