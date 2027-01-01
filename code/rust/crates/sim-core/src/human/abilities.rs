//! Python's play/abilities.py. Ported by the practice-cards task.
//! Activated abilities of your decks' cards that the engine keeps in deck AI code rather than in card hooks (the AI
//! uses them through its own plans). For the human seat they are abilities like any other: listed on the permanent or
//! land, checked for timing, tapping and mana, then carried out. Each effect returns None or the reason it can't.
//!
//! Python lists `(label, fn)`; here an `Ability<T>` (T is the `PermId` or `PermId` the ability belongs to). `act`
//! returns `Ok(None)` when it was carried out (or the person cancelled) and `Ok(Some(why))` when it can't be done.

use super::{Target, cards, choices, legal, mana};
use crate::engine::{self, stack, zones};
use crate::flow::Res;
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{DataKey, Game, Step, Val};
use crate::tag::Tag;

/// the reason an activation can't be done, or None (done, or cancelled)
pub type Why = Option<String>;
pub type Act<T> = Box<dyn Fn(&mut Game, PlayerId, T) -> Res<Why>>;

/// one activated ability the person can use: its label in the list, and what activating it does
pub struct Ability<T> {
    pub label: String,
    pub act: Act<T>,
}

pub type PermAbility = Ability<PermId>;
pub type LandAbility = Ability<PermId>;

/// (T is the permanent or land whose ability it is: what is paid inside is paid for that ability)
pub fn ability(
    label: impl Into<String>,
    f: impl Fn(&mut Game, PlayerId, PermId) -> Res<Why> + 'static,
) -> Ability<PermId> {
    let act = move |g: &mut Game, p: PlayerId, m: PermId| mana::for_ability_of(g, p, m, |g| f(g, p, m));
    Ability { label: label.into(), act: Box::new(act) }
}

fn name(g: &Game, c: CardId) -> String {
    g.db.get(c).name.to_string()
}

fn tap_ok(g: &Game, m: PermId, creature: bool) -> Why {
    let x = g.perm(m);
    if x.tapped {
        return Some(format!("{} is tapped.", x.name));
    }
    if creature && crate::engine::combat::tap_sick(g, m) {
        return Some(format!("{} has summoning sickness (it came under your control this turn).", x.name));
    }
    None
}

fn land_tap_ok(g: &Game, l: PermId) -> Why {
    if g.perm(l).tapped {
        Some(format!("{} is tapped.", name(g, g.perm(l).card())))
    } else if crate::engine::combat::tap_sick(g, l) {
        Some(format!("{} is a summoning-sick creature: it can't use a {{T}} ability.", name(g, g.perm(l).card())))
    } else {
        None
    }
}

fn pay(g: &mut Game, p: PlayerId, gn: u32, pips: &str, what: &str) -> Res<Why> {
    Ok(mana::pay_ability_from_pool(g, p, gn, pips)?.map(|why| format!("Can't activate {what}. {why}")))
}

// ------------------------------------------------------------------ permanents
/// abilities.archivist: Jace's Archivist: {U}, {T}: each player discards their hand, then draws as many as the most
/// discarded
pub fn archivist(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if let Some(why) = tap_ok(g, m, true) {
        return Ok(Some(why));
    }
    if let Some(why) = pay(g, p, 0, "U", "Jace's Archivist")? {
        return Ok(Some(why));
    }
    g.perm_mut(m).tapped = true;
    crate::glog!(g, "  {} activates Jace's Archivist", g.player(p).name);
    stack::ability_run_w(g, p, Some(m), None, "each player discards their hand and draws", None, None, 0.0, |g, _| {
        let n = g.players.iter().filter(|q| q.alive).map(|q| engine::values::hand_count(g, q.id)).max().unwrap_or(0);
        crate::glog!(g, "    everyone discards and draws {}", n);
        let ids: Vec<PlayerId> = g.players.iter().filter(|q| q.alive).map(|q| q.id).collect();
        for &q in &ids {
            if g.player(q).alive {
                let hand = g.player(q).hand.clone();
                zones::discard_cards(g, q, &hand)?;
            }
        }
        for &q in &ids {
            if g.player(q).alive {
                zones::draw(g, q, n as u32, false)?;
            }
        }
        engine::life::check_state(g)
    })?;
    Ok(None)
}

/// abilities.assault: Aggravated Assault: {3}{R}{R}: untap your creatures; after this main phase, an additional
/// combat (followed by a main phase). Sorcery speed
pub fn assault(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if let Some(why) = legal::sorcery_timing(g, p) {
        return Ok(Some(why.replace("do that", "activate Aggravated Assault")));
    }
    if let Some(why) = pay(g, p, 3, "RR", "Aggravated Assault")? {
        return Ok(Some(why));
    }
    stack::ability_run(g, p, Some(m), None, "untap, an additional combat", Some(7.0), None, |g| {
        for x in g.player(p).perms.clone() {
            if g.is_creature(x) {
                g.perm_mut(x).tapped = false;
            }
        }
        crate::glog!(
            g,
            "  {} activates Aggravated Assault: creatures untap, an extra combat follows",
            g.player(p).name
        );
        if g.step == Step::Main1 {
            g.player_mut(p).extra_combats += 1; // it comes right after this turn's combat
        } else {
            engine::combat::combat(g, p)?; // main 2: the extra combat now, then this main phase continues
        }
        Ok(())
    })?;
    Ok(None)
}

/// abilities.tortured: Tortured Existence: {B}, discard a creature card: return target creature card from your
/// graveyard to your hand
pub fn tortured(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    let tg: Vec<CardId> = g.player(p).gy.iter().copied().filter(|&c| g.db.get(c).creature).collect();
    let fodder: Vec<CardId> = g.player(p).hand.iter().copied().filter(|&c| g.db.get(c).creature).collect();
    if tg.is_empty() {
        return Ok(Some("There is no creature card in your graveyard to return.".into()));
    }
    if fodder.is_empty() {
        return Ok(Some("You have no creature card in hand to discard.".into()));
    }
    if let Some(why) = mana::ability_cost_problem(g, p, 0, "B") {
        return Ok(Some(format!("Can't activate Tortured Existence. {why}")));
    }
    let labels: Vec<String> = tg.iter().map(|&c| choices::card_label(g, c)).collect();
    let Some(k) = choices::choose(
        g,
        p,
        "target",
        "Tortured Existence: return which creature card?",
        &labels,
        Some("cancel"),
        None,
    )?
    else {
        return Ok(None); // targets first, then the costs
    };
    if let Some(why) = super::mana::pay_ability_from_pool(g, p, 0, "B")? {
        return Ok(Some(why));
    }
    let d = choices::pick_cards(g, p, &fodder, 1, "Tortured Existence: discard a creature card", "choose")?[0];
    zones::discard_cards(g, p, &[d])?;
    let c = tg[k];
    stack::ability_run_w(
        g,
        p,
        Some(m),
        None,
        &format!("return {} to hand", name(g, c)),
        None,
        None,
        0.0,
        |g, is_copy| {
            let mut c = c;
            if is_copy {
                // "you may choose a new target for the copy"
                let now: Vec<CardId> = g.player(p).gy.iter().copied().filter(|&x| g.db.get(x).creature).collect();
                let labels: Vec<String> = now.iter().map(|&x| choices::card_label(g, x)).collect();
                let prompt = "Tortured Existence (copy): return which creature card?";
                if let Some(j) = choices::choose(g, p, "target", prompt, &labels, Some("keep the target"), None)? {
                    c = now[j];
                }
            }
            if let Some(i) = g.player(p).gy.iter().position(|&x| x == c) {
                g.player_mut(p).gy.remove(i);
                g.player_mut(p).hand.push(c);
            }
            crate::glog!(g, "  {} uses Tortured Existence: {} for {}", g.player(p).name, name(g, d), name(g, c));
            Ok(())
        },
    )?;
    Ok(None)
}

