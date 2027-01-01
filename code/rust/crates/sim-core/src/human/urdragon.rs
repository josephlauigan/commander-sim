//! Practice mode for the Ur-Dragon deck's cards (`decklists/JD/ur-dragon-dragon-copies.md`) and the table shortcuts the
//! Sauron deck shares with it: what a person at the seat can do by hand that the bots do through their own code.
//!
//! The Ur-Dragon deck itself (rebuilt 11/03):
//! - **Its three combo loops** (Astral Dragon + Cursed Mirror; Miirym + Astral Dragon + Doubling Season; Garth One-Eye +
//!   Twinflame + Spark Double + Doubling Season): "start the loop" on each piece on the battlefield while the
//!   catalogue's `ready` holds (`impls/t45_urdragon_combos.rs`). It plays the catalogue's own steps (the cast, Miirym's
//!   trigger, Twinflame, Regrowth, with the opponents' windows and the pieces-must-survive check), then makes the
//!   tokens the loop makes: hasty Astral Dragon copies of the Mirror or hasty Garths, as many rounds as the person
//!   picks or enough to kill the table (the token cap bounds both), or 3/3 flying Dragon tokens for Miirym's line.
//!   Cancelling leaves everything to play by hand. In the Garth loop the person also chooses how many of the newest
//!   Garths tap for Black Lotus mana and one Braingeyser (`garth_spare`); a batch of tokens or a loop that triggers Terror
//!   of the Peaks and the like asks once for the target (`choices::DamageBatch`).
//! - **Twinflame and Dualcaster Mage**: Twinflame's copy (new targets, hasty token copies), Dualcaster Mage's enter
//!   trigger for the person (a flashed-in one or a token) and the loop shortcut (infinite hasty Dualcaster Mages).
//! - **Choosing what to attach** (Hammer of Nazahn, Sigarda's Aid, Brass Squire), **Peter Parker's Camera** and
//!   **Jaxis, the Troublemaker** activated by the person.
//!
//! For the Sauron deck's Godo, Bandit Warlord, Combat Celebrant and Helm of the Host (they left the Ur-Dragon list in
//! the 11/03 rebuild; the code and its tests live here):
//! - **The Helm loop** (Godo or Combat Celebrant wearing Helm of the Host): by hand it is 3 or more prompts per
//!   combat. Once the loop is live, the person may declare "repeat": every additional combat this turn attacks the
//!   chosen opponent with everything that can attack, with no more attack prompts. Blocks, damage, the triggers and
//!   the opponents' answers stay real. In repeat mode Godo's enter trigger skips its search and Combat Celebrant
//!   exerts without asking.
//!
//! None of this is reached by a bot: every entry point is for a seat with a person.

use super::abilities::{PermAbility, Why, ability};
use super::{cards, choices, legal, mana};
use crate::cards::Types;
use crate::engine::stack;
use crate::engine::zones;
use crate::flow::Res;
use crate::ids::{CardId, PermId, PlayerId};
use crate::impls::combos::{self, Combo};
use crate::state::{CopyExc, Ctx, DataKey, Game, StackKind, Step, Val};
use crate::sym::{Sym, intern};

pub const GODO: &str = "Godo, Bandit Warlord";
pub const CELEBRANT: &str = "Combat Celebrant";
pub const HELM: &str = "Helm of the Host";
pub const DUALCASTER: &str = "Dualcaster Mage";
pub const TWINFLAME: &str = "Twinflame";

fn live(g: &Game, m: PermId) -> bool {
    g.perm(m).on_bf && !g.perm(m).phased
}

fn pname(g: &Game, p: PlayerId) -> String {
    g.player(p).name.to_string()
}

fn cards_name(g: &Game, c: CardId) -> &str {
    &g.db.get(c).name
}

// ------------------------------------------------------------------ Cosmic Cube
/// a plain message to the person at p
fn tell_info(g: &Game, p: PlayerId, text: &str) {
    if let Some(h) = super::human_of(g, p) {
        h.tell(p, intern("info"), text);
    }
}

/// Cosmic Cube's trigger for a person: shown the top six cards (`top`, top first), asked which spell with mana value
/// `cap` or less to cast without paying its mana cost, or none. Offered: the nonland cards within the cap that no lock
/// stops and whose cost increase (`mana::cost_of_free`: Grand Arbiter Augustin IV, Aura of Silence) the person can pay.
/// A chosen card asks for its target and any additional cost (`triggers_t1::free_cast`, which returns the costs for the
/// caller to pay), then to pay the increase, which is paid here. None: nothing is cast (nothing chosen, the target prompt
/// cancelled, the increase declined), so all six go to the bottom.
pub fn cube_choose(
    g: &mut Game,
    p: PlayerId,
    top: &[CardId],
    cap: i32,
) -> Res<Option<(CardId, Ctx, super::specs::Costs)>> {
    let names: Vec<String> = top.iter().map(|&c| cards_name(g, c).to_string()).collect();
    tell_info(g, p, &format!("Cosmic Cube: you look at {}.", names.join(", ")));
    let ok: Vec<CardId> = top
        .iter()
        .copied()
        .filter(|&c| {
            let d = g.db.get(c);
            if d.land || d.cmc as i32 > cap || !crate::engine::cast::castable(g, p, c, "lib") {
                return false;
            }
            let (n, _) = crate::engine::mana::cost_of_free(g, p, c).parts();
            n == 0 || mana::can_tap_to_pay_for(g, p, c, n, "")
        })
        .collect();
    // (cast as the trigger resolves: not under an opponent's Teferi, Time Raveler)
    if ok.is_empty() || !crate::impls::line_check::instant_speed_ok(g, p) {
        return Ok(None);
    }
    let labels: Vec<String> = ok.iter().map(|&c| choices::card_label(g, c)).collect();
    let prompt = format!("Cosmic Cube: cast a spell with mana value {cap} or less without paying its mana cost?");
    let Some(k) = choices::choose(g, p, "choose", &prompt, &labels, Some("cast nothing"), None)? else {
        return Ok(None);
    };
    let c = ok[k];
    let Some((ctx, costs)) = super::triggers_t1::free_cast(g, p, c)? else { return Ok(None) };
    let name = cards_name(g, c).to_string();
    let prompt = move |n: u32| format!("Cosmic Cube: pay {{{n}}} (a cost increase) to cast {name} free?");
    if !crate::engine::cast::pay_free_asking(g, p, c, "lib", Some(&prompt))?.ok() {
        return Ok(None); // the cost increase is declined or can't be paid
    }
    Ok(Some((c, ctx, costs)))
}

