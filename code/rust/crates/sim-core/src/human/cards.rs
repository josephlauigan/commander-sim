//! Python's play/cards.py. Ported by the practice-cards task.
//! The per-card choices of the people's decks (targets, modes, tutors, pay-or-not, ordering), and the helpers the
//! person's branches in `impls/*` share.

use super::abilities::{LandAbility, PermAbility, Why, ability};
use super::{Target, choices, legal};
use crate::engine::repl;
use crate::flow::Res;
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::AimRule;
use crate::state::Ctx;
use crate::state::Game;
use crate::state::{StackItem, StackKind};

/// `hc.choose(g, p, kind, prompt, [legal.describe_target(g, p, m) for m in cands], cancel=...)`: the permanent the
/// person picks from `cands`, None if they cancel (`cancel: None` is a forced choice: the first when no answer fits).
pub fn pick_perm(
    g: &Game,
    p: PlayerId,
    kind: &str,
    prompt: &str,
    cands: &[PermId],
    cancel: Option<&str>,
) -> Res<Option<PermId>> {
    if cands.is_empty() {
        return Ok(None); // nothing to pick from: never ask (the card code should not offer the choice at all)
    }
    let labels: Vec<String> = cands.iter().map(|&m| legal::describe_target(g, p, Target::Perm(m))).collect();
    Ok(choices::choose(g, p, kind, prompt, &labels, cancel, None)?.map(|k| cands[k]))
}

/// every permanent or land that a spell or ability of p's with these colours may target and `ok` takes (the whole
/// table, for a person's "target permanent")
pub(crate) fn any_target(
    g: &Game,
    p: PlayerId,
    cols: crate::cards::Colors,
    ok: &dyn Fn(PermId) -> bool,
) -> Vec<PermId> {
    g.players
        .iter()
        .filter(|q| q.alive)
        .flat_map(|q| q.perms.iter().chain(q.lands.iter().filter(|l| !q.perms.contains(l))).copied())
        .filter(|&m| g.perm(m).on_bf && !g.perm(m).phased && ok(m) && crate::engine::values::may_target(g, p, cols, m))
        .collect()
}

/// The person picks `n` of the permanents `cands` (fewer if there are fewer), one at a time, no cancelling: "chooses two
/// creatures they control". The prompt says "(1 of 2)" when n is more than one.
pub fn pick_perms(g: &Game, p: PlayerId, kind: &str, prompt: &str, cands: &[PermId], n: usize) -> Res<Vec<PermId>> {
    let mut left: Vec<PermId> = cands.to_vec();
    let mut picked = vec![];
    let total = n.min(cands.len());
    for i in 0..total {
        let pr = if total > 1 { format!("{prompt} ({} of {total})", i + 1) } else { prompt.to_string() };
        let m = pick_perm(g, p, kind, &pr, &left, None)?.unwrap_or(left[0]);
        left.retain(|&x| x != m);
        picked.push(m);
    }
    Ok(picked)
}

/// `hc.choose(g, p, kind, prompt, [NAME(q) for q in opps], cancel=None)`: the opponent the person picks.
pub fn pick_player(g: &Game, p: PlayerId, kind: &str, prompt: &str, opps: &[PlayerId]) -> Res<PlayerId> {
    let labels: Vec<String> = opps.iter().map(|&q| g.player(q).name.to_string()).collect();
    Ok(opps[choices::choose_one(g, p, kind, prompt, &labels)?])
}

/// cards._creatures: creatures p's spell or ability can target (opponents' hexproof and shroud respected)
pub fn creatures(g: &Game, p: PlayerId, opp_only: bool) -> Vec<PermId> {
    let mut out = vec![];
    for q in g.players.iter().filter(|q| q.alive && !(opp_only && q.id == p)) {
        for &m in &q.perms {
            if g.is_creature(m)
                && !g.perm(m).phased
                && !(g.perm(m).owner != p && crate::engine::values::untargetable(g, m))
            {
                out.push(m);
            }
        }
    }
    out
}

/// cards.pick_creature: the creature the person picks (None: no target, or they decline an `optional` one)
pub fn pick_creature(
    g: &Game,
    p: PlayerId,
    prompt: &str,
    opp_only: bool,
    optional: bool,
    keep: Option<&dyn Fn(&Game, PlayerId, PermId) -> bool>,
) -> Res<Option<PermId>> {
    let tg: Vec<PermId> = creatures(g, p, opp_only).into_iter().filter(|&m| keep.is_none_or(|f| f(g, p, m))).collect();
    if tg.is_empty() {
        return Ok(None);
    }
    pick_perm(g, p, "target", prompt, &tg, if optional { Some("no target") } else { None })
}

/// cards._blink: a token is exiled for good; else t2.blink
pub fn blink(g: &mut Game, p: PlayerId, m: PermId) -> Res {
    blink_to(g, p, m, false)
}

/// `blink`, under p's own control when the card says so (`t2::blink_to`)
pub fn blink_to(g: &mut Game, p: PlayerId, m: PermId, yours: bool) -> Res {
    if g.perm(m).token {
        crate::engine::zones::leave(g, m)?;
        crate::glog!(g, "    {} (a token) is exiled for good", g.perm(m).name);
        return crate::engine::zones::exiled_from_bf(g, m, None);
    }
    crate::impls::t2::blink_to(g, p, m, yours)?;
    Ok(())
}

/// cards.ephemerate_rebound: your upkeep: cast Ephemerate from exile for free, on a creature you choose; not cast, it
/// stays in exile
pub fn ephemerate_rebound(g: &mut Game, p: PlayerId, c: CardId) -> Res {
    let cols = g.db.get(c).colors; // white: protection from white stops the target
    let cre: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| g.is_creature(m) && !g.perm(m).phased && !crate::engine::values::protected_from(g, m, cols))
        .collect();
    if cre.is_empty() || !crate::engine::cast::castable(g, p, c, "exile") {
        return Ok(());
    }
    let Some(m) = pick_perm(
        g,
        p,
        "target",
        "Rebound: cast Ephemerate again? Exile and return which creature",
        &cre,
        Some("don't cast it"),
    )?
    else {
        return Ok(());
    };
    if !crate::engine::cast::pay_free_resolving(g, p, c, "exile")?.ok() {
        return Ok(()); // the cost increase is declined or can't be paid: it stays in exile
    }
    let pl = g.player_mut(p);
    if let Some(i) = pl.exile.iter().position(|&x| x == c) {
        pl.exile.remove(i);
    }
    pl.spells_this_turn += 1;
    pl.stat("spells_cast", 1);
    pl.cast_names.insert(c);
    crate::glog!(g, "  {} casts Ephemerate from exile (rebound) on {}", g.player(p).name, g.perm(m).name);
    let aimed = Ctx { target: Some(m), ..Ctx::default() };
    if let Some((who, now)) = crate::engine::stack::cast_window(g, p, c, "ex", aimed, 3.0, vec![])? {
        g.player_mut(p).gy.push(c);
        if let Some(t) = crate::engine::stack::still_aimed(g, who, p, c, &now) {
            blink(g, who, t)?;
        }
    }
    Ok(())
}

/// cards.pick_exile: 'you may exile n cards from your graveyard': no, the suggested n, or n picked one at a time. The
/// cards, or []
pub fn pick_exile(
    g: &Game,
    p: PlayerId,
    pool: &[CardId],
    n: usize,
    prompt: &str,
    default: &[CardId],
) -> Res<Vec<CardId>> {
    let names: Vec<&str> = default.iter().map(|&c| &*g.db.get(c).name).collect();
    let labels = vec![format!("yes: {}", names.join(", ")), "yes, and I pick the cards".to_string()];
    let Some(k) = choices::choose(g, p, "choose", prompt, &labels, Some("no"), None)? else { return Ok(vec![]) };
    if k == 0 {
        return Ok(default.to_vec());
    }
    let mut picked: Vec<CardId> = vec![];
    while picked.len() < n {
        let left: Vec<CardId> = pool.iter().copied().filter(|c| !picked.contains(c)).collect();
        let labels: Vec<String> = left.iter().map(|&c| g.db.get(c).name.to_string()).collect();
        let prompt = format!("Exile which card? ({} of {n})", picked.len() + 1);
        let j = choices::choose_one(g, p, "choose", &prompt, &labels)?;
        picked.push(left[j]);
    }
    Ok(picked)
}

/// cards.pick_blue: an alternative cost that exiles a blue card from your hand (Force of Will, Force of Negation):
/// which one
pub fn pick_blue(g: &Game, p: PlayerId, blues: &[CardId], what: &str) -> Res<CardId> {
    if blues.len() == 1 {
        return Ok(blues[0]);
    }
    let labels: Vec<String> = blues.iter().map(|&c| g.db.get(c).name.to_string()).collect();
    let k = choices::choose_one(g, p, "choose", &format!("{what}: exile which blue card from your hand?"), &labels)?;
    Ok(blues[k])
}

/// cards._look: the top n cards of the library, taken off it (the top first)
fn look(g: &mut Game, p: PlayerId, n: usize) -> Vec<CardId> {
    let k = n.min(g.player(p).library.len());
    (0..k).map(|_| g.player_mut(p).library.pop().unwrap()).collect()
}

/// cards._bottom: cards to the bottom of the library (index 0)
fn bottom(g: &mut Game, p: PlayerId, cards: Vec<CardId>) {
    g.player_mut(p).library.splice(0..0, cards);
}

/// cards.expressive_iteration: top three: one into your hand, one exiled (you may play it this turn), the last on the
/// bottom
pub fn expressive_iteration(g: &mut Game, p: PlayerId) -> Res {
    let mut top = look(g, p, 3);
    if top.is_empty() {
        return Ok(());
    }
    let keep = choices::pick_cards(g, p, &top, 1, "Expressive Iteration: put which card into your hand?", "choose")?[0];
    remove_one(&mut top, keep);
    g.player_mut(p).hand.push(keep);
    if !top.is_empty() {
        let prompt = "Expressive Iteration: exile which card (you may play it this turn)?";
        let ex = choices::pick_cards(g, p, &top, 1, prompt, "choose")?[0];
        remove_one(&mut top, ex);
        let pl = g.player_mut(p);
        pl.hand.push(ex);
        pl.impulse.push(ex);
    }
    let n = top.len();
    bottom(g, p, top);
    crate::glog!(g, "    {} keeps one card, exiles one to play this turn, puts {} on the bottom", g.player(p).name, n);
    Ok(())
}

/// cards.look_and_take: look at the top n, put k into your hand, the rest on the bottom (Flow State, Stock Up)
pub fn look_and_take(g: &mut Game, p: PlayerId, n: usize, k: usize, name: &str) -> Res {
    let mut top = look(g, p, n);
    let picked = choices::pick_cards(g, p, &top, k, &format!("{name}: put which card into your hand?"), "choose")?;
    for &x in &picked {
        remove_one(&mut top, x);
        g.player_mut(p).hand.push(x);
    }
    let left = top.len();
    bottom(g, p, top);
    crate::glog!(g, "    {} takes {}, puts {} on the bottom", g.player(p).name, picked.len(), left);
    Ok(())
}

/// Python's `list.remove`: the first element equal to x
fn remove_one(v: &mut Vec<CardId>, x: CardId) {
    if let Some(i) = v.iter().position(|&y| y == x) {
        v.remove(i);
    }
}

/// cards._damage: n damage from source to x, a player or permanent chosen already (the same rules as
/// choices.deal_damage)
pub fn damage(g: &mut Game, p: PlayerId, x: Target, n: i32, source: &str, kind: &str) -> Res {
    damage_by(g, p, x, n, source, kind, None).map(|_| ())
}

/// `damage` by a permanent: returns the damage dealt, and a source with lifelink (`by`) gains that much
pub fn damage_by(g: &mut Game, p: PlayerId, x: Target, n: i32, source: &str, kind: &str, by: choices::By) -> Res<i32> {
    if n <= 0 {
        return Ok(0); // 0 damage is no damage (CR 120.8)
    }
    use crate::engine::{life, zones};
    let src = by.map(|b| b.0);
    let m = match x {
        Target::Player(q) => {
            let mut dealt = 0;
            if g.player(q).alive {
                dealt = life::lose_life_dealt(g, q, n, Some(p), crate::sym::intern(kind), None)?;
            }
            if let Some((s, ll)) = by {
                life::lifelink(g, s, ll, dealt)?;
            }
            life::check_state(g)?;
            return Ok(dealt);
        }
        Target::Perm(m) => m,
    };
    if !g.perm(m).on_bf {
        return Ok(0);
    }
    let name = g.perm(m).name;
    let creature = g.is_creature(m);
    let mut dealt = 0;
    if creature {
        dealt = life::aimed_damage(g, p, src, m, n, None)?;
        if dealt > 0 && g.perm(m).on_bf {
            crate::glog!(g, "    {} deals {} damage to {} (it survives)", source, dealt, name);
        }
    }
    let x = g.perm(m);
    let pw = crate::engine::values::ptypes(g, m).has(crate::cards::Types::PLANESWALKER);
    if x.on_bf && pw && x.loyalty.is_some() {
        // a planeswalker that is a creature too loses that much loyalty as well
        let d = if creature { dealt } else { crate::engine::damage::planeswalker(g, p, src, m, n, None)? };
        if creature && d > 0 {
            crate::engine::damage::lose_loyalty(g, m, d);
            if g.perm(m).loyalty.is_some_and(|l| l <= 0) && g.perm(m).on_bf {
                zones::leave(g, m)?;
                zones::to_zone_card(g, m, zones::Zone::Gy);
            }
        }
        if d > 0 {
            let l = g.perm(m).loyalty.unwrap_or(0).max(0);
            crate::glog!(g, "    {} deals {} damage to {} (loyalty {})", source, d, name, l);
        }
        dealt = d;
    }
    if let Some((s, ll)) = by {
        life::lifelink(g, s, ll, dealt)?;
    }
    life::check_state(g)?;
    Ok(dealt)
}

// ================================================================== abilities by the rules (cards.py ABILITIES, LANDS)
/// a choice with the page's default 'cancel' (Python's `human.choose` default): the index, None if cancelled
pub(super) fn pick(g: &Game, p: PlayerId, kind: &str, prompt: &str, labels: &[String]) -> Res<Option<usize>> {
    choices::choose(g, p, kind, prompt, labels, Some("cancel"), None)
}

fn target_labels(g: &Game, p: PlayerId, tg: &[Target]) -> Vec<String> {
    tg.iter().map(|&x| legal::describe_target(g, p, x)).collect()
}

/// a copy of an ability that does damage to a target (Rings of Brighthearth, Peter Parker's Camera) chooses its target
/// anew from everything damage can hit; "keep the target" (or no other target) keeps `t`
pub(super) fn new_damage_target(g: &Game, p: PlayerId, prompt: &str, t: Target) -> Res<Target> {
    new_damage_target_from(g, p, prompt, t, Default::default())
}

/// `new_damage_target` for a coloured source: a creature with protection from that colour is not offered
pub(super) fn new_damage_target_from(
    g: &Game,
    p: PlayerId,
    prompt: &str,
    t: Target,
    colours: crate::cards::Colors,
) -> Res<Target> {
    let tg = choices::damage_targets(g, p, colours);
    if tg.is_empty() {
        return Ok(t);
    }
    let labels = target_labels(g, p, &tg);
    Ok(choices::choose(g, p, "target", prompt, &labels, Some("keep the target"), None)?.map_or(t, |k| tg[k]))
}

pub(super) fn pname(g: &Game, p: PlayerId) -> String {
    g.player(p).name.to_string()
}

fn cname(g: &Game, c: CardId) -> String {
    g.db.get(c).name.to_string()
}

pub(super) fn pm_name(g: &Game, m: PermId) -> String {
    match g.perm(m).cd {
        Some(c) => cname(g, c),
        None => g.perm(m).name.to_string(),
    }
}

/// cards._cost: why an ability costing gn + pips can't be activated now
fn cost(g: &Game, p: PlayerId, gn: u32, pips: &str, what: &str) -> Why {
    super::mana::ability_cost_problem(g, p, gn, pips).map(|why| format!("Can't activate {what}. {why}"))
}

/// cards._tapped
fn tapped(g: &Game, m: PermId, what: Option<&str>) -> Why {
    if g.perm(m).tapped {
        Some(format!("{} is tapped.", what.map_or_else(|| pm_name(g, m), str::to_string)))
    } else {
        None
    }
}

fn land_tapped(g: &Game, l: PermId, what: &str) -> Why {
    if g.perm(l).tapped { Some(format!("{what} is tapped.")) } else { None }
}

// ------------------------------------------------------------------ planeswalkers
/// cards._loyalty: why a loyalty ability of m costing `cost` can't be activated now (sorcery speed, once per turn,
/// enough loyalty)
pub(super) fn loyalty(g: &Game, p: PlayerId, m: PermId, cost: i32) -> Why {
    // The Wandering Emperor: "As long as she entered this turn, you may activate her loyalty abilities any time you
    // could cast an instant" (a blinked one is a new object, so it counts again)
    let any_time = &*g.perm(m).name == "The Wandering Emperor" && crate::impls::t6_thanos::entered_this_turn(g, m);
    if !any_time && let Some(why) = legal::sorcery_timing(g, p) {
        return Some(why.replace("do that", "activate a loyalty ability"));
    }
    if !crate::impls::mine::pw_once(g, m) {
        return Some(format!("{} has already used a loyalty ability this turn.", pm_name(g, m)));
    }
    let l = g.perm(m).loyalty.unwrap_or(0);
    if cost < 0 && l < -cost {
        return Some(format!("{} has only {} loyalty.", pm_name(g, m), l));
    }
    None
}

/// what a walker's effect says before the loyalty is paid (Python: a str, False, a callable, or None)
pub enum Ready {
    /// nothing more to do after paying
    Now,
    /// the reason it can't be done
    Why(String),
    /// the person cancelled a choice: costs nothing
    Cancel,
    /// carry this out after the loyalty is paid and the ability resolves
    Go(Box<dyn Fn(&mut Game) -> Res>),
    /// `Go` for an ability with targets: they are announced on it as it goes on the stack (CR 602.2b), and the effect
    /// runs with those it still has and may still target as it resolves (`stack::ability_run_at`)
    At(Vec<Target>, AimRule, Box<dyn Fn(&mut Game, &[Target]) -> Res>),
    /// an ability whose targets are cards in graveyards, each with its owner: announced on its item
    /// (`stack::ability_run_cards`), and the effect gets those still there
    Grave(Vec<(CardId, PlayerId)>, Box<GraveEffect>),
}

/// what an ability does with the graveyard cards still there
pub type GraveEffect = dyn Fn(&mut Game, &[(CardId, PlayerId)]) -> Res;

pub(super) fn go(f: impl Fn(&mut Game) -> Res + 'static) -> Res<Ready> {
    Ok(Ready::Go(Box::new(f)))
}

/// `Ready::At`. `players`: they are among the things it may target; `ok`: the permanents
pub(super) fn go_at(
    targets: Vec<Target>,
    players: bool,
    ok: impl Fn(&Game, PermId) -> bool + Send + Sync + 'static,
    f: impl Fn(&mut Game, &[Target]) -> Res + 'static,
) -> Res<Ready> {
    let rule =
        AimRule { ok: std::sync::Arc::new(ok), more: targets.len() > 1, each: true, any: players, numbered: None };
    Ok(Ready::At(targets, rule, Box::new(f)))
}

pub(super) type WalkEff = fn(&mut Game, PlayerId, PermId) -> Res<Ready>;

