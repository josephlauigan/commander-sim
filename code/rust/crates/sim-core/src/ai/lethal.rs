//! "Does this finish that player?": one answer for every AI choice that bets on a kill (the combat tricks, Wild Ride,
//! Cave-In). It reads the damage, its kind (combat or not, infect, toxic, a commander's) and the
//! player: life, poison to 10, commander damage to 21, a life total that can't change, a player who can't lose,
//! prevented and redirected damage, double strike. It errs towards "no".

use crate::engine::combat::{can_block, damage_lands, double_strike, first_strike, kw, tramples};
use crate::engine::values::{cmd_dmg_by, epow, etgh};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::Game;

/// one instance of damage to a player: who controls its source, the permanent that is the source (None: a spell), and
/// whether it is combat damage
#[derive(Debug, Clone, Copy)]
pub struct Blow {
    pub actor: PlayerId,
    pub source: Option<PermId>,
    pub n: i32,
    pub combat: bool,
}

impl Blow {
    /// a spell's damage
    pub fn spell(actor: PlayerId, n: i32) -> Blow {
        Blow { actor, source: None, n, combat: false }
    }
}

/// whose death gives its controller's permanent life: its own creatures' (itself included), the other side's, any
/// creature's, or only its own death (the life: a number, its power, or for `OwnTough` the dying creature's toughness)
#[derive(Debug, Clone, Copy)]
pub enum Dies {
    Own(i32),
    Theirs(i32),
    Any(i32),
    Itself(i32),
    ItsPower,
    OwnTough,
}

/// the permanents that give their controller life when a creature dies (`tests/fix_vivi4.rs` reads the pool for more)
pub const DEATH_GAINS: &[(&str, Dies)] = &[
    ("Al Bhed Salvagers", Dies::Own(1)),
    ("Apex Witchstalker", Dies::Itself(2)),
    ("Bastion of Remembrance", Dies::Own(1)),
    ("Blood Artist", Dies::Any(1)),
    ("Cauldron of Essence", Dies::Own(1)),
    ("Conclave Mentor", Dies::ItsPower),
    ("Cruel Celebrant", Dies::Own(1)),
    ("Daxos, Blessed by the Sun", Dies::Own(1)),
    ("Deathgreeter", Dies::Any(1)),
    ("Elderfang Venom", Dies::Own(1)),
    ("Falkenrath Noble", Dies::Any(1)),
    ("Haywire Mite", Dies::Itself(2)),
    ("Moldervine Reclamation", Dies::Own(1)),
    ("Sangromancer", Dies::Theirs(3)),
    ("Sephiroth, Fabled SOLDIER // Sephiroth, One-Winged Angel", Dies::Any(1)),
    ("South Wind Avatar", Dies::OwnTough),
    ("Susurian Voidborn", Dies::Own(1)),
    ("Syr Vondam, Sunstar Exemplar", Dies::Own(1)),
    ("The Meathook Massacre", Dies::Theirs(1)),
    ("Vengeful Bloodwitch", Dies::Own(1)),
    ("Vindictive Vampire", Dies::Own(1)),
    ("Zulaport Cutthroat", Dies::Own(1)),
];

/// the permanents that give their controller life when a spell is cast: whose spell, which, and the life
pub const CAST_GAINS: &[(&str, Casts, i32)] = &[
    ("Kambal, Consul of Allocation", Casts::OppNoncreature, 2),
    ("Kor Firewalker", Casts::Colour('R'), 1),
    ("Sol'kanar the Swamp King", Casts::Colour('B'), 1),
    ("Sunscorch Regent", Casts::Opp, 1),
];

#[derive(Debug, Clone, Copy)]
pub enum Casts {
    Opp,
    OppNoncreature,
    Colour(char),
}

/// q's permanents, by name
fn named<'a, T: Copy + 'a>(
    g: &'a Game,
    q: PlayerId,
    table: &'a [(&'a str, T)],
) -> impl Iterator<Item = (PermId, T)> + 'a {
    let on = g.player(q).perms.iter().copied().filter(|&m| !g.perm(m).phased && !g.perm(m).neutered);
    on.filter_map(move |m| {
        let name = &g.db.get(g.perm(m).cd?).name;
        table.iter().find(|(n, _)| *n == &**name).map(|&(_, t)| (m, t))
    })
}

/// the life q really gains from one gain of n (Rhox Faithmender's double, Angel of Vitality's one more; 0 when q can't)
fn gained(g: &Game, q: PlayerId, n: i32) -> i32 {
    if n <= 0 {
        return 0;
    }
    crate::engine::repl::life_gain(g, q, n).unwrap_or(0).max(0)
}