// ------------------------------------------------------------------ the Helm loop: repeat the attack
fn repeat_key() -> Sym {
    intern("ur_repeat")
}

fn dest_key(q: PlayerId) -> Sym {
    intern(&format!("ur_repeat_at_{}", q.0))
}

/// Has p declared "repeat the attack in every additional combat" this turn?
pub fn repeat_on(g: &Game, p: PlayerId) -> bool {
    g.player(p).flag_turn.get(repeat_key()) == Some(&g.turn_stamp())
}

fn set_dest(g: &mut Game, p: PlayerId, q: PlayerId) {
    let stamp = g.turn_stamp();
    g.player_mut(p).flag_turn.insert(dest_key(q), stamp);
}

/// the opponent the repeated attack goes to: the one chosen, or, once they are out, the next one in turn order
fn repeat_dest(g: &mut Game, p: PlayerId) -> Option<PlayerId> {
    let stamp = g.turn_stamp();
    let opps: Vec<PlayerId> = g.after(p).filter(|&q| g.player(q).alive).collect();
    if let Some(&q) = opps.iter().find(|&&q| g.player(p).flag_turn.get(dest_key(q)) == Some(&stamp)) {
        return Some(q);
    }
    let q = *opps.first()?;
    set_dest(g, p, q);
    crate::glog!(g, "  {} repeats the attack at {} now", pname(g, p), pname(g, q));
    Some(q)
}

/// Is the Helm loop live: p controls Helm of the Host worn by Godo or Combat Celebrant (the Helm makes a token of it
/// every combat, and its first attack adds a combat)?
pub fn loop_live(g: &Game, p: PlayerId) -> bool {
    g.player(p).perms.iter().any(|&h| {
        live(g, h)
            && g.perm(h).cd.is_some_and(|c| cards_name(g, c) == HELM)
            && g.perm(h).attached.is_some_and(|a| {
                live(g, a)
                    && g.is_creature(a)
                    && g.perm(a).cd.is_some_and(|c| matches!(cards_name(g, c), GODO | CELEBRANT))
            })
    })
}

/// In repeat mode the attack is declared for the person: everything that can attack, at the chosen opponent.
pub fn repeat_attack(g: &mut Game, p: PlayerId, cands: &[PermId]) -> Option<Vec<(PlayerId, Vec<PermId>)>> {
    if !repeat_on(g, p) {
        return None;
    }
    let q = repeat_dest(g, p)?;
    crate::glog!(g, "  {} attacks {} with {} creature(s) (repeat)", pname(g, p), pname(g, q), cands.len());
    Some(vec![(q, cands.to_vec())])
}

/// After the person declared an attack with the loop live, offer to repeat it in every additional combat this turn
pub fn offer_repeat(g: &mut Game, p: PlayerId, groups: &[(PlayerId, Vec<PermId>)]) -> Res {
    let stamp = g.turn_stamp();
    let declined = intern("ur_repeat_declined");
    if repeat_on(g, p)
        || g.player(p).flag_turn.get(declined) == Some(&stamp)
        || groups.len() != 1
        || !g.human_walker_atk.is_empty()
        || !loop_live(g, p)
    {
        return Ok(());
    }
    let q = groups[0].0;
    let prompt = format!(
        "Helm loop: repeat this in every additional combat this turn, with everything that can attack at {}? \
         (No more attack prompts. Blocks, damage and answers stay real; Godo's searches are skipped and \
         Combat Celebrant exerts.)",
        pname(g, q)
    );
    let labels = ["yes, repeat the attack".to_string(), "no, I'll declare each combat".to_string()];
    if choices::choose_one(g, p, "choose", &prompt, &labels)? != 0 {
        g.player_mut(p).flag_turn.insert(declined, stamp); // asked once a turn
    } else {
        g.player_mut(p).flag_turn.insert(repeat_key(), stamp);
        set_dest(g, p, q);
        crate::glog!(g, "  {} will repeat the attack at {} in every additional combat", pname(g, p), pname(g, q));
    }
    Ok(())
}

// ------------------------------------------------------------------ attaching: the person chooses
/// "you may attach it to target creature you control" (Hammer of Nazahn, Sigarda's Aid): the creature the person
/// picks, or None for no attach
pub fn pick_attach_target(g: &Game, p: PlayerId, source: &str, e: PermId) -> Res<Option<PermId>> {
    let cre: Vec<PermId> =
        g.player(p).perms.iter().copied().filter(|&m| live(g, m) && g.is_creature(m) && m != e).collect();
    if cre.is_empty() {
        return Ok(None);
    }
    let labels: Vec<String> = cre.iter().map(|&m| legal::describe_target(g, p, super::Target::Perm(m))).collect();
    let prompt = format!("{source}: attach {} to which creature?", g.perm(e).name);
    Ok(choices::choose(g, p, "target", &prompt, &labels, Some("don't attach"), None)?.map(|k| cre[k]))
}