/// cards._walker: abilities: [(cost, text, effect)]: the effect runs after the loyalty is paid; one that needs a choice
/// asks before paying (a cancelled choice costs nothing) by returning a `Ready::Go`
pub(super) fn walker(list: &[(i32, &'static str, WalkEff)]) -> Vec<PermAbility> {
    list.iter()
        .map(|&(cost, text, eff)| {
            ability(format!("{cost:+}: {text}"), move |g: &mut Game, p: PlayerId, m: PermId| {
                walker_run(g, p, m, cost, text, &eff)
            })
        })
        .map(|mut a| {
            if a.label.starts_with("+0") || a.label.starts_with("-0") {
                a.label = a.label.replacen(&a.label[..2], "0", 1);
            }
            a
        })
        .collect()
}

/// one activation of a loyalty ability of m costing `cost` (the cost of a "-X" is known by now: the effect's own choice
/// was made before it): the timing and loyalty checks, the effect's question, the loyalty paid, the ability on the stack
pub(super) fn walker_run(
    g: &mut Game,
    p: PlayerId,
    m: PermId,
    cost: i32,
    text: &str,
    eff: &dyn Fn(&mut Game, PlayerId, PermId) -> Res<Ready>,
) -> Res<Why> {
    if let Some(why) = loyalty(g, p, m, cost) {
        return Ok(Some(why));
    }
    let ready = match eff(g, p, m)? {
        Ready::Why(why) => return Ok(Some(why)),
        Ready::Cancel => return Ok(None),
        r => r,
    };
    crate::glog!(g, "  {} activates {} {:+}: {}", pname(g, p), pm_name(g, m), cost, text);
    crate::impls::mine::pw_use(g, m, cost)?; // a walker at 0 loyalty is gone; the effect still happens
    let name = format!("{cost:+}");
    let on_table = g.player(p).perms.contains(&m);
    let (src, cd) = match (on_table, g.perm(m).cd) {
        (false, Some(cd)) => (None, Some(cd)),
        _ => (Some(m), None),
    };
    let ready = match ready {
        Ready::Grave(targets, f) => {
            crate::engine::stack::ability_run_cards(g, p, src, cd, &name, &targets, |g, now, is_copy| {
                // a copy chooses its targets anew; choosing none keeps the original's
                if is_copy
                    && let Ready::Grave(t, f2) = eff(g, p, m)?
                    && !t.is_empty()
                {
                    f2(g, &t)?;
                } else {
                    f(g, now)?;
                }
                crate::engine::life::check_state(g)
            })?;
            return Ok(None);
        }
        r => r,
    };
    let (targets, rule, go_fn): (Vec<Target>, Option<AimRule>, Option<AimedEff>) = match ready {
        Ready::At(t, rule, f) => (t, Some(rule), Some(f)),
        Ready::Go(f) => (vec![], None, Some(Box::new(move |g: &mut Game, _: &[Target]| f(g)))),
        _ => (vec![], None, None),
    };
    // a Rings of Brighthearth / Peter Parker's Camera copy: no loyalty is paid; it chooses its targets anew
    // (the effect's own question again; cancelling it keeps the original's targets)
    let aimed = !targets.is_empty();
    let colors = crate::engine::stack::aim_colors(g, src, cd);
    let run = |g: &mut Game, ts: &[Target], is_copy: bool| -> Res {
        let mut again: Option<AimedEff> = None;
        if is_copy {
            super::walkers::tell_info(
                g,
                p,
                &format!("The copy of {} {name}: choose new targets, or cancel to keep the original's.", pm_name(g, m)),
            );
            match eff(g, p, m)? {
                Ready::Go(f2) => again = Some(Box::new(move |g: &mut Game, _: &[Target]| f2(g))),
                // (a copy has as many targets as the original: choosing none keeps them)
                Ready::At(t, rule, f2) if !(t.is_empty() && aimed) => {
                    let legal = crate::engine::stack::still_aimable(g, p, colors, &rule, &t);
                    if legal.is_empty() && !t.is_empty() {
                        return Ok(());
                    }
                    again = Some(Box::new(move |g: &mut Game, _: &[Target]| f2(g, &legal)));
                }
                _ => {}
            }
        }
        // the original's targets, and none of them left: the copy does nothing (CR 608.2b)
        if again.is_none() && aimed && ts.is_empty() {
            return Ok(());
        }
        if let Some(f) = again.as_ref().or(go_fn.as_ref()) {
            f(g, ts)?;
        }
        crate::engine::life::check_state(g)
    };
    match rule {
        Some(rule) => {
            // (a numbered target of a person's walker is numbered by its controller: the Theorist's)
            let owners = perms_of(&targets).into_iter().map(|m| i32::from(g.perm(m).owner.0));
            let numbers = if rule.numbered.is_some() { owners.collect() } else { vec![] };
            crate::engine::stack::ability_run_aimed(g, p, src, cd, &name, None, &targets, rule, true, numbers, run)?;
        }
        None => {
            crate::engine::stack::ability_run_w(g, p, src, cd, &name, None, None, 0.0, |g, c| run(g, &[], c))?;
        }
    }
    Ok(None)
}

/// a loyalty ability's effect on the targets it is given
type AimedEff = Box<dyn Fn(&mut Game, &[Target]) -> Res>;

/// the permanents among some targets
pub(super) fn perms_of(ts: &[Target]) -> Vec<PermId> {
    ts.iter().filter_map(|&t| if let Target::Perm(m) = t { Some(m) } else { None }).collect()
}

/// the players among some targets
pub(super) fn players_of(ts: &[Target]) -> Vec<PlayerId> {
    ts.iter().filter_map(|&t| if let Target::Player(q) = t { Some(q) } else { None }).collect()
}

/// cards._any_player: any living player (you included), None if cancelled
pub(super) fn any_player(g: &Game, p: PlayerId, prompt: &str) -> Res<Option<PlayerId>> {
    let ps = crate::engine::values::target_players(g, p, crate::cards::Colors::NONE);
    let labels: Vec<String> =
        ps.iter().map(|&q| format!("{}{}", pname(g, q), if q == p { " (you)" } else { "" })).collect();
    if ps.is_empty() {
        return Ok(None);
    }
    Ok(pick(g, p, "target", prompt, &labels)?.map(|k| ps[k]))
}

fn vraska_minus2(g: &mut Game, p: PlayerId, _m: PermId) -> Res<Ready> {
    let cre = creatures(g, p, false);
    if cre.is_empty() {
        return Ok(Ready::Why("There is no creature to target.".into()));
    }
    let Some(t) = pick_perm(g, p, "target", "Vraska -2: which creature becomes a Treasure?", &cre, Some("cancel"))?
    else {
        return Ok(Ready::Cancel);
    };
    go_at(
        vec![Target::Perm(t)],
        false,
        |g, n| g.is_creature(n),
        move |g, ts| {
            let Some(&t) = perms_of(ts).first() else { return Ok(()) };
            if g.player(g.perm(t).owner).perms.contains(&t) {
                let q = g.perm(t).owner;
                let name = g.perm(t).name;
                crate::engine::zones::leave(g, t)?;
                g.player_mut(q).treasures += 1;
                crate::glog!(g, "    {} becomes a Treasure", name);
            }
            Ok(())
        },
    )
}

fn vraska_minus9(g: &mut Game, p: PlayerId, _m: PermId) -> Res<Ready> {
    let Some(q) = any_player(g, p, "Vraska -9: which player gets nine poison counters?")? else {
        return Ok(Ready::Cancel);
    };
    go(move |g| {
        if repl::poison_ok(g, q) {
            let pl = g.player_mut(q);
            pl.poison = pl.poison.max(9);
        }
        Ok(())
    })
}

fn vraska_zero(_g: &mut Game, p: PlayerId, _m: PermId) -> Res<Ready> {
    go(move |g| {
        crate::engine::zones::draw(g, p, 1, false)?;
        crate::engine::life::lose_life(g, p, 1, Some(p), "other", None)?;
        crate::cardcode::proliferate_all(g, p)
    })
}

fn ralz_plus1(_g: &mut Game, p: PlayerId, _m: PermId) -> Res<Ready> {
    go(move |g| choices::scry(g, p, 2, true))
}

fn ralz_minus1(_g: &mut Game, p: PlayerId, _m: PermId) -> Res<Ready> {
    go(move |g| {
        for q in crate::engine::values::target_opponents(g, p, crate::cards::Colors::from_letters("B")) {
            if !g.player(q).hand.is_empty() {
                crate::engine::cast::discard_worst(g, q, 1)?;
            }
        }
        Ok(())
    })
}

fn ralz_minus2(g: &mut Game, p: PlayerId, _m: PermId) -> Res<Ready> {
    let cs: Vec<CardId> =
        g.player(p).gy.iter().copied().filter(|&c| g.db.get(c).creature && g.db.get(c).cmc <= 3).collect();
    if cs.is_empty() {
        return Ok(Ready::Why("There is no creature card with mana value 3 or less in your graveyard.".into()));
    }
    let labels: Vec<String> = cs.iter().map(|&c| choices::card_label(g, c)).collect();
    let Some(k) = pick(g, p, "target", "Ral Zarek -2: return which creature card?", &labels)? else {
        return Ok(Ready::Cancel);
    };
    Ok(Ready::Grave(
        vec![(cs[k], p)],
        Box::new(move |g, now| {
            for &(c, _) in now {
                if let Some(i) = g.player(p).gy.iter().position(|&x| x == c) {
                    g.player_mut(p).gy.remove(i);
                    crate::engine::zones::enter(g, p, c, Default::default())?;
                }
            }
            Ok(())
        }),
    ))
}

fn ralz_minus7(g: &mut Game, p: PlayerId, _m: PermId) -> Res<Ready> {
    let opps = crate::engine::values::target_opponents(g, p, crate::cards::Colors::from_letters("B"));
    if opps.is_empty() {
        return Ok(Ready::Why("There is no opponent to target.".into()));
    }
    let labels: Vec<String> = opps.iter().map(|&q| pname(g, q)).collect();
    let Some(k) = pick(g, p, "target", "Ral Zarek -7: which opponent?", &labels)? else { return Ok(Ready::Cancel) };
    let q = opps[k];
    go(move |g| {
        let n = (0..5).filter(|_| g.rng.random() < 0.5).count() as u32;
        g.player_mut(q).skip_turns += n;
        crate::glog!(g, "    five coins: {} heads, {} skips {} turn(s)", n, pname(g, q), n);
        Ok(())
    })
}

fn ral_plus2(_g: &mut Game, p: PlayerId, _m: PermId) -> Res<Ready> {
    go(move |g| choices::scry(g, p, 1, false))
}

fn ral_minus2(_g: &mut Game, p: PlayerId, _m: PermId) -> Res<Ready> {
    go(move |g| {
        g.player_mut(p).ral_copy = Some(g.turn_stamp());
        Ok(())
    })
}

// ------------------------------------------------------------------ prepared back faces (cast a copy of the spell)
/// cards.PREPARED: card name -> (generic, pips, instant, spell, text). (Python's branch for a 'Reanimate' copy is
/// unreachable: no card here has it.)
const PREPARED: [(&str, u32, &str, bool, &str, &str); 4] = [
    ("Blazing Firesinger // Seething Song", 2, "R", true, "Seething Song", "add {R}{R}{R}{R}{R}"),
    ("Emeritus of Ideation // Ancestral Recall", 0, "U", true, "Ancestral Recall", "target player draws three"),
    ("Sanar, Unfinished Genius // Wild Idea", 3, "UR", false, "Wild Idea", "search for an instant or sorcery"),
    ("Emeritus of Conflict // Lightning Bolt", 0, "R", true, "Lightning Bolt", "3 damage to any target"),
];

/// what a cast copy does for the player it resolves for
type CopyEffect = Box<dyn FnMut(&mut Game, PlayerId, &Ctx) -> Res>;

/// cards._prepared
fn prepared(g: &Game, m: PermId) -> Vec<PermAbility> {
    let nm = pm_name(g, m);
    let Some(&(_, gn, pips, instant, spell, text)) = PREPARED.iter().find(|x| x.0 == nm) else { return vec![] };
    if !g.perm(m).data.truthy(crate::state::DataKey::Prepared) {
        return vec![];
    }
    let label = format!("prepared: cast a copy of {spell} ({}): {text}", super::mana::cost_text(gn, pips));
    vec![ability(label, move |g: &mut Game, p: PlayerId, m: PermId| {
        use crate::state::{DataKey, Val};
        if !g.perm(m).data.truthy(DataKey::Prepared) {
            let nm = pm_name(g, m);
            return Ok(Some(format!("{} is not prepared.", nm.split(" //").next().unwrap_or(&nm))));
        }
        if !crate::impls::mine::copy_allowed(g, p, spell) {
            return Ok(Some(format!("Can't cast {spell}: something in play forbids it.")));
        }
        if !instant && !crate::engine::values::has(g, p, crate::tag::Tag::Gandalf) {
            if let Some(why) = legal::sorcery_timing(g, p) {
                return Ok(Some(why.replace("do that", &format!("cast {spell} (a sorcery)"))));
            }
        }
        if let Some(why) = super::mana::ability_cost_problem(g, p, gn, pips) {
            return Ok(Some(format!("Can't cast {spell}. {why}")));
        }
        if !crate::impls::mine::copy_allowed(g, p, spell) {
            return Ok(Some("Something on the battlefield stops you casting that right now.".into()));
        }
        // the copy's effect; the number is prepared_effect's, for Thousand-Year Storm's copies of the cast
        let mut num: Option<u8> = None;
        let mut aim = Ctx::default(); // its targets, named as it is cast (CR 601.2c)
        let mut eff: CopyEffect = match spell {
            "Ancestral Recall" => {
                let Some(q) = any_player(g, p, "Ancestral Recall: which player draws three?")? else {
                    return Ok(None);
                };
                if q == p {
                    num = Some(1);
                }
                aim.face = Some(q);
                Box::new(|g, _, now| match now.face {
                    Some(q) => crate::engine::zones::draw(g, q, 3, false),
                    None => Ok(()),
                })
            }
            "Lightning Bolt" => {
                let tg = choices::damage_targets(g, p, crate::cards::Colors::from_letters("R"));
                if tg.is_empty() {
                    return Ok(Some("There is no target for Lightning Bolt.".into()));
                }
                let labels = target_labels(g, p, &tg);
                let Some(k) = pick(g, p, "target", "Lightning Bolt: 3 damage to which target?", &labels)? else {
                    return Ok(None);
                };
                match tg[k] {
                    Target::Perm(x) => aim.target = Some(x),
                    Target::Player(q) => aim.face = Some(q),
                }
                Box::new(|g, who, now| match now.target.map(Target::Perm).or(now.face.map(Target::Player)) {
                    Some(x) => damage(g, who, x, 3, "Lightning Bolt", "burn"),
                    None => Ok(()),
                })
            }
            "Seething Song" => {
                num = Some(0);
                Box::new(move |g, who, _| {
                    g.player_mut(who).pool.add('R', 5);
                    Ok(())
                })
            }
            _ => {
                num = Some(2);
                Box::new(move |g, who, _| crate::engine::tutors::tutor(g, who, "is", "Wild Idea"))
            }
        };
        crate::engine::cast::clear_mana_record(g);
        if let Some(why) = super::mana::pay_ability_from_pool(g, p, gn, pips)? {
            return Ok(Some(why));
        }
        g.mana_spent = gn + pips.len() as u32; // the prepared spell's cost (`cast_copy_with` takes the record)
        g.mana_colored = pips.chars().any(|c| c != 'C');
        g.perm_mut(m).data.set(DataKey::Prepared, Val::Bool(false));
        crate::impls::mine::cast_copy_aimed(g, p, num, Some(spell), instant, 4.0, aim, &mut *eff)?;
        Ok(None)
    })]
}

// ------------------------------------------------------------------ other permanents
fn mind_stone(_g: &Game) -> Vec<PermAbility> {
    vec![ability("{1}, {T}, sacrifice: draw a card", |g: &mut Game, p: PlayerId, m: PermId| {
        if let Some(why) = tapped(g, m, None).or_else(|| cost(g, p, 1, "", "Mind Stone")) {
            return Ok(Some(why));
        }
        if let Some(why) = super::mana::pay_from_pool(g, p, 1, "") {
            return Ok(Some(why));
        }
        g.perm_mut(m).tapped = true;
        crate::glog!(g, "  {} sacrifices Mind Stone: draw a card", pname(g, p));
        let cd = g.perm(m).cd;
        crate::engine::zones::die(g, m, "sac")?;
        if let Some(cd) = cd {
            crate::engine::stack::ability_run_w(g, p, None, Some(cd), "draw a card", None, None, 0.0, |g, _| {
                crate::engine::zones::draw(g, p, 1, false)
            })?;
        }
        Ok(None)
    })]
}

/// {1}{W}: another target creature gains lifelink until end of turn (any controller's: hexproof, shroud and protection
/// from white are respected)
fn heliod(_g: &Game) -> Vec<PermAbility> {
    vec![ability(
        "{1}{W}: another target creature gains lifelink until end of turn",
        |g: &mut Game, p: PlayerId, m: PermId| {
            if let Some(why) = cost(g, p, 1, "W", "Heliod, Sun-Crowned") {
                return Ok(Some(why));
            }
            let cands: Vec<PermId> = g
                .players
                .iter()
                .filter(|q| q.alive)
                .flat_map(|q| q.perms.iter().copied())
                .filter(|&x| crate::impls::t4::heliod_grant_legal(g, p, m, x))
                .collect();
            if cands.is_empty() {
                return Ok(Some("There is no other creature to target.".into()));
            }
            let Some(t) = pick_perm(
                g,
                p,
                "target",
                "Heliod, Sun-Crowned: which other creature gains lifelink until end of turn?",
                &cands,
                Some("cancel"),
            )?
            else {
                return Ok(None);
            };
            if let Some(why) = super::mana::pay_from_pool(g, p, 1, "W") {
                return Ok(Some(why));
            }
            crate::glog!(g, "  {} activates Heliod, Sun-Crowned: {} gains lifelink", pname(g, p), g.perm(t).name);
            let at = std::cell::Cell::new(t);
            crate::engine::stack::ability_run(
                g,
                p,
                Some(m),
                None,
                "lifelink",
                None,
                crate::engine::stack::aim_cell(&at, crate::engine::stack::rule::other(m)),
                |g| {
                    let t = at.get();
                    // still a legal target as it resolves, and a ward on it is paid or the ability is countered
                    if crate::impls::t4::heliod_grant_legal(g, p, m, t) && crate::engine::ward::pay_ward(g, p, t)? {
                        crate::impls::partials::eot_kw(g, t, "lifelink");
                    }
                    Ok(())
                },
            )?;
            Ok(None)
        },
    )]
}

fn triskelion(_g: &Game) -> Vec<PermAbility> {
    vec![ability("remove a +1/+1 counter: 1 damage to any target", |g: &mut Game, p: PlayerId, m: PermId| {
        if g.perm(m).plus <= 0 {
            return Ok(Some("Triskelion has no +1/+1 counter to remove.".into()));
        }
        let tg = choices::damage_targets(g, p, Default::default());
        let labels = target_labels(g, p, &tg);
        let Some(k) = pick(g, p, "target", "Triskelion: 1 damage to which target?", &labels)? else {
            return Ok(None);
        };
        let by = choices::by(g, Some(m)); // lifelink as the ability is activated
        g.perm_mut(m).plus -= 1;
        crate::glog!(g, "  {} removes a counter from Triskelion", pname(g, p));
        let tp = if let Target::Perm(t) = tg[k] { Some(t) } else { None };
        let at = tp.map(std::cell::Cell::new);
        crate::engine::stack::ability_run_w(
            g,
            p,
            Some(m),
            None,
            "1 damage",
            None,
            at.as_ref().and_then(|c| crate::engine::stack::aim_cell(c, crate::engine::stack::rule::creature_or_walker)),
            0.0,
            |g, is_copy| {
                let now = at.as_ref().map_or(tg[k], |c| Target::Perm(c.get()));
                let t = if is_copy {
                    new_damage_target(g, p, "The copy of Triskelion's ability: 1 damage to which target?", now)?
                } else {
                    now
                };
                damage_by(g, p, t, 1, "Triskelion", "triggers", by).map(|_| ())
            },
        )?;
        if g.player(p).perms.contains(&m) {
            super::combos::die_if_lethal(g, m)?; // no counters left, or its own pings marked on it
        }
        Ok(None)
    })]
}

/// Goblin Bombardment: "Sacrifice a creature: This enchantment deals 1 damage to any target." The target is chosen
/// before the cost is paid (CR 602.2b), then the creature is sacrificed.
fn bombardment(_g: &Game) -> Vec<PermAbility> {
    vec![ability("sacrifice a creature: 1 damage to any target", |g: &mut Game, p: PlayerId, m: PermId| {
        let cre: Vec<PermId> =
            g.player(p).perms.iter().copied().filter(|&x| g.is_creature(x) && !g.perm(x).phased).collect();
        if cre.is_empty() {
            return Ok(Some("You have no creature to sacrifice.".into()));
        }
        let red = crate::engine::values::colors_of(g, m); // a red source: protection from red makes a target illegal
        let tg = choices::damage_targets(g, p, red);
        let labels = target_labels(g, p, &tg);
        let Some(k) = pick(g, p, "target", "Goblin Bombardment: 1 damage to which target?", &labels)? else {
            return Ok(None);
        };
        let Some(x) = pick_perm(g, p, "choose", "Goblin Bombardment: sacrifice which creature?", &cre, Some("cancel"))?
        else {
            return Ok(None);
        };
        let by = choices::by(g, Some(m)); // lifelink as the ability is activated
        crate::glog!(g, "  {} sacrifices {} to Goblin Bombardment", pname(g, p), g.perm(x).name);
        crate::engine::zones::die(g, x, "sac")?;
        let tp = if let Target::Perm(t) = tg[k] { Some(t) } else { None };
        let at = tp.map(std::cell::Cell::new);
        crate::engine::stack::ability_run_w(
            g,
            p,
            Some(m),
            None,
            "1 damage",
            None,
            at.as_ref().and_then(|c| crate::engine::stack::aim_cell(c, crate::engine::stack::rule::creature_or_walker)),
            0.0,
            |g, is_copy| {
                let now = at.as_ref().map_or(tg[k], |c| Target::Perm(c.get()));
                let t = if is_copy {
                    new_damage_target_from(
                        g,
                        p,
                        "The copy of Goblin Bombardment's ability: 1 damage to which target?",
                        now,
                        red,
                    )?
                } else {
                    now
                };
                damage_by(g, p, t, 1, "Goblin Bombardment", "triggers", by).map(|_| ())
            },
        )?;
        crate::engine::life::check_state(g)?;
        Ok(None)
    })]
}

fn aetherflux(_g: &Game) -> Vec<PermAbility> {
    vec![ability("pay 50 life: 50 damage to any target", |g: &mut Game, p: PlayerId, m: PermId| {
        if !crate::engine::mana::can_pay_life(g, p, 50) {
            return Ok(Some(format!("You need 50 life to pay (you have {}).", g.player(p).life)));
        }
        let tg = choices::damage_targets(g, p, Default::default());
        let labels = target_labels(g, p, &tg);
        let Some(k) = pick(g, p, "target", "Aetherflux Reservoir: 50 damage to which target?", &labels)? else {
            return Ok(None);
        };
        crate::engine::life::lose_life(g, p, 50, Some(p), "other", None)?;
        crate::glog!(g, "  {} pays 50 life: Aetherflux Reservoir", pname(g, p));
        let tp = if let Target::Perm(t) = tg[k] { Some(t) } else { None };
        let at = tp.map(std::cell::Cell::new);
        crate::engine::stack::ability_run_w(
            g,
            p,
            Some(m),
            None,
            "50 damage",
            Some(9.0),
            at.as_ref().and_then(|c| crate::engine::stack::aim_cell(c, crate::engine::stack::rule::creature_or_walker)),
            0.0,
            |g, is_copy| {
                let now = at.as_ref().map_or(tg[k], |c| Target::Perm(c.get()));
                let t = if is_copy {
                    new_damage_target(
                        g,
                        p,
                        "The copy of Aetherflux Reservoir's ability: 50 damage to which target?",
                        now,
                    )?
                } else {
                    now
                };
                let pl = g.player_mut(p);
                pl.stat(crate::sym::intern("aether_shots"), 1);
                let turns = pl.turns;
                pl.milestone.entry(crate::sym::intern("aether")).or_insert(turns);
                damage(g, p, t, 50, "Aetherflux Reservoir", "aether")
            },
        )?;
        Ok(None)
    })]
}

fn ste(_g: &Game) -> Vec<PermAbility> {
    vec![ability("sacrifice: a basic land onto the battlefield tapped", |g: &mut Game, p: PlayerId, m: PermId| {
        crate::glog!(g, "  {} sacrifices Sakura-Tribe Elder", pname(g, p));
        let cd = g.perm(m).cd;
        crate::engine::zones::die(g, m, "sac")?;
        if let Some(cd) = cd {
            crate::engine::stack::ability_run(g, p, None, Some(cd), "search for a basic land", None, None, |g| {
                crate::engine::zones::land_ramp(g, p, 1, true)
            })?;
        }
        Ok(None)
    })]
}

type OutletEffect = fn(&mut Game, PlayerId, PermId, i32) -> Res;

/// cards._outlet: a free sacrifice outlet: "Sacrifice a creature: <text>". effect(g, p, m, power) after the sacrifice
fn outlet(text: &'static str, effect: OutletEffect) -> Vec<PermAbility> {
    outlet_of(text, effect, false)
}

/// an outlet; `another`: it can't sacrifice itself ("Sacrifice another creature", Woe Strider)
fn outlet_of(text: &'static str, effect: OutletEffect, another: bool) -> Vec<PermAbility> {
    let what = if another { "another creature" } else { "a creature" };
    vec![ability(format!("sacrifice {what}: {text}"), move |g: &mut Game, p: PlayerId, m: PermId| {
        let cre: Vec<PermId> = g
            .player(p)
            .perms
            .iter()
            .copied()
            .filter(|&x| g.is_creature(x) && !g.perm(x).phased && !(another && x == m))
            .collect();
        if cre.is_empty() {
            return Ok(Some("You have no creature to sacrifice.".into()));
        }
        let outlet_name = pm_name(g, m);
        let Some(x) =
            pick_perm(g, p, "choose", &format!("{outlet_name}: sacrifice which creature?"), &cre, Some("cancel"))?
        else {
            return Ok(None);
        };
        let pw = crate::engine::values::epow(g, x);
        crate::glog!(g, "  {} sacrifices {} to {}", pname(g, p), g.perm(x).name, outlet_name);
        crate::engine::zones::die(g, x, "sac")?;
        crate::engine::stack::ability_run(g, p, Some(m), None, text, None, None, |g| effect(g, p, m, pw))?;
        crate::engine::life::check_state(g)?;
        Ok(None)
    })]
}

/// --- model-gaps-a3: Marvin, Murderous Mimic has the sacrifice abilities of the creature outlets its controller has
pub fn marvin_outlets(g: &Game, p: PlayerId, m: PermId) -> Vec<PermAbility> {
    if pm_name(g, m) != crate::impls::newcards_b::MARVIN {
        return vec![];
    }
    let has = |n: &str| {
        g.player(p)
            .perms
            .iter()
            .any(|&x| x != m && g.perm(x).on_bf && !g.perm(x).phased && g.is_creature(x) && pm_name(g, x) == n)
    };
    let mut out = vec![];
    if has("Carrion Feeder") {
        out.extend(outlet("put a +1/+1 counter on Marvin", feeder));
    }
    if has("Viscera Seer") {
        out.extend(outlet("scry 1", |g, p, _m, _pw| choices::scry(g, p, 1, false)));
    }
    out
}

fn feeder(g: &mut Game, p: PlayerId, m: PermId, _pw: i32) -> Res {
    if g.player(p).perms.contains(&m) {
        repl::put_plus(g, m, 1);
    }
    Ok(())
}

fn dementia(g: &mut Game, p: PlayerId, _m: PermId, pw: i32) -> Res {
    let q = if pw > 0 { any_player(g, p, &format!("Altar of Dementia: which player mills {pw}?"))? } else { None };
    if let Some(q) = q {
        crate::engine::zones::mill(g, q, pw as usize)?;
        crate::glog!(g, "    Altar of Dementia: {} mills {}", pname(g, q), pw);
    }
    Ok(())
}

/// Grinding Station: {T}, sacrifice an artifact (itself, or a Treasure, Clue, Food or Blood too): target player mills
/// three cards
fn station() -> Vec<PermAbility> {
    vec![ability(
        "{T}, sacrifice an artifact: target player mills three cards",
        |g: &mut Game, p: PlayerId, m: PermId| {
            use crate::engine::choice::player_legal;
            if let Some(why) = tapped(g, m, None) {
                return Ok(Some(why));
            }
            let ps: Vec<PlayerId> =
                g.players.iter().filter(|q| q.alive && player_legal(g, p, q.id, &|_, _| true)).map(|q| q.id).collect();
            let labels: Vec<String> =
                ps.iter().map(|&q| format!("{}{}", pname(g, q), if q == p { " (you)" } else { "" })).collect();
            let prompt = "Grinding Station: which player mills three cards?";
            let Some(k) = pick(g, p, "target", prompt, &labels)? else { return Ok(None) };
            let q = ps[k];
            let pl = g.player(p);
            let arts: Vec<PermId> = pl
                .perms
                .iter()
                .chain(&pl.lands) // (an artifact land is an artifact)
                .copied()
                .filter(|&x| !g.perm(x).phased && crate::impls::partials::of_type(g, x, crate::cards::Types::ARTIFACT))
                .collect();
            let kinds = [("Treasure", pl.treasures), ("Clue", pl.clues), ("Food", pl.foods), ("Blood", pl.bloods)];
            let tokens: Vec<&'static str> = kinds.iter().filter(|x| x.1 > 0).map(|x| x.0).collect();
            let mut labels: Vec<String> = arts.iter().map(|&x| legal::describe_target(g, p, Target::Perm(x))).collect();
            labels.extend(tokens.iter().map(|k| format!("a {k} token")));
            let prompt = "Grinding Station: sacrifice which artifact?";
            let Some(k) = pick(g, p, "choose", prompt, &labels)? else { return Ok(None) };
            g.perm_mut(m).tapped = true;
            crate::glog!(g, "  {} activates Grinding Station", pname(g, p));
            if let Some(&x) = arts.get(k) {
                if g.player(p).lands.contains(&x) {
                    crate::impls::fixes::sacrifice_land(g, p, x, "Grinding Station")?;
                } else {
                    crate::engine::zones::die(g, x, "sac")?;
                }
            } else {
                sacrifice_token(g, p, tokens[k - arts.len()])?;
            }
            let name = "target player mills three cards";
            crate::engine::stack::ability_run(g, p, Some(m), None, name, None, None, |g| {
                crate::engine::zones::mill(g, q, 3)?;
                Ok(())
            })?;
            crate::engine::life::check_state(g)?;
            Ok(None)
        },
    )]
}

/// sacrifice one of p's Treasure, Clue, Food or Blood tokens (kept as counters on the player)
fn sacrifice_token(g: &mut Game, p: PlayerId, kind: &'static str) -> Res {
    use crate::hooks::{Call, Event, Sacrificed};
    let pl = g.player_mut(p);
    match kind {
        "Treasure" => pl.sac_treasure(),
        "Food" => pl.foods -= 1,
        "Clue" => pl.clues -= 1,
        _ => pl.bloods -= 1,
    }
    crate::glog!(g, "  {} sacrifices a {kind} token", pname(g, p));
    if !g.hooks.is_empty() {
        let what = Call::Sacrifice { p, what: Sacrificed::Token(kind) };
        crate::engine::hooks::fire_trigger(g, Event::Sacrifice, what)?;
    }
    Ok(())
}

fn coalition(_g: &Game) -> Vec<PermAbility> {
    vec![ability(
        "{T}: put a charge counter on it (each one is a mana of any colour at your next precombat main phase)",
        |g: &mut Game, p: PlayerId, m: PermId| {
            use crate::state::{DataKey, Val};
            if let Some(why) = tapped(g, m, None) {
                return Ok(Some(why));
            }
            g.perm_mut(m).tapped = true;
            crate::glog!(g, "  {} puts a charge counter on Coalition Relic", pname(g, p));
            crate::engine::stack::ability_run(g, p, Some(m), None, "a charge counter", None, None, |g| {
                if g.player(p).perms.contains(&m) {
                    let n = g.perm(m).data.int(DataKey::Charge);
                    g.perm_mut(m).data.set(DataKey::Charge, Val::Int(n + 1));
                }
                Ok(())
            })?;
            Ok(None)
        },
    )]
}

/// cards._citadel: Bolas's Citadel: play the top card of your library (a spell for life equal to its mana value
/// instead of its mana cost); {T}, sacrifice ten nonland permanents: each opponent loses 10 life
fn citadel(g: &Game, p: PlayerId) -> Vec<PermAbility> {
    use crate::tag::Tag;
    let mut out = vec![];
    let top = g.player(p).library.last().copied();
    if let Some(top) = top {
        let d = g.db.get(top);
        let what = if d.land { format!("play {}", d.name) } else { format!("cast {} for {} life", d.name, d.cmc) };
        out.push(ability(
            format!("{what} from the top of your library"),
            move |g: &mut Game, p: PlayerId, _m: PermId| {
                if g.player(p).library.last() != Some(&top) {
                    return Ok(Some("The top card of your library has changed.".into()));
                }
                let d = g.db.get(top);
                let nm = d.name.to_string();
                if d.land {
                    if let Some(why) = legal::sorcery_timing(g, p) {
                        return Ok(Some(why.replace("do that", "play a land")));
                    }
                    if g.player(p).lands_played as i32 >= legal::land_drops(g, p) {
                        return Ok(Some("You've already played a land this turn.".into()));
                    }
                    g.player_mut(p).library.pop();
                    crate::engine::turn::play_land_card(g, p, top, "plays (from the top, Citadel)")?;
                    crate::engine::life::check_state(g)?;
                    return Ok(None);
                }
                if !legal::instant_speed(g, p, top) {
                    if let Some(why) = legal::sorcery_timing(g, p) {
                        return Ok(Some(why.replace("do that", &format!("cast {nm}"))));
                    }
                }
                if d.tag(Tag::Ctr) {
                    return Ok(Some(format!("{nm} counters a spell: it can only be cast in response to one.")));
                }
                if [Tag::X, Tag::Tokx, Tag::Xtutor, Tag::Xdrain, Tag::Crackle, Tag::Rean, Tag::Deluge]
                    .iter()
                    .any(|&t| d.tag(t))
                {
                    return Ok(Some(format!(
                        "{nm} has a choice of X or a graveyard target the Citadel path doesn't support; draw it instead."
                    )));
                }
                if !crate::engine::mana::can_pay_life(g, p, d.cmc as i32) {
                    return Ok(Some(format!("Casting {nm} costs {} life; you have {}.", d.cmc, g.player(p).life)));
                }
                if !crate::engine::cast::castable(g, p, top, "lib") {
                    return Ok(Some(format!("Something on the battlefield stops you casting {nm} right now.")));
                }
                super::human::cast(g, p, top, "citadel")
            },
        ));
    }
    out.push(ability(
        "{T}, sacrifice ten nonland permanents: each opponent loses 10 life",
        |g: &mut Game, p: PlayerId, m: PermId| {
            if let Some(why) = tapped(g, m, Some("Bolas's Citadel")) {
                return Ok(Some(why));
            }
            let fod: Vec<PermId> = g.player(p).perms.iter().copied().filter(|&x| !g.perm(x).phased && x != m).collect();
            if fod.len() + 1 < 10 {
                return Ok(Some(format!("You need ten nonland permanents to sacrifice; you have {}.", fod.len() + 1)));
            }
            let mut picked = vec![m];
            while picked.len() < 10 {
                let left: Vec<PermId> = fod.iter().copied().filter(|x| !picked.contains(x)).collect();
                let labels = target_labels(g, p, &left.iter().map(|&x| Target::Perm(x)).collect::<Vec<_>>());
                let k = choices::choose_one(
                    g,
                    p,
                    "choose",
                    &format!("Bolas's Citadel: sacrifice which permanent? ({} of 10)", picked.len() + 1),
                    &labels,
                )?;
                picked.push(left[k]);
            }
            g.perm_mut(m).tapped = true;
            let cd = g.perm(m).cd;
            for x in picked {
                crate::engine::zones::die(g, x, "sac")?;
            }
            crate::glog!(g, "  {} sacrifices ten permanents to Bolas's Citadel: each opponent loses 10", pname(g, p));
            // an ability on the stack (before: it took effect at once): Rings of Brighthearth / Peter Parker's Camera
            // can copy it, and the table can answer it
            crate::engine::stack::ability_run(g, p, None, cd, "each opponent loses 10 life", Some(8.0), None, |g| {
                for q in g.opps(p).collect::<Vec<_>>() {
                    crate::engine::life::lose_life(g, q, 10, Some(p), "other", None)?;
                }
                Ok(())
            })?;
            crate::engine::life::check_state(g)?;
            Ok(None)
        },
    ));
    out
}

/// Cards that have compiled (DSL) abilities AND an entry in `abilities` below that asks the person what the Oracle text
/// lets them choose: the entry stands alone, the compiled abilities (which choose for the person) aren't listed too.
pub fn replaces_dsl(g: &Game, m: PermId) -> bool {
    g.perm(m).cd.is_some_and(|c| matches!(&*g.db.get(c).name, "Blightspeaker" | "Grinding Station"))
}

/// cards.abilities: the abilities of your permanent m, or None when its card isn't listed here (its card-code
/// abilities apply)
pub fn abilities(g: &Game, p: PlayerId, m: PermId) -> Option<Vec<PermAbility>> {
    let cd = g.perm(m).cd?;
    if crate::impls::bulk_white::is_face_down(g, m) {
        return Some(vec![ability(
            "turn it face up (its morph / disguise cost)",
            |g: &mut Game, p: PlayerId, m: PermId| {
                if crate::impls::bulk_white::face_up_go(g, p, m.0 as i64)? {
                    crate::engine::life::check_state(g)?;
                    Ok(None)
                } else {
                    Ok(Some("Can't turn it face up: check the mana in your pool.".into()))
                }
            },
        )]);
    }
    let nm = cname(g, cd);
    if let Some(own) = super::gaps_a::abilities(g, p, m, &nm) {
        return Some(own); // the Ur-Dragon, Kefka, Sauron and Thanos cards (practice-gaps, Agent A)
    }
    if let Some(own) = super::model_gaps_a4::abilities(g, p, m, &nm) {
        return Some(own); // Siege-Gang Commander, Syr Konrad, Professional Face-Breaker, Tinybones, Ezuri (model-gaps-a4)
    }
    if let Some(own) = super::walkers::abilities(&nm) {
        return Some(own); // Karn Liberated, Ugin, both Karns, Teferi, Wrenn and Six, Venser (walker-fixes)
    }
    Some(match nm.as_str() {
        "Bolas's Citadel" => citadel(g, p),
        "Otherworld Atlas" => atlas(),
        "Carrion Feeder" => outlet("put a +1/+1 counter on Carrion Feeder", feeder),
        "Viscera Seer" => outlet("scry 1", |g, p, _m, _pw| choices::scry(g, p, 1, false)),
        "Woe Strider" => outlet_of("scry 1", |g, p, _m, _pw| choices::scry(g, p, 1, false), true),
        "Ashnod's Altar" => outlet("add {C}{C}", |g, p, _m, _pw| {
            g.player_mut(p).pool.add('C', 2);
            Ok(())
        }),
        "Phyrexian Altar" => outlet("add one mana of any colour", |g, p, _m, _pw| {
            g.player_mut(p).pool.add('A', 1); // any colour, chosen as it is spent
            Ok(())
        }),
        "Goblin Bombardment" => bombardment(g),
        "Grinding Station" => station(),
        "Altar of Dementia" => outlet("target player mills cards equal to the sacrificed creature's power", dementia),
        "Coalition Relic" => coalition(g),
        "Vraska, Betrayal's Sting" => walker(&[
            (0, "draw a card, lose 1 life, proliferate", vraska_zero),
            (-2, "target creature becomes a Treasure", vraska_minus2),
            (-9, "a player's poison counters become nine", vraska_minus9),
        ]),
        "Ral Zarek, Guest Lecturer" => walker(&[
            (1, "surveil 2", ralz_plus1),
            (-1, "each opponent discards a card", ralz_minus1),
            (-2, "a creature card (mana value 3 or less) from your graveyard to the battlefield", ralz_minus2),
            (-7, "flip five coins: target opponent skips a turn per head", ralz_minus7),
        ]),
        "Ral, Storm Conduit" => {
            walker(&[(2, "scry 1", ral_plus2), (-2, "copy the next instant or sorcery you cast this turn", ral_minus2)])
        }
        "Mind Stone" => mind_stone(g),
        "Triskelion" => triskelion(g),
        "Heliod, Sun-Crowned" => heliod(g),
        "Yawgmoth, Thran Physician" => super::combos::yawgmoth(),
        "Aetherflux Reservoir" => aetherflux(g),
        "Sakura-Tribe Elder" => ste(g),
        "Nim Deathmantle" => vec![], // equip {4}: the Equip ability every equipment has
        "The Fire Crystal" => vec![ability(
            "{4}{R}{R}, {T}: a token copy of target creature you control, sacrificed at the beginning of the next end step",
            crate::impls::karn_gilded_cards::fire_crystal_go,
        )],
        n if PREPARED.iter().any(|x| x.0 == n) => prepared(g, m),
        n => return more_abilities(g, p, m, n),
    })
}

// ------------------------------------------------------------------ lands
fn strip(_g: &Game) -> Vec<LandAbility> {
    vec![ability("{T}, sacrifice: destroy target land", |g: &mut Game, p: PlayerId, l: PermId| {
        if let Some(why) = land_tapped_if(g, l, "Strip Mine") {
            return Ok(Some(why));
        }
        let tg: Vec<(PlayerId, PermId)> =
            g.players.iter().filter(|q| q.alive).flat_map(|q| q.lands.iter().map(move |&x| (q.id, x))).collect();
        let labels: Vec<String> = tg
            .iter()
            .map(|&(q, x)| {
                format!("{} ({})", cname(g, g.perm(x).card()), if q == p { "yours".to_string() } else { pname(g, q) })
            })
            .collect();
        let Some(k) = pick(g, p, "target", "Strip Mine: destroy which land?", &labels)? else { return Ok(None) };
        let (q, x) = tg[k];
        let cd = g.perm(l).real_card();
        crate::engine::turn::remove_land(g, p, l, Some(crate::engine::zones::Zone::Gy));
        crate::glog!(
            g,
            "  {} sacrifices Strip Mine: destroy {} ({})",
            pname(g, p),
            cname(g, g.perm(x).card()),
            pname(g, q)
        );
        let what = format!("destroy {}", cname(g, g.perm(x).card()));
        crate::engine::stack::ability_run_w(g, p, None, Some(cd), &what, None, None, 0.0, |g, is_copy| {
            let (mut q, mut x) = (q, x);
            if is_copy {
                // "you may choose a new target for the copy"
                let now: Vec<(PlayerId, PermId)> = g
                    .players
                    .iter()
                    .filter(|q| q.alive)
                    .flat_map(|q| q.lands.iter().map(move |&x| (q.id, x)))
                    .collect();
                let labels: Vec<String> = now
                    .iter()
                    .map(|&(q2, x)| {
                        format!(
                            "{} ({})",
                            cname(g, g.perm(x).card()),
                            if q2 == p { "yours".to_string() } else { pname(g, q2) }
                        )
                    })
                    .collect();
                let prompt = "The copy of Strip Mine's ability: destroy which land?";
                if let Some(j) = choices::choose(g, p, "target", prompt, &labels, Some("keep the target"), None)? {
                    (q, x) = now[j];
                }
            }
            if g.player(q).lands.contains(&x) {
                crate::impls::fixes::destroy_land(g, q, x)?;
            }
            Ok(())
        })?;
        Ok(None)
    })]
}

fn land_tapped_if(g: &Game, l: PermId, what: &str) -> Why {
    land_tapped(g, l, what)
}

fn lighthouse(_g: &Game) -> Vec<LandAbility> {
    vec![ability("{1}{U}{R}, {T}: draw a card, then discard a card", |g: &mut Game, p: PlayerId, l: PermId| {
        if let Some(why) =
            land_tapped(g, l, "Desolate Lighthouse").or_else(|| cost(g, p, 1, "UR", "Desolate Lighthouse"))
        {
            return Ok(Some(why));
        }
        if let Some(why) = super::mana::pay_from_pool(g, p, 1, "UR") {
            return Ok(Some(why));
        }
        g.perm_mut(l).tapped = true;
        crate::glog!(g, "  {} loots with Desolate Lighthouse", pname(g, p));
        let cd = g.perm(l).card();
        crate::engine::stack::ability_run(g, p, None, Some(cd), "draw, then discard", None, None, |g| {
            crate::engine::zones::draw(g, p, 1, false)?;
            crate::engine::cast::discard_worst(g, p, 1)
        })?;
        Ok(None)
    })]
}

fn summit(_g: &Game) -> Vec<LandAbility> {
    vec![ability("{2}{U}{R}, {T}: surveil 1", |g: &mut Game, p: PlayerId, l: PermId| {
        if let Some(why) = land_tapped(g, l, "Spectacle Summit").or_else(|| cost(g, p, 2, "UR", "Spectacle Summit")) {
            return Ok(Some(why));
        }
        if let Some(why) = super::mana::pay_from_pool(g, p, 2, "UR") {
            return Ok(Some(why));
        }
        g.perm_mut(l).tapped = true;
        let cd = g.perm(l).card();
        crate::engine::stack::ability_run(g, p, None, Some(cd), "surveil 1", None, None, |g| {
            choices::scry(g, p, 1, true)
        })?;
        Ok(None)
    })]
}

fn baraddur(_g: &Game) -> Vec<LandAbility> {
    vec![ability(
        "{X}{X}{B}, {T}: amass Orcs X (only if a creature died this turn)",
        |g: &mut Game, p: PlayerId, l: PermId| {
            if let Some(why) = land_tapped(g, l, "Barad-dûr") {
                return Ok(Some(why));
            }
            if g.died_turn != Some(g.turn_stamp()) {
                return Ok(Some("Barad-dûr: activate only if a creature died this turn.".into()));
            }
            let top = (g.player(p).pool.total() as i32 - 1).div_euclid(2).max(0);
            if let Some(why) = super::mana::ability_cost_problem(g, p, 0, "B") {
                return Ok(Some(format!("Can't activate Barad-dûr. {why}")));
            }
            let mut labels: Vec<String> =
                (1..=top).map(|x| format!("X = {x} ({})", super::mana::cost_text(2 * x as u32, "B"))).collect();
            if labels.is_empty() {
                labels.push("X = 0 ({B})".into());
            }
            let Some(k) = pick(g, p, "choose", "Barad-dûr: choose X (it costs {X}{X}{B}: amass Orcs X)", &labels)?
            else {
                return Ok(None);
            };
            let x = if top > 0 { k as i32 + 1 } else { 0 };
            if let Some(why) = super::mana::pay_ability_from_pool(g, p, 2 * x as u32, "B")? {
                return Ok(Some(format!("Can't activate Barad-dûr. {why}")));
            }
            g.perm_mut(l).tapped = true;
            crate::glog!(g, "  {} uses Barad-dûr: amass Orcs {}", pname(g, p), x);
            let cd = g.perm(l).card();
            crate::engine::stack::ability_run_w(
                g,
                p,
                None,
                Some(cd),
                &format!("amass Orcs {x}"),
                None,
                None,
                x as f64,
                |g, _| crate::engine::zones::amass(g, p, x),
            )?;
            Ok(None)
        },
    )]
}

fn mistrise(_g: &Game) -> Vec<LandAbility> {
    vec![ability(
        "{U}, {T}: the next spell you cast this turn can't be countered",
        |g: &mut Game, p: PlayerId, l: PermId| {
            if let Some(why) = land_tapped(g, l, "Mistrise Village").or_else(|| cost(g, p, 0, "U", "Mistrise Village"))
            {
                return Ok(Some(why));
            }
            if let Some(why) = super::mana::pay_from_pool(g, p, 0, "U") {
                return Ok(Some(why));
            }
            g.perm_mut(l).tapped = true;
            crate::glog!(
                g,
                "  {} activates Mistrise Village: the next spell this turn can't be countered",
                pname(g, p)
            );
            // an ability on the stack (before: it took effect at once): Rings of Brighthearth / Peter Parker's Camera
            // can copy it, and the table can answer it
            let cd = g.perm(l).card();
            crate::engine::stack::ability_run(
                g,
                p,
                None,
                Some(cd),
                "the next spell can't be countered",
                None,
                None,
                |g| {
                    g.player_mut(p).mistrise_next = Some(g.turn_stamp());
                    Ok(())
                },
            )?;
            Ok(None)
        },
    )]
}

/// cards.land_abilities
pub fn land_abilities(g: &Game, _p: PlayerId, l: PermId) -> Vec<LandAbility> {
    match &*cname(g, g.perm(l).card()) {
        "Strip Mine" => strip(g),
        "Desolate Lighthouse" => lighthouse(g),
        "Spectacle Summit" => summit(g),
        "Barad-dûr" => baraddur(g),
        "Mistrise Village" => mistrise(g),
        "Phyrexian Tower" => tower(g),
        "Ghost Quarter" => ghost_quarter(g),
        _ => vec![],
    }
}

// ================================================================== casting from hand: modes the card code keeps for the AI
/// cards._spell_cast: the steps of casting c from hand once it is paid for: on the stack, cast triggers, a window for
/// opponents. None if it doesn't resolve (the card has been put where that sends it); else who controls it now (the
/// caster, or whoever took it): the caller carries out its effect for them and puts the card away
fn spell_cast(g: &mut Game, p: PlayerId, c: CardId, imp: f64, what: Option<&str>) -> Res<Option<PlayerId>> {
    Ok(spell_cast_aimed(g, p, c, imp, what)?.map(|x| x.0))
}

/// `spell_cast`, also giving the targets the spell has as it resolves
fn spell_cast_aimed(
    g: &mut Game,
    p: PlayerId,
    c: CardId,
    imp: f64,
    what: Option<&str>,
) -> Res<Option<(PlayerId, Ctx)>> {
    if let Some(i) = g.player(p).hand.iter().position(|&x| x == c) {
        g.player_mut(p).hand.remove(i);
    }
    let pl = g.player_mut(p);
    pl.spells_this_turn += 1;
    pl.stat(crate::sym::intern("spells_cast"), 1);
    pl.cast_names.insert(c);
    let shown = what.map_or_else(|| cname(g, c), str::to_string);
    crate::glog!(g, "  {} casts {}", pname(g, p), shown);
    // (its targets, where the caller gave them in `cur_cast`, go on the stack with it)
    let ctx = g.cur_cast.as_ref().filter(|x| x.0 == c).map(|x| x.1.clone()).unwrap_or_default();
    crate::engine::stack::cast_window(g, p, c, "hand", ctx, imp, vec![])
}

pub(crate) const FAITH_AND_GRIEF: &str = "Ishgard, the Holy See // Faith & Grief";

/// Faith & Grief, Ishgard's adventure: up to two artifact or enchantment cards from your graveyard, chosen as it is cast
/// (the card is a land, so its spell is offered here and not by the ordinary cast; `impls::faces` resolves it)
fn faith_and_grief(g: &mut Game, p: PlayerId, c: CardId) -> Res<Why> {
    let h = crate::impls::faces::face(g, "Faith & Grief");
    let name = cname(g, h);
    if g.player(p).adv_done.contains(&c) {
        return Ok(Some(format!("{}: play it as your land drop.", cname(g, c))));
    }
    if !crate::engine::cast::castable(g, p, h, "hand") {
        return Ok(Some(format!("Can't cast {name}: something in play forbids it.")));
    }
    if let Some(why) = legal::sorcery_timing(g, p) {
        return Ok(Some(why.replace("do that", &format!("cast {name} (a sorcery)"))));
    }
    let artifact_or_enchantment =
        crate::cards::Types::union(crate::cards::Types::ARTIFACT, crate::cards::Types::ENCHANTMENT);
    let mut cands: Vec<CardId> =
        g.player(p).gy.iter().copied().filter(|&x| g.db.get(x).types.has(artifact_or_enchantment)).collect();
    let mut chosen = vec![];
    for (i, prompt) in ["Faith & Grief: return which card?", "Faith & Grief: a second card?"].into_iter().enumerate() {
        if cands.is_empty() {
            break;
        }
        let mut labels: Vec<String> = cands.iter().map(|&x| cname(g, x)).collect();
        // "up to two": none may be chosen, and declining the first question still cancels the cast
        if i == 0 {
            labels.push("no card".into());
        }
        let decline = if i == 0 { "cancel" } else { "no second card" };
        match choices::choose(g, p, "target", prompt, &labels, Some(decline), None)? {
            Some(k) if k < cands.len() => chosen.push(cands.remove(k)),
            Some(_) => break,
            None if i == 0 => return Ok(None),
            None => break,
        }
    }
    let (gn, pips) = crate::engine::mana::cost_of(g, p, h).parts();
    if let Some(why) = super::mana::cost_problem(g, p, gn, &pips) {
        return Ok(Some(format!("Can't cast {name}. {why}")));
    }
    if !crate::engine::mana::pay_price(g, p, h, gn, &pips, false)? {
        return Ok(Some(format!("Can't cast {name}: not enough mana in your pool.")));
    }
    let ctx = Ctx { mode: Some("adventure"), cards: chosen, ..Ctx::default() };
    crate::engine::cast::cast_card(g, p, c, "hand", ctx)?;
    Ok(None)
}

/// cards._cast_normally
fn cast_normally(g: &mut Game, p: PlayerId, c: CardId) -> Res<Why> {
    if let Some(why) = legal::check_cast(g, p, c, "hand") {
        return Ok(Some(why));
    }
    super::human::cast(g, p, c, "hand")
}

/// cards._cycle(2)
fn cycle2(g: &mut Game, p: PlayerId, c: CardId) -> Res<Why> {
    if !crate::engine::values::hand_proper(g, p).contains(&c) {
        return Ok(Some(format!("Can't cycle {}: it is not in your hand.", cname(g, c)))); // an exiled card held there
    }
    if let Some(why) = super::mana::cost_problem(g, p, 2, "") {
        return Ok(Some(format!("Can't cycle {}. {why}", cname(g, c))));
    }
    if let Some(why) = super::mana::pay_from_pool(g, p, 2, "") {
        return Ok(Some(why));
    }
    crate::glog!(g, "  {} cycles {}", pname(g, p), cname(g, c));
    crate::engine::zones::discard_cards(g, p, &[c])?; // a discard: the payoffs and Tergrid see it
    crate::engine::stack::ability_run(g, p, None, Some(c), "cycling: draw a card", None, None, |g| {
        crate::engine::zones::draw(g, p, 1, false)
    })?;
    Ok(None)
}

fn gy_push(g: &mut Game, p: PlayerId, c: CardId) {
    g.player_mut(p).gy.push(c);
}

fn my_creatures(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.player(p).perms.iter().copied().filter(|&m| g.is_creature(m) && !g.perm(m).phased).collect()
}

fn names_of(g: &Game, ms: &[PermId]) -> String {
    ms.iter().map(|&m| g.perm(m).name.to_string()).collect::<Vec<_>>().join(", ")
}

/// cards._twinflame
fn twinflame(g: &mut Game, p: PlayerId, c: CardId) -> Res<Why> {
    if let Some(why) = legal::check_cast(g, p, c, "hand") {
        return Ok(Some(why));
    }
    let cre = my_creatures(g, p);
    if cre.is_empty() {
        return Ok(Some("Twinflame needs a creature you control to target.".into()));
    }
    let mut picked: Vec<PermId> = vec![];
    loop {
        let left: Vec<PermId> = cre.iter().copied().filter(|m| !picked.contains(m)).collect();
        if left.is_empty() {
            break;
        }
        let n = picked.len();
        let (gn, pips) = crate::impls::mine::twinflame_cost(g, p, c, n + 1);
        let prompt = format!("Twinflame: target creature #{} ({} in all)", n + 1, super::mana::cost_text(gn, &pips));
        let cancel = if picked.is_empty() { "cancel" } else { "done" };
        let Some(m) = pick_perm(g, p, "target", &prompt, &left, Some(cancel))? else { break };
        picked.push(m);
    }
    if picked.is_empty() {
        return Ok(None);
    }
    // strive's {2}{R} for each target beyond the first, in the one total with every tax and reduction (601.2f)
    let (gn, pips) = crate::impls::mine::twinflame_cost(g, p, c, picked.len());
    if let Some(why) = super::mana::pay_card_from_pool(g, p, c, gn, &pips) {
        return Ok(Some(format!("Can't cast Twinflame on {} creatures. {why}", picked.len())));
    }
    let what = format!("Twinflame copying {}", names_of(g, &picked));
    // the spell's targets, for a copy of it (Dualcaster Mage): its Ctx carries them while it is on the stack
    let ctx = crate::state::Ctx { perms: picked.clone(), ..Default::default() };
    let prev = g.cur_cast.replace((c, ctx, crate::sym::intern("hand")));
    let cast = spell_cast_aimed(g, p, c, 3.0, Some(&what));
    g.cur_cast = prev;
    let Some((who, now)) = cast? else { return Ok(None) };
    // taken, its old targets are no longer "creatures you control": only those of the new controller's choice that are
    // get a copy
    let mut tokens = now.perms;
    if who != p {
        tokens.retain(|m| g.player(who).perms.contains(m) && g.is_creature(*m) && !g.perm(*m).phased);
    }
    super::urdragon::twinflame_tokens(g, who, &tokens, None)?;
    gy_push(g, p, c);
    crate::engine::life::check_state(g)?;
    Ok(None)
}

/// cards._ephemerate
fn ephemerate(g: &mut Game, p: PlayerId, c: CardId) -> Res<Why> {
    if let Some(why) = legal::check_cast(g, p, c, "hand") {
        return Ok(Some(why));
    }
    // Ephemerate is white: a creature with protection from white is no target
    let cols = g.db.get(c).colors;
    let cre: Vec<PermId> =
        my_creatures(g, p).into_iter().filter(|&m| !crate::engine::values::protected_from(g, m, cols)).collect();
    if cre.is_empty() {
        return Ok(Some("Ephemerate needs a creature you control to target.".into()));
    }
    let Some(m) = pick_perm(g, p, "target", "Ephemerate: exile and return which creature?", &cre, Some("cancel"))?
    else {
        return Ok(None);
    };
    let (gn, pips) = crate::engine::mana::cost_of(g, p, c).parts();
    if let Some(why) = super::mana::pay_card_from_pool(g, p, c, gn, &pips) {
        return Ok(Some(format!("Can't cast Ephemerate. {why}")));
    }
    let what = format!("Ephemerate on {}", g.perm(m).name);
    let prev = g.cur_cast.replace((c, Ctx { target: Some(m), ..Ctx::default() }, crate::sym::intern("hand")));
    let cast = spell_cast_aimed(g, p, c, 3.0, Some(&what));
    g.cur_cast = prev;
    let Some((who, now)) = cast? else { return Ok(None) };
    if who == p {
        let pl = g.player_mut(p);
        pl.exile.push(c);
        pl.rebound.push(c);
    } else {
        gy_push(g, p, c); // (rebound is for a caster's own spell)
    }
    if let Some(t) = crate::engine::stack::still_aimed(g, who, p, c, &now)
        && g.player(who).perms.contains(&t)
    {
        blink(g, who, t)?;
    }
    Ok(None)
}

/// cards._sokenzan
fn sokenzan(g: &mut Game, p: PlayerId, c: CardId) -> Res<Why> {
    use crate::tag::Tag;
    if !crate::engine::values::hand_proper(g, p).contains(&c) {
        return Ok(Some("Can't channel Sokenzan: it is not in your hand.".into()));
    }
    let leg = g
        .player(p)
        .perms
        .iter()
        .filter(|&&m| {
            g.is_creature(m) && g.perm(m).cd.is_some_and(|cd| g.db.get(cd).tag(Tag::Leg)) && !g.perm(m).phased
        })
        .count() as i32;
    let n = (3 - leg).max(0) as u32;
    if let Some(why) = super::mana::cost_problem(g, p, n, "R") {
        return Ok(Some(format!("Can't channel Sokenzan. {why}")));
    }
    if let Some(why) = super::mana::pay_from_pool(g, p, n, "R") {
        return Ok(Some(why));
    }
    crate::engine::zones::channel_discard(g, p, c)?; // a discard: one event, before the ability
    crate::glog!(g, "  {} channels Sokenzan: two 1/1 Spirits with haste", pname(g, p));
    crate::engine::stack::ability_run_w(g, p, None, Some(c), "two 1/1 Spirits", None, None, 0.0, |g, _| {
        let mut spec = crate::engine::zones::Tokens::new(2, 1);
        spec.sick = false;
        spec.color = Some(crate::cards::Colors::NONE);
        spec.types = vec!["spirit"];
        crate::engine::zones::make_tokens(g, p, spec).map(|_| ())
    })?;
    Ok(None)
}

/// Eiganjo, Seat of the Empire: channel {2}{W}, discard it: 4 damage to target attacking or blocking creature (any
/// player's), at instant speed; {1} less for each legendary creature you control. Pithing Needle stops it.
fn eiganjo(g: &mut Game, p: PlayerId, c: CardId) -> Res<Why> {
    if !crate::engine::values::hand_proper(g, p).contains(&c) {
        return Ok(Some("Can't channel Eiganjo: it is not in your hand.".into()));
    }
    if crate::impls::t6_stax::needle_stops(g, &cname(g, c)) {
        return Ok(Some("Pithing Needle names Eiganjo: its activated abilities can't be activated.".into()));
    }
    let none = crate::cards::Colors::NONE;
    let cre = crate::impls::yoshimaru_p7::combatants(g, p, none);
    if cre.is_empty() {
        return Ok(Some("Eiganjo needs an attacking or blocking creature to target.".into()));
    }
    let n = crate::impls::t6_lands::eiganjo_cost(g, p);
    if let Some(why) = super::mana::cost_problem(g, p, n, "W") {
        return Ok(Some(format!("Can't channel Eiganjo. {why}")));
    }
    let prompt = "Eiganjo: 4 damage to which attacking or blocking creature?";
    let Some(t) = pick_perm(g, p, "target", prompt, &cre, Some("cancel"))? else { return Ok(None) };
    if let Some(why) = super::mana::pay_from_pool(g, p, n, "W") {
        return Ok(Some(why));
    }
    crate::engine::zones::channel_discard(g, p, c)?; // a discard: one event, before the ability
    let what = format!("4 damage to {}", g.perm(t).name);
    crate::glog!(g, "  {} channels Eiganjo: {}", pname(g, p), what);
    let attacking = crate::engine::stack::rule::among(&crate::impls::yoshimaru_p7::combatants(g, p, none));
    let at = std::cell::Cell::new(t);
    crate::engine::stack::ability_run_w(
        g,
        p,
        None,
        Some(c),
        &what,
        None,
        crate::engine::stack::aim_cell(&at, attacking),
        0.0,
        |g, is_copy| {
            let mut t = at.get();
            if is_copy {
                // "you may choose a new target for the copy"
                let now = crate::impls::yoshimaru_p7::combatants(g, p, none);
                let prompt = "The copy of Eiganjo's ability: 4 damage to which attacking or blocking creature?";
                if !now.is_empty()
                    && let Some(x) = pick_perm(g, p, "target", prompt, &now, Some("keep the target"))?
                {
                    t = x;
                }
            }
            if crate::impls::yoshimaru_p7::combatants(g, p, none).contains(&t) {
                // real damage: a creature with toughness over 4 survives with it marked
                super::choices::apply_damage_by(g, p, Target::Perm(t), 4, "Eiganjo", "burn", None)?;
            }
            Ok(())
        },
    )?;
    Ok(None)
}

/// Takenuma, Abandoned Mire: channel {3}{B}, discard it: mill three cards, then return a creature or planeswalker card
/// from your graveyard to your hand; {1} less for each legendary creature you control. Pithing Needle stops it.
fn takenuma(g: &mut Game, p: PlayerId, c: CardId) -> Res<Why> {
    if !crate::engine::values::hand_proper(g, p).contains(&c) {
        return Ok(Some("Can't channel Takenuma: it is not in your hand.".into()));
    }
    if crate::impls::t6_stax::needle_stops(g, &cname(g, c)) {
        return Ok(Some("Pithing Needle names Takenuma: its activated abilities can't be activated.".into()));
    }
    let n = crate::impls::yoshimaru_p7::takenuma_cost(g, p);
    if let Some(why) = super::mana::ability_cost_problem(g, p, n, "B") {
        return Ok(Some(format!("Can't channel Takenuma. {why}")));
    }
    if let Some(why) = super::mana::pay_ability_from_pool(g, p, n, "B")? {
        return Ok(Some(why));
    }
    crate::impls::yoshimaru_p7::takenuma_channel(g, p, c)?;
    Ok(None)
}

// ------------------------------------------------------------------ channel
/// the channel abilities of card `name`: (its cost, which of them)
fn channels(g: &Game, p: PlayerId, name: &str) -> Vec<(u32, &'static str, u8)> {
    let legends = g
        .player(p)
        .perms
        .iter()
        .filter(|&&m| g.is_creature(m) && !g.perm(m).phased && crate::impls::mine::is_legendary(g, m))
        .count() as u32;
    // (the five channel lands cost {1} less for each legendary creature)
    let less = |generic: u32| generic.saturating_sub(legends);
    match name {
        "Otawara, Soaring City" => vec![(less(3), "U", 0)],
        "Sokenzan, Crucible of Defiance" => vec![(less(3), "R", 0)],
        "Takenuma, Abandoned Mire" => vec![(crate::impls::yoshimaru_p7::takenuma_cost(g, p), "B", 0)],
        "Eiganjo, Seat of the Empire" => vec![(crate::impls::t6_lands::eiganjo_cost(g, p), "W", 0)],
        "Greater Tanuki" => vec![(2, "G", 0)],
        "Colossal Skyturtle" => vec![(2, "G", 0), (1, "U", 1)],
        "Touch the Spirit Realm" => vec![(1, "W", 0)],
        _ => vec![],
    }
}

/// what p may target with the channel ability `which` of card c
fn channel_targets(g: &Game, p: PlayerId, c: CardId, which: u8) -> Vec<PermId> {
    use crate::cards::Types;
    let none = crate::cards::Colors::NONE;
    let types = |m: PermId| {
        let ty = crate::engine::values::ptypes(g, m);
        let t = |x: Types| ty.has(x);
        (t(Types::ARTIFACT), g.is_creature(m), t(Types::ENCHANTMENT), t(Types::PLANESWALKER))
    };
    let wanted = |m: PermId| -> bool {
        let (artifact, creature, enchantment, walker) = types(m);
        match (cname(g, c).as_str(), which) {
            ("Otawara, Soaring City", _) => artifact || creature || enchantment || walker,
            ("Colossal Skyturtle", 1) => creature,
            ("Touch the Spirit Realm", _) => artifact || creature,
            _ => false,
        }
    };
    if cname(g, c) == "Eiganjo, Seat of the Empire" {
        return crate::impls::yoshimaru_p7::combatants(g, p, none);
    }
    g.players
        .iter()
        .filter(|q| q.alive)
        .flat_map(|q| q.perms.iter().chain(&q.lands).copied())
        .filter(|&m| !g.perm(m).phased && wanted(m) && crate::engine::values::may_target(g, p, none, m))
        .collect()
}

/// the channel ability has something to act on (some need no target)
fn channel_has_use(g: &Game, p: PlayerId, c: CardId, which: u8) -> bool {
    match (cname(g, c).as_str(), which) {
        ("Sokenzan, Crucible of Defiance" | "Takenuma, Abandoned Mire" | "Greater Tanuki", _) => true,
        ("Colossal Skyturtle", 0) => g.player(p).gy.iter().any(|&x| x != c),
        _ => !channel_targets(g, p, c, which).is_empty(),
    }
}

/// could p activate an ability of the card c in their hand (channel, cycling) at all
fn hand_ability_open(g: &Game, p: PlayerId, c: CardId) -> bool {
    crate::engine::values::hand_proper(g, p).contains(&c)
        && crate::engine::cast::use_allowed(g, p, c, "hand", Some(crate::hooks::CardUse::Ability))
}

/// a channel or cycling ability of the card c that p's menu runs itself: has it something to do, and could they pay
pub(super) fn hand_ability_ready(g: &Game, p: PlayerId, c: CardId) -> bool {
    let name = cname(g, c);
    if !hand_ability_open(g, p, c) {
        return false;
    }
    if matches!(name.as_str(), "Reconnaissance Mission" | "Unearth") {
        return super::mana::could_pay(g, p, 2, ""); // cycling {2}
    }
    if name == "Talon Gates of Madara" {
        return super::mana::could_pay(g, p, 4, ""); // {4}: put it onto the battlefield (`t6_lands::gates_person`)
    }
    if name == "Boseiju, Who Endures" {
        // (its channel is `lands::boseiju_person`)
        let cost = crate::impls::lands::boseiju_cost(g, p);
        return !crate::impls::lands::boseiju_targets(g, p).is_empty() && super::mana::could_pay(g, p, cost, "G");
    }
    channels(g, p, &name)
        .into_iter()
        .any(|(gn, pips, which)| channel_has_use(g, p, c, which) && super::mana::could_pay(g, p, gn, pips))
}

/// p channels the card c in their hand (`which` of its abilities): the target, the cost, the discard, the ability
fn channel(g: &mut Game, p: PlayerId, c: CardId, which: u8) -> Res<Why> {
    let name = cname(g, c);
    let short = name.split(',').next().unwrap_or(&name).to_string();
    let Some(&(gn, pips, _)) = channels(g, p, &name).iter().find(|x| x.2 == which) else { return Ok(None) };
    if !hand_ability_open(g, p, c) {
        return Ok(Some(format!("Can't channel {short} now.")));
    }
    if !channel_has_use(g, p, c, which) {
        return Ok(Some(format!("{short}: there is nothing for its channel ability to target.")));
    }
    if let Some(why) = super::mana::cost_problem(g, p, gn, pips) {
        return Ok(Some(format!("Can't channel {short}. {why}")));
    }
    // the target, then the cost
    let mut target = None;
    let mut card = None;
    if name == "Colossal Skyturtle" && which == 0 {
        let cards: Vec<CardId> = g.player(p).gy.iter().copied().filter(|&x| x != c).collect();
        let labels: Vec<String> = cards.iter().map(|&x| cname(g, x)).collect();
        let Some(k) = pick(g, p, "target", "Colossal Skyturtle: return which card?", &labels)? else {
            return Ok(None);
        };
        card = Some(cards[k]);
    } else if name != "Greater Tanuki" {
        let cands = channel_targets(g, p, c, which);
        let prompt = format!("{short}: which target?");
        let Some(t) = pick_perm(g, p, "target", &prompt, &cands, Some("cancel"))? else { return Ok(None) };
        target = Some(t);
    }
    if let Some(why) = super::mana::pay_from_pool(g, p, gn, pips) {
        return Ok(Some(format!("Can't channel {short}. {why}")));
    }
    crate::engine::zones::channel_discard(g, p, c)?; // a discard: one event, before the ability
    crate::glog!(g, "  {} channels {short}", pname(g, p));
    let what = target.map_or_else(|| format!("{short}'s channel"), |t| format!("{short} on {}", g.perm(t).name));
    let at = target.map(std::cell::Cell::new);
    let could = channel_targets(g, p, c, which);
    crate::engine::stack::ability_run_w(
        g,
        p,
        None,
        Some(c),
        &what,
        None,
        at.as_ref().and_then(|x| crate::engine::stack::aim_cell(x, crate::engine::stack::rule::among(&could))),
        0.0,
        |g, _| {
            if let Some(x) = card {
                if let Some(i) = g.player(p).gy.iter().position(|&y| y == x) {
                    g.player_mut(p).gy.remove(i);
                    g.player_mut(p).hand.push(x);
                }
                return Ok(());
            }
            let Some(t) = at.as_ref().map(|x| x.get()) else { return crate::engine::zones::land_ramp(g, p, 1, true) };
            // (still there and still targetable as the ability resolves)
            if !channel_targets(g, p, c, which).contains(&t) {
                return Ok(());
            }
            match name.as_str() {
                "Touch the Spirit Realm" => {
                    let x = g.perm(t);
                    let (cd, orig, token) = (x.phys.or(x.cd), x.orig, x.token);
                    crate::engine::removal::apply_removal(g, Some(p), t, "exile", Some(c))?;
                    if !token
                        && !g.perm(t).on_bf
                        && let Some(cd) = cd
                        && !g.player(orig).is_commander(cd)
                        && g.player(orig).exile.contains(&cd)
                    {
                        g.eot_returns.push((orig, cd)); // back at the next end step
                    }
                    Ok(())
                }
                _ => crate::engine::removal::apply_removal(g, Some(p), t, "bounce", None),
            }
        },
    )?;
    Ok(None)
}

fn channel_first(g: &mut Game, p: PlayerId, c: CardId) -> Res<Why> {
    channel(g, p, c, 0)
}

fn channel_second(g: &mut Game, p: PlayerId, c: CardId) -> Res<Why> {
    channel(g, p, c, 1)
}

/// cards._insight
fn insight(g: &mut Game, p: PlayerId, c: CardId) -> Res<Why> {
    if let Some(why) = legal::sorcery_timing(g, p) {
        return Ok(Some(why.replace("do that", "cast Bloodsoaked Insight (a sorcery)")));
    }
    if let Some(why) = timing(g, p, c) {
        return Ok(Some(why));
    }
    let gn = crate::impls::mine::insight_cost(g, p);
    let price = |g: &Game, pips: &str| crate::impls::mine::insight_price(g, p, c, pips).parts();
    let owed = |g: &Game, pips: &str| {
        let (gn, pips) = price(g, pips);
        super::mana::card_cost_problem(g, p, c, gn, &pips)
    };
    let Some(ok) =
        ["BB", "BR", "RR"].into_iter().find(|pp| owed(g, pp).is_none())
    else {
        return Ok(Some(format!(
            "Can't cast Bloodsoaked Insight. It costs {{{gn}}}{{B/R}}{{B/R}} ({{1}} less for each life your opponents lost this turn). {}",
            owed(g, "BB").unwrap_or_default()
        )));
    };
    let opps: Vec<PlayerId> = g.opps(p).collect();
    if opps.is_empty() {
        return Ok(Some("There is no opponent to target.".into()));
    }
    let labels: Vec<String> = opps.iter().map(|&q| pname(g, q)).collect();
    let Some(k) = pick(g, p, "target", "Bloodsoaked Insight: whose library?", &labels)? else { return Ok(None) };
    let q = opps[k];
    let (gn_paid, pips) = price(g, ok);
    if let Some(why) = super::mana::pay_card_from_pool(g, p, c, gn_paid, &pips) {
        return Ok(Some(format!("Can't cast Bloodsoaked Insight. {why}")));
    }
    let what = format!("Bloodsoaked Insight on {}", pname(g, q));
    let prev = g.cur_cast.replace((c, Ctx { face: Some(q), ..Ctx::default() }, crate::sym::intern("hand")));
    let cast = spell_cast_aimed(g, p, c, 2.0, Some(&what));
    g.cur_cast = prev;
    let Some((who, now)) = cast? else { return Ok(None) };
    // (taken: the new controller's target, an opponent of theirs)
    let q = now.face.unwrap_or(q);
    if q == who {
        gy_push(g, p, c);
        return Ok(None);
    }
    let n = 3.min(g.player(q).library.len());
    let top: Vec<CardId> = (0..n).map(|_| g.player_mut(q).library.pop().unwrap()).collect();
    let until = g.player(who).turns + 1;
    let pl = g.player_mut(who);
    pl.hand.extend(top.iter().copied());
    pl.impulse_long.extend(top.iter().map(|&x| (x, until)));
    pl.any_type_ids.extend(top.iter().copied()); // "mana of any type can be spent to cast it"
    let names: Vec<String> = top.iter().map(|&x| cname(g, x)).collect();
    crate::glog!(g, "    {} from {}: playable until the end of your next turn", names.join(", "), pname(g, q));
    gy_push(g, p, c);
    Ok(None)
}

type HandFn = fn(&mut Game, PlayerId, CardId) -> Res<Why>;

/// cards.HAND: the ways to cast a hand card whose casting card code keeps for the AI: (label, fn)
fn hand_ways(name: &str) -> Option<Vec<(&'static str, HandFn)>> {
    Some(match name {
        "Twinflame" => {
            vec![("strive: token copies of creatures you control ({1}{R}, plus {2}{R} per extra target)", twinflame)]
        }
        "Ephemerate" => vec![("exile a creature you control, then return it (rebound)", ephemerate)],
        FAITH_AND_GRIEF => vec![(
            "Faith & Grief, its adventure ({3}{W}{W} sorcery): return up to two artifacts or enchantments to your hand",
            faith_and_grief,
        )],
        "Boseiju, Who Endures" => vec![(
            "channel ({1}{G}, {1} less with a legendary creature), discard it: destroy target artifact, enchantment or nonbasic land an opponent controls",
            crate::impls::lands::boseiju_person,
        )],
        "Otawara, Soaring City" => vec![(
            "channel ({3}{U}, {1} less per legendary creature), discard it: return an artifact, creature, enchantment or planeswalker",
            channel_first,
        )],
        "Greater Tanuki" => vec![
            ("cast it", cast_normally),
            ("channel ({2}{G}), discard it: a basic land onto the battlefield tapped", channel_first),
        ],
        "Colossal Skyturtle" => vec![
            ("cast it", cast_normally),
            ("channel ({2}{G}), discard it: return a card from your graveyard to your hand", channel_first),
            ("channel ({1}{U}), discard it: return a creature to its owner's hand", channel_second),
        ],
        "Touch the Spirit Realm" => vec![
            ("cast it", cast_normally),
            ("channel ({1}{W}), discard it: exile an artifact or creature until the next end step", channel_first),
        ],
        "Sokenzan, Crucible of Defiance" => {
            vec![("channel ({3}{R}, {1} less per legendary creature): two 1/1 Spirits with haste", sokenzan)]
        }
        "Takenuma, Abandoned Mire" => vec![(
            "channel ({3}{B}, {1} less per legendary creature), discard it: mill three, then return a creature or planeswalker card",
            takenuma,
        )],
        "Eiganjo, Seat of the Empire" => vec![(
            "channel ({2}{W}, {1} less per legendary creature), discard it: 4 damage to target attacking or blocking creature",
            eiganjo,
        )],
        "Bloodsoaked Insight // Sanguine Morass" => {
            vec![("Bloodsoaked Insight: an opponent's top three, playable until the end of your next turn", insight)]
        }
        "Reconnaissance Mission" | "Unearth" => {
            vec![("cast it", cast_normally), ("cycling {2}: discard it, draw a card", cycle2)]
        }
        "Clever Concealment" => vec![("phase out any number of your nonland permanents (convoke)", concealment)],
        "Rootborn Defenses" => vec![("populate; your creatures gain indestructible until end of turn", rootborn)],
        "Triplicate Spirits" => vec![("three 1/1 white flying Spirits (convoke)", triplicate)],
        "Whipcorder" => vec![
            ("cast it ({W}{W})", cast_normally),
            ("cast it face down as a 2/2 creature for {3} (morph)", morph_cast),
        ],
        "Ash Barrens" => {
            vec![("basic landcycling {1}: discard it and search for a basic land", crate::impls::lands::barrens_person)]
        }
        "Talon Gates of Madara" => {
            vec![("put it onto the battlefield ({4}, at instant speed)", crate::impls::t6_lands::gates_person)]
        }
        "Everflowing Chalice" => {
            vec![("cast it, kicked as many times as you choose (multikicker {2})", chalice_person)]
        }
        "Ragavan, Nimble Pilferer" => vec![
            ("cast it ({R})", cast_normally),
            ("dash it ({1}{R}): haste, back to your hand at end of turn", ragavan_dash_person),
        ],
        _ => return None,
    })
}

/// what a way of `hand_ways` does with its card, by the table's own wording (None: it casts the card)
fn way_use(label: &str) -> Option<crate::hooks::CardUse> {
    let ability = ["channel", "cycling", "basic landcycling", "put it onto the battlefield"];
    ability.iter().any(|w| label.starts_with(w)).then_some(crate::hooks::CardUse::Ability)
}

/// its plays from the hand are those listed in `hand_ways` (the card's own code is not asked for a person)
pub(super) fn hand_listed(g: &Game, c: CardId) -> bool {
    hand_ways(&g.db.get(c).name).is_some()
}

/// `c.name in cards.HAND`: a hand card whose casting card code handles
pub fn hand_override(g: &Game, c: CardId) -> bool {
    crate::impls::vivi_cards::has_person_hand(g, c)
        || hand_ways(&g.db.get(c).name).is_some()
        || super::alt::hand_hook(g, c)
}

/// cards.cast_from_hand: a card of yours whose casting the card code keeps for the AI: pick how (when there's a
/// choice), then cast it
pub fn cast_from_hand(g: &mut Game, p: PlayerId, c: CardId) -> Res<Why> {
    if let Some(why) = crate::impls::vivi_cards::person_hand(g, p, c)? {
        return Ok(why);
    }
    if hand_ways(&cname(g, c)).is_none() {
        return cast_or_alt(g, p, c);
    }
    let ways = hand_ways(&cname(g, c)).unwrap_or_default();
    let mut k = 0;
    if ways.len() > 1 {
        let labels: Vec<String> = ways.iter().map(|w| w.0.to_string()).collect();
        let Some(i) = pick(g, p, "choose", &format!("{}: which?", cname(g, c)), &labels)? else { return Ok(None) };
        k = i;
    }
    if let Some(why) = super::alt::hand_activation_problem(g, p, c, way_use(ways[k].0)) {
        return Ok(Some(why));
    }
    (ways[k].1)(g, p, c)
}

/// `c.name in cards.GY`: Python's table is empty
pub fn gy_override(_g: &Game, _c: CardId) -> bool {
    false
}

/// `cards.GY[c.name](g, p, c)`: never reached (no card is listed)
pub fn cast_from_gy(_g: &mut Game, _p: PlayerId, _c: CardId) -> Res<Why> {
    Ok(None)
}

/// cards.needs: what c needs before it can be cast at all (the rules check asks this), or None
pub fn needs(g: &Game, p: PlayerId, c: CardId) -> Option<String> {
    let nm = cname(g, c);
    let any_is = || {
        g.player(p).gy.iter().any(|&x| {
            let d = g.db.get(x);
            d.instant || d.sorcery
        })
    };
    match nm.as_str() {
        "Twinflame" | "Ephemerate" => {
            if my_creatures(g, p).is_empty() {
                Some(format!("{nm} needs a creature you control to target."))
            } else {
                None
            }
        }
        "Mizzix's Mastery" if !any_is() => {
            Some("Mizzix's Mastery needs an instant or sorcery card in your graveyard to target.".into())
        }
        "Flashback" if !any_is() => {
            Some("Flashback needs an instant or sorcery card in your graveyard to target.".into())
        }
        "Take Up the Shield" if creatures(g, p, false).is_empty() => {
            Some("Take Up the Shield has no creature to target.".into())
        }
        _ => None,
    }
}

// ------------------------------------------------------------------ cards first written for the Zur deck
/// cards.convoke_pay: convoke: tap your creatures to help pay (each pays {1} or one coloured pip of its colour), the
/// rest from your pool. None once paid, or why not (nothing is tapped or spent then)
pub fn convoke_pay(g: &mut Game, p: PlayerId, c: CardId, generic: u32, symbols: &str) -> Res<Why> {
    let mut gn = generic;
    let mut pips = symbols.to_string();
    let mut tapped_ms: Vec<PermId> = vec![];
    while gn > 0 || !pips.is_empty() {
        let left: Vec<PermId> = g
            .player(p)
            .perms
            .iter()
            .copied()
            .filter(|&m| g.is_creature(m) && !g.perm(m).tapped && !g.perm(m).phased && !tapped_ms.contains(&m))
            // (only one that can pay something of what is left: a colourless creature pays no pip)
            .filter(|&m| gn > 0 || pips.chars().any(|x| crate::engine::values::colors_of(g, m).has(x)))
            .collect();
        if left.is_empty() {
            break;
        }
        let prompt = format!(
            "{} (convoke): tap a creature to help pay? Still to pay: {}",
            cname(g, c),
            super::mana::cost_text(gn, &pips)
        );
        let Some(m) = pick_perm(g, p, "choose", &prompt, &left, Some("pay the rest with mana"))? else { break };
        let cols = crate::engine::values::colors_of(g, m);
        let mut ways: Vec<Option<char>> = pips.chars().filter(|&x| cols.has(x)).map(Some).collect();
        ways.dedup();
        if gn > 0 {
            ways.push(None);
        }
        let mut excluded = tapped_ms.clone();
        excluded.push(m);
        ways.retain(|&letter| {
            let mut left = pips.clone();
            if let Some(x) = letter {
                left.remove(left.find(x).unwrap());
            }
            let generic = gn - u32::from(letter.is_none());
            super::mana::convoke_left_except(g, p, c, generic, &left, &excluded).is_some()
        });
        if ways.is_empty() {
            return Ok(Some("That creature cannot complete this convoke payment.".into()));
        }
        let labels: Vec<String> =
            ways.iter().map(|x| x.map_or("pay {1}".to_string(), |c| format!("pay {{{c}}}"))).collect();
        let k = if ways.len() > 1 {
            choices::choose_one(
                g,
                p,
                "choose",
                &format!("{}: which part of the cost does this creature convoke?", cname(g, c)),
                &labels,
            )?
        } else {
            0
        };
        if let Some(letter) = ways[k] {
            pips.remove(pips.find(letter).unwrap());
        } else {
            gn -= 1;
        }
        tapped_ms.push(m);
    }
    if let Some(why) = super::mana::pay_card_from_pool(g, p, c, gn, &pips) {
        return Ok(Some(format!("Can't cast {}. {why}", cname(g, c))));
    }
    // the creatures tapped are no mana spent (CR 702.51a); they become tapped, after the mana is paid
    let record = crate::engine::cast::take_mana_record(g, p);
    for &m in &tapped_ms {
        g.perm_mut(m).tapped = true;
        crate::impls::t0_captain::became_tapped(g, m);
        crate::impls::t3_marwyn::on_tapped(g, m)?;
    }
    crate::engine::cast::put_mana_record(g, record);
    if !tapped_ms.is_empty() {
        crate::glog!(g, "  {} taps {} to convoke {}", pname(g, p), names_of(g, &tapped_ms), cname(g, c));
    }
    Ok(None)
}

/// cards._timing
fn timing(g: &Game, p: PlayerId, c: CardId) -> Why {
    if crate::engine::values::silenced(g, p) {
        return Some("You can't cast spells during this player's turn (Conqueror's Flail).".into());
    }
    if !legal::instant_speed(g, p, c) {
        if let Some(why) = legal::sorcery_timing(g, p) {
            return Some(why.replace("do that", &format!("cast {}", cname(g, c))));
        }
    }
    if !crate::engine::cast::castable(g, p, c, "hand") {
        return Some(format!("Something on the battlefield stops you casting {} right now.", cname(g, c)));
    }
    None
}

/// cards._concealment
fn concealment(g: &mut Game, p: PlayerId, c: CardId) -> Res<Why> {
    if let Some(why) = timing(g, p, c) {
        return Ok(Some(why));
    }
    let mut picked: Vec<PermId> = vec![];
    loop {
        let left: Vec<PermId> = g
            .player(p)
            .perms
            .iter()
            .copied()
            .filter(|&m| !g.perm(m).phased && !picked.contains(&m) && g.perm(m).attached.is_none())
            .collect();
        if left.is_empty() {
            break;
        }
        let prompt = format!("Clever Concealment: phase out which of your permanents? ({} so far)", picked.len());
        let cancel = if picked.is_empty() { "cancel" } else { "done" };
        let Some(m) = pick_perm(g, p, "target", &prompt, &left, Some(cancel))? else { break };
        picked.push(m);
    }
    if picked.is_empty() {
        return Ok(None);
    }
    let (gn, pips) = crate::engine::mana::named_cost(g, p, c, 2, "WW").parts();
    if let Some(why) = convoke_pay(g, p, c, gn, &pips)? {
        return Ok(Some(why));
    }
    let what = format!("Clever Concealment on {}", names_of(g, &picked));
    let prev = g.cur_cast.replace((c, Ctx { perms: picked.clone(), ..Ctx::default() }, crate::sym::intern("hand")));
    let cast = spell_cast_aimed(g, p, c, 4.0, Some(&what));
    g.cur_cast = prev;
    let Some((who, now)) = cast? else { return Ok(None) };
    // (taken: "permanents you control" are the new controller's, of the targets they chose)
    picked = now.perms;
    picked.retain(|&m| g.player(who).perms.contains(&m));
    for &m in &picked {
        if g.player(who).perms.contains(&m) {
            g.perm_mut(m).phased = true;
            // what's attached phases out with it, whoever controls it
            let all: Vec<PermId> = g.players.iter().flat_map(|q| q.perms.clone()).collect();
            for x in all {
                if g.perm(x).attached == Some(m) {
                    g.perm_mut(x).phased = true; // what's attached phases out with it
                }
            }
        }
    }
    if !g.control_links.is_empty() {
        crate::engine::control::end_links(g);
    }
    gy_push(g, p, c);
    crate::glog!(g, "    {} phase out", names_of(g, &picked));
    Ok(None)
}

/// cards._rootborn
fn rootborn(g: &mut Game, p: PlayerId, c: CardId) -> Res<Why> {
    let (gn, pips) = crate::engine::mana::named_cost(g, p, c, 2, "W").parts();
    if let Some(why) = timing(g, p, c).or_else(|| super::mana::card_cost_problem(g, p, c, gn, &pips)) {
        let keep =
            (why.starts_with("You") || why.starts_with("Cast") || why.starts_with("It")) && !why.contains("costs");
        return Ok(Some(if keep { why } else { format!("Can't cast {}. {why}", cname(g, c)) }));
    }
    if let Some(why) = super::mana::pay_card_from_pool(g, p, c, gn, &pips) {
        return Ok(Some(format!("Can't cast {}. {why}", cname(g, c))));
    }
    let Some(who) = spell_cast(g, p, c, 3.0, None)? else { return Ok(None) };
    crate::impls::zur::rootborn(g, who)?;
    gy_push(g, p, c);
    Ok(None)
}

/// cards._triplicate
fn triplicate(g: &mut Game, p: PlayerId, c: CardId) -> Res<Why> {
    if let Some(why) = timing(g, p, c) {
        return Ok(Some(why));
    }
    let (gn, pips) = crate::engine::mana::named_cost(g, p, c, 4, "WW").parts();
    if let Some(why) = convoke_pay(g, p, c, gn, &pips)? {
        return Ok(Some(why));
    }
    let Some(who) = spell_cast(g, p, c, 3.0, None)? else { return Ok(None) };
    let mut spec = crate::engine::zones::Tokens::new(3, 1);
    spec.fly = true;
    spec.color = Some(crate::cards::Colors::from_letters("W"));
    spec.types = vec!["spirit"];
    crate::engine::zones::make_tokens(g, who, spec)?;
    gy_push(g, p, c);
    Ok(None)
}

/// cards._morph_cast
fn morph_cast(g: &mut Game, p: PlayerId, c: CardId) -> Res<Why> {
    let (gn, pips) = crate::engine::mana::cost_of_alt(g, p, c, 3, "").parts(); // {3} with the cost increases
    if let Some(why) = timing(g, p, c).or_else(|| super::mana::card_cost_problem(g, p, c, gn, &pips)) {
        return Ok(Some(why.replace("Can't activate", "Can't cast")));
    }
    if let Some(why) = super::mana::pay_card_from_pool(g, p, c, gn, &pips) {
        return Ok(Some(why));
    }
    // face down: mana value 0 (CR 708.4)
    let prev = g.cur_cast.replace((c, Ctx { mv: Some(0), ..Ctx::default() }, crate::sym::intern("hand")));
    let cast = spell_cast(g, p, c, 2.0, Some("a face-down creature (morph)"));
    g.cur_cast = prev;
    let Some(who) = cast? else { return Ok(None) };
    crate::impls::galadriel::enter_face_down(g, who, c)?;
    Ok(None)
}

// ------------------------------------------------------------------ The Eternal Wanderer, Azorius Guildmage, Niv-Mizzet
fn wanderer_plus(g: &mut Game, p: PlayerId, _m: PermId) -> Res<Ready> {
    use crate::cards::Types;
    let cands: Vec<PermId> = g
        .players
        .iter()
        .filter(|q| q.alive)
        .flat_map(|q| q.perms.iter().copied())
        .filter(|&x| {
            !g.perm(x).phased
                && (g.is_creature(x) || crate::engine::values::ptypes(g, x).has(Types::ARTIFACT))
                && !(g.perm(x).owner != p && crate::engine::values::untargetable(g, x))
        })
        .collect();
    let t = if cands.is_empty() {
        None
    } else {
        pick_perm(
            g,
            p,
            "target",
            "The Eternal Wanderer +1: exile which artifact or creature until its owner's next end step?",
            &cands,
            Some("no target"),
        )?
    };
    let Some(t) = t else { return go(|_| Ok(())) };
    let kinds = |g: &Game, n: PermId| {
        g.is_creature(n) || crate::engine::values::ptypes(g, n).has(crate::cards::Types::ARTIFACT)
    };
    go_at(vec![Target::Perm(t)], false, kinds, move |g, ts| {
        for t in perms_of(ts) {
            if g.player(g.perm(t).owner).perms.contains(&t) {
                crate::impls::zur::wanderer_exile(g, p, t)?;
            }
        }
        Ok(())
    })
}

fn wanderer_zero(_g: &mut Game, p: PlayerId, _m: PermId) -> Res<Ready> {
    go(move |g| {
        let mut spec = crate::engine::zones::Tokens::new(1, 2);
        spec.color = Some(crate::cards::Colors::from_letters("W"));
        spec.types = vec!["samurai"];
        for x in crate::engine::zones::make_tokens(g, p, spec)? {
            g.perm_mut(x).data.set(
                crate::state::DataKey::Kws,
                crate::state::Val::List(vec![crate::state::Val::Str("double strike")]),
            );
        }
        Ok(())
    })
}

fn wanderer_minus4(g: &mut Game, p: PlayerId, _m: PermId) -> Res<Ready> {
    let mine = my_creatures(g, p);
    let mut keep = None;
    if !mine.is_empty() {
        let labels = target_labels(g, p, &mine.iter().map(|&x| Target::Perm(x)).collect::<Vec<_>>());
        let k = choices::choose_one(
            g,
            p,
            "choose",
            "The Eternal Wanderer -4: which of your creatures do you keep? (the rest are sacrificed)",
            &labels,
        )?;
        keep = Some(mine[k]);
    }
    go(move |g| {
        let mut doomed = vec![];
        for q in g.players.iter().filter(|q| q.alive).map(|q| q.id).collect::<Vec<_>>() {
            let k2 = if q == p { keep } else { crate::impls::zur::keep_one(g, q, p) };
            doomed.extend(
                g.player(q).perms.iter().copied().filter(|&x| g.is_creature(x) && !g.perm(x).phased && Some(x) != k2),
            );
        }
        crate::impls::zur::sacrifice_together(g, &doomed)
    })
}

fn guildmage_tap(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if let Some(why) = cost(g, p, 2, "W", "Azorius Guildmage") {
        return Ok(Some(why));
    }
    let cre = creatures(g, p, false);
    if cre.is_empty() {
        return Ok(Some("There is no creature to tap.".into()));
    }
    let Some(t) = pick_perm(g, p, "target", "Azorius Guildmage: tap which creature?", &cre, Some("cancel"))? else {
        return Ok(None);
    };
    if let Some(why) = super::mana::pay_from_pool(g, p, 2, "W") {
        return Ok(Some(why));
    }
    crate::glog!(g, "  {} activates Azorius Guildmage: tap {}", pname(g, p), g.perm(t).name);
    let what = format!("tap {}", g.perm(t).name);
    let at = std::cell::Cell::new(t);
    crate::engine::stack::ability_run_w(
        g,
        p,
        Some(m),
        None,
        &what,
        None,
        crate::engine::stack::aim_cell(&at, crate::engine::stack::rule::creature),
        0.0,
        |g, is_copy| {
            let mut t = at.get();
            if is_copy {
                // "you may choose a new target for the copy"
                let cre = creatures(g, p, false);
                let prompt = "The copy of Azorius Guildmage's ability: tap which creature?";
                if !cre.is_empty()
                    && let Some(x) = pick_perm(g, p, "target", prompt, &cre, Some("keep the target"))?
                {
                    t = x;
                }
            }
            g.perm_mut(t).tapped = true;
            Ok(())
        },
    )?;
    Ok(None)
}

fn guildmage_counter(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    use crate::state::StackKind;
    let abil: Vec<(u32, String, PlayerId)> = g
        .stack
        .iter()
        .rev()
        .filter(|it| it.kind == StackKind::Ability)
        .map(|it| (it.id, it.name.clone(), it.controller))
        .collect();
    if abil.is_empty() {
        return Ok(Some("There is no activated ability on the stack to counter.".into()));
    }
    if let Some(why) = cost(g, p, 2, "U", "Azorius Guildmage") {
        return Ok(Some(why));
    }
    let mut k = 0;
    if abil.len() > 1 {
        let labels: Vec<String> = abil.iter().map(|(_, n, c)| format!("{n} ({})", pname(g, *c))).collect();
        let Some(i) = pick(g, p, "target", "Azorius Guildmage: counter which ability?", &labels)? else {
            return Ok(None);
        };
        k = i;
    }
    let (id, name, _) = abil[k].clone();
    if let Some(why) = super::mana::pay_from_pool(g, p, 2, "U") {
        return Ok(Some(why));
    }
    crate::glog!(g, "  {} activates Azorius Guildmage: counter {}", pname(g, p), name);
    crate::engine::stack::ability_run_w(
        g,
        p,
        Some(m),
        None,
        &format!("counter {name}"),
        None,
        None,
        0.0,
        |g, is_copy| {
            let mut id = id;
            if is_copy {
                // "you may choose a new target for the copy": another activated ability still on the stack
                let now: Vec<(u32, String, PlayerId)> = g
                    .stack
                    .iter()
                    .rev()
                    .filter(|it| it.kind == crate::state::StackKind::Ability)
                    .map(|it| (it.id, it.name.clone(), it.controller))
                    .collect();
                let labels: Vec<String> = now.iter().map(|(_, n, c)| format!("{n} ({})", pname(g, *c))).collect();
                let prompt = "The copy of Azorius Guildmage's ability: counter which ability?";
                if let Some(j) = choices::choose(g, p, "target", prompt, &labels, Some("keep the target"), None)? {
                    id = now[j].0;
                }
            }
            if let Some(it) = g.stack.iter_mut().find(|it| it.id == id) {
                it.countered = true;
            }
            Ok(())
        },
    )?;
    Ok(None)
}

fn guildmage(g: &Game) -> Vec<PermAbility> {
    use crate::state::StackKind;
    let mut out = vec![ability("{2}{W}: tap target creature", guildmage_tap)];
    if g.stack.iter().any(|it| it.kind == StackKind::Ability) {
        out.push(ability("{2}{U}: counter target activated ability", guildmage_counter));
    }
    out
}

fn niv_draw(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if let Some(why) = tapped(g, m, None) {
        return Ok(Some(why));
    }
    if crate::engine::combat::tap_sick(g, m) {
        return Ok(Some("Niv-Mizzet has summoning sickness (it came under your control this turn).".into()));
    }
    g.perm_mut(m).tapped = true;
    crate::glog!(g, "  {} activates Niv-Mizzet, the Firemind: draw a card", pname(g, p));
    crate::engine::stack::ability_run(g, p, Some(m), None, "draw a card", None, None, |g| {
        crate::engine::zones::draw(g, p, 1, false)
    })?;
    Ok(None)
}

// ------------------------------------------------------------------ copying a spell: Return the Favor, Dualcaster Mage
/// cards.copy_card
pub fn copy_card(g: &Game, c: CardId) -> bool {
    matches!(&*g.db.get(c).name, "Return the Favor" | "Dualcaster Mage") || plain_copy(g, c)
}

/// "Copy target instant or sorcery spell. You may choose new targets for the copy."
pub fn plain_copy(g: &Game, c: CardId) -> bool {
    matches!(&*g.db.get(c).name, "Twincast" | "Flare of Duplication")
}

/// the nontoken red creatures p may sacrifice instead of paying Flare of Duplication's mana cost
pub(super) fn flare_fodder(g: &Game, p: PlayerId, c: CardId) -> Vec<PermId> {
    if &*g.db.get(c).name != "Flare of Duplication" || !crate::engine::altcost::tax_payable(g, p, c) {
        return vec![];
    }
    g.player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            !x.phased && !x.token && g.is_creature(m) && crate::engine::values::colors_of(g, m).has('R')
        })
        .collect()
}