/// Recurring Nightmare: "Sacrifice a creature, Return this enchantment to its owner's hand: Return target creature card
/// from your graveyard to the battlefield. Activate only as a sorcery." The target is chosen first (CR 602.2b, 601.2c),
/// then the costs are paid (601.2h): the creature to sacrifice is still on the battlefield when the target is chosen, so
/// it is never the target. A cancelled question changes nothing.
pub fn nightmare(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    use crate::impls::mikaeus_recursion as mr;
    if let Some(why) = legal::sorcery_timing(g, p) {
        return Ok(Some(why.replace("do that", "activate Recurring Nightmare")));
    }
    if !g.perm(m).on_bf || g.perm(m).owner != p || crate::cardcode::ability_locked(g, m, p) {
        return Ok(Some("Recurring Nightmare's ability can't be activated right now.".into()));
    }
    let tg = mr::nightmare_targets(g, p);
    if tg.is_empty() {
        return Ok(Some("There is no creature card in your graveyard to return.".into()));
    }
    let fodder = mr::nightmare_fodder(g, p);
    if fodder.is_empty() {
        return Ok(Some("You control no creature to sacrifice.".into()));
    }
    let labels: Vec<String> = tg.iter().map(|&c| choices::card_label(g, c)).collect();
    let prompt = "Recurring Nightmare: return which creature card from your graveyard?";
    let Some(k) = choices::choose(g, p, "target", prompt, &labels, Some("cancel"), None)? else {
        return Ok(None); // the target first, then the costs
    };
    let prompt = "Recurring Nightmare: sacrifice which creature? (cost)";
    let Some(f) = cards::pick_perm(g, p, "choose", prompt, &fodder, Some("cancel"))? else {
        return Ok(None); // nothing has been paid yet
    };
    let cd = g.perm(m).card();
    if !mr::nightmare_pay(g, p, m, f)? {
        return Ok(Some("Can't pay Recurring Nightmare's cost.".into()));
    }
    let c = tg[k];
    crate::glog!(g, "  {} activates Recurring Nightmare: sacrifices a creature for {}", g.player(p).name, name(g, c));
    stack::ability_run_w(
        g,
        p,
        None,
        Some(cd),
        &format!("return {} to the battlefield", name(g, c)),
        None,
        None,
        0.0,
        |g, is_copy| {
            let mut c = c;
            if is_copy {
                // "you may choose a new target for the copy"
                let now = mr::nightmare_targets(g, p);
                let labels: Vec<String> = now.iter().map(|&x| choices::card_label(g, x)).collect();
                let prompt = "Recurring Nightmare (copy): return which creature card?";
                if let Some(j) = choices::choose(g, p, "target", prompt, &labels, Some("keep the target"), None)? {
                    c = now[j];
                }
            }
            // an opponent's graveyard hate (Tormod's Crypt and the like) gets its answer before the card returns
            let value = crate::ai::reanimate::bval(g, p, c);
            if !g.hooks.is_empty() && crate::cardcode::gy_response(g, p, value, p)? {
                return Ok(());
            }
            mr::nightmare_resolve(g, p, c)?;
            Ok(())
        },
    )?;
    Ok(None)
}

/// Birthing Pod: "{1}{G/P}, {T}, Sacrifice a creature: Search your library for a creature card with mana value equal to 1 plus
/// the sacrificed creature's mana value, put that card onto the battlefield, then shuffle. Activate only as a sorcery."
/// The person picks the creature to sacrifice (any creature they control: a token and the commander too), pays {1}{G/P}
/// with {G} or 2 life (one question, and cancel leaves nothing paid), then taps and sacrifices; the search as it resolves
/// shows every creature card whose mana value is that creature's plus one (its last known, 0 for a token with no card),
/// and they may find nothing (CR 701.19b). The shuffle comes after the card enters.
pub fn birthing_pod(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if let Some(why) = legal::sorcery_timing(g, p) {
        return Ok(Some(why.replace("do that", "activate Birthing Pod")));
    }
    if !g.perm(m).on_bf || g.perm(m).owner != p || crate::cardcode::ability_locked(g, m, p) {
        return Ok(Some("Birthing Pod's ability can't be activated right now.".into()));
    }
    if let Some(why) = tap_ok(g, m, true) {
        return Ok(Some(why));
    }
    let fodder: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&x| {
            let y = g.perm(x);
            y.on_bf && !y.phased && g.is_creature(x) && !engine::values::no_sac(g, x)
        })
        .collect();
    if fodder.is_empty() {
        return Ok(Some("You control no creature to sacrifice.".into()));
    }
    let cost = crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 1, 1); // Forensic Gadgeteer: {1}{G/P} costs {G/P}
    if !engine::mana::can_pay_phyrexian(g, p, cost, "G", "G") {
        return Ok(Some("Can't activate Birthing Pod. {1}{G/P} needs {G} or 2 life, and {1} besides.".into()));
    }
    let prompt = "Birthing Pod: sacrifice which creature? (cost)";
    let Some(f) = cards::pick_perm(g, p, "choose", prompt, &fodder, Some("cancel"))? else {
        return Ok(None); // nothing has been paid yet
    };
    let mv = crate::engine::values::mv_of(g, f); // its last known mana value (CR 608.2h)
    if engine::mana::pay_phyrexian(g, p, cost, "G", "G", "Birthing Pod")?.is_none() {
        return Ok(None); // cancelled, or the mana is not there: nothing is paid, the creature stays
    }
    if !g.perm(f).on_bf {
        return Ok(None); // it left during the payment: the sacrifice can't be paid, so the ability isn't activated
    }
    g.perm_mut(m).tapped = true;
    zones::die(g, f, "sac")?;
    crate::glog!(g, "  {} activates Birthing Pod: sacrifices a creature of mana value {}", g.player(p).name, mv);
    stack::ability_run_w(
        g,
        p,
        Some(m),
        None,
        &format!("search for a creature card with mana value {}", mv + 1),
        None,
        None,
        0.0,
        |g, _| {
            let mut cands: Vec<CardId> = vec![];
            for c in zones::searchable(g, p) {
                let d = g.db.get(c);
                if d.creature && d.cmc == mv + 1 && !cands.iter().any(|&x| g.db.get(x).name == d.name) {
                    cands.push(c);
                }
            }
            cands.sort_by(|&a, &b| g.db.get(a).name.cmp(&g.db.get(b).name));
            let labels: Vec<String> = cands.iter().map(|&c| choices::card_label(g, c)).collect();
            let prompt = format!("Birthing Pod: find which creature card with mana value {}?", mv + 1);
            // (Opposition Agent: its controller searches)
            if zones::agent_search(g, p, &cands, 1, &prompt, false)? {
                return Ok(());
            }
            if !cands.is_empty()
                && let Some(k) = choices::choose(g, p, "search", &prompt, &labels, Some("find nothing"), None)?
            {
                let c = cands[k];
                let found = zones::take_found(g, p, c);
                engine::tutors::shuffle_library(g, p); // before the creature's arrival sets anything off
                if found {
                    crate::glog!(g, "    {} finds {}", g.player(p).name, name(g, c));
                    zones::enter(g, p, c, zones::Enter::default())?;
                }
                return Ok(());
            }
            Ok(())
        },
    )?;
    Ok(None)
}

/// abilities.loop_abilities: Sephiroth's infinite loops as a table shortcut: on each piece of a loop that is
/// assembled, 'start the loop' (the engine plays it out as its end result, after a window for opponents to answer a
/// key piece)
fn loop_abilities(g: &Game, p: PlayerId, m: PermId) -> Vec<PermAbility> {
    use crate::impls::mine;
    let mut out = vec![];
    let Some(cd) = g.perm(m).cd else { return out };
    let nm = name(g, cd);
    out.extend(super::combos::yawg_loop_abilities(g, p, m)); // Mikaeus + Yawgmoth + two undying creatures
    out.extend(super::combos::niv_abilities(g, m));
    out.extend(super::urdragon::loop_abilities(g, p, m)); // the Ur-Dragon deck's three loops
    if !mine::loop_card(&nm) {
        return out;
    }
    for (i, keys, kills) in mine::loops_now(g, p) {
        let l = &mine::LOOPS[i];
        if !l.groups.iter().any(|grp| grp.contains(&nm.as_str())) && !mine::OUTLETS.contains(&nm.as_str()) {
            continue;
        }
        let label =
            format!("start the loop: {}{}", l.name, if kills { "" } else { " (no payoff on the battlefield yet)" });
        out.push(ability(label, move |g: &mut Game, p: PlayerId, _m: PermId| {
            if i == 0 {
                return super::combos::trisk_loop(g, p, &keys); // Mikaeus + Triskelion: the person picks what it hits
            }
            mine::run_loop(g, p, i, &keys, kills)?;
            Ok(None)
        }));
    }
    out
}

