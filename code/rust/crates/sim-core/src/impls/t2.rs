//! Python's `cards/impl/t2.py`: the Tier 2 pool decks (Kaalia, Meren, Sythis, Brago, Lord Windgrace) and the staples
//! they share: the blink helpers (`blink`, `blink_value`, `flicker_worth`), `best_target_any` (Tier 3 and 4 cards use
//! it too), evoke and the monarch's Palace Jailer.

use super::common::{ExileText, WalkerAb, best_opp_creature, death_value, n_ench, oring_exile, oring_return};
use super::partials::{at_once, eot_kw, first_max, first_min, on, pack, remove_card, unpack};
use super::t1::count_type;
use crate::cards::{CardDb, Colors, Types};
use crate::engine::cast::castable;
use crate::engine::choice::{self, Slot, Spec, Tgt, TrigChoice};
use crate::engine::hooks::fire_trigger;
use crate::engine::life::{gain, lose_life, prevents_damage};
use crate::engine::mana::{can_pay, can_pay_phyrexian, can_pay_spell, cost_of, pay, pay_phyrexian, pay_spell};
use crate::engine::removal::apply_removal;
use crate::engine::repl;
use crate::engine::stack::{ability_window, may_target_window, trigger_window};
use crate::engine::turn::{crack_fetch, remove_land};
use crate::engine::tutors::{card_worth, shuffle_library};
use crate::engine::values::{epow, etgh, has_type, pval, threat, untargetable};
use crate::engine::zones::{
    Enter, Tokens, die, discard_cards, draw, enter, exiled_from_bf, land_ramp, leave, make_tokens, max_by, min_by,
    searchable,
};
use crate::flow::Res;
use crate::hooks::{Action, Assign, Call, Event, Opt, Registry, Src};
use crate::human::{choices, human_of};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{Ctx, DataKey, Game, PermData, Val};
use crate::sym::{Sym, intern};
use crate::tag::Tag;

// ------------------------------------------------------------------ helpers
fn owner(g: &Game, m: PermId) -> PlayerId {
    g.perm(m).owner
}

fn pname(g: &Game, p: PlayerId) -> Sym {
    g.player(p).name
}

/// cardimpl._eot: +dp/+dt until end of turn
fn eot(g: &mut Game, m: PermId, dp: i32, dt: i32) {
    let x = &mut g.perm_mut(m).eot_pt;
    *x = (x.0 + dp, x.1 + dt);
}

/// `p.stats[name] += 1`
fn stat(g: &mut Game, p: PlayerId, name: &str) {
    g.player_mut(p).stat(intern(name), 1);
}

/// the card's subtypes include s (Python's `s in c.subtypes`)
fn card_sub(g: &Game, c: CardId, s: &str) -> bool {
    g.db.get(c).has_subtype(s)
}

/// a permanent's card name ("" for a token without a card)
fn cname(g: &Game, m: PermId) -> &str {
    g.perm(m).cd.map_or("", |c| &g.db.get(c).name)
}

/// `c.bomb or c.pow`
fn bomb_or_pow(g: &Game, c: CardId) -> i32 {
    let d = g.db.get(c);
    if d.bomb != 0 { d.bomb } else { d.pow }
}

/// Python's `name in CI.HOOKS and 'etb' in CI.HOOKS[name]`: the card has an enters hook
fn has_etb_hook(g: &Game, c: CardId) -> bool {
    g.registry.get(c).is_some_and(|i| i.etb.is_some())
}

/// Python's `name in CI.HOOKS`: the card has code for some event
fn in_hooks(g: &Game, c: CardId) -> bool {
    g.registry.get(c).is_some_and(|i| i.live())
}

/// an activated ability of src for the AI's option list
fn ability(utility: f64, label: String, src: PermId, f: crate::hooks::AbilityFn, arg: i64) -> Opt {
    Opt { utility, label, act: Some(Action::Ability { src, f, arg }) }
}

/// a card play for the AI's option list (from hand)
fn plan(utility: f64, label: String, f: crate::hooks::PlanFn, arg: i64) -> Opt {
    Opt { utility, label, act: Some(Action::Plan { f, arg }) }
}

const NONE_ID: u32 = u32::MAX;

// ------------------------------------------------------------------ shared
/// t2.best_target_any: 'deals n damage to any target': kill the best creature it kills, else the most threatening
/// opponent's face.
pub fn best_target_any(g: &mut Game, p: PlayerId, n: i32) -> Res {
    best_target_any_by(g, p, n, None)
}

/// `best_target_any` for the damage of the permanent `src` (Terror of the Peaks, the Dragons): if it has lifelink, its
/// controller gains what it dealt
pub fn best_target_any_by(g: &mut Game, p: PlayerId, n: i32, src: Option<PermId>) -> Res {
    let by = choices::by(g, src);
    let dealt = best_target_any_dealt(g, p, n, src)?;
    if let Some((s, ll)) = by {
        crate::engine::life::lifelink(g, s, ll, dealt)?;
    }
    Ok(())
}

/// `best_target_any_by` without the gain: the damage the AI dealt, for a source whose several damages are one event
/// (Drakuseth). A person's damage is gained as it is dealt, and counts as 0 here.
fn best_target_any_dealt(g: &mut Game, p: PlayerId, n: i32, src: Option<PermId>) -> Res<i32> {
    if g.opps(p).next().is_none() {
        return Ok(0);
    }
    if human_of(g, p).is_some() {
        choices::deal_damage_batched_by(g, p, n, "Damage", "triggers", choices::by(g, src))?;
        return Ok(0);
    }
    let legal = choice::any_target(g, p, src);
    match any_target_pick_in(g, p, n, src, false, &|t| legal.contains(&t)) {
        Some(ch) => any_target_apply_ai(g, p, &ch, n, src),
        None => Ok(0),
    }
}

/// The AI's pick of "deals n damage to any target" (pure): the first opponent the damage kills, else the opposing creature
/// worth most that it kills (worth 3 or more), else the most threatening opponent's face. None: no opponent to hit.
pub fn any_target_pick(g: &Game, p: PlayerId, n: i32, by: Option<PermId>) -> Option<TrigChoice> {
    // the strict rule is new with T-tgt: it applies as a trigger goes on the stack (the choose pass) and once the flip is on.
    // Until then the no-response path chooses as each trigger resolves, exactly as `best_target_any_dealt` did, except
    // that the pick is a legal target of `by`'s damage (a player Leyline of Sanctity covers, a creature with protection
    // from the source's colour, are not named)
    let legal = choice::any_target(g, p, by);
    any_target_pick_in(g, p, n, by, g.ttgt_full || g.trig_choosing, &|t| legal.contains(&t))
}

/// `any_target_pick` with `strict` off: a seat already at 0 life or less is still named (the old rule: a source that deals
/// several damages in one event, Drakuseth, has no state-based actions between them). `strict`: a trigger of its own, so
/// the seat is out before it resolves and the batch's earlier triggers' damage counts against the targets.
///
/// `ok` says which targets may be named: the opponents and creatures it rejects are skipped, so a pick is never an illegal
/// one while a legal one exists (it changes no pick that was legal).
fn any_target_pick_in(
    g: &Game,
    p: PlayerId,
    n: i32,
    by: Option<PermId>,
    strict: bool,
    ok: &dyn Fn(Tgt) -> bool,
) -> Option<TrigChoice> {
    let all: Vec<PlayerId> = g.opps(p).collect();
    if all.is_empty() {
        return None;
    }
    let opps: Vec<PlayerId> = all.iter().copied().filter(|&q| ok(Tgt::Player(q))).collect();
    // the triggers of this batch chosen before this one (several tokens entering under Terror of the Peaks) already
    // aim at some targets: count their damage as n each, so the batch does not pile onto one that is already dead
    let pending = if strict { choice::pending_choices(g) } else { vec![] };
    let aimed = |t: Tgt| pending.iter().filter(|c| c.slot(0).any(|x| x == t)).count() as i32 * n;
    // (what is really dealt: multipliers, prevention and what keeps a player in count)
    let kills = |q: PlayerId, total: i32| crate::engine::life::damage_kills(g, Some(p), by, q, total);
    if let Some(&q) = opps.iter().find(|&&q| {
        let before = aimed(Tgt::Player(q));
        kills(q, before.saturating_add(n)) && (!strict || (g.player(q).life > 0 && !kills(q, before)))
    }) {
        return Some(TrigChoice::of_player(q));
    }
    let tg: Vec<PermId> = all
        .iter()
        .flat_map(|&q| g.player(q).perms.iter().copied())
        .filter(|&m| {
            g.is_creature(m)
                && !untargetable(g, m)
                && ok(Tgt::Perm(m))
                && etgh(g, m) <= n
                && (!strict || aimed(Tgt::Perm(m)) < etgh(g, m))
        })
        .collect();
    let live: Vec<PlayerId> =
        opps.iter().copied().filter(|&q| !strict || g.player(q).life - aimed(Tgt::Player(q)) > 0).collect();
    let spread = if live.is_empty() { &opps } else { &live };
    match max_by(&tg, |m| pval(g, m)) {
        Some(b) if pval(g, b) >= 3.0 => Some(TrigChoice::of_perm(b)),
        _ => match max_by(spread, |q| threat(g, p, q)) {
            Some(q) => Some(TrigChoice::of_player(q)),
            None => {
                // no opponent can be named (each is covered by Leyline of Sanctity or the like): the opposing creature
                // worth most that can be
                let cs: Vec<PermId> = all
                    .iter()
                    .flat_map(|&q| g.player(q).perms.iter().copied())
                    .filter(|&m| g.is_creature(m) && ok(Tgt::Perm(m)))
                    .collect();
                max_by(&cs, |m| pval(g, m)).map(TrigChoice::of_perm)
            }
        },
    }
}

/// the AI's damage to the target `ch` names (slot 0): the damage dealt (`Tgt::Perm`: removal damage; `Tgt::Player`: life loss)
pub fn any_target_apply_ai(g: &mut Game, p: PlayerId, ch: &TrigChoice, n: i32, src: Option<PermId>) -> Res<i32> {
    Ok(match ch.slot(0).next() {
        Some(Tgt::Perm(b)) => crate::engine::life::removal_damage(g, p, src, b, n, None)?,
        Some(Tgt::Player(q)) => crate::impls::noncombat_damage::dealing_from(g, src, |g| {
            crate::engine::life::lose_life_dealt(g, q, n, Some(p), "triggers", None)
        })?,
        _ => 0,
    })
}

/// "deals n damage to any target", as a triggered ability that chooses its target as it goes on the stack (CR 601.2c):
/// `trigger_window` with the choice. `n` is read as the ability resolves; the AI aims by its value now. `src` is the
/// trigger's source (the window), `by` the permanent that deals the damage (lifelink). A person's slot is `batched`:
/// they are asked once whether every trigger of a batch of tokens goes to the same target. `None`: nothing to do.
#[allow(clippy::too_many_arguments)]
pub fn any_target_window(
    g: &mut Game,
    p: PlayerId,
    src: Option<PermId>,
    by: Option<PermId>,
    name: &str,
    imp: Option<f64>,
    label: &str,
    n: &dyn Fn(&Game) -> i32,
    batched: bool,
) -> Res<Option<TrigChoice>> {
    let cands = |g: &Game| choice::any_target(g, p, by);
    let legal = |g: &Game, t: Tgt| choice::any_target_legal(g, p, by, t);
    let mut slot = Slot::one(label, &cands, &legal);
    if batched {
        slot = slot.batched();
    }
    let ai = |g: &Game| any_target_pick(g, p, n(g), by);
    crate::engine::stack::target_window(g, p, src, name, imp, &Spec::single(&slot), &ai)
}

/// the damage of an `any_target_window` choice, `n` from `by` (a source with lifelink gains what it dealt): a person's
/// damage goes through `apply_damage_by`, the AI's through removal and life loss
pub fn any_target_apply(g: &mut Game, p: PlayerId, ch: &TrigChoice, n: i32, by: Option<PermId>) -> Res {
    if n <= 0 {
        return Ok(());
    }
    let lifelink = choices::by(g, by);
    if human_of(g, p).is_some() {
        let t = match ch.slot(0).next() {
            Some(Tgt::Perm(m)) => crate::human::Target::Perm(m),
            Some(Tgt::Player(q)) => crate::human::Target::Player(q),
            _ => return Ok(()),
        };
        return choices::apply_damage_by(g, p, t, n, "Damage", "triggers", lifelink).map(|_| ());
    }
    let dealt = any_target_apply_ai(g, p, ch, n, by)?;
    if let Some((s, ll)) = lifelink {
        crate::engine::life::lifelink(g, s, ll, dealt)?;
    }
    Ok(())
}

/// how deep a chain of blinks nests before it stops: three for the AI (a chain is a combo, not a loop, here); a person
/// chooses every link, so theirs may run on (and the end is logged)
const PERSON_BLINK_DEPTH: u32 = 10;

/// t2.blink: exile m and return it under its owner's control (ETBs again, untapped, summoning sick); the permanent
/// it came back as, None if it didn't (a token, or a blink chain at its depth limit: those are combos, not loops here)
pub fn blink(g: &mut Game, p: PlayerId, m: PermId) -> Res<Option<PermId>> {
    blink_to(g, p, m, false)
}

