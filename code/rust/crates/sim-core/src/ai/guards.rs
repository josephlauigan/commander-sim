//! Plays the AI never makes: a spell that kills its caster, a removal spell with nothing worth removing, and a play
//! that draws its controller out of their library.

use crate::ai::lethal::{self, Blow};
use crate::dsl::model::{Ability, Cost, Effect, Num, To};
use crate::engine::removal::legal_targets;
use crate::engine::zones::max_by;
use crate::hooks::Action;
use crate::human::is_human;
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::Game;
use crate::tag::Tag;

// ------------------------------------------------------------------ a spell that hurts its caster
/// what `e` deals to or takes from p, who controls it, with X = `x`
fn harm_of(g: &Game, p: PlayerId, e: &Effect, x: i32) -> i32 {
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

/// would casting c (X = `x`) kill p? An opponent it kills at the same time doesn't help: that is a draw (CR 704.3)
pub fn kills_caster(g: &Game, p: PlayerId, c: CardId, x: i32) -> bool {
    let harm = self_harm(g, p, c, x);
    harm > 0 && harm >= g.player(p).life && !crate::impls::t0_giada::cant_lose(g, p)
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
    u32::try_from(g.player(p).life - 1).unwrap_or(0).min(ANY)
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
    let n: i32 = t.str(Tag::Rem)?.strip_prefix("dmg")?.parse().ok()?;
    if !t.has(Tag::Face) {
        return None;
    }
    g.opps(p).find(|&q| lethal::finishes(g, q, &[Blow::spell(p, n)]))
}

/// is c a removal spell (not a wipe or a counter) with nothing worth aiming at? Such a card has no value to cast,
/// whatever else its data says
pub fn removal_idle(g: &Game, p: PlayerId, c: CardId) -> bool {
    let d = g.db.get(c);
    !d.perm
        && d.tag(Tag::Rem)
        && !d.tag(Tag::Wipe)
        && !d.tag(Tag::Ctr)
        && removal_target(g, p, c).is_none()
        && lethal_face(g, p, c).is_none()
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

/// the library size from which no single play draws it out
const SAFE_LIBRARY: usize = 15;

/// could a play of p's draw them out: a small library, or damage that draws?
pub fn draw_risk(g: &Game, p: PlayerId) -> bool {
    !is_human(g, p) && (g.player(p).library.len() <= SAFE_LIBRARY || draws_from_damage(g, p))
}

/// does doing `a` draw p out of their library, or start a loop that will? Tried on a copy of the game in which the
/// opponents have no cards to answer with.
pub fn draws_out(g: &mut Game, p: PlayerId, a: &Action) -> bool {
    let mut after = crate::ai::search::clone(g);
    let opps: Vec<PlayerId> = after.opps(p).collect();
    for q in opps {
        after.player_mut(q).hand.clear();
    }
    if crate::ai::act::perform(&mut after, p, a).is_err() {
        return false;
    }
    let me = after.player(p);
    let lost = (me.decked || !me.alive) && !(after.over && after.winner == Some(p));
    lost || (mandatory_loop(&after, p) && !mandatory_loop(g, p) && !loop_wins(&after, p))
}

/// the last cards a damage-and-draw loop leaves in the library
const LOOP_RESERVE: usize = 4;

/// would damage of p's to an opponent, one point, run p's library out: it draws (a damage-draw permanent, or the flipped
/// Kefka on p's turn), few cards are left and the loop does not end the game first? (`lethal`: the damage finishes that
/// opponent.) A ping that may hit anything then hits its controller, which draws nothing.
pub fn ping_runs_out(g: &Game, p: PlayerId, lethal: bool) -> bool {
    let left = g.player(p).library.len();
    left <= LOOP_RESERVE
        && (draws_from_damage(g, p) || g.active == Some(p) && crate::impls::kefka::flipped(g, p))
        && !(lethal && left > 0)
        && !loop_wins(g, p)
}

/// the AI's attackers without those whose combat damage would draw it out: a paired Lookout draws a card for each
/// hit (up to four with both striking twice), and a paired pinger starts the loop
pub fn keep_in_library(g: &Game, p: PlayerId, atk: &mut Vec<PermId>) {
    if is_human(g, p) || !draws_from_damage(g, p) {
        return;
    }
    let short = g.player(p).library.len() < 4;
    atk.retain(|&m| {
        !crate::impls::vivi_cards::lookout_paired(g, p, m) || !(short || pings_on_draw(g, m) && !loop_wins(g, p))
    });
}