// ------------------------------------------------------------------ Brass Squire
fn squire_go(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    // {T}: attach target Equipment you control to target creature you control (instant speed)
    if g.perm(m).tapped {
        return Ok(Some("Brass Squire is tapped.".into()));
    }
    if crate::engine::combat::tap_sick(g, m) {
        return Ok(Some("Brass Squire has summoning sickness (it came under your control this turn).".into()));
    }
    let eqs: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&e| live(g, e) && g.perm(e).cd.is_some_and(|c| g.db.get(c).has_subtype("equipment")))
        .collect();
    if eqs.is_empty() {
        return Ok(Some("You control no Equipment to attach.".into()));
    }
    let labels: Vec<String> = eqs
        .iter()
        .map(|&e| {
            let on = g
                .perm(e)
                .attached
                .filter(|&t| live(g, t))
                .map_or(String::new(), |t| format!(" (on {})", g.perm(t).name));
            format!("{}{on}", g.perm(e).name)
        })
        .collect();
    let Some(i) =
        choices::choose(g, p, "target", "Brass Squire: attach which Equipment?", &labels, Some("cancel"), None)?
    else {
        return Ok(None);
    };
    let e = eqs[i];
    let cre: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&c| live(g, c) && g.is_creature(c) && g.perm(e).attached != Some(c))
        .collect();
    if cre.is_empty() {
        return Ok(Some(format!("{} has no other creature of yours to go on.", g.perm(e).name)));
    }
    let labels: Vec<String> = cre.iter().map(|&c| legal::describe_target(g, p, super::Target::Perm(c))).collect();
    let prompt = format!("Brass Squire: attach {} to which creature?", g.perm(e).name);
    let Some(j) = choices::choose(g, p, "target", &prompt, &labels, Some("cancel"), None)? else { return Ok(None) };
    let to = cre[j];
    g.perm_mut(m).tapped = true;
    crate::glog!(g, "  {} activates Brass Squire: {} to {}", pname(g, p), g.perm(e).name, g.perm(to).name);
    let (eqs0, cre0) = (eqs.clone(), cre.clone());
    let at = std::cell::Cell::new(to);
    stack::ability_run_w(
        g,
        p,
        Some(m),
        None,
        "attach Equipment",
        Some(5.0),
        crate::engine::stack::aim_cell(&at, crate::engine::stack::rule::among(&cre0))
            .map(crate::engine::stack::AimCell::one_of_more),
        0.0,
        |g, is_copy| {
            let (mut e, mut to) = (e, at.get());
            if is_copy {
                // "you may choose new targets for the copy": the Equipment and the creature
                let es: Vec<PermId> = eqs0.iter().copied().filter(|&x| live(g, x)).collect();
                if !es.is_empty() {
                    let labels: Vec<String> = es.iter().map(|&x| g.perm(x).name.to_string()).collect();
                    let prompt = "The copy of Brass Squire's ability: attach which Equipment?";
                    if let Some(i) = choices::choose(g, p, "target", prompt, &labels, Some("keep the target"), None)? {
                        e = es[i];
                    }
                }
                let cs: Vec<PermId> = cre0.iter().copied().filter(|&x| live(g, x)).collect();
                if !cs.is_empty() {
                    let labels: Vec<String> =
                        cs.iter().map(|&c| legal::describe_target(g, p, super::Target::Perm(c))).collect();
                    let prompt =
                        format!("The copy of Brass Squire's ability: attach {} to which creature?", g.perm(e).name);
                    if let Some(j) = choices::choose(g, p, "target", &prompt, &labels, Some("keep the target"), None)? {
                        to = cs[j];
                    }
                }
            }
            if live(g, e) && live(g, to) {
                crate::impls::cloud::attach(g, e, to);
            }
            Ok(())
        },
    )?;
    Ok(None)
}

// ------------------------------------------------------------------ Peter Parker's Camera
fn camera_go(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    let x = g.perm(m);
    if x.tapped {
        return Ok(Some("Peter Parker's Camera is tapped.".into()));
    }
    if x.data.int(DataKey::Counters) <= 0 {
        return Ok(Some("Peter Parker's Camera has no film counters left.".into()));
    }
    let items: Vec<(u32, String)> = g
        .stack
        .iter()
        .rev()
        .filter(|it| it.controller == p && !it.countered && stack::copyable(it))
        .map(|it| (it.id, it.name.clone()))
        .collect();
    if items.is_empty() {
        return Ok(Some(
            "None of your activated or triggered abilities that can be copied is on the stack. Use the Camera while one is waiting to resolve.".into(),
        ));
    }
    if let Some(why) = mana::cost_problem(g, p, 2, "") {
        return Ok(Some(format!("Can't activate Peter Parker's Camera. {why}")));
    }
    let labels: Vec<String> = items.iter().map(|x| x.1.clone()).collect();
    let Some(k) =
        choices::choose(g, p, "target", "Peter Parker's Camera: copy which ability?", &labels, Some("cancel"), None)?
    else {
        return Ok(None);
    };
    if let Some(why) = mana::pay_from_pool(g, p, 2, "") {
        return Ok(Some(why));
    }
    g.perm_mut(m).tapped = true;
    let n = g.perm(m).data.int(DataKey::Counters);
    g.perm_mut(m).data.set(DataKey::Counters, Val::Int(n - 1));
    crate::glog!(g, "  {} activates Peter Parker's Camera: copies {}", pname(g, p), items[k].1);
    // the Camera's own ability is on the stack above it: if that is countered, nothing is copied
    let target = items[k].0;
    stack::ability_run_w(
        g,
        p,
        Some(m),
        None,
        "copy target activated or triggered ability",
        Some(3.0),
        None,
        0.0,
        |g, is_copy| {
            let mut id = target;
            if is_copy {
                // "you may choose a new target for the copy": another ability of yours still on the stack
                let now: Vec<(u32, String)> = g
                    .stack
                    .iter()
                    .rev()
                    .filter(|it| it.controller == p && !it.countered && stack::copyable(it))
                    .map(|it| (it.id, it.name.clone()))
                    .collect();
                let labels: Vec<String> = now.iter().map(|x| x.1.clone()).collect();
                let prompt = "The copy of Peter Parker's Camera's ability: copy which ability?";
                if let Some(j) = choices::choose(g, p, "target", prompt, &labels, Some("keep the target"), None)? {
                    id = now[j].0;
                }
            }
            stack::copy_trigger(g, p, id).map(|_| ())
        },
    )?;
    Ok(None)
}

/// Does the person get priority on their own ability (item) so that the Camera can copy it?
pub fn camera_window(g: &Game, q: PlayerId, it: &crate::state::StackItem) -> bool {
    it.controller == q
        && it.kind != StackKind::Spell
        && (it.imp >= 5.0 || it.ctx.copy_worth.is_some())
        && stack::copyable(it)
        && stack::camera_ready(g, q)
        && !repeat_on(g, q)
}