/// the cards whose text returns what they exile under YOUR control: a stolen permanent stays with the thief
pub const RETURNS_YOURS: [&str; 5] =
    ["Cloudshift", "Conjurer's Closet", "Deadeye Navigator", "Ghostly Flicker", "Restoration Angel"];

/// `blink` by a card of p's: back under p's control when it says "under your control" (`yours`), else its owner's
pub fn blink_to(g: &mut Game, p: PlayerId, m: PermId, yours: bool) -> Res<Option<PermId>> {
    let x = g.perm(m);
    if x.token && x.on_bf {
        crate::glog!(g, "    {} (a token) is exiled for good", x.name);
        crate::engine::zones::exile_perm(g, m)?;
        return Ok(None);
    }
    if x.cd.is_none() || !x.on_bf {
        return Ok(None);
    }
    let cap = if crate::human::is_human(g, p) { PERSON_BLINK_DEPTH } else { 3 };
    if g.blink_depth >= cap {
        crate::glog!(g, "    {} is not blinked: the blink chain stops at {cap} links", g.perm(m).name);
        return Ok(None);
    }
    g.blink_depth += 1;
    let r = blink_inner(g, p, m, yours);
    g.blink_depth -= 1;
    r.map(Some)
}

/// t2._blink: the card goes out of the battlefield and comes back as a new object. A land is listed apart from the
/// permanents (`remove_land` takes it out); what comes back is decided by the card: a land card enters as a land
/// (`land_enters`), any other as a permanent, so a double-faced land card (Witch-Blessed Meadow) returns front face up.
fn blink_inner(g: &mut Game, p: PlayerId, m: PermId, yours: bool) -> Res<PermId> {
    let (cd, orig, cmd) = (g.perm(m).cd.unwrap(), g.perm(m).orig, g.perm(m).is_cmd);
    let under = if yours { p } else { orig };
    super::yoshimaru_p7::leave_battlefield(g, m)?;
    crate::impls::bulk_white::note_exile(g, m); // Ennis: a card was put into exile (a token is skipped)
    let n = if g.db.get(cd).land {
        super::yoshimaru_p7::land_enters(g, under, cd)?
    } else {
        enter(g, under, cd, Enter { orig: Some(orig), ..Enter::default() })?
    };
    g.perm_mut(n).orig = orig;
    g.perm_mut(n).is_cmd = cmd;
    // (a land has no entry number, so no leaves-the-battlefield listener hears a blinked land: they are all about
    // creatures)
    exiled_from_bf(g, m, Some(n))?;
    crate::glog!(g, "    {} is blinked", g.db.get(cd).name);
    Ok(n)
}

/// t2.blink_value: how much exiling and returning is worth for p's permanent m. A permanent owned by another player
/// is worth nothing: it returns under its owner's control
pub fn blink_value(g: &Game, p: PlayerId, m: PermId) -> i32 {
    if g.perm(m).orig != p {
        return 0;
    }
    etb_again_value(g, p, m)
}

/// `blink_value` for a blink "under your control": another player's permanent comes back p's own to keep, so one
/// borrowed until end of turn is worth its whole value too
pub fn blink_value_yours(g: &Game, p: PlayerId, m: PermId) -> i32 {
    if g.perm(m).orig == p {
        return blink_value(g, p, m);
    }
    let kept = if g.player(p).borrowed.contains(&m) { pval(g, m).round() as i32 } else { 0 };
    etb_again_value(g, p, m) + kept
}

/// what m entering again is worth (a copy of it enters; a copy of its enters trigger)
pub(crate) fn etb_again_value(g: &Game, p: PlayerId, m: PermId) -> i32 {
    if let Some(v) = crate::impls::karn_gilded::reenter_now(g, p, m) {
        return v.round() as i32; // Karn, Gilded Guardian: his draw, with the decking and hand-size guards
    }
    if crate::impls::garland::is_my_garland(g, m) {
        return crate::impls::garland::recrown_value(g, p).round() as i32;
    }
    let x = g.perm(m);
    let Some(cd) = x.cd else { return 0 };
    if x.token || x.is_cmd {
        return 0;
    }
    let mut v = crate::dsl::etb_value(g, cd);
    if has_etb_hook(g, cd) {
        v += 3;
    }
    if ["Oblivion Ring", "Banishing Light", "Detention Sphere", "Cast Out", "Journey to Nowhere"]
        .contains(&&*g.db.get(cd).name)
    {
        v = 0;
    }
    // Reaper King: a Scarecrow entering again makes it destroy a permanent
    v + crate::impls::karn_gilded_cards::reaper_king_bonus_perm(g, p, m).round() as i32
}

/// t2.flicker_worth: what flickering p's creature m is worth to p's AI: Sephiroth's values its own (mine.flicker_worth:
/// the commander Atraxa, Summon: Bahamut's restart, counters and Equipment lost); outside decks use blink_value
pub fn flicker_worth(g: &Game, p: PlayerId, m: PermId) -> f64 {
    if g.player(p).key == "seph" {
        return crate::cardcode::seph_flicker_worth(g, p, m);
    }
    blink_value(g, p, m) as f64
}

/// `flicker_worth` for the card `by`
pub fn flicker_worth_by(g: &Game, p: PlayerId, m: PermId, by: &str) -> f64 {
    if g.perm(m).orig != p && RETURNS_YOURS.contains(&by) {
        return blink_value_yours(g, p, m) as f64;
    }
    flicker_worth(g, p, m)
}

/// the person picks what to flicker from `cands` (or nothing) and it is blinked (a token is exiled for good)
pub(crate) fn flicker_choice(g: &mut Game, src: PermId, p: PlayerId, mut cands: Vec<PermId>) -> Res {
    cands.retain(|&m| on(g, p, m));
    if cands.is_empty() {
        return Ok(());
    }
    let labels: Vec<String> =
        cands.iter().map(|&m| crate::human::legal::describe_target(g, p, crate::human::Target::Perm(m))).collect();
    let prompt = format!("{}: exile one of your permanents, then return it?", cname(g, src));
    let Some(k) = crate::human::choices::choose(g, p, "target", &prompt, &labels, Some("no"), None)? else {
        return Ok(());
    };
    crate::human::cards::blink(g, p, cands[k])
}

/// t2.end_step_flicker: Soulherder, Conjurer's Closet, Teleportation Circle: at the beginning of your end step, you
/// may exile a creature you control, then return it: the one with the best enters-the-battlefield effect. rocks
/// (Teleportation Circle, which takes an artifact too): with no creature worth it, a tapped mana rock, which comes
/// back untapped for the opponents' turns
pub fn end_step_flicker(g: &mut Game, src: PermId, p: PlayerId, other: bool, rocks: bool) -> Res {
    if p != owner(g, src) {
        return Ok(());
    }
    let sname = cname(g, src).to_string();
    let yours = RETURNS_YOURS.contains(&sname.as_str());
    let human = crate::human::is_human(g, p);
    // every legal target (the Circle's also an artifact)
    let all = |g: &Game| -> Vec<PermId> {
        g.player(p)
            .perms
            .iter()
            .copied()
            .filter(|&m| {
                (m != src || !other)
                    && !g.perm(m).phased
                    && (g.is_creature(m) || (rocks && crate::engine::values::ptypes(g, m).has(Types::ARTIFACT)))
                    && !crate::engine::values::protected_from(g, m, crate::engine::values::colors_of(g, src))
            })
            .collect()
    };
    // the AI's: a creature worth blinking, else (the Circle) a tapped mana rock
    let worth = |g: &Game| -> Vec<PermId> {
        let creatures: Vec<PermId> =
            all(g).into_iter().filter(|&m| g.is_creature(m) && flicker_worth_by(g, p, m, &sname) > 0.0).collect();
        if !creatures.is_empty() || !rocks {
            return creatures;
        }
        all(g)
            .into_iter()
            .filter(|&m| {
                let x = g.perm(m);
                !x.token
                    && x.orig == p
                    && x.tapped
                    && x.cd.is_some_and(|c| {
                        let d = g.db.get(c);
                        d.tags.str(Tag::Rock).is_some() && !d.land
                    })
            })
            .collect()
    };
    let cands = |g: &Game| all(g).into_iter().map(Tgt::Perm).collect::<Vec<_>>();
    let legal = |g: &Game, t: Tgt| cands(g).contains(&t);
    let label = format!("{sname}: exile one of your permanents, then return it?");
    let slot = Slot::one(&label, &cands, &legal);
    let ai = |g: &Game| {
        let cs = worth(g);
        let best = max_by(&cs, |m| if g.is_creature(m) { flicker_worth_by(g, p, m, &sname) } else { pval(g, m) });
        Some(best.map_or_else(TrigChoice::none, |m| TrigChoice::of(Tgt::Perm(m))))
    };
    let mut what = "blink a creature";
    if !human {
        stat(g, p, &format!("flicker_chance {sname}"));
        let cs = worth(g);
        let Some(&first) = cs.first() else { return Ok(()) };
        if !g.is_creature(first) {
            what = "blink a mana rock";
        }
    }
    let may = format!("{sname}: exile it, then return it?");
    let spec = Spec::single(&slot);
    let Some(ch) = may_target_window(g, p, Some(src), what, None, &spec, &ai, &may)? else { return Ok(()) };
    let Some(m) = ch.perm(0).filter(|&m| on(g, p, m)) else { return Ok(()) };
    if human {
        return crate::human::cards::blink_to(g, p, m, yours);
    }
    stat(g, p, &format!("flicker {sname}"));
    stat(g, p, &format!("flicker {sname} -> {}", g.perm(m).name));
    blink_to(g, p, m, yours)?;
    Ok(())
}

// ======================================================== monarch, Palace Jailer
/// Palace Jailer: "When this creature enters, you become the monarch." and, as a second trigger of its own (a Stifle
/// on one leaves the other), "When this creature enters, exile target creature an opponent controls until an opponent
/// becomes the monarch."
fn jailer(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = owner(g, src);
    if trigger_window(g, o, Some(src), "become the monarch", Some(5.0))? {
        crate::cardcode::become_monarch(g, o)?;
    }
    jailer_exile(g, src, o)
}

/// the Jailer's second trigger: the target is mandatory for a person (any creature an opponent controls); the AI takes
/// its most valuable one when it is worth at least 1. The creature is linked to the game, not to the Jailer: it
/// returns when an opponent of its controller becomes the monarch (`jail_release`), whatever happened to the Jailer.
pub fn jailer_exile(g: &mut Game, src: PermId, o: PlayerId) -> Res {
    let human = crate::human::is_human(g, o);
    let targets =
        |g: &Game| super::yoshimaru_p7::targets_from(g, o, src, |g, x| g.perm(x).owner != o && g.is_creature(x));
    let wanted = |g: &Game| max_by(&targets(g), |m| pval(g, m)).filter(|&t| pval(g, t) >= 1.0);
    if if human { targets(g).is_empty() } else { wanted(g).is_none() } {
        return Ok(());
    }
    if !trigger_window(g, o, Some(src), "exile a creature until an opponent becomes the monarch", Some(5.0))? {
        return Ok(());
    }
    let t = if human {
        let cands = targets(g);
        crate::human::gaps_t2::pick_target(
            g,
            o,
            &cands,
            "Palace Jailer: exile which creature an opponent controls?",
            None,
        )?
    } else {
        wanted(g)
    };
    let Some(t) = t else { return Ok(()) };
    let src_cd = g.perm(src).cd;
    super::yoshimaru_p7::exile_target(g, o, t, src_cd)?;
    let x = g.perm(t);
    if !x.on_bf && !x.token {
        let (cd, orig) = (x.phys.or(x.cd).unwrap(), x.orig);
        if !g.player(orig).is_commander(cd) && g.player(orig).exile.contains(&cd) {
            let e = super::common::link_exiled(g, orig, cd, src);
            // the game keeps the link, not the Jailer: the object is not "until the Jailer leaves"
            if let Some((_, q, i)) = super::common::linked(g, &e) {
                g.player_mut(q).exile.obj_mut(i).until = None;
            }
            g.jailed.push((o, e));
        }
    }
    Ok(())
}

/// p became the monarch: what the Jailers exiled returns when p is an opponent of the Jailer's controller. The link
/// outlives the Jailer, and the controller's leaving the game (its opponents are still its opponents: CR 800.4i).
pub fn jail_release(g: &mut Game, p: PlayerId) -> Res {
    if g.jailed.is_empty() {
        return Ok(());
    }
    let (release, keep): (Vec<_>, Vec<_>) = std::mem::take(&mut g.jailed).into_iter().partition(|&(c, _)| c != p);
    g.jailed = keep;
    for (_, e) in release {
        let Some((cd, o, i)) = super::common::linked(g, &e) else { continue };
        if g.player(o).alive {
            g.player_mut(o).exile.remove(i);
            if g.db.get(cd).land {
                super::yoshimaru_p7::land_enters(g, o, cd)?;
            } else {
                enter(g, o, cd, Enter::default())?;
            }
            crate::glog!(g, "    {} returns to the battlefield", g.db.get(cd).name);
        }
    }
    Ok(())
}