// What a copier of p's may aim at is a spell on the stack, named by its item id: the top one, one below a trigger or
// below another spell. It is checked again as the copier resolves.

/// the instant and sorcery spells on the stack, the top first
pub(super) fn copyable_spells(g: &Game) -> Vec<u32> {
    let is = |c: CardId| g.db.get(c).instant || g.db.get(c).sorcery;
    let spells = g.stack.iter().rev().filter(|it| !it.countered && it.kind == StackKind::Spell);
    spells.filter(|it| it.card.is_some_and(is)).map(|it| it.id).collect()
}

/// what Return the Favor may copy: those spells, and the triggered and activated abilities the engine can run again,
/// the top first
pub(super) fn favor_copies(g: &Game) -> Vec<u32> {
    let spells = copyable_spells(g);
    let ability = |it: &StackItem| it.kind != StackKind::Spell && !it.countered && crate::engine::stack::copyable(it);
    g.stack.iter().rev().filter(|it| spells.contains(&it.id) || ability(it)).map(|it| it.id).collect()
}

/// the spells and activated abilities on the stack with a single target, the top first (Return the Favor's other mode)
pub(super) fn retargetable_spells(g: &Game) -> Vec<u32> {
    let single = |it: &&StackItem| super::redirect::single_target(g, it);
    let spell = |it: &&StackItem| {
        it.kind == StackKind::Spell && single(it) && (it.ctx.target.is_some() || it.ctx.face.is_some())
    };
    let ability = |it: &&StackItem| {
        let one = it.ctx.aim_rule.as_ref().is_none_or(|r| !r.more);
        it.kind == StackKind::Ability && one && !crate::engine::stack::ability_new_all(g, it).is_empty()
    };
    let items = g.stack.iter().rev().filter(|it| !it.countered && it.card.is_some());
    items.filter(|it| spell(it) || ability(it)).map(|it| it.id).collect()
}

