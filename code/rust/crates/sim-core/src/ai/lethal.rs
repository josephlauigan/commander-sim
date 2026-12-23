//! "Does this finish that player?": one answer for every AI choice that bets on a kill (the combat tricks, Wild Ride,
//! Cave-In, Warrior's Oath). It reads the damage, its kind (combat or not, infect, toxic, a commander's) and the
//! player: life, poison to 10, commander damage to 21, a life total that can't change, a player who can't lose,
//! prevented and redirected damage, double strike. It errs towards "no".

use crate::engine::combat::{can_block, double_strike, has_haste, kw};
use crate::engine::values::{cmd_dmg_by, epow};
use crate::ids::{PermId, PlayerId};
use crate::state::{Game, Step};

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
        if b.n <= 0 || cannot_be_finished(g, self.q) || crate::engine::life::prevents_damage(g, self.q, Some(b.actor)) {
            return;
        }
        let q = self.q;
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

/// the blows attacker m lands unblocked, with `boost` more power: two with double strike
fn strikes(g: &Game, p: PlayerId, m: PermId, boost: i32) -> impl Iterator<Item = Blow> {
    let blow = Blow { actor: p, source: Some(m), n: (epow(g, m) + boost).max(0), combat: true };
    std::iter::repeat_n(blow, if double_strike(g, m) { 2 } else { 1 })
}

/// the blows p's `attackers`, all sent at q, land; `boost` names one of them and the power it gains. With `blocks`,
/// each untapped creature of q's blocks one attacker it can, the hardest hitting first (trample is not counted).
pub fn landed(
    g: &Game,
    p: PlayerId,
    q: PlayerId,
    attackers: &[PermId],
    boost: Option<(PermId, i32)>,
    blocks: bool,
) -> Vec<Blow> {
    let extra = |m: PermId| boost.filter(|b| b.0 == m).map_or(0, |b| b.1);
    let weight = |m: PermId| (epow(g, m) + extra(m)).max(0) * if double_strike(g, m) { 2 } else { 1 };
    let mut order = attackers.to_vec();
    order.sort_by_key(|&m| std::cmp::Reverse(weight(m)));
    let mut free: Vec<PermId> = if blocks {
        let ready = |&b: &PermId| g.is_creature(b) && !g.perm(b).tapped && !g.perm(b).phased;
        g.player(q).perms.iter().copied().filter(ready).collect()
    } else {
        vec![]
    };
    let mut out = vec![];
    for m in order {
        match free.iter().position(|&b| can_block(g, b, m)) {
            Some(k) => {
                free.remove(k);
            }
            None => out.extend(strikes(g, p, m, extra(m))),
        }
    }
    out
}

/// the least power one of the unblocked `open` attackers must gain for their damage to finish d, for each that could
/// (empty when the attack finishes d as it stands, or nothing would)
pub fn boost_needed(g: &Game, p: PlayerId, d: PlayerId, open: &[PermId]) -> Vec<(PermId, i32)> {
    if finishes(g, d, &landed(g, p, d, open, None, false)) {
        return vec![];
    }
    // 40: no X this cast ever pays is larger
    let need = |m: PermId| (1..=40).find(|&x| finishes(g, d, &landed(g, p, d, open, Some((m, x)), false)));
    open.iter().filter_map(|&m| need(m).map(|x| (m, x))).collect()
}

/// p's creatures that may attack on a turn of p's: all of them, or those able to this turn
fn attackers(g: &Game, p: PlayerId, now: bool) -> Vec<PermId> {
    g.player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            g.is_creature(m) && !x.noatk && !x.phased && (!now || (!x.tapped && (!x.sick || has_haste(g, m))))
        })
        .collect()
}

/// does an extra turn finish every opponent? This turn's attack (before combat) and the extra turn's, each attacker
/// sent at one player in each, every creature of a defender blocking one attacker.
pub fn extra_turn_wins(g: &Game, p: PlayerId) -> bool {
    if g.player(p).library.is_empty() {
        return false; // the extra turn's draw comes first
    }
    let taxed = |q: PlayerId| {
        let (tax, cap) = crate::engine::combat::attack_restrictions(g, p, q);
        tax > 0 || cap.is_some()
    };
    if g.opps(p).any(taxed) {
        return false;
    }
    let mut tolls: Vec<Toll> = g.opps(p).map(|q| Toll::new(g, q)).collect();
    tolls.sort_by_key(|t| t.life);
    let this_turn = g.active == Some(p) && g.step == Step::Main1;
    for now in [true, false] {
        if now && !this_turn {
            continue;
        }
        let mut free = attackers(g, p, now);
        free.sort_by_key(|&m| std::cmp::Reverse(epow(g, m).max(0) * if double_strike(g, m) { 2 } else { 1 }));
        for t in tolls.iter_mut() {
            if t.finished(g) {
                continue;
            }
            let mut sent = vec![];
            let mut after = t.clone();
            while !after.finished(g) && !free.is_empty() {
                sent.push(free.remove(0));
                after = t.clone();
                for b in landed(g, p, t.q, &sent, None, true) {
                    after.hit(g, b);
                }
            }
            *t = after;
        }
    }
    !tolls.is_empty() && tolls.iter().all(|t| t.finished(g))
}