// ------------------------------------------------------------------ Jaxis, the Troublemaker
fn jaxis_go(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    // {R}, {T}, discard a card: a token that's a copy of another target creature you control; haste; draw a card when
    // it dies; sacrificed at the beginning of the next end step. Sorcery speed
    if let Some(why) = legal::sorcery_timing(g, p) {
        return Ok(Some(why.replace("do that", "activate Jaxis")));
    }
    if g.perm(m).tapped {
        return Ok(Some("Jaxis, the Troublemaker is tapped.".into()));
    }
    if crate::engine::combat::tap_sick(g, m) {
        return Ok(Some("Jaxis has summoning sickness (it came under your control this turn).".into()));
    }
    if g.player(p).hand.is_empty() {
        return Ok(Some("You have no card to discard.".into()));
    }
    if let Some(why) = mana::cost_problem(g, p, 0, "R") {
        return Ok(Some(format!("Can't activate Jaxis. {why}")));
    }
    let cre: Vec<PermId> =
        g.player(p).perms.iter().copied().filter(|&c| live(g, c) && g.is_creature(c) && c != m).collect();
    if cre.is_empty() {
        return Ok(Some("You control no other creature to copy.".into()));
    }
    let labels: Vec<String> = cre.iter().map(|&c| legal::describe_target(g, p, super::Target::Perm(c))).collect();
    let Some(k) = choices::choose(g, p, "target", "Jaxis: copy which creature?", &labels, Some("cancel"), None)? else {
        return Ok(None); // targets first, then the costs
    };
    let t = cre[k];
    let hand = g.player(p).hand.clone();
    let d = choices::pick_cards(g, p, &hand, 1, "Jaxis: discard a card", "choose")?[0];
    if let Some(why) = mana::pay_from_pool(g, p, 0, "R") {
        return Ok(Some(why));
    }
    g.perm_mut(m).tapped = true;
    zones::discard_cards(g, p, &[d])?;
    crate::glog!(g, "  {} activates Jaxis: copy {} (discards {})", pname(g, p), g.perm(t).name, cards_name(g, d));
    let label = format!("copy {}", g.perm(t).name);
    let at = std::cell::Cell::new(t);
    stack::ability_run_w(
        g,
        p,
        Some(m),
        None,
        &label,
        None,
        crate::engine::stack::aim_cell(&at, crate::engine::stack::rule::among(&cre)),
        0.0,
        |g, is_copy| {
            let mut t = at.get();
            if is_copy {
                // "you may choose a new target for the copy"
                let now: Vec<PermId> = cre.iter().copied().filter(|&c| live(g, c)).collect();
                let labels: Vec<String> =
                    now.iter().map(|&c| legal::describe_target(g, p, super::Target::Perm(c))).collect();
                let prompt = "The copy of Jaxis's ability: copy which creature?";
                if let Some(k) = choices::choose(g, p, "target", prompt, &labels, Some("keep the target"), None)? {
                    t = now[k];
                }
            }
            if !live(g, t) {
                return Ok(());
            }
            if let Some(tok) = zones::enter_copy_of(g, p, t, None)? {
                let y = g.perm_mut(tok);
                y.sick = false; // haste
                y.data.set(DataKey::JaxisCopy, Val::Bool(true)); // drawn for and sacrificed at the end step (Jaxis's own hook)
                y.data.set(DataKey::CopySac, Val::Player(p));
            }
            crate::engine::life::check_state(g)
        },
    )?;
    Ok(None)
}

/// the person's abilities of Brass Squire, Peter Parker's Camera and Jaxis (None: not one of these cards)
pub fn abilities(nm: &str) -> Option<Vec<PermAbility>> {
    Some(match nm {
        "Brass Squire" => {
            vec![ability("{T}: attach target Equipment you control to target creature you control", squire_go)]
        }
        "Peter Parker's Camera" => vec![ability(
            "{2}, {T}, remove a film counter: copy target activated or triggered ability you control",
            camera_go,
        )],
        "Jaxis, the Troublemaker" => vec![ability(
            "{R}, {T}, discard a card: a hasty token copy of another creature you control (sorcery speed)",
            jaxis_go,
        )],
        "Lathliss, Dragon Queen" => {
            vec![ability(
                "{1}{R}: Dragons you control get +1/+0 until end of turn (as many times as you can pay)",
                lathliss_go,
            )]
        }
        _ => return None,
    })
}

// ------------------------------------------------------------------ Lathliss, Dragon Queen (model-gaps-b3)
/// {1}{R}: Dragons you control get +1/+0 until end of turn. Any time you have priority; the person chooses how many
/// times, up to what the pool pays ({1}{R} each: at most the red mana, at most half the mana). Each activation is its own
/// ability on the stack; with Rings of Brighthearth the run has one answer, as Staff of Domination's draws do. (The AI's
/// option, `t45_urdragon::lathliss_options`, is not reached by a person.)
fn lathliss_go(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if !live(g, m) {
        return Ok(Some("Lathliss, Dragon Queen isn't on the battlefield.".into()));
    }
    let payable = |g: &Game, k: u32| mana::cost_problem(g, p, k, &"R".repeat(k as usize)).is_none();
    if !payable(g, 1) {
        let why = mana::cost_problem(g, p, 1, "R").unwrap_or_default();
        return Ok(Some(format!("Can't activate Lathliss, Dragon Queen. {why}")));
    }
    // the most activations the pool pays (paying k times is monotone: double, then bisect)
    let mut hi = 1u32;
    while hi < 1 << 20 && payable(g, hi * 2) {
        hi *= 2;
    }
    let (mut lo, mut top) = (hi, (hi * 2).min(1 << 20));
    while lo < top {
        let mid = lo + (top - lo).div_ceil(2);
        if payable(g, mid) {
            lo = mid;
        } else {
            top = mid - 1;
        }
    }
    let xs: Vec<u32> = choices::amount_choices(lo).into_iter().filter(|&x| x >= 1).collect();
    let labels: Vec<String> =
        xs.iter().map(|x| format!("{x} time{}: Dragons get +{x}/+0", if *x == 1 { "" } else { "s" })).collect();
    let Some(i) = choices::choose(
        g,
        p,
        "choose",
        "Lathliss, Dragon Queen: activate {1}{R} how many times?",
        &labels,
        Some("cancel"),
        None,
    )?
    else {
        return Ok(None);
    };
    let n = xs[i];
    let auto = if n > 1 && !stack::rings_of(g, p).is_empty() {
        Some(choices::yes_no(
            g,
            p,
            "Rings of Brighthearth: pay {2} to copy each activation (two pumps for each {1}{R})?",
        )?)
    } else {
        None
    };
    for _ in 0..n {
        if !live(g, m) || mana::pay_from_pool(g, p, 1, "R").is_some() {
            break;
        }
        stack::with_rings_auto(auto, || {
            stack::ability_run(g, p, Some(m), None, "Dragons get +1/+0", None, None, |g| {
                crate::impls::t45_urdragon::lathliss_pump(g, p);
                Ok(())
            })
        })?;
    }
    Ok(None)
}

