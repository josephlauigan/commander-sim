//! Plays the AI never makes: a spell that kills its caster, a removal spell with nothing worth removing, and a play
//! that draws its controller out of their library.

use crate::ai::lethal::{self, Blow};
use crate::dsl::model::{Ability, Cost, Effect, Num, Sel, To};
use crate::dsl::{DslCtx, card_matches_except, mode_value, value_of};
use crate::engine::removal::{legal_targets, rem_now};
use crate::engine::zones::max_by;
use crate::flow::Res;
use crate::hooks::Action;
use crate::human::is_human;
use crate::ids::{CardId, PermId, PlayerId};
use crate::pysum::PySum;
use crate::rng::Rng;
use crate::state::{Game, Step};
use crate::tag::Tag;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

// ------------------------------------------------------------------ what p cannot see
/// A copy to try a play on: every hidden order is replaced by one that depends on the cards alone (sorted, then shuffled
/// with a stream of its own), and the opponents' hands are re-dealt (`search::determinize`). Whatever is learnt from the
/// copy is then the same however the real libraries lie. The cards p put on top itself stay there, as does a top card
/// p may see (`seen_top`). The copy draws random numbers of its own: a coin it flips is not the game's next flip
pub fn hide(after: &mut Game, p: PlayerId, rng: &mut Rng) {
    after.rng = Rng::from_u64(rng.next_u64());
    let known = crate::engine::tutors::seen_top(after, p);
    for q in &mut after.players {
        let n = q.library.len() - if q.id == p { known } else { 0 };
        q.library[..n].sort_unstable_by_key(|c| c.0);
        if q.id != p {
            q.hand.sort_unstable_by_key(|c| c.0);
        }
    }
    crate::ai::search::determinize(after, p, rng);
}

// ------------------------------------------------------------------ a spell that hurts its caster
/// what `e` deals to or takes from p, who controls it, with X = `x`
pub(crate) fn harm_of(g: &Game, p: PlayerId, e: &Effect, x: i32) -> i32 {
    let reaches_p = match e.kind.as_str() {
        "damage" => match &e.to {
            Some(To::Sel(s)) => {
                s.sel.as_deref() == Some("player") && matches!(s.who.as_deref(), Some("you" | "each_player"))
            }
            _ => false,
        },
        "lose_life" => matches!(e.who.as_deref(), Some("you" | "each_player")),
        _ => false,
    };
    if !reaches_p {
        return 0;
    }
    let n = match &e.n {
        Some(Num::Int(k)) => *k,
        Some(Num::Name(s)) if s == "X" => x,
        Some(Num::Name(s)) if s == "that_player_nonbasic_lands" => {
            let nonbasic = |&&m: &&PermId| g.perm(m).cd.is_some_and(|c| !g.db.get(c).basic);
            g.player(p).lands.iter().filter(nonbasic).count() as i32
        }
        _ => 0,
    };
    n.saturating_mul(e.mult.unwrap_or(1))
}

/// the damage and life loss that c, cast with X = `x`, gives p, its caster, as it resolves
pub fn self_harm(g: &Game, p: PlayerId, c: CardId, x: i32) -> i32 {
    let d = g.db.get(c);
    if d.perm || g.player(p).life_locked {
        return 0;
    }
    if d.has_dsl() {
        let spell = |a: &Ability| match a {
            Ability::Spell { effects } => effects.iter().map(|e| harm_of(g, p, e, x)).sum(),
            _ => 0,
        };
        return d.abilities.iter().map(spell).sum();
    }
    d.tags.int(Tag::Lose).unwrap_or(0) + d.tags.int(Tag::Selfdmg).unwrap_or(0)
}

/// may p lose `n` life and stay in the game? (the life left over, a total that cannot change, or a permanent that keeps
/// a player at 0 life in)
pub fn can_pay_away(g: &Game, p: PlayerId, n: i32) -> bool {
    let pl = g.player(p);
    n < pl.life
        || pl.life_locked
        || crate::impls::t0_giada::cant_lose(g, p)
        || n == pl.life && crate::impls::tymna_cards::unlife(g, p)
}

/// what a cast took from its caster on a copy of the game
pub struct Toll {
    /// life paid, lost or taken as damage
    pub life: i32,
    /// the caster is out of the game and did not win it (an opponent it takes along makes a draw, CR 704.4)
    pub dies: bool,
}

/// the opponents hold as many cards as they do, and nothing they could answer with: lands, so that what counts their
/// hands (Windfall) counts them
fn disarm(after: &mut Game, p: PlayerId) {
    let land = after.db.id("Wastes");
    let opps: Vec<PlayerId> = after.opps(p).collect();
    for q in opps {
        let hand = &mut after.player_mut(q).hand;
        match land {
            Some(land) => hand.fill(land),
            None => hand.clear(),
        }
    }
}

/// What casting takes from p: `cast` runs on a copy in which the opponents hold nothing they can use and the cards p
/// cannot see are shuffled, through the engine's own code, so the target, the X, the modes, an extra cost, a doubler or a halver and
/// whatever keeps a player at 0 life in the game are what happens there. The copy has its own random numbers (`hide`;
/// the game's generator does not move)
pub fn toll(g: &Game, p: PlayerId, cast: impl FnOnce(&mut Game) -> Res<bool>) -> Toll {
    let mut after = crate::ai::search::copy_of(g);
    (after.tolling, after.in_search) = (true, true);
    after.trials = g.trials.saturating_add(1);
    after.trial_of_play = false;
    hide(&mut after, p, &mut Rng::named(&format!("toll:{}:{}", g.round, p.index())));
    disarm(&mut after, p);
    let before = after.player(p).life;
    // a playout's budget: a cast that sets off a long chain stops there, and what it took until then is read
    after.work_cap = after.work + after.settings.search.playout_work;
    after.board_cap = Some(after.settings.search.board_limit);
    // (an error is a spent budget or a game that ended: the state is read either way)
    let _ = cast(&mut after);
    let _ = crate::engine::life::check_state(&mut after);
    let me = after.player(p);
    Toll { life: before - me.life, dies: !me.alive && after.winner != Some(p) }
}