// ======================================================== Brago and blink
/// combat damage: blink every nonland permanent with an ETB worth repeating (and tapped mana rocks)
fn brago(g: &mut Game, src: Src, _p: PlayerId, a: PermId, _d: PlayerId, _dmg: i32) -> Res {
    if a != src {
        return Ok(());
    }
    let o = owner(g, src);
    let ok = |g: &Game, m: PermId| {
        let x = g.perm(m);
        m != src
            && !x.token
            && x.orig == o // --- Tiers 1/2 (brago-meren): a stolen permanent (Agent of Treachery) would go home
            && x.cd.is_some_and(|c| !g.db.get(c).land)
            && (blink_value(g, o, m) > 0 || x.tapped && g.db.get(x.cd.unwrap()).tag(Tag::Rock))
    };
    if !g.player(o).perms.iter().any(|&m| ok(g, m)) {
        return Ok(());
    }
    if !trigger_window(g, o, Some(src), "blink nonland permanents", Some(4.0))? {
        return Ok(());
    }
    let ms: Vec<PermId> = g.player(o).perms.iter().copied().filter(|&m| ok(g, m)).collect();
    // --- Tiers 1/2 (brago-meren): they return together, so the triggers they cause wait for all of them (one batch
    // for Dour Port-Mage; a blinked Reality Acid picks its new host while the old one waits to be sacrificed)
    g.resolving += 1;
    let r = ms.into_iter().try_for_each(|m| blink(g, o, m).map(|_| ()));
    g.resolving -= 1;
    r?;
    if g.resolving == 0 && !g.trig_queue.is_empty() && !g.over {
        crate::engine::stack::flush_triggers(g)?;
    }
    Ok(())
}

/// end step: blink the best ETB creature; grows when creatures are exiled
fn soulherder(g: &mut Game, src: Src, p: PlayerId) -> Res {
    end_step_flicker(g, src, p, true, false)
}

fn soulherder_grow(g: &mut Game, src: Src, m: PermId) -> Res {
    let o = owner(g, src);
    if g.is_creature(m) && trigger_window(g, o, Some(src), "a +1/+1 counter", Some(1.0))? {
        repl::put_plus(g, src, 1);
    }
    Ok(())
}

/// end step: blink the best ETB creature
fn closet(g: &mut Game, src: Src, p: PlayerId) -> Res {
    end_step_flicker(g, src, p, false, false)
}

/// end step: blink the best ETB creature, else untap a tapped mana rock by blinking it
fn teleport_circle(g: &mut Game, src: Src, p: PlayerId) -> Res {
    end_step_flicker(g, src, p, false, true)
}

/// Whenever you cast a creature spell, exile up to one other target creature you control, then return that card to
/// the battlefield under its owner's control: the one with the best enter effect (the spell itself isn't on the
/// battlefield yet)
fn flickering_hound(g: &mut Game, src: Src, caster: PlayerId, c: CardId) -> Res {
    let p = owner(g, src);
    if caster != p || !g.db.get(c).creature || !on(g, p, src) || g.perm(src).phased {
        return Ok(());
    }
    stat(g, p, "flicker_chance Flickering Hound");
    if crate::human::is_human(g, p) {
        let cands: Vec<PermId> =
            g.player(p).perms.iter().copied().filter(|&m| m != src && g.is_creature(m) && !g.perm(m).phased).collect();
        if cands.is_empty() || !trigger_window(g, p, Some(src), "blink a creature", None)? {
            return Ok(());
        }
        return flicker_choice(g, src, p, cands);
    }
    let mut cands: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| m != src && g.is_creature(m) && flicker_worth(g, p, m) > 0.0)
        .collect();
    if cands.is_empty() || !trigger_window(g, p, Some(src), "blink a creature", None)? {
        return Ok(());
    }
    cands.retain(|&m| on(g, p, m));
    if cands.is_empty() {
        return Ok(());
    }
    let m = max_by(&cands, |m| flicker_worth(g, p, m)).unwrap();
    stat(g, p, "flicker Flickering Hound");
    stat(g, p, &format!("flicker Flickering Hound -> {}", g.perm(m).name));
    blink(g, p, m)?;
    Ok(())
}

/// t2._blink_option's costs and rule, by card: (generic, pips, other)
fn blink_option_spec(name: &str) -> (u32, &'static str, bool) {
    match name {
        "Eldrazi Displacer" => (3, "", true),
        _ => (1, "U", false), // Deadeye Navigator
    }
}

/// what the blink option of `name` finds in blinking m
fn option_value(g: &Game, p: PlayerId, m: PermId, name: &str) -> i32 {
    if RETURNS_YOURS.contains(&name) { blink_value_yours(g, p, m) } else { blink_value(g, p, m) }
}

/// t2._blink_option: pay to blink your best ETB creature (Deadeye Navigator; Eldrazi Displacer's is rules2's)
fn blink_option(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let name = cname(g, src).to_string();
    let (cg, cp, other) = blink_option_spec(&name);
    if post.is_none() && !can_pay(g, p, cg, cp, false) {
        return Ok(vec![]);
    }
    if !can_pay(g, p, cg, cp, false) {
        return Ok(vec![]);
    }
    let cands: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| g.is_creature(m) && (m != src || !other) && option_value(g, p, m, &name) >= 3)
        .collect();
    let Some(t) = max_by(&cands, |m| option_value(g, p, m, &name) as f64) else { return Ok(vec![]) };
    let label = format!("{name}: blink {}", g.perm(t).name);
    Ok(vec![ability(0.5 + 0.5 * option_value(g, p, t, &name) as f64, label, src, blink_option_go, t.0 as i64)])
}

fn blink_option_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let t = PermId(arg as u32);
    let (cg, cp, _) = blink_option_spec(cname(g, src));
    if !on(g, p, t) || !can_pay(g, p, cg, cp, false) {
        return Ok(false);
    }
    if !pay(g, p, cg, cp, false)?.ok() {
        return Ok(false);
    }
    let label = format!("blink {}", g.perm(t).name);
    let (_, _, other) = blink_option_spec(cname(g, src));
    let yours = RETURNS_YOURS.contains(&cname(g, src));
    let rule = crate::state::AimRule {
        ok: std::sync::Arc::new(move |g: &Game, n| crate::engine::stack::rule::yours(p)(g, n) && n != src),
        more: false,
        each: false,
        any: false,
        numbered: None,
    };
    let aimed = [crate::human::Target::Perm(t)];
    crate::engine::stack::ability_run_at(g, p, Some(src), None, &label, None, &aimed, rule, |g, ts, is_copy| {
        let Some(&crate::human::Target::Perm(mut t)) = ts.first() else { return Ok(()) };
        // a copy may take a new target: the person's choice
        if is_copy && crate::human::is_human(g, p) {
            let cs: Vec<PermId> = g
                .player(p)
                .perms
                .iter()
                .copied()
                .filter(|&m| g.is_creature(m) && (m != src || !other) && !g.perm(m).phased)
                .collect();
            let prompt = "The copy of the blink ability: blink which creature?";
            if let Some(x) = crate::human::cards::pick_perm(g, p, "target", prompt, &cs, Some("keep the target"))? {
                t = x;
            }
        }
        if on(g, p, t) {
            blink_to(g, p, t, yours)?;
        }
        Ok(())
    })?;
    Ok(true)
}

// ======================================================== Kaalia of the Vast
const ADD: [&str; 3] = ["angel", "demon", "dragon"];

fn kaalia_ok(g: &Game, c: CardId) -> bool {
    g.db.get(c).creature && ADD.iter().any(|t| card_sub(g, c, t))
}

/// attacks: best Angel/Demon/Dragon from hand onto the battlefield attacking (ETBs fire)
fn kaalia(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    if !atk.contains(&src) || owner(g, src) != p {
        return Ok(vec![]);
    }
    if !g.player(p).hand.iter().any(|&c| kaalia_ok(g, c)) {
        return Ok(vec![]);
    }
    if !trigger_window(g, p, Some(src), "put an Angel, Demon or Dragon onto the battlefield attacking", Some(5.0))? {
        return Ok(vec![]);
    }
    let cands: Vec<CardId> = g.player(p).hand.iter().copied().filter(|&c| kaalia_ok(g, c)).collect();
    let Some(c) = first_max(&cands, |c| {
        let d = g.db.get(c);
        (d.bomb, d.pow, d.cmc)
    }) else {
        return Ok(vec![]);
    };
    remove_card(&mut g.player_mut(p).hand, c);
    let m = enter(g, p, c, Enter::default())?;
    let x = g.perm_mut(m);
    x.tapped = true;
    x.sick = false;
    crate::glog!(g, "    Kaalia puts {} onto the battlefield attacking", g.db.get(c).name);
    stat(g, p, "kaalia_cheats");
    Ok(vec![m])
}

/// "Whenever another creature enters under your control, Terror of the Peaks deals damage equal to that creature's power
/// to any target." The target is chosen as the trigger goes on the stack and checked again as it resolves (CR 601.2c,
/// 608.2b); the damage is the creature's power as it resolves. A creature token is its own trigger
/// (`terror_tokens`), so each has its own target; a person is asked once whether all of a batch go to the same one. The
/// targeting life tax is ignored.
fn terror(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let o = crate::engine::hooks::trigger_controller(g, src);
    if m == src || owner(g, m) != o || !g.is_creature(m) || epow(g, m) <= 0 {
        return Ok(());
    }
    let name = format!("{} damage to any target", epow(g, m));
    let Some(ch) = any_target_window(
        g,
        o,
        Some(src),
        Some(src),
        &name,
        Some(5.0),
        &format!("Terror of the Peaks: deal {} damage to which target?", epow(g, m)),
        &|g| epow(g, m),
        true,
    )?
    else {
        return Ok(());
    };
    any_target_apply(g, o, &ch, epow(g, m), Some(src))?;
    Ok(())
}

/// Terror of the Peaks for tokens (Young Pyromancer, Talrand, Murmuring Mystic ...): they enter through `make_tokens`, which
/// fires `tokens_enter` instead of the creature `etb` hook; one trigger per token, queued like any creature entering
/// (`engine::hooks::queue_etb_per_token`), so each goes on the stack with its own target
fn terror_tokens(g: &mut Game, src: Src, p: PlayerId, toks: &[PermId]) -> Res {
    if p != owner(g, src) || !g.perm(src).on_bf {
        return Ok(());
    }
    crate::engine::hooks::queue_etb_per_token(g, src, p, toks)
}

// Dragon tokens enter through TokensEnter, rather than Etb (Lathliss and Utvara included).
fn valkas_tokens(g: &mut Game, src: Src, p: PlayerId, toks: &[PermId]) -> Res {
    if p != owner(g, src) || !g.perm(src).on_bf {
        return Ok(());
    }
    crate::engine::hooks::queue_etb_per_token(g, src, p, toks)
}

fn tempest_tokens(g: &mut Game, src: Src, p: PlayerId, toks: &[PermId]) -> Res {
    if p != owner(g, src) || !g.perm(src).on_bf {
        return Ok(());
    }
    crate::engine::hooks::queue_etb_per_token(g, src, p, toks)
}

/// Dragon ETB damage; firebreathing not used
fn valkas(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let o = owner(g, src);
    if owner(g, m) != o || !(m == src || has_type(g, m, "dragon")) {
        return Ok(());
    }
    // "it deals X damage": the Dragon that entered is the source; X is counted as it resolves
    let n = |g: &Game| count_type(g, o, "dragon", false);
    let label = "Scourge of Valkas: damage to which target?";
    let what = "damage to any target per Dragon";
    let ch = any_target_window(g, o, Some(src), Some(m), what, Some(5.0), label, &n, true)?;
    if let Some(ch) = ch {
        let x = n(g);
        any_target_apply(g, o, &ch, x, Some(m))?;
    }
    Ok(())
}

/// flying creatures gain haste; Dragons deal damage per Dragon
fn tempest(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let o = owner(g, src);
    if owner(g, m) != o || !g.is_creature(m) {
        return Ok(());
    }
    let fly = g.perm(m).fly || crate::dsl::has_kw(g, m, "flying");
    let drag = has_type(g, m, "dragon");
    if !(fly || drag) {
        return Ok(());
    }
    if !drag {
        if trigger_window(g, o, Some(src), "haste", Some(4.0))? {
            g.perm_mut(m).sick = false;
        }
        return Ok(());
    }
    // "it deals X damage": the Dragon that entered is the source; X is counted as it resolves
    let n = |g: &Game| count_type(g, o, "dragon", false);
    let label = "Dragon Tempest: damage to which target?";
    let what = "haste / damage per Dragon";
    let ch = any_target_window(g, o, Some(src), Some(m), what, Some(4.0), label, &n, true)?;
    if fly {
        g.perm_mut(m).sick = false;
    }
    if let Some(ch) = ch {
        let x = n(g);
        any_target_apply(g, o, &ch, x, Some(m))?;
    }
    Ok(())
}