/// the life q gains as caster casts spell c, before it resolves (Kambal's 2 as a burn spell is cast)
pub fn cast_gain(g: &Game, q: PlayerId, caster: PlayerId, c: CardId) -> i32 {
    if g.player(q).life_locked {
        return 0;
    }
    let d = g.db.get(c);
    let cards = CAST_GAINS.iter().map(|&(n, w, k)| (n, (w, k))).collect::<Vec<_>>();
    named(g, q, &cards)
        .filter(|&(_, (w, _))| match w {
            Casts::Opp => caster != q,
            Casts::OppNoncreature => caster != q && !d.creature,
            Casts::Colour(x) => d.colors.has(x),
        })
        .map(|(_, (_, k))| gained(g, q, k))
        .fold(0, i32::saturating_add)
}

/// the most life q could gain from the creatures that die in a combat in which `attackers` attack q and `blockers` can
/// block (every creature that can die there is taken to)
fn death_gain(g: &Game, q: PlayerId, attackers: &[PermId], blockers: &[PermId]) -> i32 {
    if g.player(q).life_locked {
        return 0;
    }
    let theirs = attackers.len().min(blockers.len()) as i32;
    let own = blockers.len() as i32;
    named(g, q, DEATH_GAINS)
        // (each death is a gain of its own, and what scales a gain scales each)
        .map(|(m, d)| match d {
            Dies::Own(k) => gained(g, q, k).saturating_mul(own),
            Dies::Theirs(k) => gained(g, q, k).saturating_mul(theirs),
            Dies::Any(k) => gained(g, q, k).saturating_mul(own + theirs),
            Dies::Itself(k) => gained(g, q, k) * i32::from(blockers.contains(&m)),
            Dies::ItsPower => gained(g, q, epow(g, m)) * i32::from(blockers.contains(&m)),
            Dies::OwnTough => blockers.iter().map(|&b| gained(g, q, etgh(g, b))).fold(0, i32::saturating_add),
        })
        .fold(0, i32::saturating_add)
}

/// what player q has left, as damage is counted against them
#[derive(Debug, Clone)]
pub struct Toll {
    q: PlayerId,
    life: i32,
    poison: i32,
    /// combat damage added by each commander
    cmd: Vec<(PermId, i32)>,
    cmd_out: bool,
}

impl Toll {
    pub fn new(g: &Game, q: PlayerId) -> Toll {
        let pl = g.player(q);
        Toll { q, life: pl.life, poison: pl.poison as i32, cmd: vec![], cmd_out: false }
    }

    pub fn hit(&mut self, g: &Game, b: Blow) {
        if b.n <= 0
            || (b.combat && g.fog == Some(g.turn_stamp()) && !g.unpreventable())
            || cannot_be_finished(g, self.q)
            || crate::engine::life::prevents_damage(g, self.q, Some(b.actor))
        {
            return;
        }
        let q = self.q;
        // a Gisela of q's halves what reaches it (a doubler is not counted: the kill must not depend on one)
        let b = Blow { n: b.n.min(crate::impls::t3_aurelia::gisela_scale(g, q, b.n)), ..b };
        let creature = b.source.filter(|&m| g.perm(m).on_bf);
        let infect = creature.is_some_and(|m| kw(g, m, "infect"));
        let poisons = crate::engine::repl::poison_ok(g, q);
        let unlife = crate::impls::tymna_cards::unlife(g, q);
        if infect || (unlife && self.life <= 0) {
            self.poison = self.poison.saturating_add(if poisons { b.n } else { 0 });
        } else if !g.player(q).life_locked {
            let floor = g.player(q).emblems.contains(&"serra") && self.life >= 1 && b.n >= self.life;
            self.life = if floor { 1 } else { self.life.saturating_sub(b.n) };
        }
        let Some(m) = creature.filter(|_| b.combat) else { return };
        if poisons {
            self.poison = self.poison.saturating_add(crate::impls::tymna_cards::toxic_of(g, m));
        }
        if g.perm(m).is_cmd {
            let k = match self.cmd.iter().position(|c| c.0 == m) {
                Some(k) => k,
                None => {
                    self.cmd.push((m, 0));
                    self.cmd.len() - 1
                }
            };
            self.cmd[k].1 = self.cmd[k].1.saturating_add(b.n);
            self.cmd_out |= cmd_dmg_by(g, q, b.actor, m).saturating_add(self.cmd[k].1) >= 21;
        }
    }