/// the Basalt Monolith and the Rings of Brighthearth p controls (on the battlefield, not phased out)
fn basalt_rings(g: &Game, p: PlayerId) -> Option<(PermId, PermId)> {
    let find = |n: &str| {
        g.player(p).perms.iter().copied().find(|&m| {
            let x = g.perm(m);
            x.on_bf && !x.phased && !x.neutered && &*x.name == n
        })
    };
    Some((find("Basalt Monolith")?, find("Rings of Brighthearth")?))
}

/// Basalt Monolith + Rings of Brighthearth can start now: {5} in all (the same test as `combos::power_artifact`): the
/// Basalt untapped plus {2} more, or {5} from elsewhere when it is tapped
fn basalt_loop_ready(g: &Game, p: PlayerId) -> Option<(PermId, PermId)> {
    let (b, r) = basalt_rings(g, p)?;
    (mana::available(g, p) >= 5 && !crate::cardcode::ability_locked(g, b, p)).then_some((b, r))
}

/// how much {C} the person takes out of the loop, the largest first
const LOOP_AMOUNTS: [u32; 7] = [999, 500, 200, 100, 50, 20, 10];

/// Basalt Monolith and Rings of Brighthearth: unbounded colourless mana as a table shortcut. Basalt taps for {C}{C}{C};
/// its {3} untap, copied by Rings for {2}, untaps it twice and it taps twice more: {6} for {5}, one more each time
/// round. So: pay the {5} to start, give the table its window (an ability on the stack, the Stifle-type answers, and
/// removal on a piece), then take the {C} the person asks for, Basalt left tapped as the real loop leaves it.
fn basalt_loop(g: &mut Game, p: PlayerId, _m: PermId) -> Res<Why> {
    let Some((b, r)) = basalt_loop_ready(g, p) else {
        return Ok(Some(
            "The loop needs Basalt Monolith and Rings of Brighthearth, and {5} in all to start it.".into(),
        ));
    };
    if !mana::pay_tax_ask(g, p, 5, "the Basalt Monolith loop", None)?.ok() {
        return Ok(Some("Can't pay the {5} to start the loop.".into()));
    }
    crate::glog!(g, "  {} starts the loop: Basalt Monolith and Rings of Brighthearth", g.player(p).name);
    let live = |g: &Game, m: PermId| g.perm(m).on_bf && !g.perm(m).phased;
    if !stack::ability_window(g, p, Some(b), "start the loop: infinite colourless mana", Some(10.0), None)?
        || !live(g, b)
        || !live(g, r)
        || crate::ai::combo_interrupted(g, p, "basalt", &[b, r])?
    {
        crate::glog!(g, "    ...the loop is stopped");
        return Ok(None);
    }
    let amounts: Vec<u32> = LOOP_AMOUNTS.to_vec();
    let labels: Vec<String> = amounts.iter().map(|n| format!("{n} {{C}}")).collect();
    let k = choices::choose_one(g, p, "choose", "The loop runs: how much {C} do you want?", &labels)?;
    let n = amounts[k];
    g.player_mut(p).pool.add('C', n);
    g.perm_mut(b).tapped = true;
    crate::glog!(g, "    the loop makes {n} {{C}}; Basalt Monolith ends tapped");
    Ok(None)
}

/// A Power Artifact on a Basalt Monolith or Grim Monolith p controls, and the loop can start now:
/// (Power Artifact, Monolith, the mana it takes from elsewhere). The Aura reduces the Monolith's untap ({3} to {1}, {4}
/// to {2}), so each tap and untap nets mana. An untapped Monolith starts from its own mana; a tapped one needs the reduced
/// untap from the pool and lands. Not offered when the Monolith is locked, phased out, stripped of its abilities or
/// cannot tap (`power_artifact::loop_valid`).
fn pa_loop_ready(g: &Game, p: PlayerId) -> Option<(PermId, PermId, u32)> {
    pa_loop_pair(g, p, None)
}

/// `pa_loop_ready`, preferring the pair the person clicked: a pair that has `clicked` in it (the Monolith, or the Aura on
/// it) when that one can start, else the first that can
fn pa_loop_pair(g: &Game, p: PlayerId, clicked: Option<PermId>) -> Option<(PermId, PermId, u32)> {
    let mut found = None;
    for &mono in &g.player(p).perms {
        for pa in crate::impls::power_artifact::auras_on(g, mono) {
            if let Some(need) = crate::impls::power_artifact::loop_valid(g, p, pa, mono)
                && (need == 0 || mana::available(g, p) >= need)
            {
                if clicked.is_none_or(|c| c == mono || c == pa) {
                    return Some((pa, mono, need));
                }
                found.get_or_insert((pa, mono, need));
            }
        }
    }
    found
}

/// Power Artifact on a Basalt Monolith or Grim Monolith: unbounded colourless mana as a table shortcut, as Rings' is. The
/// Aura makes the Monolith's untap cost {1} (Grim: {2}) while it taps for {C}{C}{C}: pay that to start it if the
/// Monolith is tapped, give the table its window (an ability on the stack, the Stifle-type answers, removal on a piece),
/// check the Aura, the Monolith's controller and its locks again, then take the {C} the person asks for, the Monolith
/// left tapped as the real loop leaves it.
fn pa_loop(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    let Some((pa, mono, need)) = pa_loop_pair(g, p, Some(m)) else {
        return Ok(Some(
            "The loop needs a Power Artifact on your Basalt Monolith or Grim Monolith that can tap and untap now."
                .into(),
        ));
    };
    if need > 0 && !mana::pay_tax_ask(g, p, need, "the Monolith loop", None)?.ok() {
        return Ok(Some(format!("Can't pay the {{{need}}} to start the loop.")));
    }
    crate::glog!(g, "  {} starts the loop: {} with Power Artifact", g.player(p).name, g.perm(mono).name);
    let valid = |g: &Game| {
        crate::impls::power_artifact::loop_valid(g, p, pa, mono).is_some() && g.perm(pa).on_bf && g.perm(mono).on_bf
    };
    if !stack::ability_window(g, p, Some(mono), "start the loop: infinite colourless mana", Some(10.0), None)?
        || !valid(g)
        || crate::ai::combo_interrupted(g, p, "basalt", &[mono, pa])?
        || !valid(g)
    {
        crate::glog!(g, "    ...the loop is stopped");
        return Ok(None);
    }
    let amounts: Vec<u32> = LOOP_AMOUNTS.to_vec();
    let labels: Vec<String> = amounts.iter().map(|n| format!("{n} {{C}}")).collect();
    let k = choices::choose_one(g, p, "choose", "The loop runs: how much {C} do you want?", &labels)?;
    let n = amounts[k];
    g.player_mut(p).pool.add('C', n);
    g.perm_mut(mono).tapped = true;
    crate::glog!(g, "    the loop makes {n} {{C}}; {} ends tapped", g.perm(mono).name);
    Ok(None)
}

/// the indices of Staff of Domination's "{1}: untap it" and "{5}, {T}: draw a card" among its compiled abilities, found by
/// what they are (the cost as printed, the effect), never by the text of a label: a label shows the cost after reductions
fn staff_abilities(g: &Game, m: PermId) -> Option<(u16, u16)> {
    use crate::dsl::model::Ability;
    let cd = g.perm(m).cd?;
    let (mut untap, mut draw) = (None, None);
    for (i, a) in g.db.get(cd).abilities.iter().enumerate() {
        let Ability::Activated { cost, effects, .. } = a else { continue };
        let Some((gn, pips)) = cost.mana.as_deref().map(crate::engine::cast::parse_cost) else { continue };
        let [e] = effects.as_slice() else { continue };
        let plain = pips.is_empty() && cost.x.is_none();
        match (e.kind.as_str(), gn, cost.tap) {
            ("untap", 1, t) if plain && t != Some(true) => untap = Some(i as u16),
            ("draw", 5, Some(true)) if plain => draw = Some(i as u16),
            _ => {}
        }
    }
    Some((untap?, draw?))
}