// ------------------------------------------------------------------ Twinflame and Dualcaster Mage
fn my_creatures(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.player(p).perms.iter().copied().filter(|&m| live(g, m) && g.is_creature(m)).collect()
}

/// Twinflame's effect: a token copy of each creature, with haste, exiled at the beginning of the next end step. When
/// the tokens are made by a copy of the spell, `spell` is the original still on the stack: a Dualcaster Mage token's
/// enter trigger may copy it.
pub fn twinflame_tokens(g: &mut Game, p: PlayerId, targets: &[PermId], spell: Option<(CardId, &Ctx)>) -> Res {
    let batch = targets.len() > 1 && choices::batch_begin(g, p); // Terror of the Peaks and the like: asked once
    let r = twinflame_tokens_in(g, p, targets, spell);
    choices::batch_end(g, batch);
    r
}

fn twinflame_tokens_in(g: &mut Game, p: PlayerId, targets: &[PermId], spell: Option<(CardId, &Ctx)>) -> Res {
    for &m in targets {
        if !g.player(p).perms.contains(&m) {
            continue;
        }
        let cp = match g.perm(m).cd {
            Some(_) => zones::enter_copy_of(g, p, m, None)?,
            None => {
                // a token with no card: the same creature token
                let x = g.perm(m);
                let mut spec = zones::Tokens::new(1, x.pow);
                spec.tgh = Some(x.tgh);
                spec.fly = x.fly;
                spec.color = Some(x.colors);
                spec.types = x.ttypes.clone();
                spec.sick = false;
                zones::make_tokens(g, p, spec)?.first().copied()
            }
        };
        let Some(cp) = cp else { continue };
        let x = g.perm_mut(cp);
        x.sick = false; // haste; exiled at the end step
        x.temp = true;
        if g.perm(cp).on_bf && g.perm(cp).cd.is_some_and(|c| cards_name(g, c) == DUALCASTER) {
            let original = spell.and_then(|(c, _)| {
                cards::copyable_spells(g).into_iter().find(|&id| cards::spell_there(g, id).is_some_and(|x| x.0 == c))
            });
            dualcaster_etb(g, p, cp, original)?;
        }
    }
    Ok(())
}

/// A copy of Twinflame resolves for the person: it has as many targets as the spell had, and they may be changed
pub fn twinflame_copy(g: &mut Game, p: PlayerId, spell: CardId, ctx: &Ctx) -> Res {
    let slots = ctx.perms.len().max(1);
    let mut chosen: Vec<PermId> = vec![];
    for i in 0..slots {
        let cands: Vec<PermId> = my_creatures(g, p).into_iter().filter(|m| !chosen.contains(m)).collect();
        if cands.is_empty() {
            break;
        }
        let keep = ctx.perms.get(i).copied().filter(|m| cands.contains(m));
        if cands.len() == 1 {
            chosen.push(cands[0]);
            continue;
        }
        let labels: Vec<String> = cands.iter().map(|&m| legal::describe_target(g, p, super::Target::Perm(m))).collect();
        let cancel = keep.map(|k| format!("keep the same target ({})", g.perm(k).name));
        let prompt = format!("The copy of Twinflame: target creature #{} ({} in all)", i + 1, slots);
        match choices::choose(g, p, "target", &prompt, &labels, cancel.as_deref(), None)? {
            Some(k) => chosen.push(cands[k]),
            None => chosen.extend(keep),
        }
    }
    let names: Vec<String> = chosen.iter().map(|&m| g.perm(m).name.to_string()).collect();
    crate::glog!(g, "    the copy of Twinflame makes hasty token copies of {}", names.join(", "));
    twinflame_tokens(g, p, &chosen, Some((spell, ctx)))
}

fn bf_last_named(g: &Game, p: PlayerId, name: &str) -> Option<PermId> {
    g.player(p)
        .perms
        .iter()
        .rev()
        .copied()
        .find(|&m| live(g, m) && g.perm(m).cd.is_some_and(|c| cards_name(g, c) == name))
}

/// Dualcaster Mage entered (flashed in, or a token): "When this creature enters, copy target instant or sorcery
/// spell. You may choose new targets for the copy." `spell` is the spell it responds to, on the stack with its
/// targets; with no spell there is nothing to copy. The person may copy it (once, by hand) or, with Twinflame under
/// their own control before combat, run the loop.
pub fn dualcaster_etb(g: &mut Game, p: PlayerId, dm: PermId, spell: Option<u32>) -> Res {
    let Some((id, (sc, ..))) = spell.and_then(|id| Some((id, cards::spell_there(g, id)?))) else { return Ok(()) };
    let d = g.db.get(sc);
    if !(d.instant || d.sorcery) || !live(g, dm) {
        return Ok(());
    }
    let sname = d.name.to_string();
    if !stack::trigger_window(g, p, Some(dm), "copy target instant or sorcery spell", Some(6.0))? || !live(g, dm) {
        return Ok(());
    }
    let can_loop = sname == TWINFLAME
        && g.active == Some(p)
        && g.step == Step::Main1
        && cards::spell_there(g, id).is_some_and(|it| it.1 == p);
    let mut labels = vec![format!("copy {sname} (you may choose new targets)")];
    if can_loop {
        labels.push(
            "the loop: copy it again and again, aimed at a Dualcaster Mage each time (infinitely many hasty Dualcaster Mages to attack with)"
                .to_string(),
        );
    }
    let prompt = format!("Dualcaster Mage: copy {sname}?");
    let Some(k) = choices::choose(g, p, "choose", &prompt, &labels, Some("don't copy"), None)? else { return Ok(()) };
    if k == 0 {
        let Some((sc, _, ctx)) = cards::spell_there(g, id) else { return Ok(()) };
        crate::glog!(g, "    Dualcaster Mage copies {sname}");
        return crate::engine::cast::copy_spell(g, p, sc, Some(&ctx), false);
    }
    dualcaster_loop(g, p, dm)
}

/// the number of hasty Dualcaster Mages that kill the table through any blockers (2 damage each)
fn loop_tokens(g: &Game, p: PlayerId) -> usize {
    let mut n = 5;
    for q in g.opps(p) {
        let blockers =
            g.player(q).perms.iter().filter(|&&m| live(g, m) && g.is_creature(m) && !g.perm(m).tapped).count();
        n += ((g.player(q).life.max(0) as usize) + 1) / 2 + blockers;
    }
    n.clamp(10, 200)
}