/// what a permanent takes from a player for what that player does
#[derive(Debug, Clone, Copy)]
pub enum Takes {
    /// for one spell, land or creature of theirs
    Once(i32),
    /// the spell's mana value
    ManaValue,
    /// for each card they draw
    Draws(i32),
    /// for each card they discard
    Discards(i32),
    /// for each creature of theirs that dies
    Deaths(i32),
    /// for each permanent sacrificed
    Sacrifices(i32),
}

/// the permanents that punish what a play does: a play made beside one is tried out before the AI makes it.
/// `tests/punisher_census.rs` holds the list against the pool's card texts
pub const PUNISHERS: &[(&str, Takes)] = &[
    ("Sheoldred, the Apocalypse", Takes::Draws(2)),
    ("Fate Unraveler", Takes::Draws(1)),
    ("Ob Nixilis, the Hate-Twisted", Takes::Draws(1)),
    ("Orcish Bowmasters", Takes::Draws(1)),
    ("Underworld Dreams", Takes::Draws(1)),
    ("Megrim", Takes::Discards(2)),
    ("Liliana's Caress", Takes::Discards(2)),
    ("Massacre Wurm", Takes::Deaths(2)),
    ("Archfiend of the Dross", Takes::Deaths(2)),
    ("Mayhem Devil", Takes::Sacrifices(1)),
    ("Kambal, Consul of Allocation", Takes::Once(2)),
    ("Liesa, Shroud of Dusk", Takes::Once(2)),
    ("Painful Quandary", Takes::Once(5)),
    ("Dragonlord Kolaghan", Takes::Once(10)),
    ("Polluted Bonds", Takes::Once(2)),
    ("Suture Priest", Takes::Once(1)),
    ("Kaervek the Merciless", Takes::ManaValue),
    ("The Lord of Pain", Takes::ManaValue),
];

/// what a permanent takes from a player when creatures die or permanents leave
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Death {
    /// from its own controller, not from the others
    pub own: bool,
    /// the life for each of them (0: as much as its power)
    pub each: i32,
    pub of: Of,
}

/// what a `Death` counts
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Of {
    /// every creature, whoever's: all that can die
    Creatures,
    /// every permanent (artifacts and tokens leaving count too)
    Permanents,
    /// its own death
    Itself,
}

const fn others(each: i32, of: Of) -> Death {
    Death { own: false, each, of }
}
const fn owners(each: i32, of: Of) -> Death {
    Death { own: true, each, of }
}

/// the cards that take life for a death or a permanent leaving by card code; a compiled ability is read instead
/// (`compiled_death`). `tests/punisher_census.rs` holds both against the pool's card texts
pub const DEATH_CODE: &[(&str, Death)] = &[
    ("Al Bhed Salvagers", others(1, Of::Permanents)),
    ("Blood Artist", others(1, Of::Creatures)),
    ("Boggart Shenanigans", others(1, Of::Creatures)),
    ("Cruel Celebrant", others(1, Of::Creatures)),
    ("Disciple of the Vault", others(1, Of::Permanents)),
    ("Goblin Arsonist", others(1, Of::Itself)),
    ("Juri, Master of the Revue", others(0, Of::Itself)),
    ("Marionette Apprentice", others(1, Of::Permanents)),
    ("Marionette Master", others(0, Of::Permanents)),
    ("Nadier's Nightblade", others(1, Of::Permanents)),
    ("Omnath, Locus of Rage", others(3, Of::Creatures)),
    ("Outpost Siege", others(1, Of::Creatures)),
    ("Pashalik Mons", others(1, Of::Creatures)),
    ("Rapacious Guest", others(0, Of::Itself)),
    ("Sephiroth, Fabled SOLDIER // Sephiroth, One-Winged Angel", others(1, Of::Creatures)),
    ("Susurian Voidborn", others(1, Of::Permanents)),
    ("Syr Konrad, the Grim", others(1, Of::Creatures)),
    ("Vindictive Vampire", others(1, Of::Creatures)),
    ("Zulaport Cutthroat", others(1, Of::Creatures)),
    ("Zurgo Stormrender", others(1, Of::Permanents)),
    ("Bone Devourer", owners(0, Of::Itself)),
    ("Callous Inspector", owners(1, Of::Itself)),
    ("Dark Prophecy", owners(1, Of::Creatures)),
    ("Illusions of Grandeur", owners(20, Of::Itself)),
    ("Midnight Reaper", owners(1, Of::Creatures)),
    ("Skemfar Avenger", owners(1, Of::Creatures)),
];

/// the life a card's compiled "dies" trigger takes, if it takes any
pub fn compiled_death(d: &crate::cards::CardDef) -> Option<Death> {
    if !d.has_dsl() {
        return None;
    }
    d.abilities.iter().find_map(|a| {
        let Ability::Triggered { event, source, effects, .. } = a else { return None };
        if event != "dies" {
            return None;
        }
        let of = if source.as_deref() == Some("self") { Of::Itself } else { Of::Creatures };
        effects.iter().find_map(|e| {
            let own = match e.kind.as_str() {
                "lose_life" => e.who.as_deref() == Some("you"),
                "damage" => match &e.to {
                    Some(To::Sel(s)) if matches!(s.sel.as_deref(), Some("player" | "any_target")) => {
                        s.who.as_deref() == Some("you")
                    }
                    _ => return None,
                },
                _ => return None,
            };
            let each = match e.n {
                Some(Num::Int(k)) => k,
                _ => 0,
            };
            Some(Death { own, each, of })
        })
    })
}

/// what card d takes from a player for a death or a leaving
pub fn death_take(d: &crate::cards::CardDef) -> Option<Death> {
    DEATH_CODE.iter().find(|x| x.0 == &*d.name).map(|x| x.1).or_else(|| compiled_death(d))
}