/// the cost text of Staff's untap and its draw as p pays them now ("{1}", "{5}"; reduced by Forensic Gadgeteer, Power Artifact)
fn staff_costs(g: &Game, p: PlayerId, m: PermId) -> (String, String) {
    let text = |i: Option<u16>, printed: &str| {
        i.and_then(|i| crate::dsl::ability_mana_text(g, p, m, i)).unwrap_or_else(|| printed.to_string())
    };
    let ids = staff_abilities(g, m);
    (text(ids.map(|x| x.0), "{1}"), text(ids.map(|x| x.1), "{5}"))
}

/// Staff of Domination: {1}: untap it, {5}, {T}: draw a card, again and again with mana to spare (each cost as the game
/// charges it now: Forensic Gadgeteer and Power Artifact take mana off)
fn staff_draw(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    let abil = crate::dsl::human_abilities(g, p, m);
    let ids = staff_abilities(g, m).filter(|&(u, d)| abil.iter().any(|a| a.1 == u) && abil.iter().any(|a| a.1 == d));
    let Some((untap, draw)) = ids else {
        return Ok(Some("Staff of Domination's abilities aren't available.".into()));
    };
    let (c_untap, c_draw) = staff_costs(g, p, m);
    let room = g.player(p).library.len().saturating_sub(1) as u32; // never the last card
    if room == 0 {
        return Ok(Some("Your library is nearly empty.".into()));
    }
    let xs: Vec<u32> = choices::amount_choices(room).into_iter().filter(|&x| x >= 1).collect();
    let labels: Vec<String> = xs.iter().map(|x| format!("draw {x} card{}", if *x == 1 { "" } else { "s" })).collect();
    let Some(i) = choices::choose(
        g,
        p,
        "choose",
        &format!("Staff of Domination: draw how many cards ({c_untap} untap, then {c_draw}, {{T}} each time)?"),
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
            &format!(
                "Rings of Brighthearth: pay {{2}} to copy each draw ability (two cards for each {c_draw}, {{T}})?"
            ),
        )?)
    } else {
        None
    };
    let mut drawn = 0u32;
    while drawn < n && !g.over && g.player(p).library.len() > 1 {
        // the run's one Rings answer covers the {1} untap and the draw alike (a single draw asks Rings' question as it
        // is, untap and draw each; the last draw of a longer run is never copied: it would draw one card too many, and
        // the untap before it is not copied either)
        let ans = if n > 1 && n - drawn < 2 { Some(false) } else { auto };
        if g.perm(m).tapped && !stack::with_rings_auto(ans, || crate::dsl::activate(g, p, m, untap))? {
            break;
        }
        let before = g.player(p).library.len();
        if !stack::with_rings_auto(ans, || crate::dsl::activate(g, p, m, draw))? {
            break;
        }
        drawn += before.saturating_sub(g.player(p).library.len()) as u32;
    }
    if drawn == 0 {
        return Ok(Some(format!(
            "Can't activate Staff of Domination: it costs {c_untap} to untap and {c_draw} to draw."
        )));
    }
    crate::glog!(
        g,
        "    {} drew {drawn} card{} with Staff of Domination",
        g.player(p).name,
        if drawn == 1 { "" } else { "s" }
    );
    Ok(None)
}

/// the artifacts a Key activation can untap: the Key itself (it is tapped by the cost) and every tapped artifact on the
/// battlefield that the Key can legally target (`kr_weaponry::key_target_ok`: not shrouded, hexproof or protected, whoever
/// controls it)
fn key_targets(g: &Game, p: PlayerId, key: PermId) -> Vec<PermId> {
    let _ = p;
    let mut out: Vec<PermId> = vec![];
    // nonland permanents and lands (an artifact land is in `lands`; a token land can be in both: no duplicates)
    for q in g.players.iter().filter(|q| q.alive) {
        for &x in q.perms.iter().chain(q.lands.iter()) {
            if (x == key || g.perm(x).tapped)
                && crate::impls::kr_weaponry::key_target_ok(g, key, x)
                && !out.contains(&x)
            {
                out.push(x);
            }
        }
    }
    out
}

/// Voltaic Key: {1}, {T}: untap target artifact (any artifact, the Key itself and an opponent's included). The person
/// picks the target; the Key is tapped before the {1} is paid so it can't pay its own cost with its untap-chain mana
fn voltaic_key(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    untap_key(g, p, m, "Voltaic Key", crate::impls::kr_weaponry::voltaic_cost(g, p, m))
}

/// Galvanic Key (flash): {3}, {T}: untap target artifact, as Voltaic Key's but for {3}
fn galvanic_key(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    untap_key(g, p, m, "Galvanic Key", crate::impls::kr_weaponry::galvanic_cost(g, p, m))
}

/// Thran Weaponry: {2}, {T}: all creatures get +2/+2 for as long as it remains tapped. Each activation that resolves while
/// it is tapped adds its own +2/+2 (`kr_weaponry::resolve_pump`); one that resolves with it untapped does nothing. The
/// person holds priority on their own activation when they hold a ready Key (`kr_weaponry::person_window`): a Key
/// activated in response untaps Weaponry and it can be activated again, every activation resolving with it tapped
fn weaponry(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if g.perm(m).neutered {
        return Ok(Some("Thran Weaponry has lost its abilities.".into()));
    }
    if engine::values::stopped(g, "Thran Weaponry") {
        return Ok(Some("Disruptor Flute: Thran Weaponry's activated abilities can't be activated.".into()));
    }
    // `creature: true`: an artifact animated this turn (Karn, the Great Creator) is summoning sick and cannot pay {T}
    if let Some(why) = tap_ok(g, m, true) {
        return Ok(Some(why));
    }
    if let Some(why) = pay(g, p, crate::impls::kr_weaponry::weaponry_cost(g, p, m), "", "Thran Weaponry")? {
        return Ok(Some(why));
    }
    g.perm_mut(m).tapped = true; // the cost
    crate::impls::kr_weaponry::untapped(g, m); // it was untapped: a pump left from before has ended
    crate::glog!(g, "  {} activates Thran Weaponry", g.player(p).name);
    stack::ability_run_w(
        g,
        p,
        Some(m),
        None,
        "all creatures get +2/+2 while it stays tapped",
        Some(7.0),
        None,
        0.0,
        |g, _is_copy| {
            crate::impls::kr_weaponry::resolve_pump(g, m);
            Ok(())
        },
    )?;
    Ok(None)
}

/// "{N}, {T}: untap target artifact" of the Voltaic Key and the Galvanic Key. Refused (nothing spent) when the Key is tapped,
/// has lost its abilities, is a summoning-sick animated artifact or the pool is short
fn untap_key(g: &mut Game, p: PlayerId, m: PermId, what: &str, cost: u32) -> Res<Why> {
    if g.perm(m).neutered {
        return Ok(Some(format!("{what} has lost its abilities.")));
    }
    if engine::values::stopped(g, what) {
        return Ok(Some(format!("Disruptor Flute: {what}'s activated abilities can't be activated.")));
    }
    if let Some(why) = tap_ok(g, m, true) {
        return Ok(Some(why));
    }
    g.perm_mut(m).tapped = true;
    let problem = mana::cost_problem(g, p, cost, "");
    g.perm_mut(m).tapped = false;
    if let Some(why) = problem {
        return Ok(Some(format!("Can't activate {what}. {why}")));
    }
    let cands = key_targets(g, p, m);
    let Some(t) =
        super::cards::pick_perm(g, p, "target", &format!("{what}: untap which artifact?"), &cands, Some("cancel"))?
    else {
        return Ok(None);
    };
    g.perm_mut(m).tapped = true;
    if let Some(why) = pay(g, p, cost, "", what)? {
        g.perm_mut(m).tapped = false;
        return Ok(Some(why));
    }
    crate::glog!(g, "  {} activates {what}: untap {}", g.player(p).name, g.perm(t).name);
    let nm = format!("untap {}", g.perm(t).name);
    let at = std::cell::Cell::new(t);
    stack::ability_run_w(
        g,
        p,
        Some(m),
        None,
        &nm,
        None,
        crate::engine::stack::aim_cell(&at, crate::engine::stack::rule::artifact),
        0.0,
        |g, is_copy| {
            let mut x = at.get();
            if is_copy {
                // "you may choose new targets for the copy"
                let cands = key_targets(g, p, m);
                if let Some(y) = super::cards::pick_perm(
                    g,
                    p,
                    "target",
                    &format!("{what} (copy): untap which artifact?"),
                    &cands,
                    Some("keep the target"),
                )? {
                    x = y;
                }
            }
            // the target must still be a legal one as the ability resolves (not phased out, not shrouded now)
            // an opposing artifact with ward: the Key's controller pays it or the ability is countered
            if g.perm(x).tapped && crate::impls::kr_weaponry::key_target_ok(g, m, x) && engine::ward::pay_ward(g, p, x)?
            {
                g.perm_mut(x).tapped = false;
                crate::impls::kr_weaponry::untapped(g, x); // Thran Weaponry: its pump ends
                crate::glog!(g, "    {} untaps", g.perm(x).name);
                engine::life::check_state(g)?; // creatures that only the ended pump kept alive die before anyone acts
            }
            Ok(())
        },
    )?;
    Ok(None)
}