/// 4 + 3 + 3 damage split by the any-target heuristic
fn drakuseth(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    if atk.contains(&src) && trigger_window(g, p, Some(src), "4, 3 and 3 damage to any targets", Some(6.0))? {
        drakuseth_damage(g, p, src)?;
    }
    Ok(vec![])
}

/// "4 damage to any target and 3 damage to each of up to two other targets": three different targets, chosen first;
/// one ability, so every ward is settled before any damage (CR 702.21a), and one source dealing all of it at once is
/// one damage event, one life gain (CR 702.15e)
fn drakuseth_damage(g: &mut Game, p: PlayerId, src: PermId) -> Res {
    if g.opps(p).next().is_none() {
        return Ok(());
    }
    let person = human_of(g, p).is_some();
    let lifelink = crate::engine::life::has_lifelink(g, src);
    let picks: Vec<(Tgt, i32)> =
        if person { drakuseth_person_picks(g, p, src)? } else { drakuseth_ai_picks(g, p, src) };
    let perms: Vec<PermId> = picks
        .iter()
        .filter_map(|x| match x.0 {
            Tgt::Perm(m) => Some(m),
            _ => None,
        })
        .collect();
    let mut dealt = 0i32;
    crate::engine::damage::targeted(g, p, &perms, |g| {
        for &(t, n) in &picks {
            if g.over {
                break;
            }
            let d = if person {
                let t = match t {
                    Tgt::Perm(m) => crate::human::Target::Perm(m),
                    Tgt::Player(q) => crate::human::Target::Player(q),
                    _ => continue,
                };
                choices::apply_damage_by(g, p, t, n, "Damage", "triggers", Some((src, false)))?
            } else {
                any_target_apply_ai(g, p, &TrigChoice::of(t), n, Some(src))?
            };
            dealt = dealt.saturating_add(d);
        }
        Ok(())
    })?;
    crate::engine::life::lifelink(g, src, lifelink, dealt)?;
    Ok(())
}

/// the AI's three targets, each by `any_target_pick_in` among those not yet named whose ward it pays on top of the
/// others'; an optional one is never a warded creature the damage would not kill
fn drakuseth_ai_picks(g: &Game, p: PlayerId, src: PermId) -> Vec<(Tgt, i32)> {
    let legal = choice::any_target(g, p, Some(src));
    let mut picks: Vec<(Tgt, i32)> = vec![];
    for (i, n) in [4, 3, 3].into_iter().enumerate() {
        let named: Vec<(PermId, usize)> = picks
            .iter()
            .filter_map(|x| match x.0 {
                Tgt::Perm(m) => Some((m, 0)),
                _ => None,
            })
            .collect();
        let ok = |t: Tgt| {
            if !legal.contains(&t) || picks.iter().any(|x| x.0 == t) {
                return false;
            }
            let Tgt::Perm(m) = t else { return true };
            if i > 0 && crate::engine::ward::has_ward(g, m) && (!g.is_creature(m) || etgh(g, m) > n) {
                return false;
            }
            let mut all = named.clone();
            all.push((m, 0));
            crate::engine::ward::ward_picks(g, p, &all, &[all.len()]).len() == all.len()
        };
        if let Some(t) = any_target_pick_in(g, p, n, Some(src), false, &ok).and_then(|ch| ch.slot(0).next()) {
            picks.push((t, n));
        }
    }
    picks
}

/// the person's targets: one for the 4 damage, then up to two others for 3 each
fn drakuseth_person_picks(g: &Game, p: PlayerId, src: PermId) -> Res<Vec<(Tgt, i32)>> {
    let mut left = choices::targets_by(g, p, choices::by(g, Some(src)));
    let mut picks: Vec<(Tgt, i32)> = vec![];
    for n in [4, 3, 3] {
        if left.is_empty() {
            break;
        }
        let labels: Vec<String> = left.iter().map(|&x| crate::human::legal::describe_target(g, p, x)).collect();
        let prompt = format!("Drakuseth: deal {n} damage to which target?");
        let none = (!picks.is_empty()).then_some("no more targets");
        let Some(k) = choices::choose(g, p, "target", &prompt, &labels, none, None)? else { break };
        picks.push((Tgt::from(left.remove(k)), n));
    }
    Ok(picks)
}

/// combat damage to a player: that much damage to each creature they control
fn balefire(g: &mut Game, src: Src, _p: PlayerId, a: PermId, d: PlayerId, dmg: i32) -> Res {
    if a == src {
        let o = owner(g, src);
        let label = format!("{dmg} damage to each creature {} controls", pname(g, d));
        if trigger_window(g, o, Some(src), &label, Some(6.0))? {
            let ll = crate::engine::life::has_lifelink(g, src);
            let hits: Vec<(PermId, i32)> =
                g.player(d).perms.iter().filter(|&&m| g.is_creature(m)).map(|&m| (m, dmg)).collect();
            let dealt = crate::engine::life::damage_creatures(g, o, Some(src), &hits)?;
            crate::engine::life::lifelink(g, src, ll, dealt)?;
        }
    }
    Ok(())
}

/// attacking alone unblocked sets life to 1; the attack-alone rule is not forced on the AI
fn moc(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], d: PlayerId, assign: &mut Assign) -> Res {
    if atk.contains(&src)
        && atk.len() == 1
        && !assign.iter().any(|&(a, _)| a == src)
        && g.player(d).life > 1
        && !prevents_damage(g, d, Some(p))
    {
        let label = format!("{}'s life total becomes 1", pname(g, d));
        if !trigger_window(g, p, Some(src), &label, Some(7.0))? || g.player(d).life <= 1 {
            return Ok(());
        }
        let n = g.player(d).life - 1;
        lose_life(g, d, n, Some(p), "triggers", Some(false))?; // "life total becomes 1": not damage
        let pw = epow(g, src);
        eot(g, src, -pw, 0);
    }
    Ok(())
}

/// landfall: exile a nonland permanent until it leaves
fn admonition(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p == owner(g, src) && trigger_window(g, p, Some(src), "exile a nonland permanent", Some(5.0))? && on(g, p, src) {
        oring_exile(g, src, p, |_, m| m != src, false, false, ExileText::UP_TO_ANY)?;
    }
    Ok(())
}

fn admonition_leave(g: &mut Game, src: Src, _m: PermId) -> Res {
    oring_return(g, src)
}

/// exiles up to three opposing creatures (graveyard targets not used); they return to hand when it leaves
fn serenity(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = owner(g, src);
    if !trigger_window(g, o, Some(src), "exile up to three creatures", Some(6.0))? || !on(g, o, src) {
        return Ok(());
    }
    let src_cd = g.perm(src).cd;
    let (targets, from_gy) = if crate::human::is_human(g, o) {
        serenity_person_picks(g, o, src)?
    } else {
        let mut ranked: Vec<(PermId, usize)> = g
            .opps(o)
            .flat_map(|q| g.player(q).perms.iter().copied())
            .filter(|&x| g.is_creature(x) && super::common::may_be_targeted(g, o, src, x) && pval(g, x) >= 2.0)
            .map(|x| (x, 0))
            .collect();
        ranked.sort_by(|a, b| pval(g, b.0).total_cmp(&pval(g, a.0)));
        (crate::engine::ward::ward_picks(g, o, &ranked, &[3]), vec![])
    };
    // one ability: every ward is settled before anything is exiled (CR 702.21a)
    crate::engine::damage::targeted(g, o, &targets, |g| {
        let mut entries = vec![];
        for &x in &targets {
            let xo = owner(g, x);
            apply_removal(g, Some(o), x, "exile", src_cd)?;
            let y = g.perm(x);
            if !on(g, xo, x) && !y.token && y.cd.is_some_and(|cd| g.player(y.orig).exile.contains(&cd)) {
                entries.push(super::common::link_exiled(g, y.orig, y.cd.unwrap(), src));
            }
        }
        for &(q, cd) in &from_gy {
            if remove_card(&mut g.player_mut(q).gy, cd) {
                g.player_mut(q).exile.push(cd);
                entries.push(super::common::link_exiled(g, q, cd, src));
            }
        }
        for entry in entries {
            let data = &mut g.perm_mut(src).data;
            match data.get_mut(DataKey::Serenity) {
                Some(Val::List(v)) => v.push(entry),
                _ => data.set(DataKey::Serenity, Val::List(vec![entry])),
            }
        }
        Ok(())
    })
}

/// "You may exile up to three other target creatures from the battlefield and/or creature cards from graveyards": the
/// person's picks, as (creatures on the battlefield, cards in graveyards)
#[allow(clippy::type_complexity)]
fn serenity_person_picks(g: &Game, p: PlayerId, src: PermId) -> Res<(Vec<PermId>, Vec<(PlayerId, CardId)>)> {
    let mut perms: Vec<PermId> = g
        .players
        .iter()
        .filter(|q| q.alive)
        .flat_map(|q| q.perms.iter().copied())
        .filter(|&x| x != src && g.is_creature(x) && super::common::may_be_targeted(g, p, src, x))
        .collect();
    let mut cards: Vec<(PlayerId, CardId)> = g
        .players
        .iter()
        .filter(|q| q.alive)
        .flat_map(|q| q.gy.iter().filter(|&&c| g.db.get(c).creature).map(move |&c| (q.id, c)))
        .collect();
    let (mut targets, mut from_gy) = (vec![], vec![]);
    for i in 1..=3 {
        if perms.is_empty() && cards.is_empty() {
            break;
        }
        let mut labels: Vec<String> =
            perms.iter().map(|&x| crate::human::legal::describe_target(g, p, crate::human::Target::Perm(x))).collect();
        labels.extend(cards.iter().map(|&(q, c)| format!("{} in {}'s graveyard", g.db.get(c).name, g.player(q).name)));
        let prompt = format!("Angel of Serenity: exile which creature or creature card? ({i} of 3)");
        let Some(k) = choices::choose(g, p, "target", &prompt, &labels, Some("no more targets"), None)? else {
            break;
        };
        if k < perms.len() {
            targets.push(perms.remove(k));
        } else {
            from_gy.push(cards.remove(k - perms.len()));
        }
    }
    Ok((targets, from_gy))
}
fn serenity_leave(g: &mut Game, src: Src, _m: PermId) -> Res {
    let Some(Val::List(v)) = g.perm(src).data.get(DataKey::Serenity).cloned() else { return Ok(()) };
    for e in v {
        if let Some((cd, q, i)) = super::common::linked(g, &e) {
            let pl = g.player_mut(q);
            pl.exile.remove(i);
            pl.hand.push(cd);
        }
    }
    Ok(())
}

/// flash, ETB indestructible; the transform is not modeled
fn avacyn(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let o = owner(g, src);
    if m == src && trigger_window(g, o, Some(src), "your creatures gain indestructible", Some(5.0))? {
        for x in g.player(o).perms.clone() {
            if g.is_creature(x) {
                eot_kw(g, x, "indestructible");
            }
        }
    }
    Ok(())
}

/// opponents can't gain life
fn despair_nolife(g: &Game, src: Src, p: PlayerId) -> bool {
    p != owner(g, src)
}

/// each end step: opponents lose life equal to the life they lost this turn
fn despair(g: &mut Game, src: Src, _p: PlayerId) -> Res {
    let st = g.turn_stamp();
    let o = owner(g, src);
    let lost = |g: &Game, q: PlayerId| g.player(q).lost_turn.is_some_and(|lt| lt.0 == st && lt.1 > 0);
    if !g.opps(o).any(|q| lost(g, q)) {
        return Ok(());
    }
    if !trigger_window(g, o, Some(src), "opponents lose life equal to life lost this turn", Some(5.0))? {
        return Ok(());
    }
    for q in g.opps(o).collect::<Vec<_>>() {
        if lost(g, q) {
            let n = g.player(q).lost_turn.unwrap().1;
            lose_life(g, q, n, Some(o), "drain", None)?;
        }
    }
    Ok(())
}

/// every spell costs its caster 2 life; the recast-for-life clause is ignored
fn liesa(g: &mut Game, src: Src, caster: PlayerId, _c: CardId) -> Res {
    let o = owner(g, src);
    if !trigger_window(g, o, Some(src), &format!("{} loses 2 life", pname(g, caster)), None)? {
        return Ok(());
    }
    lose_life(g, caster, 2, Some(if caster != o { o } else { caster }), "drain", None)
}

/// exerts for 4 damage to a creature every other attack
fn glorybringer(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    let turns = g.player(p).turns as i64;
    if !atk.contains(&src) || matches!(g.perm(src).data.get(DataKey::Exerted), Some(Val::Int(t)) if *t == turns - 1) {
        return Ok(vec![]);
    }
    let cands: Vec<PermId> = g
        .opps(p)
        .flat_map(|q| g.player(q).perms.iter().copied())
        .filter(|&m| g.is_creature(m) && !has_type(g, m, "dragon") && !untargetable(g, m) && etgh(g, m) <= 4)
        .collect();
    if let Some(best) = max_by(&cands, |m| pval(g, m))
        && pval(g, best) >= 2.0
    {
        let ok = trigger_window(g, p, Some(src), &format!("4 damage to {}", g.perm(best).name), Some(5.0))?;
        let mut data = PermData::default();
        data.set(DataKey::Exerted, Val::Int(turns));
        g.perm_mut(src).data = data;
        if ok && on(g, owner(g, best), best) {
            let cd = g.perm(src).cd;
            crate::engine::life::removal_damage(g, p, Some(src), best, 4, cd)?;
        }
    }
    Ok(vec![])
}