/// the spell `id` if it is still on the stack to be acted on: (its card, its controller, its targets)
pub(super) fn spell_there(g: &Game, id: u32) -> Option<(CardId, PlayerId, Ctx)> {
    let it = g.stack.iter().find(|it| it.id == id && !it.countered)?;
    let card = it.card?;
    let mut ctx = it.ctx.clone();
    // (a spell cast by its own card code keeps its targets in `cur_cast`)
    if ctx.target.is_none()
        && ctx.face.is_none()
        && ctx.perms.is_empty()
        && let Some((c, live, _)) = &g.cur_cast
        && *c == card
    {
        ctx = live.clone();
    }
    Some((card, it.controller, ctx))
}

/// the person picks one of the spells `ids` (with one there is nothing to ask)
pub(super) fn pick_spell(g: &Game, p: PlayerId, prompt: &str, ids: &[u32]) -> Res<Option<u32>> {
    if ids.len() == 1 {
        return Ok(Some(ids[0]));
    }
    let labels: Vec<String> = ids
        .iter()
        .filter_map(|&id| {
            if let Some(it) = g.stack.iter().find(|it| it.id == id && it.kind != StackKind::Spell) {
                return Some(format!("{} ({}'s)", it.name, pname(g, it.controller)));
            }
            let (card, by, ctx) = spell_there(g, id)?;
            let at = match (ctx.target, ctx.face) {
                (Some(m), _) => format!(", at {}", legal::describe_target(g, p, Target::Perm(m))),
                (None, Some(q)) => format!(", at {}", legal::describe_target(g, p, Target::Player(q))),
                _ => String::new(),
            };
            Some(format!("{} ({}'s{at})", cname(g, card), pname(g, by)))
        })
        .collect();
    Ok(pick(g, p, "target", prompt, &labels)?.map(|k| ids[k]))
}