/// how many times over what punisher `m` of q's takes from p is counted: twice at the least, one more for each doubler
/// that applies to it, and no less than what they multiply to. `event` is what its ability hears ("dies", "cast", ""):
/// the engine's own trigger copiers for it (Teysa Karlov, Drivnod, Gandalf the White, over whatever may set it off) and
/// for the source (Delney, Roaming Throne, Harmonic Prodigy), The Masamune and Echoes of Eternity (not modelled, so read
/// from the text); then the damage and life-loss doublers
fn punish_times(g: &Game, p: PlayerId, q: PlayerId, m: PermId, event: &'static str) -> i32 {
    let mut triggers = 0;
    if !event.is_empty() {
        let all = g.players.iter().flat_map(|q| q.perms.iter().copied());
        let kind = crate::sym::intern(event);
        triggers = all.map(|x| crate::engine::repl::trigger_copies(g, q, kind, Some(x))).max().unwrap_or(0).max(0);
    }
    triggers += i32::try_from(crate::engine::stack::extra_for(g, m)).unwrap_or(0);
    let has =
        |name: &str| g.player(q).perms.iter().any(|&x| g.perm(x).on_bf && !g.perm(x).phased && g.perm(x).name == name);
    let equipped = g.players.iter().flat_map(|q| &q.perms).any(|&e| {
        let x = g.perm(e);
        x.attached == Some(m) && x.name == "The Masamune"
    });
    triggers += i32::from(event == "dies" && equipped);
    let colourless = crate::engine::values::colors_of(g, m).count() == 0;
    triggers += i32::from(colourless && g.perm(m).name != "Echoes of Eternity" && has("Echoes of Eternity"));
    // damage: q's own sources (Fiery Emancipation, Angrath's Marauders, Twinflame Tyrant), Stagger and Gisela; life
    // loss: Bloodletter of Aclazotz
    let own = if q == p { 1 } else { crate::engine::combat::fiery(g, q) };
    let gisela = crate::impls::t3_aurelia::gisela_scale(g, p, 8) / 8;
    let mult = own
        .saturating_mul(crate::engine::life::stagger_mult(g, p))
        .saturating_mul(gisela.max(1))
        .saturating_mul(crate::impls::t45_edgar::bloodletter(g, p, 1));
    let doublers = triggers + mult.max(1).ilog2() as i32;
    (2 + doublers).max((1 + triggers).saturating_mul(mult))
}

/// could what the punishers on the battlefield take for a play of p's (casting `c`, when the play is a card) reach p's
/// life total? Twice the amount counts, as for the spell's own harm, and more for each doubler (`punish_times`)
fn punished(g: &Game, p: PlayerId, c: Option<CardId>) -> bool {
    let pl = g.player(p);
    let mut bound = 0i32;
    let many = |a: i32, n: usize| a.saturating_mul(i32::try_from(n).unwrap_or(i32::MAX));
    for q in g.players.iter().filter(|q| q.alive) {
        for &m in &q.perms {
            let x = g.perm(m);
            if x.phased || x.neutered || !x.on_bf {
                continue;
            }
            if let Some(d) = x.cd.and_then(|cd| death_take(g.db.get(cd))).filter(|d| d.own == (q.id == p)) {
                let n = match d.of {
                    Of::Creatures => {
                        let all = g.players.iter().flat_map(|q| &q.perms);
                        all.filter(|&&m| g.is_creature(m)).count() + 1
                    }
                    Of::Permanents => g.players.iter().map(|q| q.perms.len()).sum::<usize>() + 1,
                    Of::Itself => 1,
                };
                let each = if d.each == 0 { crate::engine::values::epow(g, m).max(1) } else { d.each };
                bound = bound.saturating_add(many(each, n).saturating_mul(punish_times(g, p, q.id, m, "dies")));
            }
            // (Liesa takes life from every player, her controller too)
            if q.id == p && x.name != "Liesa, Shroud of Dusk" {
                continue;
            }
            let Some(&(_, takes)) = PUNISHERS.iter().find(|(n, _)| *n == &*x.name) else { continue };
            let event = match takes {
                Takes::Once(_) | Takes::ManaValue => "cast",
                Takes::Deaths(_) | Takes::Sacrifices(_) => "dies",
                Takes::Draws(_) | Takes::Discards(_) => "",
            };
            let taken = match takes {
                Takes::Once(a) => a,
                Takes::ManaValue => c.map_or(16, |c| g.db.get(c).cmc as i32),
                // a wheel draws seven; an X spell draws about what all the mana there is pays for
                Takes::Draws(a) => {
                    let mana = crate::engine::mana::total_mana(g, p, false) as usize;
                    many(a, 8.max(mana).max(pl.hand.len() + 1))
                }
                Takes::Discards(a) => many(a, pl.hand.len()),
                Takes::Deaths(a) => many(a, pl.perms.iter().filter(|&&m| g.is_creature(m)).count() + 1),
                Takes::Sacrifices(a) => many(a, pl.perms.len() + 1),
            };
            bound = bound.saturating_add(taken.saturating_mul(punish_times(g, p, q.id, m, event)));
        }
    }
    bound > 0 && pl.life <= bound
}

/// at this life or less every cast is tried out: a permanent's trigger or a land's damage could be the death of p
const LOW_LIFE: i32 = 6;

/// the most c's own data can take from p, who casts it, before any doubler (None: it takes nothing): what decides
/// whether a cast is worth trying out. An amount the board sets is the largest the board could give
fn harm_bound(g: &Game, p: PlayerId, c: CardId) -> Option<i32> {
    fn takes(g: &Game, p: PlayerId, e: &Effect) -> i32 {
        e.modes.iter().flatten().fold(harm_of(g, p, e, i32::MAX), |n, x| n.saturating_add(takes(g, p, x)))
    }
    let d = g.db.get(c);
    let t = &d.tags;
    let mv = |cd: &CardId| g.db.get(*cd).cmc as i32;
    let mut most = [Tag::Lose, Tag::Selfdmg, Tag::Fblife].iter().filter_map(|&k| t.int(k)).sum::<i32>();
    most += 2 * i32::from(t.has(Tag::Seal)) + 4 * i32::from(t.has(Tag::Snuff));
    if t.has(Tag::Losemv) {
        let cards = g.players.iter().flat_map(|q| q.perms.iter().filter_map(|&m| g.perm(m).cd));
        most += cards.map(|cd| mv(&cd)).max().unwrap_or(0);
    }
    if t.has(Tag::Deluge) {
        let all = g.players.iter().flat_map(|q| q.perms.iter().copied());
        most += all.filter(|&m| g.is_creature(m)).map(|m| crate::engine::values::etgh(g, m)).max().unwrap_or(0);
    }
    match &*d.name {
        "Grim Servant" => most += 3,
        "Pact of the Serpent" => most = i32::MAX,
        _ => {}
    }
    for a in d.abilities.iter() {
        if let Ability::Spell { effects } | Ability::Triggered { effects, .. } = a {
            most = effects.iter().fold(most, |n, e| n.saturating_add(takes(g, p, e)));
        }
    }
    (most > 0).then_some(most)
}