    /// would the player be out by now?
    pub fn finished(&self, g: &Game) -> bool {
        !cannot_be_finished(g, self.q)
            && ((self.life <= 0 && !crate::impls::tymna_cards::unlife(g, self.q)) || self.poison >= 10 || self.cmd_out)
    }
}

/// q can't lose now, or q's damage goes to a creature instead
fn cannot_be_finished(g: &Game, q: PlayerId) -> bool {
    crate::impls::t0_giada::cant_lose(g, q)
        || crate::impls::t6_stax::grace_active(g, q)
        || crate::impls::t12_lightpaws::pariah_of(g, q).is_some()
}

/// do these blows finish q?
pub fn finishes(g: &Game, q: PlayerId, blows: &[Blow]) -> bool {
    let mut t = Toll::new(g, q);
    for &b in blows {
        t.hit(g, b);
    }
    t.finished(g)
}

/// the damage steps m deals damage in: the first-strike step, the regular one
fn steps(g: &Game, m: PermId) -> [bool; 2] {
    [first_strike(g, m), !first_strike(g, m) || double_strike(g, m)]
}

/// the blow attacker m lands unblocked in each damage step, with `boost` more power
fn strikes(g: &Game, p: PlayerId, m: PermId, boost: i32) -> [Option<Blow>; 2] {
    let blow = Blow { actor: p, source: Some(m), n: (epow(g, m) + boost).max(0), combat: true };
    // (damage a lock or a replacement stops at the source lands nothing)
    let stopped = crate::engine::repl::source_prevented(g, m) || crate::engine::repl::dovin(g, m);
    steps(g, m).map(|hits| (hits && !stopped).then_some(blow))
}

/// the blows of all the attackers in the order the combat deals them: the first-strike step, then the regular one
fn in_order(blows: &[[Option<Blow>; 2]]) -> impl Iterator<Item = Blow> + '_ {
    (0..2).flat_map(|step| blows.iter().filter_map(move |b| b[step]))
}

/// the blows p's `attackers` land when nothing blocks them; `boost` names one of them and the power it gains
pub fn landed(g: &Game, p: PlayerId, attackers: &[PermId], boost: Option<(PermId, i32)>) -> Vec<Blow> {
    let extra = |m: PermId| boost.filter(|b| b.0 == m).map_or(0, |b| b.1);
    let blows: Vec<_> = attackers.iter().map(|&m| strikes(g, p, m, extra(m))).collect();
    in_order(&blows).collect()
}

/// one of the ways a player loses to damage
#[derive(Clone, Copy)]
enum Way {
    Life,
    Poison,
    /// this commander's combat damage
    Commander(PermId),
}

impl Way {
    /// how far the damage counted in `t` has gone this way (`start`: before it)
    fn gone(self, start: &Toll, t: &Toll) -> i32 {
        match self {
            Way::Life => start.life.saturating_sub(t.life),
            Way::Poison => t.poison.saturating_sub(start.poison),
            Way::Commander(m) => t.cmd.iter().find(|c| c.0 == m).map_or(0, |c| c.1),
        }
    }

    fn met(self, g: &Game, p: PlayerId, t: &Toll) -> bool {
        let dead = match self {
            Way::Life => t.life <= 0 && !crate::impls::tymna_cards::unlife(g, t.q),
            Way::Poison => t.poison >= 10,
            Way::Commander(m) => cmd_dmg_by(g, t.q, p, m).saturating_add(self.gone(t, t)) >= 21,
        };
        dead && !cannot_be_finished(g, t.q)
    }
}

/// do p's `attackers`, all sent at q, finish q however q blocks? (`boost` as in `landed`.) Each untapped creature of q's
/// blocks one attacker it can, and a blocked attacker deals q nothing, but for a trampler's excess over its blocker's
/// toughness (one the blocker kills in the first-strike step deals nothing in the regular one; one blocker is taken to
/// stop a menace creature). One way
/// of losing has to hold after the blocks that take the most off that way, with the life q's lifelink blockers and death
/// triggers could gain back
pub fn finishes_through(
    g: &Game,
    p: PlayerId,
    q: PlayerId,
    attackers: &[PermId],
    boost: Option<(PermId, i32)>,
) -> bool {
    finishes_through_after(g, p, q, attackers, boost, 0)
}