/// p casts Twincast or Flare of Duplication at an instant or sorcery spell on the stack
fn twincast_in_response(g: &mut Game, p: PlayerId, c: CardId) -> Res<Why> {
    let name = cname(g, c);
    let ids = copyable_spells(g);
    if ids.is_empty() {
        return Ok(Some(format!("{name}: there is no instant or sorcery spell to copy.")));
    }
    let (gn, pips) = crate::engine::mana::cost_of(g, p, c).parts();
    let fodder = flare_fodder(g, p, c);
    let short = super::mana::card_cost_problem(g, p, c, gn, &pips);
    let mut sacrifice = short.is_some();
    if sacrifice && fodder.is_empty() {
        return Ok(Some(format!("Can't cast {name}. {}", short.unwrap_or_default())));
    }
    if !crate::engine::cast::castable(g, p, c, "hand") {
        return Ok(Some(format!("Something on the battlefield stops you casting {name} right now.")));
    }
    let Some(id) = pick_spell(g, p, &format!("{name}: copy which spell?"), &ids)? else { return Ok(None) };
    let Some((spell, ..)) = spell_there(g, id) else { return Ok(None) };
    if !sacrifice && !fodder.is_empty() {
        let labels = vec![
            format!("pay {}", super::mana::cost_text(gn, &pips)),
            "sacrifice a nontoken red creature instead".to_string(),
        ];
        let Some(k) = pick(g, p, "choose", &format!("{name}: how do you pay?"), &labels)? else { return Ok(None) };
        sacrifice = k == 1;
    }
    if sacrifice {
        let labels: Vec<String> = fodder.iter().map(|&m| g.perm(m).name.to_string()).collect();
        let prompt = format!("{name}: sacrifice which creature?");
        let Some(k) = pick(g, p, "target", &prompt, &labels)? else { return Ok(None) };
        if !crate::engine::altcost::pay_tax(g, p, c)?.ok() {
            return Ok(Some(format!("Can't pay the extra cost of casting {name}.")));
        }
        crate::glog!(g, "  {} sacrifices {} to cast {name}", pname(g, p), labels[k]);
        crate::engine::zones::die(g, fodder[k], "sac")?;
    } else if let Some(why) = super::mana::pay_card_from_pool(g, p, c, gn, &pips) {
        return Ok(Some(why));
    }
    let what = format!("{name} at {}", g.db.get(spell).name);
    let Some(who) = spell_cast(g, p, c, 5.0, Some(&what))? else { return Ok(None) };
    if let Some((spell, _, ctx)) = spell_there(g, id) {
        crate::engine::cast::copy_spell(g, who, spell, Some(&ctx), false)?;
    } else {
        crate::glog!(g, "    {name} fizzles: the spell has left the stack");
    }
    gy_push(g, p, c);
    Ok(None)
}