/// 1 damage to each opposing flier, tapping them
fn thundermaw(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = owner(g, src);
    if !trigger_window(g, o, Some(src), "1 damage to each opposing flier and tap them", Some(5.0))? {
        return Ok(());
    }
    let fliers: Vec<PermId> = g
        .opps(o)
        .flat_map(|q| g.player(q).perms.clone())
        .filter(|&x| !g.perm(x).phased && g.is_creature(x) && (g.perm(x).fly || crate::dsl::has_kw(g, x, "flying")))
        .collect();
    // "Tap them" is the same instruction's: they are tapped whether or not the damage kills
    for &x in &fliers {
        g.perm_mut(x).tapped = true;
    }
    let ll = crate::engine::life::has_lifelink(g, src);
    let hits: Vec<(PermId, i32)> = fliers.iter().map(|&x| (x, 1)).collect();
    let dealt = crate::engine::life::damage_creatures(g, o, Some(src), &hits)?;
    crate::engine::life::lifelink(g, src, ll, dealt)
}

/// mentor; +2/+0, trample and vigilance on the best attacker each combat
fn aurelia_ex(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p != owner(g, src) {
        return Ok(());
    }
    let ready = |g: &Game, m: PermId| g.is_creature(m) && !g.perm(m).noatk;
    if !g.player(p).perms.iter().any(|&m| ready(g, m)) {
        return Ok(());
    }
    if !trigger_window(g, p, Some(src), "a creature gets +2/+0, trample and vigilance", None)? {
        return Ok(());
    }
    let cr: Vec<PermId> = g.player(p).perms.iter().copied().filter(|&m| ready(g, m)).collect();
    if let Some(t) = first_max(&cr, |m| (g.perm(m).is_cmd, epow(g, m))) {
        eot(g, t, 2, 0);
        eot_kw(g, t, "trample");
        eot_kw(g, t, "vigilance");
    }
    Ok(())
}

/// upkeep: target player draws a card and loses 1 life. The AI picks itself (above 10 life); a person picks the player
fn bloodgift(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p != owner(g, src) {
        return Ok(());
    }
    // no "may": some player draws and loses 1 life. With no player it may target the ability is removed (CR 603.3d)
    let who = if crate::human::is_human(g, p) {
        let who = crate::engine::values::target_players(g, p, crate::cards::Colors::from_letters("B"));
        if who.is_empty() {
            return Ok(());
        }
        let labels: Vec<String> =
            who.iter().map(|&q| crate::human::legal::describe_target(g, p, crate::human::Target::Player(q))).collect();
        let k = choices::choose_one(
            g,
            p,
            "target",
            "Bloodgift Demon: target player draws a card and loses 1 life?",
            &labels,
        )?;
        who[k]
    } else {
        let Some(q) = bloodgift_target(g, p) else { return Ok(()) };
        q
    };
    if trigger_window(g, p, Some(src), "target player draws a card and loses 1 life", None)? {
        draw(g, who, 1, false)?;
        lose_life(g, who, 1, Some(p), "other", None)?;
    }
    Ok(())
}

/// whom the AI's Bloodgift Demon targets: an opponent it kills (1 life left, or no card to draw), else itself while it
/// has the card and the life to spare, else the opponent with the least life, else itself (None: nobody can be targeted)
fn bloodgift_target(g: &Game, p: PlayerId) -> Option<PlayerId> {
    let black = crate::cards::Colors::from_letters("B");
    let opps = crate::engine::values::target_opponents(g, p, black);
    let me = crate::engine::values::may_target_player(g, p, p, black).then_some(p);
    let dies = |q: PlayerId| {
        let x = g.player(q);
        !crate::impls::t0_giada::cant_lose(g, q)
            && (x.life <= 1 && !x.life_locked || x.library.is_empty() && crate::ai::guards::empty_is_loss(g, q))
    };
    if let Some(&q) = opps.iter().find(|&&q| dies(q)) {
        return Some(q);
    }
    if me.is_some() && g.player(p).life > 10 && crate::ai::guards::may_draw(g, p, 1) {
        return me;
    }
    opps.into_iter().min_by_key(|&q| g.player(q).life).or(me)
}

/// nonland cards to hand until one with MV < 4 (the exiled lands are skipped)
fn belzenlok(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = owner(g, src);
    if !trigger_window(g, o, Some(src), "put nonland cards into your hand", Some(4.0))? {
        return Ok(());
    }
    for _ in 0..4 {
        let Some(nl) = g.player(o).library.iter().rev().copied().find(|&c| !g.db.get(c).land) else { break };
        let pl = g.player_mut(o);
        remove_card(&mut pl.library, nl);
        pl.hand.push(nl);
        lose_life(g, o, 1, Some(o), "other", None)?;
        if g.db.get(nl).cmc < 4 {
            break;
        }
    }
    Ok(())
}

/// 4/4 Angel on 5+ life gained in a turn; the pump is not used
fn resplendent(g: &mut Game, src: Src, _p: PlayerId) -> Res {
    let o = owner(g, src);
    let st = g.turn_stamp();
    if g.player(o).gained_turn.is_some_and(|gt| gt.0 == st && gt.1 >= 5)
        && trigger_window(g, o, Some(src), "create a 4/4 Angel", None)?
    {
        let spec =
            Tokens { fly: true, color: Some(Colors::from_letters("W")), types: vec!["angel"], ..Tokens::new(1, 4) };
        make_tokens(g, o, spec)?;
    }
    Ok(())
}

// ======================================================== Lord Windgrace (lands)
/// +2: discard a card (a land when it pays), draw one (two for a land)
fn wg_plus(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    if g.player(p).hand.is_empty() {
        return draw(g, p, 1, false);
    }
    let hand = g.player(p).hand.clone();
    let lands: Vec<CardId> = hand.iter().copied().filter(|&c| g.db.get(c).land).collect();
    let c = if !lands.is_empty()
        && (lands.len() >= 2 || g.player(p).gy.iter().any(|&x| g.db.get(x).land) || g.player(p).lands.len() >= 5)
    {
        lands[0]
    } else {
        min_by(&hand, |c| card_worth(g, p, c, false)).unwrap()
    };
    discard_cards(g, p, &[c])?;
    let land = g.db.get(c).land;
    draw(g, p, if land { 2 } else { 1 }, false)?;
    if !g.hooks.is_empty() && land {
        fire_trigger(g, Event::LandGy, Call::Cards { p, cards: vec![c] })?;
    }
    Ok(())
}

/// -3: two land cards from your graveyard onto the battlefield (the most colours first, then fetch lands)
/// the two lands -3 returns: those of the most colours, a fetch land first among equals
pub(crate) fn wg_picks(g: &Game, mut ls: Vec<CardId>) -> Vec<CardId> {
    let key = |c: CardId| {
        let t = &g.db.get(c).tags;
        (-(t.str(Tag::C).map_or(0, |s| s.chars().count()) as i64), !t.has(Tag::F))
    };
    ls.sort_by_key(|&c| key(c));
    ls.truncate(2);
    ls
}

fn wg_minus(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    let ls = super::common::aimed_cards(g, p, |g| {
        wg_picks(g, g.player(p).gy.iter().copied().filter(|&c| g.db.get(c).land).collect())
    });
    for c in ls {
        remove_card(&mut g.player_mut(p).gy, c);
        let l = crate::engine::turn::land_put_in(g, p, c, Default::default())?;
        if g.db.get(c).tag(Tag::F) && g.player(p).lands.last() == Some(&l) {
            crack_fetch(g, p, l)?;
        }
    }
    Ok(())
}

/// -11: destroy up to six nonland permanents, six 2/2 Cat Warriors
fn wg_ult(g: &mut Game, p: PlayerId, src: PermId) -> Res {
    // six different permanents it can destroy, the most valuable first, whose wards are paid together
    let mut cs: Vec<PermId> = g
        .opps(p)
        .flat_map(|q| g.player(q).perms.iter().copied())
        .filter(|&m| {
            super::common::may_be_targeted(g, p, src, m)
                && !super::common::is_land_object(g, m)
                && !crate::engine::values::indestructible(g, m)
        })
        .collect();
    cs.sort_by(|&a, &b| pval(g, b).total_cmp(&pval(g, a)));
    let ts = crate::engine::ward::pick_n(g, p, &cs, 6);
    crate::engine::damage::targeted(g, p, &ts, |g| {
        for &t in &ts {
            if g.perm(t).on_bf {
                apply_removal(g, Some(p), t, "destroy", None)?;
            }
        }
        let spec =
            Tokens { color: Some(Colors::from_letters("G")), types: vec!["cat", "warrior"], ..Tokens::new(6, 2) };
        make_tokens(g, p, spec)?;
        Ok(())
    })
}

fn gy_lands(g: &Game, p: PlayerId) -> usize {
    g.player(p).gy.iter().filter(|&&c| g.db.get(c).land).count()
}

/// loyalty abilities and ultimate (forestwalk on the Cats ignored)
pub const WINDGRACE: [WalkerAb; 3] = [
    WalkerAb { delta: 2, label: "discard, draw", val: |_, _, _| Some(2.5), eff: wg_plus },
    WalkerAb {
        delta: -3,
        label: "two lands back",
        val: |g, p, _| {
            let n = gy_lands(g, p);
            if n >= 1 { Some(1.5 + 1.5 * n.min(2) as f64) } else { None }
        },
        eff: wg_minus,
    },
    WalkerAb { delta: -11, label: "ultimate", val: |_, _, _| Some(12.0), eff: wg_ult },
];
static WINDGRACE_ABS: [WalkerAb; 3] = WINDGRACE;

/// main-phase landfall: an additional combat (the per-attack +1/+0 is not modeled)
fn moraug(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if owner(g, src) == p
        && g.active == Some(p)
        && g.player(p).combat_no < 1
        && g.player(p).extra_combats < 3
        && trigger_window(g, p, Some(src), "an additional combat phase", Some(5.0))?
        && g.player(p).extra_combats < 3
    {
        g.player_mut(p).extra_combats += 1;
    }
    Ok(())
}

/// landfall: a 5/5 Elemental
fn omnath(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if owner(g, src) == p && trigger_window(g, p, Some(src), "create a 5/5 Elemental", None)? {
        let spec = Tokens { color: Some(Colors::from_letters("RG")), types: vec!["elemental"], ..Tokens::new(1, 5) };
        make_tokens(g, p, spec)?;
        let turns = g.player(p).turns;
        g.player_mut(p).milestone.entry("omnath").or_insert(turns); // the omnath deck's plan online
    }
    Ok(())
}

/// an Elemental of yours dies (or Omnath): 3 damage to any target
fn omnath_dies(g: &mut Game, src: Src, m: PermId, _cause: Sym) -> Res {
    let o = owner(g, src);
    if (owner(g, m) == o && g.is_creature(m) && has_type(g, m, "elemental") || m == src)
        && trigger_window(g, o, Some(src), "3 damage to any target", Some(4.0))?
    {
        best_target_any_by(g, o, 3, Some(src))?;
    }
    Ok(())
}

/// +1/+1 per land on the battlefield and in the graveyard (common.SELF_PT)
fn multani_pt(g: &Game, p: PlayerId, _m: PermId) -> (i32, i32) {
    let k = crate::impls::lands::count(g, p) as i32 + gy_lands(g, p) as i32;
    (k, k)
}

/// its own power/toughness rule is on
fn selfpt_on(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m == src {
        g.selfpt = true;
    }
    Ok(())
}

/// upkeep: sacrifice it unless you sacrifice a land (a tapped one, the fewest colours)
fn gitrog_up(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p != owner(g, src) {
        return Ok(());
    }
    if !trigger_window(g, p, Some(src), "sacrifice it unless you sacrifice a land", None)? || !on(g, p, src) {
        return Ok(());
    }
    let lands = g.player(p).lands.clone();
    let chosen = if crate::human::is_human(g, p) {
        let ask = "The Gitrog Monster: sacrifice which land? (none: the Monster is sacrificed)";
        crate::human::cards::pick_perm(g, p, "choose", ask, &lands, Some("none"))?
    } else if lands.len() >= 4 {
        first_min(&lands, |l| {
            let land = g.perm(l);
            (!land.tapped, g.db.get(land.card()).tags.str(Tag::C).map_or(0, |s| s.chars().count()))
        })
    } else {
        None
    };
    if let Some(l) = chosen {
        let cd = g.perm(l).card();
        if remove_land(g, p, l, Some(crate::engine::zones::Zone::Gy)) {
            crate::engine::hooks::fire_trigger_for_land(g, l, Event::LandGy, Call::Cards { p, cards: vec![cd] })?;
        }
    } else {
        die(g, src, "sac")?;
    }
    Ok(())
}