/// the players p can target with Gleaming Splendor
fn splendor_targets(g: &Game, p: PlayerId) -> Vec<PlayerId> {
    engine::values::target_players(g, p, crate::cards::Colors::from_letters("W"))
}

/// Gleaming Splendor: {2}{W}: two target players each draw a card. The person picks the two players (themselves
/// included); the draw hook then gives the Treasure for an opponent's second card of the turn, as it does for the AI
fn splendor(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    let cands = splendor_targets(g, p);
    if cands.len() < 2 {
        return Ok(Some("There aren't two players you can target.".into()));
    }
    if let Some(why) = mana::cost_problem(g, p, 2, "W") {
        return Ok(Some(format!("Can't activate Gleaming Splendor. {why}")));
    }
    let (first, second) = if cands.len() == 2 {
        (cands[0], cands[1]) // two players in the game: both are the targets, nothing to choose
    } else {
        let labels: Vec<String> = cands.iter().map(|&q| legal::describe_target(g, p, Target::Player(q))).collect();
        let Some(a) = choices::choose(
            g,
            p,
            "target",
            "Gleaming Splendor: the first target player draws a card",
            &labels,
            Some("cancel"),
            None,
        )?
        else {
            return Ok(None);
        };
        let rest: Vec<PlayerId> = cands.iter().copied().filter(|&q| q != cands[a]).collect();
        let labels: Vec<String> = rest.iter().map(|&q| legal::describe_target(g, p, Target::Player(q))).collect();
        let Some(b) = choices::choose(
            g,
            p,
            "target",
            "Gleaming Splendor: the second target player draws a card",
            &labels,
            Some("cancel"),
            None,
        )?
        else {
            return Ok(None);
        };
        (cands[a], rest[b])
    };
    if let Some(why) = pay(g, p, 2, "W", "Gleaming Splendor")? {
        return Ok(Some(why));
    }
    let who = |g: &Game, q: PlayerId| g.player(q).name.to_string();
    crate::glog!(
        g,
        "  {} activates Gleaming Splendor: {} and {} each draw a card",
        g.player(p).name,
        who(g, first),
        who(g, second)
    );
    stack::ability_run_w(
        g,
        p,
        Some(m),
        None,
        "two target players each draw a card",
        Some(3.0),
        None,
        0.0,
        |g, is_copy| {
            let mut two = [first, second];
            if is_copy {
                // "you may choose new targets for the copy"
                let cands = splendor_targets(g, p);
                if cands.len() > 2 {
                    let pick = |g: &Game, left: &[PlayerId], which: &str| -> Res<Option<PlayerId>> {
                        let labels: Vec<String> =
                            left.iter().map(|&q| legal::describe_target(g, p, Target::Player(q))).collect();
                        let prompt = format!("Gleaming Splendor (copy): the {which} target player draws a card");
                        Ok(choices::choose(g, p, "target", &prompt, &labels, Some("keep the targets"), None)?
                            .map(|k| left[k]))
                    };
                    if let Some(a) = pick(g, &cands, "first")? {
                        let rest: Vec<PlayerId> = cands.iter().copied().filter(|&q| q != a).collect();
                        let b = if rest.len() == 1 { Some(rest[0]) } else { pick(g, &rest, "second")? };
                        if let Some(b) = b {
                            two = [a, b];
                        }
                    }
                }
            }
            for q in two {
                if g.player(q).alive {
                    zones::draw(g, q, 1, false)?;
                }
            }
            engine::life::check_state(g)
        },
    )?;
    Ok(None)
}

pub const STORMTAMER: &str = "Siren Stormtamer";

/// the spells and abilities on the stack that target p or a creature of theirs (their item ids, newest first)
pub fn stormtamer_targets(g: &Game, p: PlayerId) -> Vec<u32> {
    let mine = |m: PermId| g.player(p).perms.contains(&m) && g.is_creature(m);
    g.stack
        .iter()
        .rev()
        .filter(|it| !it.countered)
        .filter(|it| {
            it.ctx.face == Some(p)
                || it.ctx.faces.contains(&p)
                || it.ctx.target.is_some_and(mine)
                || it.ctx.perms.iter().any(|&m| mine(m))
        })
        .map(|it| it.id)
        .collect()
}

/// Siren Stormtamer ({U}, sacrifice it: counter target spell or ability that targets you or a creature you control)
fn stormtamer(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    let ids = stormtamer_targets(g, p);
    if ids.is_empty() {
        return Ok(Some("No spell or ability on the stack targets you or a creature you control.".into()));
    }
    let mut k = 0;
    if ids.len() > 1 {
        let labels: Vec<String> =
            ids.iter().filter_map(|&id| g.stack.iter().find(|x| x.id == id)).map(|x| x.name.clone()).collect();
        let prompt = format!("{STORMTAMER}: counter which?");
        let Some(i) = super::choices::choose(g, p, "target", &prompt, &labels, Some("cancel"), None)? else {
            return Ok(None);
        };
        k = i;
    }
    let id = ids[k];
    let Some(card) = g.perm(m).cd else { return Ok(None) };
    let imp = g.stack.iter().find(|x| x.id == id).map_or(4.0, |x| x.imp);
    if let Some(why) = crate::human::mana::pay_from_pool(g, p, 0, "U") {
        return Ok(Some(why));
    }
    crate::engine::zones::die(g, m, "sac")?;
    stormtamer_ability(g, p, card, id, imp)?;
    Ok(None)
}

/// Siren Stormtamer's ability, its cost paid: it goes on the stack aimed at item `id`
pub fn stormtamer_ability(g: &mut Game, p: PlayerId, card: CardId, id: u32, imp: f64) -> Res {
    crate::engine::stack::ability_run(g, p, None, Some(card), "counter", Some(imp), None, |g| {
        // the target is checked again as it resolves (CR 608.2b): it may have been changed
        if !stormtamer_targets(g, p).contains(&id) {
            return Ok(());
        }
        let Some(it) = g.stack.iter().find(|x| x.id == id && !x.countered) else { return Ok(()) };
        if it.kind == crate::state::StackKind::Spell && !crate::engine::stack::counterable(g, it) {
            return Ok(()); // the ability resolves and the spell stays
        }
        let what = it.name.clone();
        if let Some(x) = g.stack.iter_mut().find(|x| x.id == id) {
            x.countered = true;
            x.countered_by = Some(card);
        }
        crate::glog!(g, "    {what} is countered ({STORMTAMER})");
        Ok(())
    })?;
    Ok(())
}

/// Kozilek, the Great Distortion: the person picks the spell and the card to discard
fn distortion(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    use crate::impls::eldrazi_core::{distort, distortion_fodder, distortion_targets};
    let spells: Vec<(u32, String)> = distortion_targets(g, p)
        .into_iter()
        .filter_map(|id| g.stack.iter().find(|x| x.id == id))
        .map(|it| {
            let who =
                if it.controller == p { "your".to_string() } else { format!("{}'s", g.player(it.controller).name) };
            let tail = if crate::engine::stack::counterable(g, it) { "" } else { " (can't be countered)" };
            (it.id, format!("{who} {}{tail}", it.name))
        })
        .collect();
    if spells.is_empty() {
        return Ok(Some("No spell on the stack has the mana value of a card in your hand.".into()));
    }
    let mut k = 0;
    if spells.len() > 1 {
        let labels: Vec<String> = spells.iter().map(|s| s.1.clone()).collect();
        let prompt = "Kozilek: counter which spell?";
        let Some(i) = super::choices::choose(g, p, "target", prompt, &labels, Some("cancel"), None)? else {
            return Ok(None);
        };
        k = i;
    }
    let (id, what) = spells[k].clone();
    let Some(it) = g.stack.iter().find(|x| x.id == id) else { return Ok(None) };
    let cards = distortion_fodder(g, p, it);
    let labels: Vec<String> = cards.iter().map(|&c| name(g, c)).collect();
    let prompt = format!("Discard which card to counter {what}?");
    let Some(i) = super::choices::choose(g, p, "card", &prompt, &labels, Some("cancel"), None)? else {
        return Ok(None);
    };
    distort(g, p, m, id, cards[i])?;
    Ok(None)
}