/// `finishes_through` after a cast for the attack that gives q `gain` life (`cast_gain`)
pub fn finishes_through_after(
    g: &Game,
    p: PlayerId,
    q: PlayerId,
    attackers: &[PermId],
    boost: Option<(PermId, i32)>,
    gain: i32,
) -> bool {
    let extra = |m: PermId| boost.filter(|b| b.0 == m).map_or(0, |b| b.1);
    let ready = |&b: &PermId| g.is_creature(b) && !g.perm(b).tapped && !g.perm(b).phased;
    let blockers: Vec<PermId> = g.player(q).perms.iter().copied().filter(ready).collect();
    let linked =
        |&&b: &&PermId| (g.perm(b).lifelink || kw(g, b, "lifelink")) && attackers.iter().any(|&a| can_block(g, b, a));
    // (two damage steps at most, a gain in each, of the damage as the combat scales it)
    let back: i32 = blockers
        .iter()
        .filter(linked)
        .map(|&b| gained(g, q, dealt_back(g, p, q, b)).saturating_mul(2))
        .fold(0, i32::saturating_add);
    let can: Vec<Vec<usize>> =
        attackers.iter().map(|&a| (0..blockers.len()).filter(|&k| can_block(g, blockers[k], a)).collect()).collect();
    let mut start = Toll::new(g, q);
    if !g.player(q).life_locked {
        start.life = start.life.saturating_add(back);
    }
    start.life = start.life.saturating_add(death_gain(g, q, attackers, &blockers)).saturating_add(gain);
    // Phyrexian Unlife turns the damage past q's last life into poison, so what a blocker stops depends on what got
    // through before it: with a blocker about, only the poison of infect is claimed
    let unsure = crate::impls::tymna_cards::unlife(g, q) && can.iter().any(|c| !c.is_empty());
    let commanders = attackers.iter().copied().filter(|&m| g.perm(m).is_cmd).map(Way::Commander);
    [Way::Life, Way::Poison].into_iter().chain(commanders).any(|way| {
        let mut start = start.clone();
        if unsure && matches!(way, Way::Poison) {
            start.life = i32::MAX; // no damage turns into poison
        }
        // what gets through attacker a when blocker k blocks it: nothing, or a trampler's excess in each of its damage
        // steps
        let through = |a: usize, k: usize| -> [Option<Blow>; 2] {
            let (m, x) = (attackers[a], blockers[k]);
            let mut open = strikes(g, p, m, extra(m));
            if crate::impls::t45_krenko::sting_first_strike(g, m, x) && open[0].is_none() {
                open.swap(0, 1); // Sting: it strikes first against this blocker
            }
            if !tramples(g, p, m) {
                return [None; 2];
            }
            let deadly = crate::engine::life::has_deathtouch(g, m);
            let lands = damage_lands(g, m, x);
            let mut left = etgh(g, x).max(0); // what is lethal to the blocker still
            let mut past = [None; 2];
            for (step, blow) in open.into_iter().enumerate() {
                if step == 1 && strikes_down(g, p, q, x, m) {
                    break; // dead before the regular step
                }
                let Some(mut blow) = blow else { continue };
                if step == 1 && hits_first(g, x, m) && (kw(g, x, "wither") || kw(g, x, "infect")) {
                    blow.n = blow.n.saturating_sub(dealt_back(g, p, q, x)).max(0); // -1/-1 counters since the first step
                }
                let to_it = blow.n.min(if deadly { left.min(1) } else { left });
                past[step] = (blow.n > to_it).then_some(Blow { n: blow.n - to_it, ..blow });
                if lands && to_it > 0 {
                    let gone = deadly && !crate::engine::values::indestructible(g, x);
                    // (what q's Gisela leaves of it is marked; a doubler is not counted, as in `Toll::hit`)
                    let marked = to_it.min(crate::impls::t3_aurelia::gisela_scale(g, q, to_it));
                    left = if gone && marked > 0 { 0 } else { left - marked };
                }
            }
            past
        };
        // what a block takes off this way of losing
        let stops: Vec<Vec<(usize, i64)>> = attackers
            .iter()
            .enumerate()
            .map(|(a, &m)| {
                let gone = |blows: [Option<Blow>; 2]| {
                    let mut t = start.clone();
                    blows.into_iter().flatten().for_each(|b| t.hit(g, b));
                    i64::from(way.gone(&start, &t))
                };
                let whole = gone(strikes(g, p, m, extra(m)));
                can[a].iter().map(|&k| (k, (whole - gone(through(a, k))).max(0))).collect()
            })
            .collect();
        // q blocks to take the most off
        let blocking = best_blocks(&stops, blockers.len());
        let mut t = start.clone();
        let blows: Vec<_> = attackers
            .iter()
            .enumerate()
            .map(|(a, &m)| match blocking.iter().position(|&x| x == Some(a)) {
                Some(k) => through(a, k),
                None => strikes(g, p, m, extra(m)),
            })
            .collect();
        in_order(&blows).for_each(|b| t.hit(g, b));
        way.met(g, p, &t)
    })
}