/// is p too far from death for a spell that takes `n` from them to be worth trying out?
pub fn out_of_reach(g: &Game, p: PlayerId, n: i32) -> bool {
    let life = g.player(p).life;
    life > LOW_LIFE && life > n.saturating_mul(2)
}

/// the trials inside a trial that still decline a cast which would kill
const MAX_TRIALS: u8 = 3;

/// could what c itself takes from p be p's death? (twice the amount: an opponent's damage doubler)
fn own_harm_reaches(g: &Game, p: PlayerId, c: CardId) -> bool {
    harm_bound(g, p, c).is_some_and(|b| g.player(p).life <= b.saturating_mul(2))
}

/// is the play `a` one p should not make: its trial takes p out of the game, or it does nothing at all. A cast is the
/// thing tried; anything else is asked about each cast it leads to (one that would kill is declined there, as in the
/// game, and the play goes on without it; a play that was only that cast then does nothing)
fn fails_its_trial(g: &Game, p: PlayerId, a: &Action) -> bool {
    let cast = matches!(a, Action::Cast { .. } | Action::Removal { .. } | Action::Wipe { .. });
    let mut idle = false;
    let t = toll(g, p, |h| {
        h.trial_of_play = !cast;
        let made = crate::ai::act::perform(h, p, a);
        idle = !cast && matches!(made, Ok(false));
        made
    });
    t.dies || idle
}

/// would the play `a` kill p: what `main_options` leaves out. A spell that hurts by its own data is tried; any other
/// play (a card's own way of casting, an ability paid in life) is tried when p is low. Punishers are not asked about
/// here, where every option would be tried at every decision: the play that is made asks (`kills_as_made`,
/// `kills_caster`), and a refusal moves on to the next option. Asked of the whole play, before anything it moves or pays
pub fn kills_player(g: &Game, p: PlayerId, a: &Action) -> bool {
    let tries = match a {
        Action::Cast { card, .. } | Action::Removal { card, .. } | Action::Wipe { card, .. } => {
            own_harm_reaches(g, p, *card)
        }
        _ => g.player(p).life <= LOW_LIFE,
    };
    !g.tolling && !is_human(g, p) && tries && fails_its_trial(g, p, a)
}

/// Would the play `a` be a cast a lock forbids p (Silence, Drannith Magistrate, Rule of Law ...)? A play that names
/// its card asks about it; a card's own play pays before it casts, so under a lock it is made on a copy first, and the
/// card it casts there is asked about where it lies now
pub fn locked_as_made(g: &Game, p: PlayerId, a: &Action) -> bool {
    if g.tolling || matches!(a, Action::Clue | Action::Equip { .. }) || !crate::engine::cast::casting_restricted(g, p) {
        return false;
    }
    let lies_in = |c: CardId| {
        let pl = g.player(p);
        if pl.cmd_zone_of(c) {
            "cmd"
        } else if pl.hand.contains(&c) {
            "hand"
        } else if g.players.iter().any(|q| q.gy.contains(&c)) {
            "gy"
        } else if pl.library.last() == Some(&c) {
            "lib"
        } else {
            "exile"
        }
    };
    if let Action::Cast { card, .. }
    | Action::Removal { card, .. }
    | Action::Wipe { card, .. }
    | Action::Face { card, .. }
    | Action::Crackle { card, .. } = *a
    {
        return crate::engine::cast::forbidden(g, p, card, card, lies_in(card));
    }
    let mut after = crate::ai::search::copy_of(g);
    (after.tolling, after.in_search) = (true, true);
    after.humans = Default::default();
    after.work_cap = after.work + after.settings.search.playout_work;
    after.board_cap = Some(after.settings.search.board_limit);
    after.cast_watch = Some((p, None));
    let _ = crate::ai::act::perform(&mut after, p, a);
    let Some((_, Some((c, spell)))) = after.cast_watch else { return false };
    crate::engine::cast::forbidden(g, p, c, spell, lies_in(c))
}

/// would the play `a` kill p, asked by `act::perform` as it is made. A cast asks for itself where it is cast
/// (`kills_caster`); any other play is tried when p is low or a punisher could reach p
pub fn kills_as_made(g: &Game, p: PlayerId, a: &Action) -> bool {
    !matches!(a, Action::Cast { .. } | Action::Removal { .. } | Action::Wipe { .. })
        && !g.tolling
        && !is_human(g, p)
        && (g.player(p).life <= LOW_LIFE || punished(g, p, None))
        && fails_its_trial(g, p, a)
}

/// would casting c kill p? `cast` is the whole cast as it would be made. Asked wherever the AI casts, before anything
/// is paid or moved. (A player who is already out of life, and about to lose for it, has nothing left to save by
/// holding a card)
pub fn kills_caster(g: &Game, p: PlayerId, c: CardId, cast: impl FnOnce(&mut Game) -> Res<bool>) -> bool {
    // (inside a trial of a cast, that cast is not tried again; a cast it leads to, a cascade, is declined as in the
    // game, and so is one a trial of an ability leads to; a few trials deep)
    (!g.tolling || (g.cast_depth > 0 || g.trial_of_play) && g.trials < MAX_TRIALS) && kills(g, p, c, cast)
}

/// `kills_caster` asked by the cast itself, of a caller that has not asked and may have paid already. A trial of an
/// ability makes that cast, so that a play that pays first is refused whole
pub fn kills_caster_paid(g: &Game, p: PlayerId, c: CardId, cast: impl FnOnce(&mut Game) -> Res<bool>) -> bool {
    (!g.tolling || g.cast_depth > 0 && g.trials < MAX_TRIALS) && kills(g, p, c, cast)
}

fn kills(g: &Game, p: PlayerId, c: CardId, cast: impl FnOnce(&mut Game) -> Res<bool>) -> bool {
    !is_human(g, p)
        && can_pay_away(g, p, 0)
        && (g.player(p).life <= LOW_LIFE || own_harm_reaches(g, p, c) || punished(g, p, Some(c)))
        && toll(g, p, cast).dies
}