/// Dualcaster Mage + Twinflame, as a table shortcut: the opponents get a window to answer a key piece, then the
/// infinite copies are played out as enough hasty Dualcaster Mage tokens to kill the table (exiled at the end step),
/// to attack with: blocks and damage are real.
fn dualcaster_loop(g: &mut Game, p: PlayerId, dm: PermId) -> Res {
    crate::glog!(g, "  {} goes for the Dualcaster Mage + Twinflame loop", pname(g, p));
    if crate::ai::combo_interrupted(g, p, "urdragon", &[dm])? {
        crate::glog!(g, "    ...the loop is stopped");
        return Ok(());
    }
    let n = loop_tokens(g, p);
    let mut made = 0;
    let batch = choices::batch_begin(g, p); // Terror of the Peaks and the like: one question for all the tokens
    for _ in 0..n {
        let r = zones::enter_copy_of(g, p, dm, None);
        let Some(t) = r.inspect_err(|_| choices::batch_end(g, batch))? else { break };
        let x = g.perm_mut(t);
        x.sick = false;
        x.temp = true;
        made += 1;
    }
    choices::batch_end(g, batch);
    crate::glog!(
        g,
        "    {made} hasty Dualcaster Mages (as good as infinite; exiled at the end step): attack with them"
    );
    crate::engine::life::check_state(g)
}

/// The person casts Dualcaster Mage in response to a spell: the creature spell resolves, then its enter trigger copies
/// the instant or sorcery spell they pick. None, or why not
pub fn dualcaster_flash(g: &mut Game, p: PlayerId, c: CardId) -> Res<Why> {
    // (rules let it be cast with no spell to copy; a person who asks for that gets the refusal instead of a lost card)
    if cards::copyable_spells(g).is_empty() {
        return Ok(Some("Dualcaster Mage: there is no instant or sorcery spell to copy.".into()));
    }
    if !crate::engine::cast::castable(g, p, c, "hand") {
        return Ok(Some("Something on the battlefield stops you casting that right now.".into()));
    }
    let cost = crate::engine::mana::named_cost(g, p, c, 1, "RR");
    if let Some(why) = mana::pay_card_from_pool(g, p, c, cost.generic(), cost.pips()) {
        return Ok(Some(format!("Can't cast Dualcaster Mage. {why}")));
    }
    crate::glog!(g, "  {} flashes in Dualcaster Mage", pname(g, p));
    if crate::engine::cast::cast_card(g, p, c, "hand", Default::default())?
        && !g.over
        && let Some(dm) = bf_last_named(g, p, DUALCASTER)
    {
        cards::dualcaster_copy(g, p, dm)?;
    }
    Ok(None)
}

// ------------------------------------------------------------------ the Ur-Dragon deck's three loops
// The catalogue (`impls/t45_urdragon_combos.rs`) plays these for a bot: the steps with their answer windows, then a
// finish. The person gets the same steps (the engine's own casts, Miirym's trigger, the opponents' windows and the
// pieces-must-survive check) and a finish that makes the tokens the loop makes, as many as the person asks for. It is an
// ability on every piece on the battlefield, listed only while the catalogue's `ready` holds (the pieces out, the
// timing, and the whole line's mana in the pool); the person can always cancel and play it by hand.

const ASTRAL: &str = "Astral Dragon";
const MIRROR_CARD: &str = "Cursed Mirror";
const GARTH: &str = "Garth One-Eye";
const LOOP_MIRROR: &str = "Astral Dragon + Cursed Mirror";
const LOOP_MIIRYM: &str = "Miirym + Astral Dragon + Doubling Season";
const LOOP_GARTH: &str = "Garth One-Eye + Twinflame + Spark Double + Doubling Season";

/// the loops of the catalogue that are live for p and have the permanent m as a piece
fn live_loops(g: &Game, p: PlayerId, m: PermId) -> Vec<&'static str> {
    let Some(cd) = g.perm(m).cd else { return vec![] };
    if !live(g, m) {
        return vec![];
    }
    let nm = cards_name(g, cd);
    [LOOP_MIRROR, LOOP_MIIRYM, LOOP_GARTH]
        .into_iter()
        .filter(|&part| {
            let Some(i) = combos::combo_index(part) else { return false };
            combos::all()[i].groups.iter().any(|grp| grp.contains(&nm)) && combos::ready_to_go(g, p, i)
        })
        .collect()
}

/// "start the loop" on each piece of a live Ur-Dragon loop (Astral Dragon + Cursed Mirror; Miirym + Astral Dragon +
/// Doubling Season; Garth One-Eye + Twinflame + Spark Double + Doubling Season)
pub fn loop_abilities(g: &Game, p: PlayerId, m: PermId) -> Vec<PermAbility> {
    live_loops(g, p, m)
        .into_iter()
        .map(|part| {
            let what = match part {
                LOOP_MIRROR | LOOP_MIIRYM => "cast Astral Dragon",
                _ => "cast Twinflame",
            };
            ability(format!("start the loop: {part} ({what} and play the loop out)"), move |g: &mut Game, p, _m| {
                go_loop(g, p, part)
            })
        })
        .collect()
}

fn round_labels(kill: &str) -> Vec<String> {
    let mut v = vec![kill.to_string()];
    v.extend(["once around", "twice around", "three times around", "five times around"].map(String::from));
    v
}

/// hasty creatures it takes to kill every opponent through their untapped blockers, at `pow` damage each
fn attackers_needed(g: &Game, p: PlayerId, pow: i32) -> usize {
    let pow = pow.max(1) as usize;
    let mut n = 3;
    for q in g.opps(p).filter(|&q| g.player(q).alive) {
        let blockers =
            g.player(q).perms.iter().filter(|&&m| live(g, m) && g.is_creature(m) && !g.perm(m).tapped).count();
        n += (g.player(q).life.max(0) as usize).div_ceil(pow) + blockers;
    }
    n.clamp(5, crate::engine::zones::TOKEN_CAP)
}

/// p's creatures that are named `name`, can attack now (untapped, not summoning sick)
fn ready_attackers(g: &Game, p: PlayerId, name: &str) -> usize {
    g.player(p)
        .perms
        .iter()
        .filter(|&&m| {
            let x = g.perm(m);
            live(g, m) && g.is_creature(m) && !x.tapped && !x.sick && x.cd.is_some_and(|c| cards_name(g, c) == name)
        })
        .count()
}