/// a land card of yours went to the graveyard: draw
fn gitrog_draw(g: &mut Game, src: Src, p: PlayerId, _cd: CardId) -> Res {
    if p == owner(g, src) && trigger_window(g, p, Some(src), "draw a card", None)? {
        draw(g, p, 1, false)?;
    }
    Ok(())
}

/// an extra land drop
fn own_one(g: &Game, src: Src, p: PlayerId) -> i32 {
    (p == owner(g, src)) as i32
}

/// you discarded one or more land cards (one discard event): draw
fn gitrog_discards(g: &mut Game, src: Src, q: PlayerId, cards: &[CardId]) -> Res {
    if q == owner(g, src)
        && cards.iter().any(|&c| g.db.get(c).land)
        && trigger_window(g, q, Some(src), "draw a card", None)?
    {
        draw(g, q, 1, false)?;
    }
    Ok(())
}

/// landfall: gain 1 life
fn courser_life(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p == owner(g, src) && trigger_window(g, p, Some(src), "gain 1 life", Some(1.0))? {
        gain(g, p, 1)?;
    }
    Ok(())
}

/// Mulch: the top four, lands to hand, the rest to the graveyard
fn mulch(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    let n = 4.min(g.player(p).library.len());
    let pl = g.player_mut(p);
    let top: Vec<CardId> = (0..n).map(|_| pl.library.pop().unwrap()).collect();
    for x in top {
        if g.db.get(x).land {
            g.player_mut(p).hand.push(x);
        } else {
            g.player_mut(p).gy.push(x);
        }
    }
    Ok("gy")
}

fn mulch_prio(_g: &Game, _p: PlayerId, _c: CardId) -> i32 {
    40
}

/// kicked when {2} more is available
fn grow(g: &mut Game, p: PlayerId, _c: CardId, ctx: &Ctx) -> Res<Sym> {
    // (a person pays the kicker as they cast it, `human::specs`; the AI as it resolves)
    let n = if crate::human::is_human(g, p) {
        1 + ctx.kicks.min(1)
    } else if can_pay(g, p, 2, "", false) && pay(g, p, 2, "", false)?.checked() {
        2
    } else {
        1
    };
    land_ramp(g, p, n, false)?;
    Ok("gy")
}

fn grow_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    if g.player(p).turns <= 6 { 60 } else { 30 }
}

/// two basic-typed lands tapped; the Desert Zombies are not modeled
fn hour(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    land_ramp(g, p, 2, true)?;
    Ok("gy")
}

fn hour_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    if g.player(p).turns <= 8 { 55 } else { 30 }
}

// ======================================================== Meren of Clan Nel Toth (recursion)
/// another creature of yours dies: an experience counter
fn meren_xp(g: &mut Game, src: Src, m: PermId, _cause: Sym) -> Res {
    let o = owner(g, src);
    if owner(g, m) == o
        && m != src
        && g.is_creature(m)
        && trigger_window(g, o, Some(src), "get an experience counter", Some(2.0))?
    {
        g.player_mut(o).experience += 1;
    }
    Ok(())
}

/// end step: best creature back (battlefield if its MV fits the experience, else hand)
fn meren_end(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p != owner(g, src) {
        return Ok(());
    }
    if !g.player(p).gy.iter().any(|&c| g.db.get(c).creature) {
        return Ok(());
    }
    if !trigger_window(g, p, Some(src), "return a creature card from your graveyard", Some(4.0))? {
        return Ok(());
    }
    let cs: Vec<CardId> = g.player(p).gy.iter().copied().filter(|&c| g.db.get(c).creature).collect();
    if cs.is_empty() {
        return Ok(());
    }
    let xp = g.player(p).experience;
    let ok: Vec<CardId> = cs.iter().copied().filter(|&c| g.db.get(c).cmc as i32 <= xp).collect();
    if !ok.is_empty() {
        let c = first_max(&ok, |c| {
            let v = crate::dsl::etb_value(g, c) + bomb_or_pow(g, c) + if in_hooks(g, c) { 3 } else { 0 };
            (v, g.db.get(c).cmc)
        })
        .unwrap();
        remove_card(&mut g.player_mut(p).gy, c);
        enter(g, p, c, Enter::default())?;
        crate::glog!(g, "    Meren returns {} to the battlefield", g.db.get(c).name);
    } else {
        let c = max_by(&cs, |c| card_worth(g, p, c, false)).unwrap();
        let pl = g.player_mut(p);
        remove_card(&mut pl.gy, c);
        pl.hand.push(c);
    }
    Ok(())
}

/// t2.EVOKE: the evoke cost of each card with one
fn evoke_cost(name: &str) -> Option<(u32, &'static str)> {
    match name {
        "Shriekmaw" => Some((1, "B")),
        "Mulldrifter" => Some((2, "U")),
        _ => None,
    }
}

/// t2.evoke_options: evoke Shriekmaw or Mulldrifter when the full cost is out of reach (the outside decks' card plays)
pub fn evoke_options(g: &mut Game, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let mut o = vec![];
    if post.is_none() {
        return Ok(o);
    }
    for c in g.player(p).hand.clone() {
        let name = g.db.get(c).name.to_string();
        let Some((gen_, pips)) = evoke_cost(&name) else { continue };
        if !castable(g, p, c, "hand") {
            continue;
        }
        let fg_cost = cost_of(g, p, c);
        let eg_cost = crate::engine::mana::cost_of_alt(g, p, c, gen_, pips); // the evoke cost with the cost increases
        if can_pay_spell(g, p, c, &fg_cost, false) || !can_pay_spell(g, p, c, &eg_cost, false) {
            continue;
        }
        let u = if name == "Shriekmaw" {
            let t = best_opp_creature(g, p, |m| {
                !g.perm(m).cd.is_some_and(|cd| {
                    let d = g.db.get(cd);
                    d.types.has(Types::ARTIFACT) || d.colors.has('B')
                })
            });
            match t {
                Some(t) if pval(g, t) >= 3.0 => pval(g, t) - 2.5,
                _ => continue,
            }
        } else {
            2.5
        };
        o.push(plan(u, format!("evoke {name}"), evoke_go, c.0 as i64));
    }
    Ok(o)
}

fn evoke_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    let (gen_, pips) = evoke_cost(&g.db.get(c).name).unwrap();
    let cost = crate::engine::mana::cost_of_alt(g, p, c, gen_, pips);
    if !g.player(p).hand.contains(&c) || !can_pay_spell(g, p, c, &cost, false) {
        return Ok(false);
    }
    if !pay_spell(g, p, c, &cost, false)?.checked() {
        return Ok(false);
    }
    remove_card(&mut g.player_mut(p).hand, c);
    g.player_mut(p).spells_this_turn += 1;
    crate::glog!(g, "  {} evokes {}", pname(g, p), g.db.get(c).name);
    let Some((who, _)) = crate::engine::stack::cast_window(g, p, c, "hand", Ctx::default(), 3.0, vec![])? else {
        return Ok(true);
    };
    let m = enter(g, who, c, Enter { was_cast: true, orig: (who != p).then_some(p), ..Enter::default() })?;
    if on(g, who, m) {
        die(g, m, "sac")?;
    }
    Ok(true)
}

/// discards the worst creature (or one Meren can return) for the best one
fn survival(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_none() || !can_pay(g, p, 0, "G", false) {
        return Ok(vec![]);
    }
    let disc: Vec<CardId> = g.player(p).hand.iter().copied().filter(|&c| g.db.get(c).creature).collect();
    let lib: Vec<CardId> = searchable(g, p).into_iter().filter(|&c| g.db.get(c).creature).collect();
    if disc.is_empty() || lib.is_empty() {
        return Ok(vec![]);
    }
    let mut d = min_by(&disc, |c| card_worth(g, p, c, false)).unwrap();
    let reanim = g.player(p).perms.iter().any(|&m| cname(g, m) == "Meren of Clan Nel Toth");
    if reanim {
        let xp = g.player(p).experience as i64;
        d = first_max(&disc, |c| {
            let cmc = g.db.get(c).cmc as i64;
            if cmc <= xp { cmc } else { -1 }
        })
        .unwrap();
    }
    let name = crate::ai::tutor_pick(g, p, "cre"); // the wish list first, then impact
    let want = match lib.iter().copied().find(|&c| Some(c) == name) {
        Some(c) => c,
        None => max_by(&lib, |c| crate::ai::tutor_value(g, p, c)).unwrap(),
    };
    let u = 1.5 + card_worth(g, p, want, false) / 30.0;
    Ok(vec![ability(u, "Survival of the Fittest".into(), src, survival_go, pack(d.0 as u32, want.0 as u32))])
}

fn survival_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let (d, want) = unpack(arg);
    let (d, want) = (CardId(d as u16), CardId(want as u16));
    if !g.player(p).hand.contains(&d) || !can_pay(g, p, 0, "G", false) {
        return Ok(false);
    }
    if !crate::engine::reserve::pay_keeping_cards(g, p, 0, "G", &[d])? {
        return Ok(false);
    }
    discard_cards(g, p, &[d])?;
    if !ability_window(g, p, Some(src), "search for a creature", None, None)? {
        return Ok(true);
    }
    let seen = crate::engine::zones::searchable(g, p);
    let creatures: Vec<CardId> = seen.iter().copied().filter(|&c| g.db.get(c).creature).collect();
    if crate::engine::zones::agent_search(g, p, &creatures, 1, "search for a creature card", false)? {
        return Ok(true); // Opposition Agent
    }
    // the card is chosen as the search resolves: under Aven Mindcensor the best creature of the top four
    let want = if seen.contains(&want) {
        Some(want)
    } else {
        crate::engine::zones::max_by(&creatures, |c| card_worth(g, p, c, false))
    };
    let found = want.filter(|&c| crate::engine::zones::take_found(g, p, c));
    if let Some(want) = found {
        g.player_mut(p).hand.push(want);
    }
    shuffle_library(g, p); // found or not
    if let Some(want) = found {
        g.player_mut(p).stat("tutored", 1);
        crate::ai::rules::mark_tutored(g, p, want); // --- phase4-rules
    }
    Ok(true)
}

/// the Pod's cost ({1}{G/P}) can be paid when creature m is the one sacrificed with it: m can still be tapped for mana,
/// but a Priest of Yawgmoth's payment can't sacrifice it as well (one permanent pays one sacrifice cost)
fn pod_payable_without(g: &mut Game, p: PlayerId, cost: u32, m: PermId) -> bool {
    g.sac_reserved = Some(m);
    let ok = can_pay_phyrexian(g, p, cost, "G", "G");
    g.sac_reserved = None;
    ok
}

/// sacrifice a creature for one with MV one higher, when it upgrades
fn pod(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    // the AI's activation; a person activates it from the permanent's abilities and picks the fodder and the card
    // (`human::abilities::birthing_pod`, D6)
    if post.is_none() || crate::human::is_human(g, p) {
        return Ok(vec![]);
    }
    // the Pod is a noncreature artifact: summoning sickness (CR 302.6) restricts only a creature's {T} ability
    if g.perm(src).tapped || crate::engine::combat::tap_sick(g, src) {
        return Ok(vec![]);
    }
    let cost = crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 1, 1);
    let fod: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            g.is_creature(m) && !g.perm(m).token && !g.perm(m).phased && g.perm(m).cd.is_some() && !g.perm(m).is_cmd
        })
        .collect();
    let lib = searchable(g, p);
    let mut best: Option<(f64, PermId, CardId)> = None;
    for m in fod {
        if !pod_payable_without(g, p, cost, m) {
            continue; // the cost has to be payable when this creature is the one sacrificed (not also a Priest's fodder)
        }
        let cmc = crate::engine::values::mv_of(g, m);
        let up: Vec<CardId> = lib
            .iter()
            .copied()
            .filter(|&c| {
                g.db.get(c).creature
                    && g.db.get(c).cmc == cmc + 1
                    && crate::impls::karn_gilded_cards::pod_target_ok_after(g, p, c, Some(m)) // Thassa's Oracle only when it wins
            })
            .collect();
        // a Scarecrow fetched makes Reaper King destroy a permanent (`reaper_king_bonus`, 0 without one out)
        let worth =
            |c: CardId| card_worth(g, p, c, false) / 10.0 + crate::impls::karn_gilded_cards::reaper_king_bonus(g, p, c);
        if let Some(c) = max_by(&up, worth) {
            let gain_ = worth(c) - pval(g, m) + 1.0;
            if best.is_none_or(|b| gain_ > b.0) {
                best = Some((gain_, m, c));
            }
        }
    }
    let Some((v, m, c)) = best.filter(|b| b.0 >= 0.5) else { return Ok(vec![]) };
    let label = format!("Birthing Pod {} -> {}", g.perm(m).name, g.db.get(c).name);
    Ok(vec![ability(1.5 + v, label, src, pod_go, pack(m.0, c.0 as u32))])
}