/// what the life a spell costs its caster takes off its value: more, the less there is left
pub fn harm_cost(g: &Game, p: PlayerId, c: CardId) -> f64 {
    4.0 * f64::from(self_harm(g, p, c, 0)) / f64::from(g.player(p).life.max(1))
}

/// the largest X p's AI may pay for an activated ability of `src` with this cost: what leaves it alive
pub fn x_cap(g: &Game, p: PlayerId, src: PermId, cost: &Cost) -> u32 {
    const ANY: u32 = 30;
    let Some(cd) = g.perm(src).cd else { return ANY };
    let hurts = g.db.get(cd).abilities.iter().any(|a| {
        matches!(a, Ability::Activated { cost: c, effects, .. } if c == cost
            && effects.iter().any(|e| harm_of(g, p, e, 1) > 0))
    });
    if !hurts || g.player(p).life_locked || crate::impls::t0_giada::cant_lose(g, p) {
        return ANY;
    }
    let spare = if can_pay_away(g, p, g.player(p).life) { 0 } else { 1 };
    u32::try_from(g.player(p).life - spare).unwrap_or(0).min(ANY)
}

// ------------------------------------------------------------------ removal with nothing to remove
/// a removal spell is cast for a target at least this much worth (`pval_for`): no removal on trivial things
const WORTH: f64 = 2.5;

/// the target c, a removal spell, is worth casting at: a legal one (one its damage kills) that matters
pub fn removal_target(g: &Game, p: PlayerId, c: CardId) -> Option<PermId> {
    let t = &g.db.get(c).tags;
    let targets = legal_targets(g, p, t.str(Tag::Rem)?, t.str(Tag::Tgt).unwrap_or("c"), t.has(Tag::Mv4), Some(c));
    max_by(&targets, |m| super::values::pval_for(g, p, m)).filter(|&m| super::values::pval_for(g, p, m) >= WORTH)
}

/// an opponent that c, a burn spell that may go to a player, finishes
pub fn lethal_face(g: &Game, p: PlayerId, c: CardId) -> Option<PlayerId> {
    let t = &g.db.get(c).tags;
    let n: i32 = rem_now(g, p, c)?.strip_prefix("dmg")?.parse().ok()?;
    if !t.has(Tag::Face) {
        return None;
    }
    g.opps(p).find(|&q| lethal::finishes(g, q, &[Blow::spell(p, n - lethal::cast_gain(g, q, p, c))]))
}

/// is c a removal spell (not a wipe or a counter) with nothing worth aiming at? Then only `other_uses` is left
pub fn removal_idle(g: &Game, p: PlayerId, c: CardId) -> bool {
    let d = g.db.get(c);
    !d.perm
        && d.tag(Tag::Rem)
        && !d.tag(Tag::Wipe)
        && !d.tag(Tag::Ctr)
        && removal_target(g, p, c).is_none()
        && lethal_face(g, p, c).is_none()
        && !spell_modes(g, c).any(|mode| mode_kill(g, p, c, mode).is_some())
}

/// the modes of c's compiled modal spell
fn spell_modes(g: &Game, c: CardId) -> impl Iterator<Item = &[Effect]> {
    let effects = g.db.get(c).abilities.iter().filter_map(|a| match a {
        Ability::Spell { effects } => Some(effects),
        _ => None,
    });
    effects.flatten().filter(|e| e.kind == "modal").flat_map(|m| m.modes.iter().map(Vec::as_slice))
}

/// an opponent that c's mode, nothing but damage or life loss at one player, would put out of the game (Misery Charm's
/// 2 life, Kolaghan's Command's 2 damage)
pub fn mode_kill(g: &Game, p: PlayerId, c: CardId, mode: &[Effect]) -> Option<PlayerId> {
    if mode.is_empty() || !mode.iter().all(face_only) {
        return None;
    }
    let cols = g.db.get(c).colors;
    let total = |kind: &str| -> i32 {
        mode.iter()
            .filter(|e| e.kind == kind)
            .filter_map(|e| if let Some(Num::Int(k)) = e.n { Some(k) } else { None })
            .sum()
    };
    let (damage, loss) = (total("damage"), total("lose_life"));
    g.opps(p).find(|&q| {
        let gain = lethal::cast_gain(g, q, p, c);
        crate::engine::values::may_target_player(g, p, q, cols)
            && (damage > 0 && lethal::finishes(g, q, &[Blow::spell(p, damage - gain)])
                || loss > 0 && !can_pay_away(g, q, loss.saturating_add(gain)))
    })
}

// ------------------------------------------------------------------ what else a removal spell does
/// the permanent or spell an effect is aimed at (not every permanent, a player, or "up to" that many)
fn aimed(e: &Effect) -> Option<&Sel> {
    if !matches!(e.kind.as_str(), "destroy" | "exile" | "bounce" | "tuck" | "damage") {
        return None;
    }
    let sel = e.what.as_ref().or(match &e.to {
        Some(To::Sel(s)) => Some(&**s),
        _ => None,
    })?;
    (!matches!(sel.sel.as_deref(), Some("all" | "player" | "any_target")) && sel.upto != Some(true)).then_some(sel)
}

/// damage or life loss at one player: on its own no reason to cast a removal spell
fn face_only(e: &Effect) -> bool {
    match e.kind.as_str() {
        "damage" => matches!(&e.to, Some(To::Sel(s)) if matches!(s.sel.as_deref(), Some("player" | "any_target"))
            && !matches!(s.who.as_deref(), Some("each_opponent" | "each_player"))),
        "lose_life" => matches!(e.who.as_deref(), Some("target_player" | "target_opponent")),
        _ => false,
    }
}

/// would the effect do something for p, resolving now? (A grant or a pump waits for something to answer; a scry, a
/// surveil or a token for an opponent only rides along)
fn does_something(g: &Game, p: PlayerId, c: CardId, e: &Effect) -> bool {
    let pl = g.player(p);
    match e.kind.as_str() {
        "draw" | "token" | "treasure" | "clue" | "amass" | "gain_life" | "lose_life" | "damage" => true,
        "creature_backlash" | "sacrifice" => true, // (their value says whether it is for the better)
        "counters" => pl.perms.iter().any(|&m| g.is_creature(m) && !g.perm(m).phased),
        "discard" => g.opps(p).any(|q| !g.player(q).hand.is_empty()),
        "exile_graveyard" => g.opps(p).any(|q| !g.player(q).gy.is_empty()),
        "regrow" => pl.gy.iter().any(|&x| card_matches_except(g, x, e.filter.as_ref(), Some(c))),
        "untap" => pl.perms.iter().any(|&m| g.perm(m).tapped),
        _ => false,
    }
}