/// "{T}: Copy target instant or sorcery spell you control" (Stella Lee, after three spells this turn) and the same for
/// {2} (Kitsa, at power 3 or more): the generic mana, when m is one of them and its condition holds now
fn copier_cost(g: &Game, p: PlayerId, m: PermId) -> Option<u32> {
    let x = g.perm(m);
    if x.neutered || x.phased || x.tapped || crate::engine::combat::tap_sick(g, m) {
        return None;
    }
    match &*g.db.get(x.cd?).name {
        STELLA if crate::engine::cast::casts_this_turn(g, p) >= 3 => Some(0),
        KITSA if crate::engine::values::epow(g, m) >= 3 => Some(2),
        _ => None,
    }
}

const STELLA: &str = "Stella Lee, Wild Card";
const KITSA: &str = "Kitsa, Otterball Elite";

/// p's own instant and sorcery spells on the stack, the top first
fn own_spells(g: &Game, p: PlayerId) -> Vec<u32> {
    let mine = |id: &u32| g.stack.iter().any(|it| it.id == *id && it.controller == p);
    super::cards::copyable_spells(g).into_iter().filter(mine).collect()
}

/// p controls a creature that can copy one of their spells on the stack now
pub fn copier_ready(g: &Game, p: PlayerId) -> bool {
    !own_spells(g, p).is_empty() && g.player(p).perms.iter().any(|&m| copier_cost(g, p, m).is_some())
}

fn copy_own_spell(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    let what = g.perm(m).name.to_string();
    let (Some(cost), ids) = (copier_cost(g, p, m), own_spells(g, p)) else {
        return Ok(Some(format!("{what} can't copy a spell now.")));
    };
    if ids.is_empty() {
        return Ok(Some(format!("{what}: you have no instant or sorcery spell to copy.")));
    }
    let Some(id) = super::cards::pick_spell(g, p, &format!("{what}: copy which of your spells?"), &ids)? else {
        return Ok(None);
    };
    if cost > 0
        && let Some(why) = pay(g, p, cost, "", &what)?
    {
        return Ok(Some(why));
    }
    g.perm_mut(m).tapped = true;
    crate::glog!(g, "  {} activates {what}: copy a spell", g.player(p).name);
    stack::ability_run_w(g, p, Some(m), None, "copy a spell", None, None, 0.0, |g, _| {
        if let Some((spell, _, ctx)) = super::cards::spell_there(g, id) {
            crate::engine::cast::copy_spell(g, p, spell, Some(&ctx), false)?;
        }
        Ok(())
    })?;
    Ok(None)
}

const SPELLSKITE: &str = "Spellskite";

/// the spells and abilities on the stack with a target that could become Spellskite m: (the item, the target)
fn skite_targets(g: &Game, m: PermId) -> Vec<(u32, super::redirect::Old)> {
    use super::redirect::Old;
    let mut out = vec![];
    for it in g.stack.iter().rev().filter(|it| !it.countered) {
        if it.kind == crate::state::StackKind::Ability {
            // an activated or loyalty ability: its own restriction says whether Spellskite could be its target
            if let Some(old) = it.ctx.target.map(Old::Perm).or(it.ctx.face.map(Old::Player))
                && stack::ability_may_retarget(g, it, m)
            {
                out.push((it.id, old));
            }
            continue;
        }
        // a spell: may this target be changed to Spellskite by the spell's own words (CR 115.7a)
        let olds = super::redirect::old_targets(&it.ctx).into_iter();
        let olds = olds.filter(|o| matches!(o, Old::Perm(_) | Old::Player(_) | Old::Slot(_)));
        out.extend(olds.filter(|&o| super::redirect::may_change_to(g, it.id, o, m)).map(|o| (it.id, o)));
    }
    out
}

/// "{U/P}: Change a target of target spell or ability to Spellskite": the person picks which
fn spellskite(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    use super::redirect::{New, Old};
    let found = skite_targets(g, m);
    if found.is_empty() {
        return Ok(Some("Spellskite: nothing on the stack has a target it could take.".into()));
    }
    let labels: Vec<String> = found
        .iter()
        .filter_map(|&(id, old)| {
            let it = g.stack.iter().find(|x| x.id == id)?;
            let at = match super::redirect::held(&it.ctx, old) {
                Old::Perm(t) => legal::describe_target(g, p, Target::Perm(t)),
                Old::Player(q) => legal::describe_target(g, p, Target::Player(q)),
                _ => String::new(),
            };
            Some(format!("{} (targeting {at})", it.name))
        })
        .collect();
    let prompt = "Spellskite: change which target to it?";
    let Some(k) = choices::choose(g, p, "target", prompt, &labels, Some("cancel"), None)? else {
        return Ok(None);
    };
    let (id, old) = found[k];
    let pay_life = vec!["pay {U}".to_string(), "pay 2 life".to_string()];
    let can_life = crate::engine::mana::can_pay_life(g, p, 2);
    let how = if can_life { choices::choose_one(g, p, "choose", "Spellskite: how do you pay?", &pay_life)? } else { 0 };
    if how == 1 {
        crate::engine::life::lose_life(g, p, 2, Some(p), "life", None)?;
    } else if let Some(why) = pay(g, p, 0, "U", SPELLSKITE)? {
        return Ok(Some(why));
    }
    crate::glog!(g, "  {} activates Spellskite", g.player(p).name);
    stack::ability_run_w(g, p, Some(m), None, "change a target to Spellskite", None, None, 0.0, |g, _| {
        if g.perm(m).on_bf && g.stack.iter().any(|x| x.id == id && !x.countered) {
            super::redirect::retarget_from(g, id, old, New::Target(Target::Perm(m)));
        }
        Ok(())
    })?;
    Ok(None)
}