fn pod_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let (m, c) = unpack(arg);
    let (m, c) = (PermId(m), CardId(c as u16));
    let cost = crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 1, 1); // Forensic Gadgeteer: {1}{G/P} costs {G/P}
    if !on(g, p, m)
        || g.perm(m).phased
        || !g.player(p).library.contains(&c)
        || g.perm(src).tapped
        || !pod_payable_without(g, p, cost, m)
    {
        return Ok(false);
    }
    // {1}{G/P}: the colour, or 2 life when it can't be paid and the life total allows it (the mana first, then the life).
    // The creature sacrificed as part of the cost can pay mana (tapped) but is not also a Priest of Yawgmoth's sacrifice
    // (an artifact creature is its fodder too: one permanent pays one sacrifice cost)
    g.sac_reserved = Some(m);
    let paid = pay_phyrexian(g, p, cost, "G", "G", "Birthing Pod");
    g.sac_reserved = None;
    if paid?.is_none() || !on(g, p, m) {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    die(g, m, "sac")?;
    let label = format!("search for {}", g.db.get(c).name);
    if !ability_window(g, p, Some(src), &label, Some(6.0), None)? {
        return Ok(true);
    }
    // the card is chosen as the search resolves: under Aven Mindcensor another of that mana value in the top four
    let seen = crate::engine::zones::searchable(g, p);
    let mv = g.db.get(c).cmc;
    let cs: Vec<CardId> = seen.iter().copied().filter(|&x| g.db.get(x).creature && g.db.get(x).cmc == mv).collect();
    if crate::engine::zones::agent_search(g, p, &cs, 1, "search for a creature card", false)? {
        return Ok(true); // Opposition Agent
    }
    let c = if seen.contains(&c) { Some(c) } else { crate::engine::zones::max_by(&cs, |x| card_worth(g, p, x, false)) };
    let found = c.filter(|&c| crate::engine::zones::take_found(g, p, c));
    shuffle_library(g, p);
    if let Some(c) = found {
        enter(g, p, c, Enter::default())?;
    }
    Ok(true)
}

fn leap_fodder(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| g.is_creature(m) && (g.perm(m).token || pval(g, m) < 2.0) && !g.perm(m).is_cmd)
        .collect()
}

/// sacrifice spare creatures for the next creature card
fn leap(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_none() || !can_pay(g, p, 0, "G", false) {
        return Ok(vec![]);
    }
    let fod = leap_fodder(g, p);
    if fod.is_empty() || !g.player(p).library.iter().any(|&c| g.db.get(c).creature) {
        return Ok(vec![]);
    }
    let m = min_by(&fod, |x| pval(g, x)).unwrap();
    let u = 2.0 + death_value(g, p, None) / 2.0;
    Ok(vec![ability(u, "Evolutionary Leap".into(), src, leap_go, m.0 as i64)])
}

fn leap_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let m = PermId(arg as u32);
    if !on(g, p, m) || !can_pay(g, p, 0, "G", false) {
        return Ok(false);
    }
    if !crate::engine::reserve::pay_sparing(g, p, 0, "G", &[m])? {
        return Ok(false);
    }
    die(g, m, "sac")?;
    if !ability_window(g, p, Some(src), "reveal until a creature", None, None)? {
        return Ok(true);
    }
    let lib = &g.player(p).library;
    if let Some(i) = (0..lib.len()).rev().find(|&i| g.db.get(lib[i]).creature) {
        let pl = g.player_mut(p);
        let c = pl.library.remove(i);
        pl.hand.push(c);
    }
    Ok(true)
}

/// sacrifice a creature: the two best creature cards return tapped
fn victimize(g: &mut Game, p: PlayerId, _c: CardId, ctx: &Ctx) -> Res<Sym> {
    // the targets were chosen as it was cast, or by the player who took or copied it (`redirect::own_gy_targets`);
    // the creature to sacrifice is chosen here, as it resolves
    let person = crate::human::is_human(g, p);
    let taken = ctx.owner.is_some_and(|o| o != p);
    if ctx.rean_src == Some(p) || (person && !taken) {
        victimize_chosen(g, p, &ctx.cards)?;
        return Ok("gy");
    }
    // (taken with no choice made: the caster's targets are not p's)
    if person {
        victimize_taken(g, p)?;
        return Ok("gy");
    }
    let mut cs: Vec<CardId> = g.player(p).gy.iter().copied().filter(|&x| g.db.get(x).creature).collect();
    if cs.is_empty() {
        return Ok("gy"); // no legal target: nothing happens
    }
    let fod: Vec<PermId> =
        g.player(p).perms.iter().copied().filter(|&m| g.is_creature(m) && !g.perm(m).is_cmd).collect();
    let Some(f) = min_by(&fod, |m| pval(g, m)) else { return Ok("gy") };
    die(g, f, "sac")?;
    let key = |x: CardId| -(bomb_or_pow(g, x) as f64 + g.db.get(x).cmc as f64 * 0.1);
    cs.sort_by(|a, b| key(*a).partial_cmp(&key(*b)).unwrap_or(std::cmp::Ordering::Equal));
    cs.truncate(2);
    cs.retain(|x| g.player(p).gy.contains(x)); // (the sacrifice may have moved one)
    for x in cs {
        remove_card(&mut g.player_mut(p).gy, x);
        let m = enter(g, p, x, Enter::default())?;
        g.perm_mut(m).tapped = true;
    }
    Ok("gy")
}

/// Victimize with its targets chosen: sacrifice a creature; if you do, the chosen cards still in your graveyard return
/// tapped. With none still there the spell does nothing (CR 608.2b)
fn victimize_chosen(g: &mut Game, p: PlayerId, targets: &[CardId]) -> Res {
    let legal: Vec<CardId> =
        targets.iter().copied().filter(|x| g.player(p).gy.contains(x) && g.db.get(*x).creature).collect();
    let fodder: Vec<PermId> = g.player(p).perms.iter().copied().filter(|&m| g.is_creature(m)).collect();
    if legal.is_empty() || fodder.is_empty() {
        return Ok(());
    }
    let pick = if crate::human::is_human(g, p) {
        let labels: Vec<String> = fodder.iter().map(|&m| g.perm(m).name.to_string()).collect();
        let prompt = "Victimize: sacrifice which creature?";
        crate::human::choices::choose(g, p, "target", prompt, &labels, None, None)?.map(|i| fodder[i])
    } else {
        min_by(&fodder, |m| pval(g, m) + if g.perm(m).is_cmd { 1000.0 } else { 0.0 })
    };
    let Some(f) = pick else { return Ok(()) };
    die(g, f, "sac")?;
    for x in legal {
        if remove_card(&mut g.player_mut(p).gy, x) {
            let m = enter(g, p, x, Enter::default())?;
            g.perm_mut(m).tapped = true;
        }
    }
    Ok(())
}

/// a person who took Victimize: new targets in their own graveyard, then the creature to sacrifice (part of the
/// resolution: without one nothing returns)
fn victimize_taken(g: &mut Game, p: PlayerId) -> Res {
    let mut cards: Vec<CardId> = g.player(p).gy.iter().copied().filter(|&x| g.db.get(x).creature).collect();
    let mut chosen = vec![];
    while chosen.len() < 2 && !cards.is_empty() {
        let labels: Vec<String> = cards.iter().map(|&x| g.db.get(x).name.to_string()).collect();
        let prompt = "Victimize: return which creature card from your graveyard?";
        let Some(i) = crate::human::choices::choose(g, p, "target", prompt, &labels, Some("no more"), None)? else {
            break;
        };
        chosen.push(cards.remove(i));
    }
    let fodder: Vec<PermId> = g.player(p).perms.iter().copied().filter(|&m| g.is_creature(m)).collect();
    if chosen.len() < 2 || fodder.is_empty() {
        return Ok(()); // "choose two target creature cards": without two there is nothing to choose
    }
    let labels: Vec<String> = fodder.iter().map(|&m| g.perm(m).name.to_string()).collect();
    let Some(i) =
        crate::human::choices::choose(g, p, "target", "Victimize: sacrifice which creature?", &labels, None, None)?
    else {
        return Ok(());
    };
    die(g, fodder[i], "sac")?;
    for x in chosen {
        if remove_card(&mut g.player_mut(p).gy, x) {
            let m = enter(g, p, x, Enter::default())?;
            g.perm_mut(m).tapped = true;
        }
    }
    Ok(())
}

fn victimize_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    let pl = g.player(p);
    let big = pl.gy.iter().filter(|&&x| g.db.get(x).creature && bomb_or_pow(g, x) >= 4).count() >= 1;
    let fodder = pl.perms.iter().any(|&m| g.is_creature(m) && (g.perm(m).token || pval(g, m) < 2.5));
    if big && fodder { 58 } else { 0 }
}

// ======================================================== Sythis, Harvest's Hand (enchantress)
/// t2._constellation: an enchantment entering under your control draws a card
fn constellation(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let o = owner(g, src);
    if owner(g, m) == o
        && crate::engine::values::ptypes(g, m).has(Types::ENCHANTMENT)
        && trigger_window(g, o, Some(src), "constellation: draw a card", None)?
    {
        if cname(g, src) == "Setessan Champion" {
            repl::put_plus(g, src, 1); // and a +1/+1 counter
        }
        draw(g, o, 1, false)?;
    }
    Ok(())
}

/// Spirit Cleric per enchantment cast (P/T = Spirits you control)
fn haunting(g: &mut Game, src: Src, caster: PlayerId, c: CardId) -> Res {
    if caster == owner(g, src) && g.db.get(c).types.has(Types::ENCHANTMENT) {
        g.selfpt = true;
        if trigger_window(g, caster, Some(src), "create a Spirit Cleric", None)? {
            let spec =
                Tokens { color: Some(Colors::from_letters("W")), types: vec!["spirit", "cleric"], ..Tokens::new(1, 1) };
            make_tokens(g, caster, spec)?;
        }
    }
    Ok(())
}

/// flying and vigilance at seven enchantments
fn haunting_kw(g: &Game, src: Src, m: PermId, kw: Sym) -> bool {
    let o = owner(g, src);
    (kw == "flying" || kw == "vigilance") && owner(g, m) == o && g.is_creature(m) && n_ench(g, o) >= 7
}

/// returns an enchantment each upkeep; animating enchantments at five is not modeled
fn starfield(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p != owner(g, src) {
        return Ok(());
    }
    let ok = |g: &Game, c: CardId| g.db.get(c).types.has(Types::ENCHANTMENT) && !card_sub(g, c, "aura");
    let found = |g: &Game| -> Vec<CardId> { g.player(p).gy.iter().copied().filter(|&c| ok(g, c)).collect() };
    let cands = |g: &Game| found(g).into_iter().map(|c| Tgt::Card(c, p)).collect::<Vec<_>>();
    let legal = |g: &Game, t: Tgt| cands(g).contains(&t);
    let slot = Slot::one("Starfield of Nyx: return which enchantment card from your graveyard?", &cands, &legal);
    let ai = |g: &Game| max_by(&found(g), |c| card_worth(g, p, c, false)).map(|c| TrigChoice::of(Tgt::Card(c, p)));
    let what = "return an enchantment from your graveyard";
    let may = "Starfield of Nyx: return it to the battlefield?";
    let spec = Spec::single(&slot);
    let Some(ch) = may_target_window(g, p, Some(src), what, Some(4.0), &spec, &ai, may)? else { return Ok(()) };
    if let Some(c) = ch.card(0) {
        remove_card(&mut g.player_mut(p).gy, c);
        enter(g, p, c, Enter::default())?;
    }
    Ok(())
}

/// mana equal to an opponent's Islands once each turn (precombat)
fn carpet(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p != owner(g, src) {
        return Ok(());
    }
    let x = g
        .opps(p)
        .map(|q| {
            crate::impls::lands::controlled(g, q)
                .filter(|&l| {
                    let d = g.db.get(g.perm(l).card());
                    d.has_subtype("island") || &*d.name == "Island"
                })
                .count()
        })
        .max()
        .unwrap_or(0) as u32;
    if x != 0 && trigger_window(g, p, Some(src), &format!("add {x} mana"), Some(2.0))? {
        // "X mana of any one color": one colour for all of it, chosen to suit the hand
        let k = crate::engine::mana::pick_one_colour(g, p, x)?;
        g.player_mut(p).mana.add(k, x);
    }
    Ok(())
}

/// blinks your best ETB creature (immediately, not at end step), else 3 life.
/// Not registered: in Python rules2.py's enters hook replaces this one, so it never runs.
#[allow(dead_code)]
fn prince(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = owner(g, src);
    if !trigger_window(g, o, Some(src), "blink a creature or gain 3 life", None)? {
        return Ok(());
    }
    let cands: Vec<PermId> = g
        .player(o)
        .perms
        .iter()
        .copied()
        .filter(|&x| x != src && g.is_creature(x) && blink_value(g, o, x) >= 3)
        .collect();
    match max_by(&cands, |x| blink_value(g, o, x) as f64) {
        Some(t) => {
            blink(g, o, t)?;
        }
        None => gain(g, o, 3)?,
    }
    Ok(())
}

// ======================================================== value blinks: Ephemerate, Restoration Angel (pool decks)
/// t2.STYLE_KEYS: your decks with their own blink play (they cast these by their own AI)
const STYLE_KEYS: [&str; 2] = ["seph", "najeela"];