/// could nothing come of the mode, resolving now? (Only the effects whose use is plain from the zones they read)
pub fn comes_to_nothing(g: &Game, p: PlayerId, c: CardId, mode: &[Effect]) -> bool {
    let read = |e: &Effect| match e.kind.as_str() {
        "counters" => e.what.as_ref().is_some_and(|s| s.sel.as_deref() == Some("all")),
        "discard" => e.who.as_deref() != Some("you"),
        "regrow" => e.from.as_deref().is_none_or(|f| f == "yours"),
        "exile_graveyard" | "untap" => true,
        _ => false,
    };
    !mode.is_empty() && mode.iter().all(|e| read(e) && !does_something(g, p, c, e))
}

/// what c, a removal spell, does when cast now with nothing worth removing, on `dsl::value_of`'s scale (None: nothing,
/// removing something is all it can do). Read from its data: the modes of its compiled spell that can be chosen now,
/// the effects of a spell that needs nothing to aim at, the draw and token tags of a card with no compiled spell, and
/// the X of an X spell that makes tokens
pub fn other_uses(g: &Game, p: PlayerId, c: CardId) -> Option<f64> {
    let d = g.db.get(c);
    let effects: Vec<&Effect> = d
        .abilities
        .iter()
        .filter_map(|a| match a {
            Ability::Spell { effects } => Some(effects),
            _ => None,
        })
        .flatten()
        .collect();
    let value = |e: &Effect| value_of(g, p, std::slice::from_ref(e), Some(c));
    let mut v = 0.0;
    if effects.is_empty() {
        let n = |t: Tag| f64::from(d.tags.int(t).unwrap_or(0));
        v = 1.3 * n(Tag::Draw) + 0.8 * n(Tag::Treas);
    } else if let Some(m) = effects.iter().find(|e| e.kind == "modal") {
        let k = m.choose.unwrap_or(1) as usize;
        let (mut own, mut face) = (vec![], vec![]);
        for mode in &m.modes {
            if mode.iter().any(|e| aimed(e).is_some()) || !mode.iter().any(|e| does_something(g, p, c, e)) {
                continue;
            }
            let worth: f64 = mode.iter().map(value).psum();
            if worth > 0.0 {
                if mode.iter().all(face_only) { face.push(worth) } else { own.push(worth) }
            }
        }
        if !own.is_empty() {
            own.append(&mut face); // damage to a player goes along with a mode that is a reason to cast
            own.sort_by(|a, b| b.total_cmp(a));
            v = own.into_iter().take(k).psum();
        }
        // the AI takes its k best modes as the spell resolves: one of the others may then hit its own permanent
        let ctx = DslCtx::default();
        let mut all: Vec<f64> = m.modes.iter().map(|x| mode_value(g, p, x, Some(c), &ctx, d.colors)).collect();
        all.sort_by(|a, b| b.total_cmp(a));
        v += all.into_iter().take(k).filter(|&x| x < -1.0).psum();
    } else if !effects.iter().any(|e| aimed(e).is_some()) {
        v = effects.iter().filter(|e| !face_only(e) && does_something(g, p, c, e)).map(|&e| value(e)).psum();
    }
    if d.tag(Tag::Tokx) {
        v += 0.4 * f64::from(super::brain::max_x(g, p, c, 1, d.tag(Tag::Convoke)).clamp(0, 5));
    }
    (v > 0.0).then_some(v)
}

// ------------------------------------------------------------------ drawing from an empty library
const PINGERS: [&str; 2] = ["Niv-Mizzet, Parun", "Niv-Mizzet, the Firemind"];

/// p has permanents whose damage draws cards
fn draws_from_damage(g: &Game, p: PlayerId) -> bool {
    g.player(p)
        .perms
        .iter()
        .any(|&m| matches!(g.perm(m).name, "Niv-Mizzet, Visionary" | "Tandem Lookout" | "Curiosity" | "Ophidian Eye"))
}

/// is `m` a creature whose controller pings for each card they draw?
pub fn pings_on_draw(g: &Game, m: PermId) -> bool {
    PINGERS.contains(&g.perm(m).name) && !g.perm(m).neutered
}

/// p has a loop of mandatory triggers: a draw pings, and the ping draws (Niv-Mizzet, Visionary; Tandem Lookout paired
/// with the pinger)
pub fn mandatory_loop(g: &Game, p: PlayerId) -> bool {
    let perms = &g.player(p).perms;
    let live = |m: PermId| g.perm(m).on_bf && !g.perm(m).phased;
    perms.iter().any(|&m| {
        live(m)
            && pings_on_draw(g, m)
            && (perms.iter().any(|&v| live(v) && g.perm(v).name == "Niv-Mizzet, Visionary")
                || crate::impls::vivi_cards::lookout_paired(g, p, m))
    })
}

/// does a draw-and-ping loop end with p winning: a card left to draw for every point of damage the opponents need?
pub fn loop_wins(g: &Game, p: PlayerId) -> bool {
    let mut need = 1;
    for q in g.opps(p) {
        let life = g.player(q).life.max(0);
        if !lethal::finishes(g, q, &[Blow::spell(p, life.max(1))]) {
            return false;
        }
        need += life;
    }
    g.player(p).library.len() as i32 >= need
}

// ------------------------------------------------------------------ the empty library
/// is an empty library a loss for p? Not for a player who can't lose, nor for one whose draw from it wins
pub fn empty_is_loss(g: &Game, p: PlayerId) -> bool {
    !crate::impls::t0_giada::cant_lose(g, p) && !crate::engine::repl::labman(g, p)
}

/// no library below this size is taken to be safe: more than any one deck's whole board is made to draw
/// (`tests/fix_vivi6.rs` puts each out)
pub const SMALL_LIBRARY: usize = 20;