/// the damage one strike of q's blocker b deals to an attacker of p's, as the combat scales it
fn dealt_back(g: &Game, p: PlayerId, q: PlayerId, b: PermId) -> i32 {
    use crate::engine::{combat::fiery, life::stagger_mult};
    let back = epow(g, b)
        .max(0)
        .saturating_mul(crate::impls::kuja::flare_star(g, Some(b)))
        .saturating_mul(fiery(g, q).saturating_mul(stagger_mult(g, p)));
    crate::impls::t3_aurelia::gisela_scale(g, p, back)
}

/// does m deal its damage to `other` in the first-strike step?
fn hits_first(g: &Game, m: PermId, other: PermId) -> bool {
    first_strike(g, m) || crate::impls::t45_krenko::sting_first_strike(g, m, other)
}

/// does q's blocker b kill p's attacker a in the first-strike step, so that a deals nothing in the regular one? (In one
/// step both deal their damage: a dying trampler's excess still gets through.)
fn strikes_down(g: &Game, p: PlayerId, q: PlayerId, b: PermId, a: PermId) -> bool {
    if !hits_first(g, b, a) {
        return false;
    }
    let dealt = dealt_back(g, p, q, b);
    dealt > 0 && (dealt >= etgh(g, a) || crate::engine::life::has_deathtouch(g, b))
}

/// the blocks that take the most off: attacker `a` blocked by blocker k takes `stops[a]`'s weight for k off, each blocker
/// blocks one attacker and each attacker is blocked once. The blocker-to-attacker assignment (a heaviest matching, grown
/// along the augmenting path that gains most until none gains)
fn best_blocks(stops: &[Vec<(usize, i64)>], blockers: usize) -> Vec<Option<usize>> {
    let weight = |a: usize, k: usize| stops[a].iter().find(|x| x.0 == k).map_or(0, |x| x.1);
    let mut blocking: Vec<Option<usize>> = vec![None; blockers];
    loop {
        // the most an alternating path gains by ending with attacker a freed of a blocker (Bellman-Ford; a free attacker
        // starts at 0), and the blocker it came through
        let mut gain: Vec<i64> =
            (0..stops.len()).map(|a| if blocking.contains(&Some(a)) { i64::MIN } else { 0 }).collect();
        let mut via: Vec<Option<(usize, usize)>> = vec![None; stops.len()];
        let mut best: Option<(i64, usize, usize)> = None;
        for _ in 0..=stops.len() {
            let mut changed = false;
            for a in 0..stops.len() {
                if gain[a] == i64::MIN {
                    continue;
                }
                for &(k, w) in &stops[a] {
                    match blocking[k] {
                        None => {
                            if best.is_none_or(|b| gain[a] + w > b.0) {
                                best = Some((gain[a] + w, a, k));
                            }
                        }
                        Some(other) if other != a => {
                            let next = gain[a] + w - weight(other, k);
                            if next > gain[other] {
                                (gain[other], via[other], changed) = (next, Some((a, k)), true);
                            }
                        }
                        Some(_) => {}
                    }
                }
            }
            if !changed {
                break;
            }
        }
        let Some((total, mut a, mut k)) = best.filter(|b| b.0 > 0) else { return blocking };
        debug_assert!(total > 0);
        // walk the path back, each attacker taking the blocker after it
        for _ in 0..=stops.len() {
            blocking[k] = Some(a);
            let Some((before, freed)) = via[a] else { break };
            (a, k) = (before, freed);
        }
    }
}

/// the least power one of the unblocked `open` attackers must gain for their damage to finish d, for each that could
/// (empty when the attack finishes d as it stands, or nothing would). `gain`: the life d has from the cast that pumps
/// (`cast_gain`)
pub fn boost_needed(g: &Game, p: PlayerId, d: PlayerId, open: &[PermId], gain: i32) -> Vec<(PermId, i32)> {
    if finishes(g, d, &landed(g, p, open, None)) {
        return vec![];
    }
    let mut start = Toll::new(g, d);
    start.life = start.life.saturating_add(gain);
    let boosted = |m: PermId, x: i32| {
        let mut t = start.clone();
        landed(g, p, open, Some((m, x))).into_iter().for_each(|b| t.hit(g, b));
        t.finished(g)
    };
    // 40: no X this cast ever pays is larger
    let need = |m: PermId| (1..=40).find(|&x| boosted(m, x));
    open.iter().filter_map(|&m| need(m).map(|x| (m, x))).collect()
}