fn value_blink_cost(name: &str) -> (u32, &'static str) {
    if name == "Ephemerate" { (0, "W") } else { (3, "W") }
}

/// t2._value_blink: cast at the end of an opponent's turn for value: blink your best enters-the-battlefield creature
/// (Ephemerate rebounds; Restoration Angel also arrives as a 3/4 flash flier). Kept for protection when nothing is
/// worth it. Registered for Restoration Angel; Ephemerate's hand option is mine.py's (it replaces this one).
fn value_blink(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let name = g.db.get(c).name.to_string();
    let (gen_, pips) = value_blink_cost(&name);
    let resto = name == "Restoration Angel";
    if post.is_some()
        || g.active == Some(p)
        || !g.player(p).hand.contains(&c)
        || STYLE_KEYS.contains(&g.player(p).key)
        || !crate::engine::mana::can_pay_cast(g, p, c, gen_, pips)
    {
        return Ok(vec![]);
    }
    let cands: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            g.is_creature(m)
                && !g.perm(m).token
                && option_value(g, p, m, &name) >= 3
                && !(resto && has_type(g, m, "angel"))
        })
        .collect();
    let t = max_by(&cands, |m| option_value(g, p, m, &name) as f64);
    if t.is_none() && !resto {
        return Ok(vec![]);
    }
    let v = t.map_or(0, |t| option_value(g, p, t, &name)) as f64 + if resto { 2.5 } else { 0.0 };
    if v < 3.0 {
        return Ok(vec![]);
    }
    let arg = pack(c.0 as u32, t.map_or(NONE_ID, |t| t.0));
    Ok(vec![plan(v - 1.0, format!("{name} (end of turn)"), value_blink_go, arg)])
}

fn value_blink_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let (c, t) = unpack(arg);
    let c = CardId(c as u16);
    let t = (t != NONE_ID).then_some(PermId(t));
    let name = g.db.get(c).name.to_string();
    let (gen_, pips) = value_blink_cost(&name);
    if !g.player(p).hand.contains(&c) || !crate::engine::mana::can_pay_cast(g, p, c, gen_, pips) {
        return Ok(false);
    }
    if !crate::engine::mana::pay_cast(g, p, c, gen_, pips)?.checked() {
        return Ok(false);
    }
    remove_card(&mut g.player_mut(p).hand, c);
    let pl = g.player_mut(p);
    pl.spells_this_turn += 1;
    pl.cast_names.insert(c);
    // (only Ephemerate is a spell with a target: a creature's is its enters trigger's)
    let aimed = Ctx { target: t.filter(|_| name == "Ephemerate"), ..Ctx::default() };
    let Some((who, now)) = crate::engine::stack::cast_window(g, p, c, "hand", aimed, 3.0, vec![])? else {
        return Ok(true);
    };
    if name == "Ephemerate" {
        // rebound is the caster's: taken, the card just goes to its owner's graveyard
        let pl = g.player_mut(p);
        if who == p {
            pl.exile.push(c);
            pl.rebound.push(c);
        } else {
            pl.gy.push(c);
        }
        if let Some(t) = crate::engine::stack::still_aimed(g, who, p, c, &now)
            && on(g, who, t)
        {
            blink(g, who, t)?;
        }
    } else {
        g.resto_target = t.filter(|&t| on(g, who, t)); // its enters trigger blinks this one
        let how = Enter { was_cast: true, orig: (who != p).then_some(p), ..Enter::default() };
        let r = enter(g, who, c, how);
        g.resto_target = None;
        r?;
    }
    match t {
        Some(t) => crate::glog!(g, "  {} casts {name} at end of turn: blinks {}", pname(g, p), g.perm(t).name),
        None => crate::glog!(g, "  {} casts {name} at end of turn", pname(g, p)),
    }
    Ok(true)
}

/// when it enters: you may exile target non-Angel creature you control, then return it. A person picks the creature (or none).
fn resto_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = owner(g, src);
    // Restoration Angel is white: a creature with protection from white is no target
    let ok = |g: &Game, x: PermId| {
        g.is_creature(x)
            && !g.perm(x).phased
            && x != src
            && !has_type(g, x, "angel")
            && !crate::engine::values::protected_from(g, x, crate::engine::values::colors_of(g, src))
    };
    if !g.player(o).perms.iter().any(|&x| ok(g, x)) {
        return Ok(());
    }
    // the AI only puts it on the stack with a worthwhile blink
    let t = g.resto_target;
    if human_of(g, o).is_none() && t.is_none_or(|t| !ok(g, t) || !on(g, o, t)) {
        let best = g
            .player(o)
            .perms
            .iter()
            .filter(|&&x| ok(g, x))
            .map(|&x| flicker_worth_by(g, o, x, "Restoration Angel"))
            .fold(None, |a: Option<f64>, v| Some(a.map_or(v, |a| if v > a { v } else { a })))
            .unwrap_or(0.0);
        if best < 3.0 {
            return Ok(());
        }
    }
    let cands =
        |g: &Game| -> Vec<Tgt> { g.player(o).perms.iter().copied().filter(|&x| ok(g, x)).map(Tgt::Perm).collect() };
    let legal = |g: &Game, t: Tgt| cands(g).contains(&t);
    let slot =
        Slot::one("Restoration Angel enters: exile and return which non-Angel creature of yours?", &cands, &legal);
    // the creature it was flashed in for, else the best blink worth having
    let meant = g.resto_target;
    let ai = |g: &Game| {
        let mine: Vec<PermId> = g.player(o).perms.iter().copied().filter(|&x| ok(g, x)).collect();
        let best = max_by(&mine, |x| flicker_worth_by(g, o, x, "Restoration Angel"))
            .filter(|&b| flicker_worth_by(g, o, b, "Restoration Angel") >= 3.0);
        Some(
            meant.filter(|t| mine.contains(t)).or(best).map_or_else(TrigChoice::none, |t| TrigChoice::of(Tgt::Perm(t))),
        )
    };
    let spec = Spec::single(&slot);
    let may = "Restoration Angel: exile it, then return it?";
    let what = "blink a non-Angel creature";
    let Some(ch) = may_target_window(g, o, Some(src), what, Some(4.0), &spec, &ai, may)? else { return Ok(()) };
    if let Some(t) = ch.perm(0)
        && on(g, o, t)
    {
        stat(g, o, "flicker Restoration Angel");
        stat(g, o, &format!("flicker Restoration Angel -> {}", g.perm(t).name));
        if g.perm(t).token {
            leave(g, t)?;
            exiled_from_bf(g, t, None)?;
            crate::glog!(g, "    {} (a token) is exiled for good", g.perm(t).name);
        } else {
            blink_to(g, o, t, true)?;
        }
    }
    Ok(())
}

// ======================================================== registration
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    // monarch, Palace Jailer
    let c = r.card(db, "Palace Jailer")?;
    c.etb = Some(jailer);
    // Brago and blink
    r.card(db, "Brago, King Eternal")?.combat_damage = Some(brago);
    let c = r.card(db, "Soulherder")?;
    c.end_step = Some(soulherder);
    at_once(c, Event::EndStep, true); // the hook itself has no trigger_window (end_step_flicker's is its own round)
    c.exiled_from_bf = Some(soulherder_grow);
    let c = r.card(db, "Conjurer's Closet")?;
    c.end_step = Some(closet);
    at_once(c, Event::EndStep, true);
    let c = r.card(db, "Teleportation Circle")?;
    c.end_step = Some(teleport_circle);
    at_once(c, Event::EndStep, true);
    r.card(db, "Flickering Hound")?.cast = Some(flickering_hound);
    // Eldrazi Displacer: rules2's options hook replaces t2's (blink_option)
    r.card(db, "Deadeye Navigator")?.options = Some(blink_option);
    // Kaalia of the Vast
    r.card(db, "Kaalia of the Vast")?.attack = Some(kaalia);
    let c = r.card(db, "Terror of the Peaks")?;
    c.etb = Some(terror);
    c.tokens_enter = Some(terror_tokens);
    *c = c.enter_queues(Event::TokensEnter); // queues the real triggers once per token; blanked as a trigger
    *c = c.enter_trigger(Event::TokensEnter); // its enters trigger for tokens (a hook that runs now)
    let c = r.card(db, "Scourge of Valkas")?;
    c.etb = Some(valkas);
    c.tokens_enter = Some(valkas_tokens);
    *c = c.enter_trigger(Event::TokensEnter);
    let c = r.card(db, "Dragon Tempest")?;
    c.etb = Some(tempest);
    c.tokens_enter = Some(tempest_tokens);
    *c = c.enter_trigger(Event::TokensEnter);
    r.card(db, "Drakuseth, Maw of Flames")?.attack = Some(drakuseth);
    r.card(db, "Balefire Dragon")?.combat_damage = Some(balefire);
    r.card(db, "Master of Cruelties")?.blocks = Some(moc);
    let c = r.card(db, "Admonition Angel")?;
    c.landfall = Some(admonition);
    c.leaves = Some(admonition_leave);
    at_once(c, Event::Leaves, true);
    *c = c.enter_trigger(Event::Leaves); // "When this creature leaves the battlefield, return all cards exiled with it"
    let c = r.card(db, "Angel of Serenity")?;
    c.etb = Some(serenity);
    c.leaves = Some(serenity_leave);
    at_once(c, Event::Leaves, true);
    *c = c.enter_trigger(Event::Leaves); // "When this creature leaves the battlefield, return the exiled cards"
    r.card(db, "Archangel Avacyn // Avacyn, the Purifier")?.etb = Some(avacyn);
    let c = r.card(db, "Archfiend of Despair")?;
    c.no_lifegain = Some(despair_nolife);
    c.end_step = Some(despair);
    r.card(db, "Liesa, Shroud of Dusk")?.cast = Some(liesa);
    r.card(db, "Glorybringer")?.attack = Some(glorybringer);
    r.card(db, "Thundermaw Hellkite")?.etb = Some(thundermaw);
    r.card(db, "Aurelia, Exemplar of Justice")?.upkeep = Some(aurelia_ex);
    r.card(db, "Bloodgift Demon")?.upkeep = Some(bloodgift);
    r.card(db, "Demonlord Belzenlok")?.etb = Some(belzenlok);
    r.card(db, "Resplendent Angel")?.end_step = Some(resplendent);
    // Lord Windgrace (lands)
    super::common::walker(r, db, "Lord Windgrace", &WINDGRACE_ABS)?;
    r.card(db, "Moraug, Fury of Akoum")?.landfall = Some(moraug);
    let c = r.card(db, "Omnath, Locus of Rage")?;
    c.landfall = Some(omnath);
    c.dies = Some(omnath_dies);
    let c = r.card(db, "Multani, Yavimaya's Avatar")?;
    c.self_pt = Some(multani_pt);
    c.etb = Some(selfpt_on);
    at_once(c, Event::Etb, true);
    let c = r.card(db, "The Gitrog Monster")?;
    c.upkeep = Some(gitrog_up);
    c.land_gy = Some(gitrog_draw);
    c.extra_lands = Some(own_one);
    c.discard_batch = Some(gitrog_discards);
    let c = r.card(db, "Courser of Kruphix")?;
    c.lands_from_top = Some(own_one);
    c.landfall = Some(courser_life);
    r.card(db, "Conduit of Worlds")?.lands_from_gy = Some(own_one);
    let c = r.card(db, "Mulch")?;
    c.resolve = Some(mulch);
    c.prio = Some(mulch_prio);
    let c = r.card(db, "Grow from the Ashes")?;
    c.resolve = Some(grow);
    c.prio = Some(grow_prio);
    let c = r.card(db, "Hour of Promise")?;
    c.resolve = Some(hour);
    c.prio = Some(hour_prio);
    // Meren of Clan Nel Toth (recursion)
    let c = r.card(db, "Meren of Clan Nel Toth")?;
    c.dies = Some(meren_xp);
    c.end_step = Some(meren_end);
    r.card(db, "Survival of the Fittest")?.options = Some(survival);
    r.card(db, "Birthing Pod")?.options = Some(pod);
    r.card(db, "Evolutionary Leap")?.options = Some(leap);
    let c = r.card(db, "Victimize")?;
    c.resolve = Some(victimize);
    c.prio = Some(victimize_prio);
    // Sythis, Harvest's Hand (enchantress)
    r.card(db, "Setessan Champion")?.etb = Some(constellation);
    r.card(db, "Eidolon of Blossoms")?.etb = Some(constellation);
    let c = r.card(db, "Hallowed Haunting")?;
    c.cast = Some(haunting);
    c.grant_kw = Some(haunting_kw);
    r.card(db, "Starfield of Nyx")?.upkeep = Some(starfield);
    r.card(db, "Carpet of Flowers")?.main1 = Some(carpet); // "at the beginning of each of your main phases"
    // Charming Prince: rules2's enters hook replaces t2's (prince)
    // value blinks: Ephemerate's hand option is mine.py's (it replaces t2's value_blink)
    let c = r.card(db, "Restoration Angel")?;
    c.etb = Some(resto_etb);
    c.hand_options = Some(value_blink);
    Ok(())
}