/// permanents under which forced draws have no bound a count of the board gives: as many cards as the life lost or
/// gained, the damage dealt, a creature's counters or power; and Tombstone Stairwell, whose end steps kill as many
/// creatures as the graveyards hold creature cards
const UNBOUNDED_DRAWERS: [&str; 5] =
    ["Vilis, Broker of Blood", "Lich's Mastery", "Bone Devourer", "Jenova, Ancient Calamity", "Tombstone Stairwell"];

/// more cards than the draws p cannot turn down take up to p's next main phase on this board (None: no such number is
/// known, ask the reserve). On a board where nothing takes a card by force (`CardDef::takes_own` on p's side,
/// `takes_others` on another's, from the cards' Oracle texts) that is `SMALL_LIBRARY`: only draw steps take cards.
/// With such a card, an emblem or the monarch, counted per permanent that isn't a land, tokens and copies each: 4 of its
/// controller's cards (a draw at each player's end step or upkeep), 2 of another's (Howling Mine, Seizan), and 8 for the
/// draw step and a dredge in its place, never less than `SMALL_LIBRARY`. Linear in the board
fn safe_size(g: &Game, p: PlayerId) -> Option<usize> {
    let mut size = 8;
    // (a suspended spell is cast in an upkeep: it may draw or search)
    let mut taker = g.monarch == Some(p) || g.players.iter().any(|q| !q.emblems.is_empty() || !q.suspended.is_empty());
    for q in &g.players {
        let own = q.id == p;
        for &m in &q.perms {
            let perm = g.perm(m);
            if UNBOUNDED_DRAWERS.contains(&perm.name) {
                return None;
            }
            size += if own { 4 } else { 2 };
            taker |= perm.cd.is_some_and(|c| takes(g, c, own))
                || perm.data.truthy(crate::state::DataKey::JaxisCopy)
                || perm.data.truthy(crate::state::DataKey::Blitz);
        }
        taker |= q.lands.iter().any(|&l| g.perm(l).cd.is_some_and(|c| takes(g, c, own)));
    }
    let size = if taker { size.max(SMALL_LIBRARY) } else { SMALL_LIBRARY };
    Some(size + g.player(p).delayed_draws as usize)
}

/// can card c take a card from p's library by force, controlled by p (`own`) or by another player?
fn takes(g: &Game, c: CardId, own: bool) -> bool {
    let d = g.db.get(c);
    if own { d.takes_own } else { d.takes_others }
}

/// is p's library too large for any draw it cannot turn down to run it out before p's next main phase?
fn library_safe(g: &Game, p: PlayerId) -> bool {
    safe_size(g, p).is_some_and(|size| g.player(p).library.len() >= size)
}

/// the cards p's library has to keep for the draws p cannot turn down before p can act in its own next main phase,
/// played on a copy (no optional draw is taken there, `next_draws`). 0 for a player an empty library does not put out,
/// and on the turn p tries to win
pub fn library_reserve(g: &Game, p: PlayerId) -> usize {
    if g.sizing {
        return usize::MAX / 2; // inside the trial itself: nothing optional is drawn
    }
    if g.t6_going == Some(p) || !empty_is_loss(g, p) {
        return 0;
    }
    next_draws(g, p)
}

/// may p take `n` cards it does not have to from its own library (a draw or a mill it chooses)? A person decides for
/// themselves; the AI leaves what its next draws need
pub fn may_draw(g: &Game, p: PlayerId, n: usize) -> bool {
    let left = g.player(p).library.len();
    !g.sizing
        && (is_human(g, p) || !empty_is_loss(g, p)
            // (damage that draws can loop through any library: such a board is always asked)
            || !draws_from_damage(g, p) && safe_size(g, p).is_some_and(|size| left >= size.saturating_add(n))
            // (a library that does not hold them needs no trial)
            || left >= n && left >= n.saturating_add(library_reserve(g, p)))
}

/// `may_draw` for a play of choice that also keeps a margin: below `keep` cards in the library the AI makes it only
/// where an empty library is no loss to it (it cannot lose, or has no draw it cannot turn down)
pub fn may_draw_keeping(g: &Game, p: PlayerId, n: usize, keep: usize) -> bool {
    let left = g.player(p).library.len();
    if left >= keep || is_human(g, p) {
        may_draw(g, p, n)
    } else {
        !g.sizing && (!empty_is_loss(g, p) || left >= n && library_reserve(g, p) == 0)
    }
}

/// set by a test: every answer taken from the memo is worked out afresh as well, a difference stops the game, and
/// `RESERVE_RECHECKED` counts them
pub static RECHECK_RESERVE: AtomicBool = AtomicBool::new(false);
pub static RESERVE_RECHECKED: AtomicU64 = AtomicU64::new(0);

/// the cards the turns between now and p's next main phase take from p's library, on a copy (`play_ahead`): everyone's
/// hand is lands (nothing to answer with) and every library is lands nothing is lost to. The trial is a copy of the game
/// and up to a turn start for each seat, and a long row of optional draws refused asks again after each: the last answer
/// stands as long as nothing the trial reads has changed (`state::same_for_trial`)
fn next_draws(g: &Game, p: PlayerId) -> usize {
    if let Some((q, taken, was)) = &*g.reserve_memo.0.borrow()
        && *q == p
        && crate::state::same_for_trial(g, was)
    {
        if RECHECK_RESERVE.load(Ordering::Relaxed) {
            RESERVE_RECHECKED.fetch_add(1, Ordering::Relaxed);
            assert_eq!(*taken, tried_draws(g, p), "the reserve's memo is stale");
        }
        return *taken;
    }
    let taken = tried_draws(g, p);
    let mut was = Box::new(g.clone());
    (was.log, was.audit, was.probe_audit) = (None, None, None);
    *g.reserve_memo.0.borrow_mut() = Some((p, taken, was));
    taken
}

fn tried_draws(g: &Game, p: PlayerId) -> usize {
    const FILL: usize = 2 * SMALL_LIBRARY;
    let Some(filler) = g.db.id("Wastes") else { return 1 };
    let mut h = crate::ai::search::copy_of(g);
    (h.tolling, h.in_search, h.sizing) = (true, true, true);
    h.humans = Default::default();
    // (p's library as large as the real one, so that the answer is never cut off by the trial's)
    let fill = FILL.max(h.player(p).library.len());
    for q in &mut h.players {
        q.hand.fill(filler);
        q.library = vec![filler; if q.id == p { fill } else { FILL }];
    }
    h.work_cap = h.work + h.settings.search.playout_work;
    // (no cap on the board: the turns are played however large it is)
    h.board_cap = None;
    let played = play_ahead(&mut h, p);
    let taken = fill.saturating_sub(h.player(p).library.len());
    // (an error is a spent budget or a game that ended: the draw step's card is kept even if the trial stopped short)
    if played.is_err() { taken.max(1) } else { taken }
}