/// abilities.permanent_abilities: the abilities of permanent m
pub fn permanent_abilities(g: &Game, p: PlayerId, m: PermId) -> Vec<PermAbility> {
    let Some(cd) = g.perm(m).cd else { return vec![] };
    let d = g.db.get(cd);
    let mut out = vec![];
    // --- the abilities the AI takes through hooks (`human::defense`)
    match &*d.name {
        "Spore Frog" => {
            out.push(ability("sacrifice it: prevent all combat damage this turn", super::defense::spore_frog))
        }
        "Cromat" => {
            for (k, label) in [
                "{W}{B}: destroy target creature blocking or blocked by it",
                "{U}{R}: flying until end of turn",
                "{R}{W}: +1/+1 until end of turn",
                "{G}{U}: put it on top of its owner's library",
            ]
            .into_iter()
            .enumerate()
            {
                out.push(ability(label, move |g: &mut Game, p: PlayerId, m: PermId| {
                    super::defense::cromat(g, p, m, k)
                }));
            }
        }
        "Sisters of Stone Death" => {
            out.push(ability("{B}{G}: exile target creature blocking or blocked by it", super::defense::sisters))
        }
        "Tajic, Legion's Edge" => out.push(ability("{R}{W}: first strike until end of turn", super::defense::tajic)),
        "Sensei's Divining Top" => {
            out.push(ability(
                "{1}: look at the top three cards of your library and reorder them",
                super::defense::top_look,
            ));
            out.push(ability("{T}: draw a card, then put it on top of your library", super::defense::top_draw));
        }
        "Scroll Rack" => out.push(ability(
            "{1}, {T}: exchange cards in your hand with the top of your library",
            super::defense::scroll_rack,
        )),
        _ => {}
    }
    if d.tag(Tag::Archivist) {
        out.push(ability("{U}, {T}: each player discards their hand and draws that many", archivist));
    }
    if d.tag(Tag::Assault) {
        out.push(ability("{3}{R}{R}: untap your creatures; an additional combat (sorcery speed)", assault));
    }
    if d.tags.str(Tag::Fill) == Some("tortured") {
        out.push(ability(
            "{B}, discard a creature card: return a creature card from your graveyard to your hand",
            tortured,
        ));
    }
    if &*d.name == "Recurring Nightmare" {
        out.push(ability(
            "Sacrifice a creature, return Recurring Nightmare to its owner's hand: return target creature card from your graveyard to the battlefield (sorcery speed)",
            nightmare,
        ));
    }
    if &*d.name == "Birthing Pod" && !g.perm(m).neutered {
        out.push(ability(
            "{1}{G/P}, {T}, Sacrifice a creature: search for a creature card with mana value 1 more (sorcery speed)",
            birthing_pod,
        ));
    }
    if &*d.name == crate::impls::eldrazi_core::DISTORTION && !g.perm(m).neutered {
        out.push(ability("Discard a card with mana value X: counter target spell with mana value X", distortion));
    }
    if let Some(cost) = copier_cost(g, p, m).filter(|_| !own_spells(g, p).is_empty()) {
        let cost = if cost == 0 { "{T}".to_string() } else { format!("{{{cost}}}, {{T}}") };
        out.push(ability(format!("{cost}: copy target instant or sorcery spell you control"), copy_own_spell));
    }
    if &*d.name == SPELLSKITE && !g.perm(m).neutered && !skite_targets(g, m).is_empty() {
        out.push(ability("{U/P}: change a target of a spell or ability to Spellskite", spellskite));
    }
    if &*d.name == STORMTAMER && !g.perm(m).neutered {
        out.push(ability("{U}, sacrifice: counter a spell or ability that targets you or your creature", stormtamer));
    }
    out.extend(loop_abilities(g, p, m));
    // Basalt Monolith + Rings of Brighthearth: the infinite-mana shortcut on each piece
    if matches!(&*d.name, "Basalt Monolith" | "Rings of Brighthearth") && basalt_loop_ready(g, p).is_some() {
        out.push(ability("start the loop: infinite colourless mana", basalt_loop));
    }
    // Power Artifact on a Basalt Monolith or Grim Monolith (this player's): the same shortcut, on each of the pieces
    if matches!(&*d.name, "Basalt Monolith" | "Grim Monolith" | "Power Artifact") && pa_loop_ready(g, p).is_some() {
        out.push(ability("start the loop: infinite colourless mana (Power Artifact)", pa_loop));
    }
    if &*d.name == "Staff of Domination" {
        let (u, w) = staff_costs(g, p, m);
        out.push(ability(
            format!("draw N cards: untap for {u}, draw for {w} and tapping it, again and again"),
            staff_draw,
        ));
    }
    // a Key or Weaponry that lost its abilities (Tishana's Tidebinder) offers nothing
    // (a Power Artifact on it shows in the cost; Forensic Gadgeteer's discount is charged and not shown, as it always was)
    let note = |n: u32| crate::impls::power_artifact::label_note(g, p, m, n, 0);
    let shown = |n: u32| crate::impls::power_artifact::shown_cost(g, p, m, n, 0);
    if &*d.name == "Voltaic Key" && !g.perm(m).neutered {
        out.push(ability(format!("{{{}}}, {{T}}: untap target artifact{}", shown(1), note(1)), voltaic_key));
    }
    if &*d.name == "Galvanic Key" && !g.perm(m).neutered {
        out.push(ability(format!("{{{}}}, {{T}}: untap target artifact{}", shown(3), note(3)), galvanic_key));
    }
    if &*d.name == "Thran Weaponry" && !g.perm(m).neutered {
        out.push(ability(
            format!("{{{}}}, {{T}}: all creatures get +2/+2 for as long as it remains tapped{}", shown(2), note(2)),
            weaponry,
        ));
    }
    if &*d.name == "Gleaming Splendor" {
        out.push(ability("{2}{W}: two target players each draw a card", splendor));
    }
    if &*d.name == "Urza, Lord High Artificer" {
        out.push(ability("{5}: shuffle your library, then play the top card free this turn", urza_five));
    }
    out
}

// ------------------------------------------------------------------ lands
/// abilities.passage: Rogue's Passage: {4}, {T}: target creature can't be blocked this turn
fn passage(g: &mut Game, p: PlayerId, l: PermId) -> Res<Why> {
    if let Some(why) = land_tap_ok(g, l) {
        return Ok(Some(why));
    }
    if let Some(why) = mana::cost_problem(g, p, 4, "") {
        return Ok(Some(format!("Can't activate Rogue's Passage. {why}")));
    }
    let cre: Vec<PermId> = g
        .players
        .iter()
        .filter(|q| q.alive)
        .flat_map(|q| q.perms.iter().copied())
        .filter(|&m| {
            g.is_creature(m) && !g.perm(m).phased && !(g.perm(m).owner != p && engine::values::untargetable(g, m))
        })
        .collect();
    if cre.is_empty() {
        return Ok(Some("There is no creature to target.".into()));
    }
    let labels: Vec<String> = cre.iter().map(|&x| legal::describe_target(g, p, Target::Perm(x))).collect();
    let Some(k) = choices::choose(
        g,
        p,
        "target",
        "Rogue's Passage: which creature can't be blocked this turn?",
        &labels,
        Some("cancel"),
        None,
    )?
    else {
        return Ok(None);
    };
    if let Some(why) = mana::pay_from_pool(g, p, 4, "") {
        return Ok(Some(why));
    }
    g.perm_mut(l).tapped = true;
    let m = cre[k];
    crate::glog!(g, "  {} activates Rogue's Passage: {} can't be blocked this turn", g.player(p).name, g.perm(m).name);
    let cd = g.perm(l).card();
    let nm = format!("{} can't be blocked", g.perm(m).name);
    let at = std::cell::Cell::new(m);
    stack::ability_run_w(
        g,
        p,
        None,
        Some(cd),
        &nm,
        None,
        crate::engine::stack::aim_cell(&at, crate::engine::stack::rule::creature),
        0.0,
        |g, is_copy| {
            let mut t = at.get();
            if is_copy {
                // "you may choose a new target for the copy"
                let labels: Vec<String> = cre.iter().map(|&x| legal::describe_target(g, p, Target::Perm(x))).collect();
                let prompt = "Rogue's Passage (copy): which creature can't be blocked this turn?";
                if let Some(j) = choices::choose(g, p, "target", prompt, &labels, Some("keep the target"), None)? {
                    t = cre[j];
                }
            }
            if g.perm(t).on_bf {
                let st = g.turn_stamp();
                g.perm_mut(t).data.set(DataKey::Unbl, Val::Stamp(st));
            }
            Ok(())
        },
    )?;
    Ok(None)
}

/// abilities.grounds: Scavenger Grounds: {2}, {T}, sacrifice a Desert: exile all graveyards
fn grounds(g: &mut Game, p: PlayerId, l: PermId) -> Res<Why> {
    if let Some(why) = land_tap_ok(g, l) {
        return Ok(Some(why));
    }
    let deserts: Vec<PermId> =
        g.player(p).lands.iter().copied().filter(|&x| g.db.get(g.perm(x).card()).tag(Tag::Desert)).collect();
    if let Some(why) = pay(g, p, 2, "", "Scavenger Grounds")? {
        return Ok(Some(why));
    }
    g.perm_mut(l).tapped = true;
    let d = if deserts.contains(&l) { l } else { deserts[0] }; // it is a Desert itself: sacrifice it (the usual choice)
    engine::turn::remove_land(g, p, d, Some(crate::engine::zones::Zone::Gy));
    crate::glog!(g, "  {} activates Scavenger Grounds", g.player(p).name);
    let cd = g.perm(l).card();
    stack::ability_run_w(g, p, None, Some(cd), "exile all graveyards", Some(9.0), None, 0.0, |g, _| {
        for q in g.players.iter().filter(|q| q.alive).map(|q| q.id).collect::<Vec<_>>() {
            let gy = std::mem::take(&mut g.player_mut(q).gy);
            g.player_mut(q).exile.extend(gy);
        }
        crate::glog!(g, "    all graveyards are exiled");
        Ok(())
    })?;
    Ok(None)
}