fn go_loop(g: &mut Game, p: PlayerId, part: &'static str) -> Res<Why> {
    let Some(i) = combos::combo_index(part) else { return Ok(Some("That loop is not in the catalogue.".into())) };
    if !combos::ready_to_go(g, p, i) {
        return Ok(Some(format!(
            "The loop ({part}) is not live: it needs the pieces out, the card in hand, the whole line's mana in your pool \
             and (Astral Dragon + Cursed Mirror, Garth) a combat still to come."
        )));
    }
    let (prompt, labels, finish): (String, Vec<String>, [fn(&mut Game, PlayerId) -> Res; 5]) = match part {
        LOOP_MIRROR => (
            "Astral Dragon + Cursed Mirror: cast Astral Dragon (the opponents may answer it, its trigger and the pieces). \
             Each hasty Dragon copy of the Mirror makes two more. How far?"
                .into(),
            round_labels("until there are enough hasty Dragons to kill the table (up to the token cap)"),
            [
                mirror_finish::<0>,
                mirror_finish::<1>,
                mirror_finish::<2>,
                mirror_finish::<3>,
                mirror_finish::<5>,
            ],
        ),
        LOOP_GARTH => (
            "Garth + Twinflame + Spark Double + Doubling Season: cast Twinflame on Spark Double's Garth, Regrowth brings \
             it back (the opponents may answer each). Then Twinflame again on every Garth. How far?"
                .into(),
            round_labels("until there are enough hasty Garths to kill the table (up to the token cap)"),
            [garth_finish::<0>, garth_finish::<1>, garth_finish::<2>, garth_finish::<3>, garth_finish::<5>],
        ),
        _ => (
            "Miirym + Astral Dragon + Doubling Season: cast Astral Dragon (the opponents may answer it, its trigger and \
             the pieces). Miirym's copy and every Project Image add Doubling Seasons: the board grows without bound. How \
             many 3/3 flying Dragon tokens (summoning sick; the next combat is the kill)?"
                .into(),
            vec![
                "fill the battlefield (up to the token cap)".to_string(),
                "about a hundred".to_string(),
                "about fifty".to_string(),
                "about ten".to_string(),
                "about five".to_string(),
            ],
            [flood::<0>, flood::<100>, flood::<50>, flood::<10>, flood::<5>],
        ),
    };
    let Some(k) = choices::choose(g, p, "choose", &prompt, &labels, Some("cancel, I'll play it by hand"), None)? else {
        return Ok(None);
    };
    let cmb = combos::all()[i];
    let person = Combo {
        name: cmb.name,
        groups: cmb.groups,
        ready: cmb.ready,
        mana: cmb.mana,
        finish: Some(finish[k]),
        xcost: cmb.xcost,
        steps: cmb.steps,
        takes: cmb.takes,
    };
    crate::glog!(g, "  {} goes for the {part} loop", pname(g, p));
    let batch = choices::batch_begin(g, p); // Terror of the Peaks and the like: one question for all the tokens
    let r = combos::run_steps(g, p, &person);
    choices::batch_end(g, batch);
    r?;
    crate::engine::life::check_state(g)?;
    Ok(None)
}

/// Astral Dragon + Cursed Mirror: each Astral Dragon's Project Image makes two Cursed Mirror tokens, each entering as a
/// copy of Astral Dragon with haste (an artifact too) whose own Project Image makes two more. `R` rounds, or (0) until
/// the hasty Dragons could kill the table. The Mirror copies last until end of turn, then the tokens are Mirrors again.
fn mirror_finish<const R: usize>(g: &mut Game, p: PlayerId) -> Res {
    let (Some(astral), Some(mirror)) = (g.db.id(ASTRAL), g.db.id(MIRROR_CARD)) else { return Ok(()) };
    let exc = CopyExc { add_types: Types::ARTIFACT, haste: true, revert_to: Some(mirror), ..CopyExc::default() };
    let need = |g: &Game| if R == 0 { attackers_needed(g, p, 3) } else { usize::MAX };
    // the Project Image of the Dragon just cast stands in for the first round (its step only checked the pieces)
    let (mut triggers, mut rounds) = (1, 0);
    g.combo_spell = true; // the Dragons' own Project Image is the loop itself: no per-token prompt
    let r = (|| -> Res {
        while !g.over && triggers > 0 && (R == 0 || rounds < R) && ready_attackers(g, p, ASTRAL) < need(g) {
            let per = crate::engine::repl::creature_tokens(g, p, 2) as usize;
            let mut made = 0;
            'round: for _ in 0..triggers {
                for _ in 0..per {
                    let Some(t) = zones::enter_token_copy_with(g, p, astral, Some(exc))? else { break 'round };
                    if g.perm(t).on_bf {
                        g.perm_mut(t).sick = false; // haste
                        made += 1;
                    }
                }
            }
            rounds += 1;
            triggers = made;
            crate::glog!(g, "    round {rounds}: {made} more hasty Astral Dragons (Cursed Mirror copies)");
        }
        Ok(())
    })();
    g.combo_spell = false;
    r?;
    crate::glog!(
        g,
        "    {} hasty Astral Dragons can attack (the Mirror tokens go back to being Mirrors next turn)",
        ready_attackers(g, p, ASTRAL)
    );
    crate::engine::life::check_state(g)
}