/// Dualcaster Mage's enter trigger for a person: the spell they pick, if it is still there as the trigger resolves
pub(super) fn dualcaster_copy(g: &mut Game, p: PlayerId, dm: PermId) -> Res {
    let ids = copyable_spells(g);
    if ids.is_empty() {
        return Ok(());
    }
    let Some(id) = pick_spell(g, p, "Dualcaster Mage: copy which spell?", &ids)? else { return Ok(()) };
    super::urdragon::dualcaster_etb(g, p, dm, Some(id))
}

/// cards.copy_in_response: p casts Return the Favor, Dualcaster Mage, Twincast or Flare of Duplication at a spell on
/// the stack. None, or why not
pub fn copy_in_response(g: &mut Game, p: PlayerId, c: CardId) -> Res<Why> {
    if &*g.db.get(c).name == "Dualcaster Mage" {
        return super::urdragon::dualcaster_flash(g, p, c);
    }
    if plain_copy(g, c) {
        return twincast_in_response(g, p, c);
    }
    let (copies, moves) = (favor_copies(g), retargetable_spells(g));
    let mut modes: Vec<(&str, String)> = vec![];
    if !copies.is_empty() {
        let what = if copies == copyable_spells(g) { "an instant or sorcery spell" } else { "a spell or ability" };
        modes.push(("copy", format!("copy {what} (you may choose new targets)")));
    }
    if !moves.is_empty() {
        modes.push(("redirect", "change the target of a spell or ability".to_string()));
    }
    if modes.is_empty() {
        return Ok(Some("Return the Favor has nothing on the stack to copy or to redirect.".into()));
    }
    let mut labels: Vec<String> = modes.iter().map(|(_, t)| format!("{t} (+{{1}})")).collect();
    if modes.len() == 2 {
        labels.push("both (+{2})".into());
    }
    let Some(k) = pick(g, p, "choose", "Return the Favor (spree): which modes?", &labels)? else { return Ok(None) };
    let chosen: Vec<&str> = if k < modes.len() { vec![modes[k].0] } else { modes.iter().map(|m| m.0).collect() };
    // spree: each mode's {1} is in the one total with {R}{R} and every tax and reduction (601.2f)
    let (gn, pips) = crate::engine::cast::price_with(g, p, c, chosen.len() as u32, "").parts();
    if let Some(why) = super::mana::card_cost_problem(g, p, c, gn, &pips) {
        return Ok(Some(format!("Can't cast Return the Favor. {why}")));
    }
    if !crate::engine::cast::castable(g, p, c, "hand") {
        return Ok(Some("Something on the battlefield stops you casting Return the Favor right now.".into()));
    }
    let mut copy: Option<u32> = None;
    if chosen.contains(&"copy") {
        let Some(id) = pick_spell(g, p, "Return the Favor: copy which spell?", &copies)? else { return Ok(None) };
        copy = Some(id);
    }
    let mut redirect: Option<(u32, Target)> = None;
    let mut of_ability = false;
    if chosen.contains(&"redirect") {
        let prompt = "Return the Favor: change the target of which spell or ability?";
        let Some(id) = pick_spell(g, p, prompt, &moves)? else {
            return Ok(None);
        };
        let Some((card, by, cx)) = spell_there(g, id) else { return Ok(None) };
        let ability = g.stack.iter().find(|x| x.id == id && x.kind == StackKind::Ability);
        of_ability = ability.is_some();
        let all = match ability {
            Some(it) => crate::engine::stack::ability_new_all(g, it),
            None => legal::new_targets(g, by, card, &cx).unwrap_or_default(),
        };
        let tg: Vec<Target> = all
            .into_iter()
            .filter(|x| match x {
                Target::Perm(m) => cx.target != Some(*m),
                Target::Player(q) => cx.face != Some(*q),
            })
            .collect();
        let sname = cname(g, card);
        if tg.is_empty() {
            return Ok(Some(format!("{sname} has no other legal target.")));
        }
        let labels = target_labels(g, p, &tg);
        let Some(j) = pick(g, p, "target", &format!("Return the Favor: the new target for {sname}"), &labels)? else {
            return Ok(None);
        };
        redirect = Some((id, tg[j]));
    }
    if let Some(why) = super::mana::pay_card_from_pool(g, p, c, gn, &pips) {
        return Ok(Some(format!("Can't cast Return the Favor. {why}")));
    }
    let shown = copy.or(redirect.map(|x| x.0)).and_then(|id| spell_there(g, id)).map(|x| cname(g, x.0));
    let what = format!("Return the Favor ({}) at {}", chosen.join(" and "), shown.unwrap_or_default());
    let Some(who) = spell_cast(g, p, c, 5.0, Some(&what))? else { return Ok(None) };
    if let Some((id, n)) = redirect
        && let Some((card, ..)) = spell_there(g, id)
    {
        if who != p {
            super::redirect::retarget_by(g, who, id)?; // taken: the new target is its new controller's choice
        } else {
            // the spell on the stack changes (every field that records the old target), and the live context with it
            super::redirect::retarget(g, id, super::redirect::New::Target(n));
            let now = g.stack.iter().find(|x| x.id == id).map(|x| x.ctx.clone());
            if let Some((cc, live, _)) = g.cur_cast.as_mut()
                && *cc == card
                && !of_ability
                && let Some(now) = now
            {
                (live.target, live.face, live.perms, live.faces, live.slots, live.host, live.victim) =
                    (now.target, now.face, now.perms, now.faces, now.slots, now.host, now.victim);
            }
            crate::glog!(g, "    {} now targets {}", cname(g, card), legal::describe_target(g, p, n));
        }
    }
    if let Some(id) = copy.filter(|&id| g.stack.iter().any(|it| it.id == id && it.kind != StackKind::Spell)) {
        crate::engine::stack::copy_trigger(g, who, id)?;
    } else if let Some((spell, _, ctx)) = copy.and_then(|id| spell_there(g, id)) {
        crate::engine::cast::copy_spell(g, who, spell, Some(&ctx), false)?;
    }
    gy_push(g, p, c);
    Ok(None)
}