/// abilities.land_abilities: the abilities of land l (cards.py's first, then the Passage / Scavenger Grounds ones)
pub fn land_abilities(g: &Game, p: PlayerId, l: PermId) -> Vec<LandAbility> {
    if engine::mana::moon_land(g, l) {
        return vec![]; // Blood Moon: a plain Mountain has none of its own abilities
    }
    let mut out = super::cards::land_abilities(g, p, l);
    out.extend(super::karn::land_abilities(g, p, l));
    out.extend(super::fetch::land_abilities(g, l));
    out.extend(super::cloud::land_abilities(g, l));
    out.extend(super::model_gaps::land_abilities(g, l));
    let d = g.db.get(g.perm(l).card());
    if &*d.name == "Kor Haven" && !engine::mana::moon_land(g, l) {
        out.push(ability(
            "{1}{W}, {T}: prevent the combat damage of target attacking creature",
            super::defense::kor_haven,
        ));
    }
    if d.tag(Tag::Passage) {
        out.push(ability("{4}, {T}: target creature can't be blocked this turn", passage));
    }
    if d.tag(Tag::Desert) && &*d.name == "Scavenger Grounds" {
        out.push(ability("{2}, {T}, sacrifice a Desert: exile all graveyards", grounds));
    }
    if crate::impls::t12_windgrace::is_stage(g, l) && !engine::mana::moon_land(g, l) {
        out.push(ability("{2}, {T}: becomes a copy of target land, except it has this ability", stage));
    }
    if &*d.name == crate::impls::mikaeus_cards::STRONGHOLD && !engine::mana::moon_land(g, l) {
        out.push(ability(
            "{1}{B}, {T}: put target creature card from your graveyard on top of your library",
            stronghold,
        ));
    }
    if &*d.name == "Minas Tirith" && !engine::mana::moon_land(g, l) {
        out.push(ability(
            "{1}{W}, {T}: draw a card (only if you attacked with two or more creatures this turn)",
            minas,
        ));
    }
    out
}

/// Thespian's Stage: {2}, {T}: it becomes a copy of target land, keeping this ability. The land is chosen as the ability
/// is activated (cancel: nothing is paid). The AI's use is `impls::t12_windgrace::stage_options`
fn stage(g: &mut Game, p: PlayerId, l: PermId) -> Res<Why> {
    use crate::impls::t12_windgrace::{stage_become, stage_targets};
    if let Some(why) = land_tap_ok(g, l) {
        return Ok(Some(why));
    }
    let cands = stage_targets(g, p, l);
    if cands.is_empty() {
        return Ok(Some("There is no other land to copy.".into()));
    }
    if let Some(why) = mana::cost_problem(g, p, 2, "") {
        return Ok(Some(format!("Can't activate Thespian's Stage. {why}")));
    }
    let labels: Vec<String> =
        cands.iter().map(|&t| crate::human::legal::describe_target(g, p, crate::human::Target::Perm(t))).collect();
    let prompt = "Thespian's Stage: become a copy of which land?";
    let Some(k) = choices::choose(g, p, "target", prompt, &labels, Some("cancel"), None)? else { return Ok(None) };
    g.perm_mut(l).tapped = true;
    if let Some(why) = pay(g, p, 2, "", "Thespian's Stage")? {
        g.perm_mut(l).tapped = false;
        return Ok(Some(why));
    }
    crate::glog!(g, "  {} activates Thespian's Stage", g.player(p).name);
    stage_become(g, p, l, cands[k])?;
    engine::life::check_state(g)?;
    Ok(None)
}

/// Volrath's Stronghold: {1}{B}, {T}: put target creature card from your graveyard on top of your library. The creature card
/// is chosen as the ability is activated (cancel: nothing is paid); it must still be in the graveyard as the ability
/// resolves. A Rings of Brighthearth copy chooses again (cancel keeps the original's target). The AI's use is
/// `impls::mikaeus_cards::stronghold_options`.
fn stronghold(g: &mut Game, p: PlayerId, l: PermId) -> Res<Why> {
    use crate::impls::mikaeus_cards::{stronghold_put, stronghold_targets};
    if let Some(why) = land_tap_ok(g, l) {
        return Ok(Some(why));
    }
    let cands = stronghold_targets(g, p);
    if cands.is_empty() {
        return Ok(Some("You have no creature card in your graveyard.".into()));
    }
    if let Some(why) = mana::ability_cost_problem(g, p, 1, "B") {
        return Ok(Some(format!("Can't activate Volrath's Stronghold. {why}")));
    }
    let prompt = "Volrath's Stronghold: which creature card goes on top of your library?";
    let Some(c) = super::gaps_t2::pick_card(g, p, &cands, prompt, Some("cancel"))? else { return Ok(None) };
    // Rings of Brighthearth: the person says whether to pay {2} for each copy and, as a copy is put on the stack, chooses
    // its target (CR 707.10c) before anyone has priority on it ("you may choose a new target for the copy")
    let rings = stack::rings_of(g, p).len();
    let mut copy_targets: Vec<Option<CardId>> = vec![];
    let mut auto = None;
    if rings > 0 {
        // {1}{B} for the ability and {2} for each copy: from the pool and the untapped sources (Rings' payment taps
        // them), not the Stronghold itself, which the ability taps
        g.perm_mut(l).tapped = true;
        let spare = mana::available(g, p);
        g.perm_mut(l).tapped = false;
        let affordable = (spare.saturating_sub(2) / 2).min(rings as u32) as usize;
        let copy = affordable > 0
            && super::choices::yes_no(
                g,
                p,
                "Rings of Brighthearth: pay {2} to copy Volrath's Stronghold's ability (you may choose a new target for the copy)?",
            )?;
        auto = Some(copy);
        if copy {
            let prompt = "Volrath's Stronghold (copy): which creature card goes on top of your library?";
            for _ in 0..affordable {
                copy_targets.push(super::gaps_t2::pick_card(g, p, &cands, prompt, Some("keep the target"))?);
            }
        }
    }
    if let Some(why) = pay(g, p, 1, "B", "Volrath's Stronghold")? {
        return Ok(Some(why));
    }
    g.perm_mut(l).tapped = true;
    crate::glog!(g, "  {} activates Volrath's Stronghold: {} on top of the library", g.player(p).name, name(g, c));
    let cd = g.perm(l).card();
    let what = format!("{} on top of the library", name(g, c));
    let mut copy_targets = copy_targets.into_iter();
    stack::with_rings_auto(auto, || {
        stack::ability_run_w(g, p, None, Some(cd), &what, None, None, 0.0, |g, is_copy| {
            let t = if is_copy { copy_targets.next().flatten().unwrap_or(c) } else { c };
            stronghold_put(g, p, t);
            Ok(())
        })
    })?;
    Ok(None)
}

/// Minas Tirith: {1}{W}, {T}: draw a card. Activate only if you attacked with two or more creatures this turn. Always
/// listed (before any attack too), with the reason when it can't be used now; the AI's use is `impls::yoshimaru_cards`
fn minas(g: &mut Game, p: PlayerId, l: PermId) -> Res<Why> {
    if let Some(why) = land_tap_ok(g, l) {
        return Ok(Some(why));
    }
    if !crate::impls::yoshimaru_cards::attacked_with_two(g, p) {
        return Ok(Some("Minas Tirith: activate only if you attacked with two or more creatures this turn.".into()));
    }
    if let Some(why) = pay(g, p, 1, "W", "Minas Tirith")? {
        return Ok(Some(why));
    }
    g.perm_mut(l).tapped = true;
    crate::glog!(g, "  {} activates Minas Tirith", g.player(p).name);
    let cd = g.perm(l).card();
    stack::ability_run(g, p, None, Some(cd), "draw a card", None, None, |g| zones::draw(g, p, 1, false))?;
    engine::life::check_state(g)?;
    Ok(None)
}

/// Urza, Lord High Artificer: {5}: shuffle your library, then exile the top card; you may play it free this turn
/// (the AI's resolution, `impls::t5::urza_top`; added 2026-11-04 when Urza joined the Ur-Dragon list)
fn urza_five(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if g.player(p).library.is_empty() {
        return Ok(Some("Your library is empty.".into()));
    }
    if let Some(why) = pay(g, p, 5, "", "Urza")? {
        return Ok(Some(why));
    }
    crate::glog!(g, "  {} activates Urza, Lord High Artificer", g.player(p).name);
    crate::impls::t5::urza_top(g, m, p)?;
    Ok(None)
}