/// what lies between now and the beginning of p's next main phase. Asked in p's own upkeep or draw step, that is this
/// turn's. Later it is next turn's: the rest of the current turn and its end step, then each opponent's turn that comes
/// before p's (its start through the beginning of its first main phase, and its end step), then p's own turn start
/// through the beginning of its first main phase. A step that is under way (`Game::turn_ahead`) is played over whole:
/// what it has drawn already is counted again, never too little. Extra turns are not foreseen
fn play_ahead(h: &mut Game, p: PlayerId) -> crate::flow::Res {
    use crate::engine::turn;
    let on = |h: &Game, q: PlayerId| !h.over && h.player(q).alive;
    if let Some(a) = h.active {
        let ahead = h.turn_ahead;
        if ahead >= 3 {
            turn::upkeep(h, a)?;
        }
        if ahead >= 2 && !h.over {
            turn::draw_step(h, a)?;
        }
        // (the Theorists' draws come after the turn's: asked between the two, they are still to come)
        if ahead == 1 && !h.over {
            turn::rest_of_draw_step(h, a)?;
        }
        if a == p && ahead >= 1 {
            return if on(h, p) { turn::main1_begins(h, p) } else { Ok(()) };
        }
        // the rest of this turn (asked as the main phase begins, a Saga's chapter drawing: what is left of that beginning)
        if (ahead >= 1 || h.step == Step::Start) && on(h, a) {
            turn::main1_begins(h, a)?;
        }
        if h.step != Step::End && on(h, a) {
            h.step = Step::End;
            turn::end_step(h, a)?;
        }
        for q in h.after(a).take_while(|&q| q != p).collect::<Vec<_>>() {
            if on(h, q) {
                turn::step_start(h, q)?;
            }
            if on(h, q) {
                h.step = Step::End;
                turn::end_step(h, q)?;
            }
        }
    }
    if !on(h, p) {
        return Ok(());
    }
    turn::step_start(h, p)
}

/// the library size from which no single play draws it out
const SAFE_LIBRARY: usize = 15;

/// could a play of p's draw them out: a small library, or damage that draws?
pub fn draw_risk(g: &Game, p: PlayerId) -> bool {
    !is_human(g, p) && (g.player(p).library.len() <= SAFE_LIBRARY || draws_from_damage(g, p))
}

/// does doing `a` draw p out of their library, or start a loop that will? Tried on a copy of the game in which the
/// opponents have no cards to answer with and no library lies as it really does.
pub fn draws_out(g: &mut Game, p: PlayerId, a: &Action) -> bool {
    let mut after = crate::ai::search::clone(g);
    hide(&mut after, p, &mut Rng::named(&format!("draws:{}:{}", g.round, p.index())));
    disarm(&mut after, p);
    if crate::ai::act::perform(&mut after, p, a).is_err() {
        return false;
    }
    let me = after.player(p);
    let lost = (me.decked && empty_is_loss(&after, p) || !me.alive) && !(after.over && after.winner == Some(p));
    lost || (mandatory_loop(&after, p) && !mandatory_loop(g, p) && !loop_wins(&after, p))
}

/// does the board hold more permanents than a look-ahead searches (`board_limit`)? A trial of one play then runs every
/// trigger on all of them, and a trial of every play at every decision costs the game many times over
pub fn crowded(g: &Game) -> bool {
    g.players.iter().map(|q| q.perms.len()).sum::<usize>() > g.settings.search.board_limit
}

/// on a crowded board `main_options` offers every play untried, and the one being taken is tried here (`draws_out`)
pub fn draws_out_as_taken(g: &mut Game, p: PlayerId, a: &Action) -> bool {
    // (a copy under a board limit cannot run the trial)
    !g.tolling && g.board_cap.is_none() && crowded(g) && draw_risk(g, p) && draws_out(g, p, a)
}

/// the last cards a damage-and-draw loop leaves in the library
const LOOP_RESERVE: usize = 4;

/// would damage of p's to an opponent, one point, run p's library out: it draws (a damage-draw permanent, or the flipped
/// Kefka on p's turn), few cards are left and the loop does not end the game first? (`lethal`: the damage finishes that
/// opponent.) A ping that may hit anything then hits its controller, which draws nothing.
pub fn ping_runs_out(g: &Game, p: PlayerId, lethal: bool) -> bool {
    if !empty_is_loss(g, p) || library_safe(g, p) {
        return false;
    }
    let left = g.player(p).library.len();
    // nothing to keep (the draw step is skipped, or the turn p tries to win): only the draw from an empty library loses
    let reserve = library_reserve(g, p);
    let keep = if reserve == 0 { 0 } else { LOOP_RESERVE.max(reserve) };
    left <= keep
        && (draws_from_damage(g, p) || g.active == Some(p) && crate::impls::kefka::flipped(g, p))
        && !(lethal && left > 0)
        && !loop_wins(g, p)
}

/// the AI's attackers without those whose combat damage would draw it out: a paired Lookout draws a card for each
/// hit (up to four with both striking twice), and a paired pinger starts the loop
pub fn keep_in_library(g: &Game, p: PlayerId, atk: &mut Vec<PermId>) {
    if is_human(g, p) || !draws_from_damage(g, p) || !empty_is_loss(g, p) || library_safe(g, p) {
        return;
    }
    let (left, reserve) = (g.player(p).library.len(), library_reserve(g, p));
    let hits = atk.iter().filter(|&&m| crate::impls::vivi_cards::lookout_paired(g, p, m));
    let hits: usize = hits.map(|&m| if crate::engine::combat::double_strike(g, m) { 2 } else { 1 }).sum();
    let short = left < if reserve == 0 { hits } else { LOOP_RESERVE.max(reserve) };
    atk.retain(|&m| {
        !crate::impls::vivi_cards::lookout_paired(g, p, m) || !(short || pings_on_draw(g, m) && !loop_wins(g, p))
    });
}