// ------------------------------------------------------------------ choices as your spells resolve (Veyran's deck)
/// cards.jeskas_will: choose one (both if you control your commander): add {R} for each card in target opponent's
/// hand; exile the top three cards of your library, you may play them this turn. True: handled
pub fn jeskas_will(g: &mut Game, p: PlayerId) -> Res<bool> {
    let mut opts: Vec<String> = vec![
        "add {R} for each card in target opponent's hand".into(),
        "exile your top three cards: you may play them this turn".into(),
    ];
    if crate::engine::values::commander_out(g, p) {
        opts.push("both".into());
    }
    let prompt = format!(
        "Jeska's Will: choose one{}",
        if opts.len() == 3 { " (or both: you control your commander)" } else { "" }
    );
    let k = choices::choose_one(g, p, "choose", &prompt, &opts)?;
    if k == 0 || k == 2 {
        let opps = crate::engine::values::target_opponents(g, p, crate::cards::Colors::from_letters("R"));
        if !opps.is_empty() {
            let labels: Vec<String> = opps
                .iter()
                .map(|&q| format!("{} ({} cards)", pname(g, q), crate::engine::values::hand_count(g, q)))
                .collect();
            let j = choices::choose_one(g, p, "target", "Jeska's Will: which opponent's hand?", &labels)?;
            let n = crate::engine::values::hand_count(g, opps[j]) as u32;
            g.player_mut(p).pool.add('R', n);
            crate::glog!(g, "    Jeska's Will adds {} red mana", n);
        }
    }
    if k == 1 || k == 2 {
        let top = look(g, p, 3);
        for &x in &top {
            let pl = g.player_mut(p);
            pl.hand.push(x);
            pl.seen.insert(x);
        }
        g.player_mut(p).impulse.extend(top.iter().copied());
        let names: Vec<String> = top.iter().map(|&x| cname(g, x)).collect();
        crate::glog!(g, "    Jeska's Will exiles {} (playable this turn)", names.join(", "));
    }
    Ok(true)
}

/// cards.mastery_target: Mizzix's Mastery's target as it's cast: an instant or sorcery card in your graveyard (None:
/// cancelled)
pub fn mastery_target(g: &mut Game, p: PlayerId, c: CardId) -> Res<Option<CardId>> {
    let cs: Vec<CardId> =
        g.player(p).gy.iter().copied().filter(|&x| (g.db.get(x).instant || g.db.get(x).sorcery) && x != c).collect();
    let labels: Vec<String> = cs.iter().map(|&x| choices::card_label(g, x)).collect();
    let k = pick(g, p, "target", "Mizzix's Mastery: exile which instant or sorcery (you cast a copy free)?", &labels)?;
    Ok(k.map(|k| cs[k]))
}

/// cards.flashback_target: Flashback (the card): target instant or sorcery card in your graveyard gains flashback
/// this turn. True: handled
pub fn flashback_target(g: &mut Game, p: PlayerId) -> Res<bool> {
    let cs: Vec<CardId> =
        g.player(p).gy.iter().copied().filter(|&x| g.db.get(x).instant || g.db.get(x).sorcery).collect();
    // (Python excludes the Flashback card itself, c; it's on the stack, not in the graveyard, so no difference)
    if cs.is_empty() {
        return Ok(true);
    }
    let labels: Vec<String> = cs.iter().map(|&x| choices::card_label(g, x)).collect();
    let k = choices::choose_one(
        g,
        p,
        "target",
        "Flashback: which instant or sorcery gains flashback this turn (its mana cost)?",
        &labels,
    )?;
    let st = g.turn_stamp();
    let pl = g.player_mut(p);
    if pl.fb_grant.as_ref().map(|x| x.0) != Some(st) {
        pl.fb_grant = Some((st, vec![])); // last turn's grants have ended
    }
    pl.fb_grant.as_mut().unwrap().1.push(cs[k]);
    crate::glog!(g, "    {} gains flashback this turn", cname(g, cs[k]));
    Ok(true)
}

/// cards.granted_flashback
pub fn granted_flashback(g: &Game, p: PlayerId, c: CardId) -> bool {
    matches!(&g.player(p).fb_grant, Some((st, cs)) if *st == g.turn_stamp() && cs.contains(&c))
}

/// cards.dredge: your draw step: dredge a card in your graveyard instead of drawing? True if you did
pub fn dredge(g: &mut Game, p: PlayerId) -> Res<bool> {
    use crate::tag::Tag;
    let imps: Vec<CardId> = g.player(p).gy.iter().copied().filter(|&c| g.db.get(c).tag(Tag::Dredge)).collect();
    if imps.is_empty() || g.player(p).library.len() < 5 {
        return Ok(false);
    }
    let nm = cname(g, imps[0]);
    if !choices::yes_no(
        g,
        p,
        &format!("Draw step: dredge {nm} (mill five, return it to your hand) instead of drawing?"),
    )? {
        return Ok(false);
    }
    let pl = g.player_mut(p);
    if let Some(i) = pl.gy.iter().position(|&x| x == imps[0]) {
        pl.gy.remove(i);
    }
    pl.hand.push(imps[0]);
    crate::engine::zones::mill(g, p, 5)?;
    g.player_mut(p).stat(crate::sym::intern("dredged"), 1);
    crate::glog!(g, "  {} dredges {} (mills five)", pname(g, p), nm);
    Ok(true)
}

/// cards.CAST_TARGET: tagless spells with a creature target chosen as they're cast
pub enum CastTarget {
    /// the card has no such target
    NotNeeded,
    /// the person cancelled
    Cancelled,
    Picked(PermId),
}

/// A tagless spell's creature target, chosen before paying its costs.
pub fn cast_target(g: &Game, p: PlayerId, c: CardId) -> Res<CastTarget> {
    let prompt = match &*g.db.get(c).name {
        "Take Up the Shield" => "Take Up the Shield: which creature gets a +1/+1 counter, lifelink and indestructible?",
        "Malakir Rebirth // Malakir Mire" => "Malakir Rebirth: which creature returns tapped when it dies this turn?",
        "Feign Death" => "Feign Death: which creature returns (tapped, with a +1/+1 counter) if it dies this turn?",
        _ => return Ok(CastTarget::NotNeeded),
    };
    let keep =
        |g: &Game, p: PlayerId, m: PermId| !(g.perm(m).owner == p && crate::impls::zur::untargetable_by_you(g, m));
    Ok(match pick_creature(g, p, prompt, false, true, Some(&keep))? {
        Some(t) => CastTarget::Picked(t),
        None => CastTarget::Cancelled,
    })
}

// ------------------------------------------------------------------ Galadriel's deck (Bant Rebels)
pub(super) fn creature_tap_ok(g: &Game, m: PermId) -> Why {
    tapped(g, m, None).or_else(|| {
        if crate::engine::combat::tap_sick(g, m) {
            Some(format!("{} has summoning sickness (it came under your control this turn).", pm_name(g, m)))
        } else {
            None
        }
    })
}

/// cards._gal_pay: pay a creature's ability from your pool (Secluded Courtyard's mana may pay if it's of the named
/// type). None once paid, or why not
pub(super) fn gal_pay(g: &mut Game, p: PlayerId, m: PermId, gn: u32, pips: &str, _what: &str) -> Res<Why> {
    use super::mana::Spending;
    let prev = std::mem::replace(&mut g.player_mut(p).pool.spending, Some(Spending::Perm(m)));
    let result = super::mana::pay_ability_from_pool(g, p, gn, pips);
    g.player_mut(p).pool.spending = prev;
    result
}

/// cards._pick_x: X for an ability, up to the mana in your pool
fn pick_x(g: &Game, p: PlayerId, what: &str, lo: u32) -> Res<Option<u32>> {
    let n = g.player(p).pool.total() + g.player(p).mana.plain_but_white();
    if n < lo {
        return Ok(None);
    }
    let xs: Vec<u32> = (lo..=n).collect();
    let labels: Vec<String> = xs.iter().map(|x| format!("X = {x}")).collect();
    Ok(pick(g, p, "choose", &format!("{what}: X = ? (your pool has {n} mana)"), &labels)?.map(|k| xs[k]))
}

fn searcher(gn: u32, cap: u32) -> Vec<PermAbility> {
    vec![ability(
        format!(
            "{{{gn}}}, {{T}}: search for a Rebel permanent card with mana value {cap} or less, put it onto the battlefield"
        ),
        move |g: &mut Game, p: PlayerId, m: PermId| {
            if let Some(why) = creature_tap_ok(g, m) {
                return Ok(Some(why));
            }
            let nm = pm_name(g, m);
            if let Some(why) = gal_pay(g, p, m, gn, "", &nm)? {
                return Ok(Some(why));
            }
            g.perm_mut(m).tapped = true;
            let nm = pm_name(g, m);
            crate::glog!(g, "  {} activates {}", pname(g, p), nm);
            crate::engine::stack::ability_run(
                g,
                p,
                Some(m),
                None,
                &format!("search for a Rebel (mana value {cap} or less)"),
                None,
                None,
                |g| crate::impls::galadriel::put_rebel(g, p, &nm, cap, false).map(|_| ()),
            )?;
            Ok(None)
        },
    )]
}

/// Blightspeaker: "{T}: Target player loses 1 life." (the person picks the player, you included) and "{4}, {T}: Search
/// your library for a Rebel permanent card with mana value 3 or less, put it onto the battlefield, then shuffle." (the
/// Ramosian Lieutenant's search, which asks which Rebel)
fn blightspeaker() -> Vec<PermAbility> {
    let mut out = vec![ability("{T}: target player loses 1 life", |g: &mut Game, p: PlayerId, m: PermId| {
        if let Some(why) = creature_tap_ok(g, m) {
            return Ok(Some(why));
        }
        let Some(q) = any_player(g, p, "Blightspeaker: which player loses 1 life?")? else { return Ok(None) };
        g.perm_mut(m).tapped = true;
        crate::glog!(g, "  {} activates Blightspeaker: {} loses 1 life", pname(g, p), pname(g, q));
        crate::engine::stack::ability_run_w(
            g,
            p,
            Some(m),
            None,
            "target player loses 1 life",
            None,
            None,
            0.0,
            |g, is_copy| {
                let mut q = q;
                if is_copy
                    && let Some(x) =
                        any_player(g, p, "The copy of Blightspeaker's ability: which player loses 1 life?")?
                {
                    q = x;
                }
                crate::engine::life::lose_life(g, q, 1, Some(p), "other", None)?;
                crate::engine::life::check_state(g)
            },
        )?;
        Ok(None)
    })];
    out.extend(searcher(4, 3));
    out
}

fn lin_search(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if let Some(why) = creature_tap_ok(g, m) {
        return Ok(Some(why));
    }
    let Some(x) = pick_x(g, p, "Lin Sivvi", 0)? else { return Ok(None) };
    if let Some(why) = gal_pay(g, p, m, x, "", "Lin Sivvi")? {
        return Ok(Some(why));
    }
    g.perm_mut(m).tapped = true;
    crate::glog!(g, "  {} activates Lin Sivvi, X = {}", pname(g, p), x);
    crate::engine::stack::ability_run(
        g,
        p,
        Some(m),
        None,
        &format!("search for a Rebel (mana value {x} or less)"),
        None,
        None,
        |g| crate::impls::galadriel::put_rebel(g, p, "Lin Sivvi", x, false).map(|_| ()),
    )?;
    Ok(None)
}

fn lin_bottom(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    let gy = g.player(p).gy.clone();
    let mut cs = crate::impls::galadriel::rebel_cards(g, p, &gy, 99);
    cs.extend(gy.iter().copied().filter(|&c| !g.db.get(c).perm && g.db.get(c).has_subtype("rebel")));
    if cs.is_empty() {
        return Ok(Some("There is no Rebel card in your graveyard.".into()));
    }
    let labels: Vec<String> = cs.iter().map(|&c| cname(g, c)).collect();
    let Some(k) = pick(
        g,
        p,
        "target",
        "Lin Sivvi: put which Rebel card from your graveyard on the bottom of your library?",
        &labels,
    )?
    else {
        return Ok(None);
    };
    if let Some(why) = gal_pay(g, p, m, 3, "", "Lin Sivvi")? {
        return Ok(Some(why));
    }
    let c = cs[k];
    crate::glog!(g, "  {} activates Lin Sivvi: {} to the bottom of the library", pname(g, p), cname(g, c));
    let what = format!("put {} on the bottom of the library", cname(g, c));
    crate::engine::stack::ability_run_w(g, p, Some(m), None, &what, None, None, 0.0, |g, is_copy| {
        let mut c = c;
        if is_copy {
            // "you may choose a new target for the copy"
            let gy = g.player(p).gy.clone();
            let mut cs = crate::impls::galadriel::rebel_cards(g, p, &gy, 99);
            cs.extend(gy.iter().copied().filter(|&c| !g.db.get(c).perm && g.db.get(c).has_subtype("rebel")));
            let labels: Vec<String> = cs.iter().map(|&c| cname(g, c)).collect();
            let prompt = "The copy of Lin Sivvi's ability: put which Rebel card from your graveyard on the bottom?";
            if let Some(j) = choices::choose(g, p, "target", prompt, &labels, Some("keep the target"), None)? {
                c = cs[j];
            }
        }
        let pl = g.player_mut(p);
        if let Some(i) = pl.gy.iter().position(|&x| x == c) {
            pl.gy.remove(i);
            pl.library.insert(0, c);
        }
        Ok(())
    })?;
    Ok(None)
}

/// Ramosian Revivalist: {6}, {T}: return TARGET Rebel permanent card with mana value 5 or less from your graveyard to
/// the battlefield. The target is chosen first (a cancelled choice costs nothing); the card comes back when the ability
/// resolves, if it is still there. (The AI fixes its target on activation too: `galadriel::revivalist_go`.)
fn revivalist(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if let Some(why) = creature_tap_ok(g, m) {
        return Ok(Some(why));
    }
    let gy = g.player(p).gy.clone();
    let cs = crate::impls::galadriel::rebel_cards(g, p, &gy, 5);
    if cs.is_empty() {
        return Ok(Some("There is no Rebel permanent card with mana value 5 or less in your graveyard.".into()));
    }
    let labels: Vec<String> = cs.iter().map(|&c| format!("{} (mana value {})", cname(g, c), g.db.get(c).cmc)).collect();
    let Some(k) = pick(g, p, "target", "Ramosian Revivalist: return which Rebel permanent card?", &labels)? else {
        return Ok(None);
    };
    let c = cs[k];
    if let Some(why) = gal_pay(g, p, m, 6, "", "Ramosian Revivalist")? {
        return Ok(Some(why));
    }
    g.perm_mut(m).tapped = true;
    crate::glog!(g, "  {} activates Ramosian Revivalist: {} returns", pname(g, p), cname(g, c));
    let what = format!("return {} to the battlefield", cname(g, c));
    crate::engine::stack::ability_run_w(g, p, Some(m), None, &what, None, None, 0.0, |g, is_copy| {
        let mut c = c;
        if is_copy {
            // "you may choose a new target for the copy"
            let gy = g.player(p).gy.clone();
            let cs = crate::impls::galadriel::rebel_cards(g, p, &gy, 5);
            let labels: Vec<String> =
                cs.iter().map(|&c| format!("{} (mana value {})", cname(g, c), g.db.get(c).cmc)).collect();
            let prompt = "The copy of Ramosian Revivalist's ability: return which Rebel permanent card?";
            if let Some(j) = choices::choose(g, p, "target", prompt, &labels, Some("keep the target"), None)? {
                c = cs[j];
            }
        }
        if let Some(i) = g.player(p).gy.iter().position(|&x| x == c) {
            g.player_mut(p).gy.remove(i);
            crate::glog!(g, "    Ramosian Revivalist puts {} onto the battlefield", cname(g, c));
            g.player_mut(p).stat("rebels_fetched", 1);
            crate::engine::zones::enter(g, p, c, crate::engine::zones::Enter::default())?;
        }
        Ok(())
    })?;
    Ok(None)
}

fn bringer(colour: char, word: &'static str) -> Vec<PermAbility> {
    let label = format!("{{T}}, sacrifice it: exile target {word} creature");
    vec![ability(label, move |g: &mut Game, p: PlayerId, m: PermId| {
        if let Some(why) = creature_tap_ok(g, m) {
            return Ok(Some(why));
        }
        let w = crate::cards::Colors::from_letters("W");
        let cre: Vec<PermId> = creatures(g, p, false)
            .into_iter()
            .filter(|&x| {
                crate::engine::values::colors_of(g, x).has(colour) && !crate::engine::values::protected_from(g, x, w)
            })
            .collect();
        if cre.is_empty() {
            return Ok(Some(format!("There is no {word} creature to target.")));
        }
        let prompt = format!("{}: exile which {word} creature?", pm_name(g, m));
        let Some(t) = pick_perm(g, p, "target", &prompt, &cre, Some("cancel"))? else { return Ok(None) };
        // the sacrifice is the cost; the exile is the ability's effect (a copy chooses another creature)
        g.perm_mut(m).tapped = true;
        let sname = pm_name(g, m);
        crate::glog!(g, "  {} sacrifices {}: exile {}", pname(g, p), sname, g.perm(t).name);
        crate::engine::zones::die(g, m, "sac")?;
        let cd = g.perm(m).cd.unwrap();
        let what = format!("exile {}", g.perm(t).name);
        let at = std::cell::Cell::new(t);
        crate::engine::stack::ability_run_w(
            g,
            p,
            None,
            Some(cd),
            &what,
            Some(6.0),
            crate::engine::stack::aim_cell(&at, crate::engine::stack::rule::among(&cre)),
            0.0,
            |g, is_copy| {
                let mut t = at.get();
                if is_copy {
                    let now: Vec<PermId> = cre.iter().copied().filter(|&x| g.perm(x).on_bf).collect();
                    let prompt = format!("The copy of {sname}'s ability: exile which {word} creature?");
                    if !now.is_empty()
                        && let Some(x) = pick_perm(g, p, "target", &prompt, &now, Some("keep the target"))?
                    {
                        t = x;
                    }
                }
                if g.perm(t).on_bf && !crate::engine::values::untargetable(g, t) {
                    crate::engine::removal::apply_removal(g, Some(p), t, "exile", None)?;
                }
                Ok(())
            },
        )?;
        Ok(None)
    })]
}

fn ballista(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if let Some(why) = creature_tap_ok(g, m) {
        return Ok(Some(why));
    }
    let w = crate::cards::Colors::from_letters("W");
    let mut fighting: Vec<PermId> = g.in_combat.clone();
    for &x in &g.blocking {
        if !fighting.contains(&x) {
            fighting.push(x);
        }
    }
    let cre: Vec<PermId> = fighting
        .into_iter()
        .filter(|&x| {
            g.perm(x).on_bf
                && g.player(g.perm(x).owner).perms.contains(&x)
                && !(g.perm(x).owner != p && crate::engine::values::untargetable(g, x))
                && !crate::engine::values::protected_from(g, x, w)
        })
        .collect();
    if cre.is_empty() {
        return Ok(Some("Ballista Squad needs an attacking or blocking creature to target.".into()));
    }
    let Some(t) = pick_perm(
        g,
        p,
        "target",
        "Ballista Squad: X damage to which attacking or blocking creature?",
        &cre,
        Some("cancel"),
    )?
    else {
        return Ok(None);
    };
    let Some(x) = pick_x(g, p, "Ballista Squad (plus {W})", 0)? else { return Ok(None) };
    if let Some(why) = gal_pay(g, p, m, x, "W", "Ballista Squad")? {
        return Ok(Some(why));
    }
    g.perm_mut(m).tapped = true;
    let tn = g.perm(t).name;
    crate::glog!(g, "  {} activates Ballista Squad: {} damage to {}", pname(g, p), x, tn);
    let what = format!("{x} damage to {tn}");
    let at = std::cell::Cell::new(t);
    crate::engine::stack::ability_run_w(
        g,
        p,
        Some(m),
        None,
        &what,
        None,
        crate::engine::stack::aim_cell(&at, crate::engine::stack::rule::among(&cre)),
        0.0,
        |g, is_copy| {
            let mut t = at.get();
            if is_copy {
                // "you may choose a new target for the copy"
                let now: Vec<PermId> = cre.iter().copied().filter(|&y| g.perm(y).on_bf).collect();
                let prompt = "The copy of Ballista Squad's ability: damage to which attacking or blocking creature?";
                if !now.is_empty()
                    && let Some(y) = pick_perm(g, p, "target", prompt, &now, Some("keep the target"))?
                {
                    t = y;
                }
            }
            let tn = g.perm(t).name;
            if g.player(g.perm(t).owner).perms.contains(&t) {
                if crate::engine::life::removal_damage(g, p, Some(m), t, x as i32, None)? > 0 && g.perm(t).on_bf {
                    crate::glog!(g, "    {} survives", tn);
                }
            }
            Ok(())
        },
    )?;
    Ok(None)
}

fn tapper(gn: u32, pips: &'static str, tough: i32, label: &'static str) -> Vec<PermAbility> {
    vec![ability(label, move |g: &mut Game, p: PlayerId, m: PermId| {
        if let Some(why) = creature_tap_ok(g, m) {
            return Ok(Some(why));
        }
        let cre: Vec<PermId> =
            creatures(g, p, false).into_iter().filter(|&x| crate::engine::values::etgh(g, x) <= tough).collect();
        if cre.is_empty() {
            return Ok(Some("There is no creature it can tap.".into()));
        }
        let nm = pm_name(g, m);
        let Some(t) = pick_perm(g, p, "target", &format!("{nm}: tap which creature?"), &cre, Some("cancel"))? else {
            return Ok(None);
        };
        if let Some(why) = gal_pay(g, p, m, gn, pips, &nm)? {
            return Ok(Some(why));
        }
        g.perm_mut(m).tapped = true;
        let tn = g.perm(t).name;
        crate::glog!(g, "  {} activates {}: tap {}", pname(g, p), nm, tn);
        let at = std::cell::Cell::new(t);
        crate::engine::stack::ability_run_w(
            g,
            p,
            Some(m),
            None,
            &format!("tap {tn}"),
            None,
            crate::engine::stack::aim_cell(&at, crate::engine::stack::rule::among(&cre)),
            0.0,
            |g, is_copy| {
                let mut t = at.get();
                if is_copy {
                    // "you may choose a new target for the copy"
                    let now: Vec<PermId> = cre.iter().copied().filter(|&y| g.perm(y).on_bf).collect();
                    let prompt = format!("The copy of {nm}'s ability: tap which creature?");
                    if !now.is_empty()
                        && let Some(y) = pick_perm(g, p, "target", &prompt, &now, Some("keep the target"))?
                    {
                        t = y;
                    }
                }
                if g.player(g.perm(t).owner).perms.contains(&t) {
                    g.perm_mut(t).tapped = true;
                }
                Ok(())
            },
        )?;
        Ok(None)
    })]
}