/// Garth + Twinflame + Spark Double + Doubling Season, after the first Twinflame and Regrowth: Twinflame again on every
/// Garth (strive paid for by the Black Lotuses the Garths make), a hasty token Garth for each, twice as many with
/// Doubling Season; the tokens are exiled at the end step. `R` rounds, or (0) until the hasty Garths could kill the table.
fn garth_finish<const R: usize>(g: &mut Game, p: PlayerId) -> Res {
    let garths = |g: &Game| -> Vec<PermId> {
        g.player(p)
            .perms
            .iter()
            .copied()
            .filter(|&m| live(g, m) && g.is_creature(m) && g.perm(m).cd.is_some_and(|c| cards_name(g, c) == GARTH))
            .collect()
    };
    let Some(&first) = garths(g).first() else { return Ok(()) };
    let pow = crate::engine::values::epow(g, first);
    let exc = CopyExc { haste: true, not_legendary: true, ..CopyExc::default() };
    let mut rounds = 0;
    let mut last: Vec<PermId> = vec![]; // the newest batch of token Garths
    let need = if R == 0 { attackers_needed(g, p, pow) } else { usize::MAX };
    while !g.over && (R == 0 || rounds < R) && ready_attackers(g, p, GARTH) < need {
        let targets = garths(g);
        let per = crate::engine::repl::creature_tokens(g, p, 1) as usize;
        let mut made = 0;
        last.clear();
        'round: for &t in &targets {
            for _ in 0..per {
                let Some(tok) = zones::enter_copy_of(g, p, t, Some(exc))? else { break 'round };
                if g.perm(tok).on_bf {
                    let x = g.perm_mut(tok);
                    x.sick = false; // haste
                    x.temp = true; // exiled at the beginning of the next end step
                    made += 1;
                    last.push(tok);
                }
            }
        }
        rounds += 1;
        crate::glog!(g, "    round {rounds}: Twinflame on {} Garth(s): {made} more hasty token Garths", targets.len());
        if made == 0 {
            break;
        }
    }
    garth_spare(g, p, &last)?;
    crate::glog!(g, "    {} hasty Garths can attack (exiled at the end step)", ready_attackers(g, p, GARTH));
    crate::engine::life::check_state(g)
}

/// The loop's Black Lotus and Braingeyser rounds, as the person's choice about the newest batch of token Garths: each
/// Garth that taps instead of attacking chooses a name. Black Lotus makes a Lotus (three mana of one colour); one Garth
/// may choose Braingeyser instead, cast for {X}{U}{U} out of the Lotuses' mana (target player draws X cards). The
/// mana left goes to the person's pool, in the colour they pick, for the rest of the phase. (The earlier rounds' Garths
/// stay untapped attackers, as before: their Lotuses were what paid for the next Twinflame.)
fn garth_spare(g: &mut Game, p: PlayerId, batch: &[PermId]) -> Res {
    let ready: Vec<PermId> = batch.iter().copied().filter(|&m| live(g, m) && !g.perm(m).tapped).collect();
    let n = ready.len();
    if n == 0 {
        return Ok(());
    }
    let mut ks: Vec<usize> = vec![0];
    ks.extend([1, 2, 3, 5, 10, 20, 50, 100].into_iter().filter(|&k| k < n));
    ks.push(n);
    let labels: Vec<String> = ks
        .iter()
        .map(|&k| match k {
            0 => format!("none: all {n} attack"),
            k if k == n => format!("all {n} tap: Black Lotus / Braingeyser (none of the new Garths attack)"),
            k => format!("{k} tap: Black Lotus / Braingeyser (the other {} attack)", n - k),
        })
        .collect();
    let prompt = format!(
        "Garth loop: the {n} newest token Garths are hasty and untapped. A Garth that taps chooses a name: Black Lotus \
         (three mana of one colour) or Braingeyser. How many tap instead of attacking?"
    );
    let k = ks[choices::choose_one(g, p, "choose", &prompt, &labels)?];
    if k == 0 {
        return Ok(());
    }
    for &m in &ready[..k] {
        g.perm_mut(m).tapped = true;
    }
    let mut lotuses = k;
    let mut budget = 3 * lotuses as u32;
    // Braingeyser: one of the tapped Garths, X drawn, {X}{U}{U} from the Lotuses' mana
    if k >= 2 {
        let me = p;
        let mut who: Vec<PlayerId> = vec![me];
        who.extend(g.opps(p).filter(|&q| g.player(q).alive));
        let labels: Vec<String> = ["no Braingeyser".to_string()]
            .into_iter()
            .chain(who.iter().map(|&q| {
                if q == p {
                    "Braingeyser: you draw X cards".to_string()
                } else {
                    format!("Braingeyser: {} draws X cards", pname(g, q))
                }
            }))
            .collect();
        let prompt = format!(
            "Garth loop: one of the {k} tapped Garths can choose Braingeyser ({{X}}{{U}}{{U}} out of the Lotuses' mana). Cast it?"
        );
        let w = choices::choose_one(g, p, "choose", &prompt, &labels)?;
        if w > 0 {
            let target = who[w - 1];
            lotuses -= 1;
            budget = 3 * lotuses as u32;
            let max_x = budget.saturating_sub(2).min(g.player(target).library.len() as u32);
            let xs = choices::amount_choices(max_x);
            let xl: Vec<String> = xs.iter().map(|x| format!("X = {x}")).collect();
            let prompt =
                format!("Braingeyser: {} draws X cards ({{X}}{{U}}{{U}} of the {budget} mana)", pname(g, target));
            let x = xs[choices::choose_one(g, p, "choose", &prompt, &xl)?];
            if x > 0 {
                budget -= x + 2;
                crate::glog!(g, "    a Garth's Braingeyser copy: {} draws {x} cards", pname(g, target));
                zones::draw(g, target, x, false)?;
            } else {
                lotuses += 1; // not cast after all: that Garth made a Lotus
                budget = 3 * lotuses as u32;
            }
        }
    }
    if budget > 0 {
        let cols = ["W", "U", "B", "R", "G"];
        let mut labels: Vec<String> = cols.iter().map(|c| format!("all {budget} mana as {{{c}}}")).collect();
        labels.push("spread over the five colours".to_string());
        let prompt = format!("Garth loop: Black Lotus mana, {budget} in all: which colour?");
        let c = choices::choose_one(g, p, "choose", &prompt, &labels)?;
        if c < 5 {
            g.player_mut(p).pool.add(cols[c].chars().next().unwrap(), budget);
        } else {
            for (i, col) in cols.iter().enumerate() {
                let share = budget / 5 + u32::from((i as u32) < budget % 5);
                g.player_mut(p).pool.add(col.chars().next().unwrap(), share);
            }
        }
        crate::glog!(g, "    {} Black Lotus mana ({budget}) is in the pool", pname(g, p));
    }
    Ok(())
}

/// Miirym + Astral Dragon + Doubling Season: about `N` 3/3 flying Dragon tokens (0: up to the token cap), the catalogue's
/// own finish with a number
fn flood<const N: u32>(g: &mut Game, p: PlayerId) -> Res {
    let mult = crate::engine::repl::creature_tokens(g, p, 1).max(1);
    let n = if N == 0 { crate::engine::zones::TOKEN_CAP as u32 } else { N.div_ceil(mult) };
    crate::impls::t45_urdragon_combos::dragon_flood_n(g, p, n)?;
    crate::engine::life::check_state(g)
}