fn maskwood(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if let Some(why) = tapped(g, m, None).or_else(|| cost(g, p, 3, "", "Maskwood Nexus")) {
        return Ok(Some(why));
    }
    if let Some(why) = super::mana::pay_from_pool(g, p, 3, "") {
        return Ok(Some(why));
    }
    g.perm_mut(m).tapped = true;
    crate::glog!(g, "  {} activates Maskwood Nexus", pname(g, p));
    crate::engine::stack::ability_run(g, p, Some(m), None, "a 2/2 Shapeshifter with changeling", None, None, |g| {
        crate::impls::galadriel::shapeshifter(g, p).map(|_| ())
    })?;
    Ok(None)
}

fn mirror(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    let Some(x) = pick_x(g, p, "Mirror Entity", 0)? else { return Ok(None) };
    if let Some(why) = gal_pay(g, p, m, x, "", "Mirror Entity")? {
        return Ok(Some(why));
    }
    crate::glog!(g, "  {} activates Mirror Entity, X = {}", pname(g, p), x);
    let what = format!("your creatures become {x}/{x}");
    crate::engine::stack::ability_run(g, p, Some(m), None, &what, None, None, |g| {
        crate::impls::galadriel::mirror(g, p, x as i32).map(|_| ())
    })?;
    Ok(None)
}

fn elspeth_plus(_g: &mut Game, p: PlayerId, _m: PermId) -> Res<Ready> {
    go(move |g| {
        let mut spec = crate::engine::zones::Tokens::new(3, 1);
        spec.color = Some(crate::cards::Colors::from_letters("W"));
        spec.types = vec!["soldier"];
        crate::engine::zones::make_tokens(g, p, spec)?;
        Ok(())
    })
}

fn elspeth_minus3(_g: &mut Game, _p: PlayerId, _m: PermId) -> Res<Ready> {
    go(|g| {
        for q in g.players.iter().map(|q| q.id).collect::<Vec<_>>() {
            for x in g.player(q).perms.clone() {
                if g.is_creature(x) && !g.perm(x).phased && crate::engine::values::epow(g, x) >= 4 {
                    crate::engine::zones::die(g, x, "destroy")?;
                }
            }
        }
        Ok(())
    })
}

fn theorist_plus(_g: &mut Game, p: PlayerId, _m: PermId) -> Res<Ready> {
    go(move |g| {
        let mut spec = crate::engine::zones::Tokens::new(1, 1);
        spec.color = Some(crate::cards::Colors::from_letters("U"));
        spec.types = vec!["illusion"];
        crate::engine::zones::make_tokens(g, p, spec)?;
        Ok(())
    })
}

/// -2: the person picks up to one artifact or creature of each opponent (targets are chosen before the loyalty is paid)
fn theorist_minus2(g: &mut Game, p: PlayerId, m: PermId) -> Res<Ready> {
    let mut targets = vec![];
    for q in g.opps(p).collect::<Vec<_>>() {
        let cands = crate::impls::common::theorist_cands(g, p, m, q);
        if cands.is_empty() {
            continue;
        }
        let prompt =
            format!("The Theorist, Jace Beleren -2: return which of {}'s artifacts or creatures to hand?", pname(g, q));
        if let Some(t) = pick_perm(g, p, "target", &prompt, &cands, Some("no target"))? {
            targets.push(t);
        }
    }
    let legal = move |g: &Game, n: PermId| {
        crate::impls::common::theorist_legal(g, p, crate::engine::values::colors_of(g, m), n)
    };
    let targets = targets.into_iter().map(Target::Perm).collect();
    // (only the targets still legal as the ability resolves: CR 608.2b; each stays "that player"'s)
    let ready = go_at(targets, false, legal, move |g, ts| {
        let ts: Vec<PermId> = perms_of(ts)
            .into_iter()
            .filter(|&t| crate::impls::common::aim_number(g, t).is_none_or(|k| k == i32::from(g.perm(t).owner.0)))
            .collect();
        crate::engine::damage::targeted(g, p, &ts, |g| {
            for &t in &ts {
                if g.perm(t).on_bf {
                    crate::engine::removal::apply_removal(g, Some(p), t, "bounce", None)?;
                }
            }
            Ok(())
        })?;
        Ok(())
    })?;
    Ok(match ready {
        Ready::At(t, mut rule, f) => {
            rule.numbered = Some(std::sync::Arc::new(|g: &Game, k: i32, m| i32::from(g.perm(m).owner.0) == k));
            Ready::At(t, rule, f)
        }
        other => other,
    })
}

fn theorist_minus6(_g: &mut Game, p: PlayerId, _m: PermId) -> Res<Ready> {
    go(move |g| {
        crate::engine::zones::draw(g, p, 3, false)?;
        let x = crate::engine::values::hand_count(g, p) as i32;
        for m in crate::impls::common::theorist_creatures(g, p) {
            if g.perm(m).on_bf {
                crate::engine::repl::put_counters(g, p, m, x);
            }
        }
        Ok(())
    })
}

fn elspeth_minus7(_g: &mut Game, p: PlayerId, _m: PermId) -> Res<Ready> {
    go(move |g| {
        crate::impls::galadriel::elspeth_emblem(g, p);
        Ok(())
    })
}

fn turn_up(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if let Some(why) = cost(g, p, 0, "W", "turn Whipcorder face up") {
        return Ok(Some(why));
    }
    if let Some(why) = super::mana::pay_from_pool(g, p, 0, "W") {
        return Ok(Some(why));
    }
    crate::impls::galadriel::turn_face_up(g, p, m);
    Ok(None)
}

// ------------------------------------------------------------------ Necropotence (Zur's deck)
/// Necropotence's ability for a person: they pick how much life to pay (up to their life total: the cost is only life, so
/// an empty library does not stop it); `near_death::necro_activate` pays it, puts the ability on the stack and exiles the
/// cards face down until the next end step. Refused while their life total can't change (Teferi's Protection).
fn necro(g: &mut Game, p: PlayerId, _m: PermId) -> Res<Why> {
    if crate::engine::combat::blocked(g, p, "Necropotence") {
        return Ok(Some("Disruptor Flute names Necropotence: its ability can't be activated.".into()));
    }
    if crate::impls::near_death::necro_usable(g, p).is_none() {
        return Ok(Some("Necropotence's ability can't be activated.".into()));
    }
    if g.player(p).life_locked {
        return Ok(Some("Your life total can't change (Teferi's Protection): you can't pay life.".into()));
    }
    let most = g.player(p).life;
    if most < 1 {
        return Ok(Some("You have no life to pay with.".into()));
    }
    let labels: Vec<String> = (1..=most).map(|n| format!("pay {n} life")).collect();
    let prompt = format!(
        "Necropotence: pay how much life? (you have {}; the cards come to your hand at your next end step)",
        g.player(p).life
    );
    let Some(k) = pick(g, p, "choose", &prompt, &labels)? else { return Ok(None) };
    crate::impls::near_death::necro_activate(g, p, k as i32 + 1, false)?;
    Ok(None)
}

// ------------------------------------------------------------------ Y'shtola's deck (Esper Drain)
/// cards._own_hand: the cards in your hand (not the ones taken from opponents, which are in exile)
fn own_hand(g: &Game, p: PlayerId) -> Vec<CardId> {
    g.player(p).hand.iter().copied().filter(|c| !g.player(p).stolen.contains_key(c)).collect()
}

fn syphon_mage(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    let why = creature_tap_ok(g, m)
        .or_else(|| if own_hand(g, p).is_empty() { Some("You have no card in hand to discard.".into()) } else { None })
        .or_else(|| cost(g, p, 2, "B", "Urborg Syphon-Mage"));
    if why.is_some() {
        return Ok(why);
    }
    let cs = own_hand(g, p);
    let labels: Vec<String> = cs.iter().map(|&c| choices::card_label(g, c)).collect();
    let Some(k) = pick(g, p, "choose", "Urborg Syphon-Mage: discard which card?", &labels)? else { return Ok(None) };
    if let Some(why) = super::mana::pay_ability_from_pool(g, p, 2, "B")? {
        return Ok(Some(why));
    }
    g.perm_mut(m).tapped = true;
    crate::engine::zones::discard_cards(g, p, &[cs[k]])?;
    crate::impls::yshtola::syphon(g, p, m)?;
    Ok(None)
}

fn inheritance(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if let Some(why) = cost(g, p, 5, "B", "Ill-Gotten Inheritance") {
        return Ok(Some(why));
    }
    let opps = crate::engine::values::target_opponents(g, p, crate::cards::Colors::from_letters("B"));
    if opps.is_empty() {
        return Ok(Some("There is no opponent to target.".into()));
    }
    let labels: Vec<String> = opps.iter().map(|&q| format!("{} ({} life)", pname(g, q), g.player(q).life)).collect();
    let Some(k) = pick(g, p, "target", "Ill-Gotten Inheritance: 4 damage to which opponent?", &labels)? else {
        return Ok(None);
    };
    if let Some(why) = super::mana::pay_ability_from_pool(g, p, 5, "B")? {
        return Ok(Some(why));
    }
    crate::impls::yshtola::inheritance_sac(g, p, m, opps[k])?;
    Ok(None)
}

fn jesters_cap(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if let Some(why) = tapped(g, m, None).or_else(|| cost(g, p, 2, "", "Jester's Cap")) {
        return Ok(Some(why));
    }
    let ps: Vec<PlayerId> = g.players.iter().filter(|q| q.alive).map(|q| q.id).collect();
    let labels: Vec<String> =
        ps.iter().map(|&q| format!("{}{}", pname(g, q), if q == p { " (you)" } else { "" })).collect();
    let Some(k) = pick(g, p, "target", "Jester's Cap: search which player's library?", &labels)? else {
        return Ok(None);
    };
    if let Some(why) = super::mana::pay_from_pool(g, p, 2, "") {
        return Ok(Some(why));
    }
    crate::impls::yshtola::cap_use(g, p, m, ps[k])?;
    Ok(None)
}

fn narset_minus2(_g: &mut Game, _p: PlayerId, m: PermId) -> Res<Ready> {
    let p = _p;
    go(move |g| crate::impls::common::narset_dig(g, p, m))
}

/// the rest of cards.ABILITIES (the decks added later in cards.py)
fn more_abilities(g: &Game, p: PlayerId, m: PermId, nm: &str) -> Option<Vec<PermAbility>> {
    let _ = p;
    Some(match nm {
        "Azorius Guildmage" => guildmage(g),
        "The Eternal Wanderer" => walker(&[
            (1, "exile up to one target artifact or creature until its owner's next end step", wanderer_plus),
            (0, "create a 2/2 white Samurai with double strike", wanderer_zero),
            (-4, "each player keeps one creature and sacrifices the rest", wanderer_minus4),
        ]),
        "Niv-Mizzet, the Firemind" => vec![ability("{T}: draw a card", niv_draw)],
        "Ramosian Sergeant" => searcher(3, 2),
        "Ramosian Lieutenant" => searcher(4, 3),
        "Blightspeaker" => blightspeaker(),
        "Ramosian Captain" | "Defiant Vanguard" => searcher(5, 4),
        "Ramosian Commander" => searcher(6, 5),
        "Lin Sivvi, Defiant Hero" => vec![
            ability(
                "{X}, {T}: search for a Rebel permanent card with mana value X or less, put it onto the battlefield",
                lin_search,
            ),
            ability("{3}: put target Rebel card from your graveyard on the bottom of your library", lin_bottom),
        ],
        "Ramosian Revivalist" => vec![ability(
            "{6}, {T}: return a Rebel permanent card with mana value 5 or less from your graveyard to the battlefield",
            revivalist,
        )],
        "Lawbringer" => bringer('R', "red"),
        "Lightbringer" => bringer('B', "black"),
        "Ballista Squad" => vec![ability("{X}{W}, {T}: X damage to target attacking or blocking creature", ballista)],
        "Errant Doomsayers" => tapper(0, "", 2, "{T}: tap target creature with toughness 2 or less"),
        "Whipcorder" => {
            if crate::impls::galadriel::face_down(g.perm(m)) {
                vec![ability("turn it face up ({W})", turn_up)]
            } else {
                tapper(0, "W", 999, "{W}, {T}: tap target creature")
            }
        }
        "Maskwood Nexus" => vec![ability("{3}, {T}: a 2/2 blue Shapeshifter with changeling", maskwood)],
        "Mirror Entity" => vec![ability(
            "{X}: until end of turn, your creatures have base power and toughness X/X and gain all creature types",
            mirror,
        )],
        "Elspeth, Sun's Champion" => walker(&[
            (1, "create three 1/1 white Soldiers", elspeth_plus),
            (-3, "destroy all creatures with power 4 or greater", elspeth_minus3),
            (-7, "emblem: your creatures get +2/+2 and have flying", elspeth_minus7),
        ]),
        "The Theorist, Jace Beleren" => walker(&[
            (1, "create a 1/1 blue Illusion creature token", theorist_plus),
            (
                -2,
                "for each opponent, return up to one target artifact or creature that player controls to its owner's hand",
                theorist_minus2,
            ),
            (
                -6,
                "draw three cards, then put X +1/+1 counters on each creature you control (X = cards in hand)",
                theorist_minus6,
            ),
        ]),
        "Lion's Eye Diamond" => vec![ability(
            "discard your hand, sacrifice it: add three mana of any one colour (a mana ability, at instant speed)",
            super::thanos::led,
        )],
        "Underworld Breach" => return super::thanos::breach_abilities(g, p),
        "Necropotence" => vec![ability(
            "pay 1 life (any number of times): exile the top card of your library face down; put it into your hand at the beginning of your next end step",
            necro,
        )],
        "Urborg Syphon-Mage" => vec![ability(
            "{2}{B}, {T}, discard a card: each other player loses 2 life; you gain the life lost this way",
            syphon_mage,
        )],
        "Ill-Gotten Inheritance" => {
            vec![ability("{5}{B}, sacrifice it: 4 damage to target opponent; you gain 4 life", inheritance)]
        }
        "Jester's Cap" => vec![ability(
            "{2}, {T}, sacrifice it: search target player's library for three cards and exile them",
            jesters_cap,
        )],
        "Narset, Parter of Veils" => {
            walker(&[(-2, "look at the top four; take a noncreature, nonland card", narset_minus2)])
        }
        n @ ("Brass Squire" | "Peter Parker's Camera" | "Jaxis, the Troublemaker" | "Lathliss, Dragon Queen") => {
            return super::urdragon::abilities(n);
        }
        n @ ("Cryptbreaker" | "Bog Witch" | "Zombie Infestation" | "Tergrid's Lantern" | "Doom Whisperer") => {
            return super::gix::abilities(n);
        } // the Gix deck's outlets
        n => return super::gaps_c::abilities(g, p, m, n),
    })
}

/// A card with a `hand_options` hook (dash, evoke, transmute ...): the person may cast it normally or take one of the
/// hook's ways. The hook's ways only show once their cost can be paid from the person's pool.
fn cast_or_alt(g: &mut Game, p: PlayerId, c: CardId) -> Res<Why> {
    let alts = super::alt::hand_alts(g, p, c)?;
    if alts.is_empty() {
        return cast_normally(g, p, c);
    }
    // (a land is not cast: its hand abilities only)
    let normal = !g.db.get(c).land;
    let mut labels = vec![];
    if normal {
        labels.push(format!("cast {} normally", cname(g, c).split(" // ").next().unwrap_or("")));
    }
    labels.extend(alts.iter().map(|a| a.0.clone()));
    let Some(k) = pick(g, p, "choose", &format!("{}: which?", cname(g, c)), &labels)? else { return Ok(None) };
    if normal && k == 0 {
        return cast_normally(g, p, c);
    }
    let ways = vec![alts.into_iter().nth(k - usize::from(normal)).unwrap()];
    super::alt::pick_and_run(g, p, c, ways)
}

// ------------------------------------------------------------------ alternative costs the card code keeps for the AI
/// Everflowing Chalice: multikicker {2}; it enters with a charge counter per kick and taps for {C} per counter.
/// The person says how many kicks (the AI's `chalice` option caps it at three and judges the mana itself).
fn chalice_person(g: &mut Game, p: PlayerId, c: CardId) -> Res<Why> {
    if let Some(why) = legal::check_cast(g, p, c, "hand") {
        return Ok(Some(why));
    }
    let max = (g.player(p).pool.total() / 2).min(8);
    let labels: Vec<String> = (0..=max)
        .map(|k| match k {
            0 => "no kicks (it taps for nothing)".to_string(),
            1 => "kick it once ({2})".to_string(),
            _ => format!("kick it {k} times ({{{}}})", 2 * k),
        })
        .collect();
    let prompt = format!("{}: multikicker {{2}}: how many times?", cname(g, c));
    let Some(k) = pick(g, p, "choose", &prompt, &labels)? else { return Ok(None) };
    if !crate::impls::rules::chalice_go(g, p, crate::impls::partials::pack(c.0 as u32, k as u32))? {
        return Ok(Some(format!("Can't cast {} kicked {k} times with the mana in your pool.", cname(g, c))));
    }
    Ok(None)
}

/// Ragavan's dash {1}{R}: cast with haste, returned to its owner's hand at the beginning of the next end step.
fn ragavan_dash_person(g: &mut Game, p: PlayerId, c: CardId) -> Res<Why> {
    if let Some(why) = timing(g, p, c) {
        return Ok(Some(why));
    }
    let dash = crate::engine::mana::named_cost(g, p, c, 1, "R");
    if let Some(why) = super::mana::card_cost_problem(g, p, c, dash.generic(), dash.pips()) {
        return Ok(Some(format!("Can't dash {}. {why}", cname(g, c))));
    }
    crate::impls::rules2::ragavan_go(g, p, c.0 as i64)?;
    crate::engine::life::check_state(g)?;
    Ok(None)
}

/// Phyrexian Tower: {T}, sacrifice a creature: add {B}{B}. The person picks the creature (the AI only offers it when
/// a death payoff makes it worth it).
fn tower(_g: &Game) -> Vec<LandAbility> {
    vec![ability("{T}, sacrifice a creature: add {B}{B}", |g: &mut Game, p: PlayerId, l: PermId| {
        if let Some(why) = land_tapped(g, l, "Phyrexian Tower") {
            return Ok(Some(why));
        }
        let cre = my_creatures(g, p);
        if cre.is_empty() {
            return Ok(Some("Phyrexian Tower: you have no creature to sacrifice.".into()));
        }
        let labels: Vec<String> = cre.iter().map(|&m| legal::describe_target(g, p, Target::Perm(m))).collect();
        let Some(k) = pick(g, p, "choose", "Phyrexian Tower: sacrifice which creature?", &labels)? else {
            return Ok(None);
        };
        g.perm_mut(l).tapped = true;
        crate::glog!(g, "  {} sacrifices {} to Phyrexian Tower", pname(g, p), g.perm(cre[k]).name);
        crate::engine::zones::die(g, cre[k], "sac")?;
        g.player_mut(p).pool.add('B', 2);
        Ok(None)
    })]
}

/// Ghost Quarter: {T}, sacrifice: destroy target land; its controller may search for a basic land. The person picks
/// the land (the AI only offers it against a key land).
fn ghost_quarter(_g: &Game) -> Vec<LandAbility> {
    vec![ability(
        "{T}, sacrifice: destroy target land (its controller may search for a basic)",
        |g: &mut Game, p: PlayerId, l: PermId| {
            if let Some(why) = land_tapped(g, l, "Ghost Quarter") {
                return Ok(Some(why));
            }
            let tg: Vec<(PlayerId, PermId)> = g
                .players
                .iter()
                .filter(|q| q.alive)
                .flat_map(|q| q.lands.iter().map(move |&x| (q.id, x)))
                .filter(|&(_, x)| x != l)
                .collect();
            let labels: Vec<String> = tg
                .iter()
                .map(|&(q, x)| {
                    format!(
                        "{} ({})",
                        cname(g, g.perm(x).card()),
                        if q == p { "yours".to_string() } else { pname(g, q) }
                    )
                })
                .collect();
            let Some(k) = pick(g, p, "target", "Ghost Quarter: destroy which land?", &labels)? else {
                return Ok(None);
            };
            let arg = crate::impls::partials::pack(l.0, tg[k].1.0);
            crate::impls::lands::ld_land_go(g, p, arg)?;
            Ok(None)
        },
    )]
}

/// Otherworld Atlas: {T}: put a charge counter on it. {T}: each player draws a card for each charge counter on it.
fn atlas() -> Vec<PermAbility> {
    use crate::impls::sheoldred::atlas_go;
    vec![
        ability("{T}: put a charge counter on Otherworld Atlas", |g: &mut Game, p: PlayerId, m: PermId| {
            atlas_go(g, m, p, 0)?;
            Ok(None)
        }),
        ability(
            "{T}: each player draws a card for each charge counter on it",
            |g: &mut Game, p: PlayerId, m: PermId| {
                atlas_go(g, m, p, 1)?;
                crate::engine::life::check_state(g)?;
                Ok(None)
            },
        ),
    ]
}

/// Demonic Embrace from the graveyard: pay {1}{B}{B} (its mana cost), 3 life and discard a card; the person chooses the
/// discard (the AI's `embrace_go` picks). Where it goes is still chosen by the Aura's own code.
pub fn embrace_person(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    if !crate::engine::cast::castable(g, p, CardId(arg as u16), "gy") {
        return Ok(false); // asked before the mana or the life
    }
    let c = CardId(arg as u16);
    if !g.player(p).gy.contains(&c) || !crate::engine::mana::can_pay_life(g, p, 3) || g.player(p).hand.is_empty() {
        return Ok(false);
    }
    if !crate::engine::mana::can_pay_cast(g, p, c, 1, "BB") {
        return Ok(false);
    }
    let prompt = "Demonic Embrace: discard a card to cast it from your graveyard";
    let hand = g.player(p).hand.clone();
    let labels: Vec<String> = hand.iter().map(|&x| choices::card_label(g, x)).collect();
    let Some(k) = pick(g, p, "choose", prompt, &labels)? else { return Ok(true) };
    if !crate::engine::mana::pay_cast(g, p, c, 1, "BB")?.ok() {
        return Ok(false);
    }
    let spent = crate::engine::cast::take_mana_record(g, p);
    crate::engine::life::lose_life(g, p, 3, Some(p), "life", None)?;
    crate::engine::zones::discard_cards(g, p, &[hand[k]])?;
    crate::engine::cast::put_mana_record(g, spent);
    crate::engine::cast::cast_card(g, p, c, "escape", crate::state::Ctx::default())?;
    crate::impls::kefka::gy_left(g, p, 1)?;
    Ok(true)
}
