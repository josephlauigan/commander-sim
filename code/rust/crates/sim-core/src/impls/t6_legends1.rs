//! Tier 6 "legends1" batch: Sisay's legends (Derevi, Emiel, Selvala, Agatha's Soul Cauldron, Deadpool, Ioreth,
//! Marvin, Shang-Chi, Tyvar, Loki's Scepter). Cards only: no shared engine code is changed here (what the engine
//! must still learn is in rust/agents/engine-needs-legends1.md). Each card's doc comment says how it is modeled.

use crate::cards::Colors;
use crate::engine::activation::Plain;
use crate::engine::choice::{self, Slot, Spec, Tgt, TrigChoice};
use crate::engine::mana::{Shape, Source, Unit, can_pay, pay};
use crate::engine::pool::Restr;
use crate::engine::repl;
use crate::engine::stack::{ability_run, may_target_window, trigger_window};
use crate::engine::values::colors_of;
use crate::engine::values::{epow, pval, untargetable};
use crate::engine::zones::{Enter, die, draw, enter, max_by};
use crate::flow::Res;
use crate::hooks::{Action, Event, Opt, Registry, Src};
use crate::human::mana::{could_pay, may_pay_asking};
use crate::ids::{CardId, PermId, PlayerId};
use crate::impls::partials::{pack, unpack};
use crate::state::{DataKey, Game, Val};
use crate::tag::Tag;

fn owner(g: &Game, m: PermId) -> PlayerId {
    g.perm(m).owner
}

fn live(g: &Game, m: PermId) -> bool {
    g.perm(m).on_bf && !g.perm(m).phased
}

// ================================================================== Derevi, Empyrial Tactician
const DEREVI: &str = "Derevi, Empyrial Tactician";

/// "{1}{G}{W}{U}: Put Derevi onto the battlefield from the command zone": an activated ability, not a cast (no commander
/// tax, no counterspell for a spell, any time p has priority)
fn derevi_ability_ok(g: &Game, p: PlayerId, c: CardId) -> bool {
    &*g.db.get(c).name == DEREVI && g.player(p).cmd_zone_of(c) && !crate::impls::t6_stax::needle_stops(g, DEREVI)
}

/// the ability, its cost paid: it goes on the stack, and Derevi enters if it is still in the command zone
fn derevi_enter(g: &mut Game, p: PlayerId, c: CardId) -> Res {
    crate::glog!(g, "  {} activates {DEREVI} from the command zone", g.player(p).name);
    ability_run(g, p, None, Some(c), "put it onto the battlefield", Some(5.0), None, |g| {
        if g.player(p).cmd_zone_of(c) {
            g.player_mut(p).set_cmd_zone(c, false);
            enter(g, p, c, Enter::default())?;
        }
        Ok(())
    })?;
    Ok(())
}

/// a person's "cast" of their commander: Derevi's ability is the other way. None: not Derevi's ability, cast as usual
pub fn derevi_person(g: &mut Game, p: PlayerId, c: CardId) -> Res<Option<Option<String>>> {
    if !derevi_ability_ok(g, p, c) || crate::human::mana::cost_problem(g, p, 1, "GWU").is_some() {
        return Ok(None);
    }
    if crate::human::legal::check_cast(g, p, c, "cmd").is_none() {
        let ways = ["cast Derevi".to_string(), "{1}{G}{W}{U}: put it onto the battlefield".to_string()];
        let prompt = "Derevi, Empyrial Tactician: which?";
        match crate::human::choices::choose(g, p, "choose", prompt, &ways, Some("cancel"), None)? {
            Some(0) => return Ok(None),
            Some(_) => {}
            None => return Ok(Some(None)),
        }
    }
    if let Some(why) = crate::human::mana::pay_from_pool(g, p, 1, "GWU") {
        return Ok(Some(Some(why)));
    }
    derevi_enter(g, p, c)?;
    Ok(Some(None))
}

/// the AI uses the ability once the commander tax makes casting Derevi dearer than it, or when it may not cast Derevi
/// (Drannith Magistrate, a Rule of Law already used): the ability is no cast
pub fn derevi_options(g: &Game, p: PlayerId) -> Vec<Opt> {
    let c = g.player(p).cmds_in_zone().find(|&c| derevi_ability_ok(g, p, c));
    let better = |c| g.player(p).tax_of(c) >= 2 || !crate::engine::cast::castable(g, p, c, "cmd");
    let Some(c) = c.filter(|&c| can_pay(g, p, 1, "GWU", false) && better(c)) else {
        return vec![];
    };
    let act = Some(Action::Plan { f: derevi_go, arg: c.0 as i64 });
    vec![Opt { utility: 3.0, label: "Derevi from the command zone ({1}{G}{W}{U})".into(), act }]
}

fn derevi_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    if !derevi_ability_ok(g, p, c) || !can_pay(g, p, 1, "GWU", false) {
        return Ok(false);
    }
    if !pay(g, p, 1, "GWU", false)?.checked() {
        return Ok(false);
    }
    derevi_enter(g, p, c)?;
    Ok(true)
}

/// what untapping the tapped permanent m is worth to p: the mana it makes (a rock, a dork, a land that taps for
/// more than one), or half its power value for another creature
fn untap_gain(g: &Game, p: PlayerId, m: PermId) -> f64 {
    let x = g.perm(m);
    let Some(c) = x.cd else { return 0.0 };
    if !x.tapped || !live(g, m) {
        return 0.0;
    }
    let d = g.db.get(c);
    if let Some(rock) = d.tags.str(Tag::Rock) {
        let a = rock.split_once(':').map_or(rock, |s| s.0);
        return crate::cardcode::dyn_mana_perm(g, p, m).unwrap_or_else(|| a.parse().unwrap_or(1)) as f64;
    }
    if d.tags.str(Tag::Dork).is_some() {
        return crate::cardcode::dyn_mana_perm(g, p, m).unwrap_or(1) as f64;
    }
    if g.is_creature(m) && !x.sick { 0.25 * pval(g, m) } else { 0.0 }
}

/// the tapped land of p that untapping pays the most: (land, mana it makes)
fn untap_land(g: &Game, p: PlayerId) -> Option<(crate::ids::PermId, f64)> {
    g.player(p)
        .lands
        .iter()
        .copied()
        .filter(|&l| g.perm(l).tapped)
        .map(|l| {
            let amt = crate::cardcode::dyn_mana_land(g, p, l)
                .map_or_else(|| g.db.get(g.perm(l).card()).tags.int(Tag::Amt).unwrap_or(1), |n| n as i32);
            (l, amt as f64)
        })
        .fold(None, |b: Option<(crate::ids::PermId, f64)>, x| match b {
            Some(y) if y.1 >= x.1 => Some(y),
            _ => Some(x),
        })
}

/// Derevi's "you may tap or untap target permanent", the target chosen as it goes on the stack and "tap or untap" as
/// it resolves. The AI untaps its tapped mana source (or creature) of the most worth; else, on its own turn, taps the
/// best untapped creature an opponent could block with; else does nothing.
fn derevi_target_window(g: &mut Game, src: PermId, p: PlayerId) -> Res {
    let ai = |g: &Game| {
        let mine: Vec<PermId> = g.player(p).perms.clone();
        let bp = max_by(&mine, |m| untap_gain(g, p, m)).filter(|&m| untap_gain(g, p, m) > 0.0);
        let bl = untap_land(g, p);
        let pv = bp.map_or(0.0, |m| untap_gain(g, p, m));
        let lv = bl.map_or(0.0, |x| x.1);
        if pv > 0.0 && pv >= lv {
            return bp.map(TrigChoice::of_perm);
        }
        if let Some((l, _)) = bl.filter(|x| x.1 > 0.0 && lv > 0.0) {
            return Some(TrigChoice::of_perm(l));
        }
        if g.active != Some(p) {
            return None;
        }
        let cs: Vec<PermId> = g
            .opps(p)
            .flat_map(|q| g.player(q).perms.clone())
            .filter(|&m| live(g, m) && g.is_creature(m) && !g.perm(m).tapped && !untargetable(g, m))
            .collect();
        max_by(&cs, |m| pval(g, m)).filter(|&m| epow(g, m) >= 2).map(TrigChoice::of_perm)
    };
    let cands = |g: &Game| -> Vec<Tgt> {
        let colors = colors_of(g, src);
        let all = g.players.iter().filter(|x| x.alive).flat_map(|x| x.perms.iter().chain(&x.lands).copied());
        all.filter(|&m| crate::engine::values::may_target(g, p, colors, m)).map(Tgt::Perm).collect()
    };
    let legal = |g: &Game, t: Tgt| cands(g).contains(&t);
    let slot = Slot::one("Derevi: tap or untap which permanent?", &cands, &legal);
    let what = "tap or untap target permanent";
    let spec = Spec::single(&slot);
    let may = "Derevi: tap or untap it?";
    let Some(m) = may_target_window(g, p, Some(src), what, None, &spec, &ai, may)?.and_then(|c| c.perm(0)) else {
        return Ok(());
    };
    let theirs = g.perm(m).owner != p;
    let tap = match crate::human::is_human(g, p) {
        true => {
            let labels = ["tap".to_string(), "untap".to_string()];
            let prompt = format!("Derevi: tap or untap {}?", g.perm(m).name);
            crate::human::choices::choose_one(g, p, "choose", &prompt, &labels)? == 0
        }
        false => theirs,
    };
    if theirs && !crate::engine::ward::pay_ward(g, p, m)? {
        return Ok(()); // (a ward countered it)
    }
    g.perm_mut(m).tapped = tap;
    crate::glog!(g, "    Derevi {} {}", if tap { "taps" } else { "untaps" }, g.perm(m).name);
    Ok(())
}

/// When Derevi enters: tap or untap target permanent
fn derevi_etb(g: &mut Game, src: Src, p: PlayerId, m: PermId) -> Res {
    if m != src || p != owner(g, src) {
        return Ok(());
    }
    derevi_target_window(g, src, p)?;
    Ok(())
}

/// whenever a creature you control deals combat damage to a player: tap or untap target permanent
fn derevi_hit(g: &mut Game, src: Src, p: PlayerId, _a: PermId, d: PlayerId, _dmg: i32) -> Res {
    if p != owner(g, src) || d == p || !live(g, src) {
        return Ok(());
    }
    derevi_target_window(g, src, p)?;
    Ok(())
}

// ================================================================== Emiel the Blessed
/// **Emiel the Blessed**: {3}: blink another creature you control (compiled from the Oracle text). Whenever another
/// creature you control enters, you may pay {G/W} (paid with W, else G) to put a +1/+1 counter on it (two if it is a
/// Unicorn). The AI pays whenever it can spare the mana.
const EMIEL_ASK: &str = "Emiel the Blessed: pay {G/W} for a +1/+1 counter?";

fn emiel_etb(g: &mut Game, src: Src, p: PlayerId, m: PermId) -> Res {
    // (no `live(src)` test: a triggered ability exists apart from its source, CR 113.7a; `hooked` already left out a source that was
    // gone as the creature entered)
    if m == src || p != owner(g, src) || !live(g, m) || !g.is_creature(m) || owner(g, m) != p {
        return Ok(());
    }
    if !could_pay(g, p, 0, "W") && !could_pay(g, p, 0, "G") {
        return Ok(());
    }
    // ("you may pay": a person is asked at resolution; the AI pays whenever it can)
    if !trigger_window(g, p, Some(src), "pay {G/W} for a +1/+1 counter", None)?
        || may_pay_asking(g, p, &[(0, "W"), (0, "G")], "Emiel the Blessed, a +1/+1 counter", Some(EMIEL_ASK))?.is_none()
    {
        return Ok(());
    }
    let n = if crate::engine::values::has_type(g, m, "unicorn") { 2 } else { 1 };
    repl::put_plus(g, m, n);
    crate::glog!(g, "    Emiel puts {} +1/+1 counter(s) on {}", n, g.perm(m).name);
    Ok(())
}

/// creature tokens entered under p's control (a run-now hook): one of Emiel's enters triggers for each, as for any
/// creature entering (`hooks::queue_etb_per_token`)
fn emiel_tokens(g: &mut Game, src: Src, p: PlayerId, toks: &[PermId]) -> Res {
    if p != owner(g, src) {
        return Ok(());
    }
    let toks: Vec<PermId> = toks.iter().copied().filter(|&t| g.is_creature(t)).collect();
    crate::engine::hooks::queue_etb_per_token(g, src, p, &toks)
}

// ================================================================== Selvala, Heart of the Wilds
/// **Selvala**: whenever another creature enters, its controller may draw a card if its power is greater than each
/// other creature's power. The mana ability ({G}, {T}: X mana of any colours, X the greatest power among your
/// creatures) is the `dork` tag with `dyn_mana_perm` = X - 1: the {G} it costs is netted off.
fn selvala_etb(g: &mut Game, src: Src, p: PlayerId, m: PermId) -> Res {
    if m == src || !live(g, src) || !live(g, m) || !g.is_creature(m) {
        return Ok(());
    }
    let pw = epow(g, m);
    let all: Vec<PermId> = std::iter::once(p)
        .chain(g.opps(p))
        .flat_map(|q| g.player(q).perms.clone())
        .filter(|&x| x != m && live(g, x) && g.is_creature(x))
        .collect();
    if all.iter().any(|&x| epow(g, x) >= pw) {
        return Ok(());
    }
    if crate::engine::stack::may_window(g, p, Some(src), "draw a card (greatest power)", None)? {
        draw(g, p, 1, false)?;
    }
    Ok(())
}

// ================================================================== Agatha's Soul Cauldron
const CAULDRON: &str = "Agatha's Soul Cauldron";

/// p's Cauldrons whose abilities work
fn cauldrons(g: &Game, p: PlayerId) -> impl Iterator<Item = PermId> + '_ {
    g.player(p).perms.iter().copied().filter(|&m| {
        let x = g.perm(m);
        live(g, m) && !x.neutered && x.cd.is_some_and(|c| &*g.db.get(c).name == CAULDRON)
    })
}

/// "You may spend mana as though it were mana of any color to activate abilities of creatures you control." (The
/// person's pool and the compiled abilities read this; the AI's hand-written abilities still pay their colours.)
pub fn wild_mana(g: &Game, p: PlayerId, m: PermId) -> bool {
    g.perm(m).owner == p && g.is_creature(m) && cauldrons(g, p).next().is_some()
}

/// the creature cards exiled with p's Cauldrons whose activated abilities creature m has: m has a +1/+1 counter
pub fn donors(g: &Game, p: PlayerId, m: PermId) -> Vec<CardId> {
    let mut out: Vec<CardId> = vec![];
    let x = g.perm(m);
    if x.plus <= 0 || x.owner != p || !live(g, m) || !g.is_creature(m) {
        return out;
    }
    for src in cauldrons(g, p) {
        let Some(Val::List(v)) = g.perm(src).data.get(DataKey::Exiled) else { continue };
        for e in v {
            let Val::List(pair) = e else { continue };
            if let (Some(Val::Card(c)), Some(Val::Player(q))) = (pair.first(), pair.get(1))
                && g.player(*q).exile.contains(c)
                && g.db.get(*c).creature
                && !out.contains(c)
            {
                out.push(*c);
            }
        }
    }
    out
}

/// does the card have an activated ability a creature could use with it (a mana ability counts)
fn has_activated(g: &Game, c: CardId) -> bool {
    let d = g.db.get(c);
    d.tag(Tag::Dork) || g.registry.get(c).is_some_and(|i| i.options.is_some()) || d.has_dsl()
}

/// the card the AI exiles: the best creature card in an opponent's graveyard (denying reanimation and recursion),
/// else one of its own with an activated ability its countered creatures would get
fn cauldron_pick(g: &Game, p: PlayerId) -> Option<(PlayerId, CardId)> {
    let mut best: Option<(PlayerId, CardId, f64)> = None;
    for q in g.opps(p) {
        for &c in &g.player(q).gy {
            if !g.db.get(c).creature {
                continue;
            }
            let w = crate::engine::tutors::card_worth(g, q, c, true);
            if best.is_none_or(|b| w > b.2) {
                best = Some((q, c, w));
            }
        }
    }
    best.map(|b| (b.0, b.1)).or_else(|| {
        g.player(p).gy.iter().copied().find(|&c| g.db.get(c).creature && has_activated(g, c)).map(|c| (p, c))
    })
}

fn my_creatures(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.player(p).perms.iter().copied().filter(|&m| live(g, m) && g.is_creature(m)).collect()
}

/// **Agatha's Soul Cauldron**: {T}: exile target card from a graveyard; when a creature card is exiled this way, put a
/// +1/+1 counter on target creature you control. A person exiles any card at any time. The AI exiles a creature card
/// (`cauldron_pick`) onto its best creature, in the second main phase or the end-of-turn window, and uses what the
/// countered creatures gain (`granted_options`).
fn cauldron_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if !live(g, src) || owner(g, src) != p {
        return Ok(vec![]);
    }
    let person = crate::human::is_human(g, p);
    let mut out = vec![];
    let exile = if person {
        g.players.iter().any(|q| !q.gy.is_empty())
    } else {
        post != Some(false) && cauldron_pick(g, p).is_some() && !my_creatures(g, p).is_empty()
    };
    if exile && !g.perm(src).tapped {
        out.push(Opt {
            utility: 1.0,
            label: if person {
                "{T}: exile a card from a graveyard (a creature card: +1/+1 counter on your creature)".into()
            } else {
                "exile a creature card from a graveyard (Cauldron)".into()
            },
            act: Some(Action::Ability { src, f: cauldron_go, arg: 0 }),
        });
    }
    // (a person finds what a creature gained on that creature, `human::human::abilities_of`)
    if !person && cauldrons(g, p).next() == Some(src) {
        out.extend(granted_options(g, p, post)?);
    }
    Ok(out)
}

/// the activated abilities the AI's countered creatures gained: the compiled ones and the cards' own `options`
fn granted_options(g: &mut Game, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let sorcery_ok = g.active == Some(p) && matches!(g.step, crate::state::Step::Main1 | crate::state::Step::Main2);
    let mut out = vec![];
    for m in my_creatures(g, p) {
        let cards = donors(g, p, m);
        if cards.is_empty() || crate::cardcode::ability_locked(g, m, p) {
            continue;
        }
        for (cd, idx, u) in crate::dsl::borrowed_options(g, p, m, sorcery_ok)? {
            out.push(Opt {
                utility: u,
                label: format!("{} uses {}'s ability (Cauldron)", g.perm(m).name, g.db.get(cd).name),
                act: Some(Action::Ability { src: m, f: granted_go, arg: pack(cd.0 as u32, idx as u32) }),
            });
        }
        for cd in cards {
            let name = g.db.get(cd).name.to_string();
            if crate::impls::newcards_b::NOT_ACTIVATED.contains(&name.as_str()) {
                continue;
            }
            let Some(f) = g.registry.get(cd).and_then(|i| i.options) else { continue };
            for mut o in f(g, m, p, post)? {
                o.label = format!("{name} (Cauldron): {}", o.label);
                out.push(o);
            }
        }
    }
    Ok(out)
}

/// activate a compiled ability creature `src` gained: `arg` packs (card, ability index)
pub fn granted_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let (cd, idx) = unpack(arg);
    crate::dsl::activate_borrowed(g, p, src, CardId(cd as _), idx as u16)
}

fn cauldron_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !live(g, src) || owner(g, src) != p || g.perm(src).tapped {
        return Ok(false);
    }
    let (q, c) = if crate::human::is_human(g, p) {
        let cards: Vec<(PlayerId, CardId)> = g.players.iter().flat_map(|q| q.gy.iter().map(|&c| (q.id, c))).collect();
        let labels: Vec<String> = cards
            .iter()
            .map(|&(q, c)| format!("{} ({}'s graveyard)", crate::human::choices::card_label(g, c), g.player(q).name))
            .collect();
        let prompt = "Agatha's Soul Cauldron: exile which card?";
        let pick = crate::human::choices::choose(g, p, "target", prompt, &labels, Some("cancel"), None)?;
        let Some(k) = pick else { return Ok(false) };
        cards[k]
    } else {
        let Some(x) = cauldron_pick(g, p) else { return Ok(false) };
        if my_creatures(g, p).is_empty() {
            return Ok(false);
        }
        x
    };
    g.perm_mut(src).tapped = true;
    let name = "exile a card from a graveyard";
    crate::engine::stack::ability_run(g, p, Some(src), None, name, None, None, |g| cauldron_exile(g, src, p, q, c))?;
    Ok(true)
}

fn cauldron_exile(g: &mut Game, src: PermId, p: PlayerId, q: PlayerId, c: CardId) -> Res {
    if !g.player(q).gy.contains(&c) {
        return Ok(()); // its target left the graveyard: nothing happens
    }
    g.player_mut(q).gy.retain(|&x| x != c);
    g.player_mut(q).exile.push(c);
    crate::glog!(g, "  Agatha's Soul Cauldron exiles {}", g.db.get(c).name);
    if g.db.get(c).has_dsl() {
        g.dsl_on = true; // its compiled abilities may be used by a countered creature
    }
    let mut all = match g.perm(src).data.get(DataKey::Exiled) {
        Some(Val::List(v)) => v.clone(),
        _ => vec![],
    };
    all.push(Val::List(vec![Val::Card(c), Val::Player(q)]));
    g.perm_mut(src).data.set(DataKey::Exiled, Val::List(all));
    if !g.db.get(c).creature {
        return Ok(());
    }
    // "when a creature card is exiled this way, put a +1/+1 counter on target creature you control"
    let legal = |&m: &PermId| choice::perm_legal(g, p, Some(src), m, &|_, _| true);
    let cs: Vec<PermId> = my_creatures(g, p).into_iter().filter(legal).collect();
    let t = if crate::human::is_human(g, p) {
        let labels: Vec<String> =
            cs.iter().map(|&m| crate::human::legal::describe_target(g, p, crate::human::Target::Perm(m))).collect();
        if cs.is_empty() {
            None
        } else {
            let prompt = "Agatha's Soul Cauldron: put a +1/+1 counter on which creature you control?";
            Some(cs[crate::human::choices::choose_one(g, p, "target", prompt, &labels)?])
        }
    } else {
        max_by(&cs, |m| pval(g, m))
    };
    if let Some(t) = t {
        repl::put_plus(g, t, 1);
        crate::glog!(g, "    +1/+1 counter on {}", g.perm(t).name);
    }
    Ok(())
}

/// the countered creatures' mana abilities from the exiled cards (`extra_mana`): for a person, each borrowed ability
/// that makes another colour (or more mana) than the ones listed before it, beside the creature's own; for the AI, one
/// unit per creature with none yet. One tap uses one of them (`one_tap`)
fn cauldron_mana(g: &Game, src: Src, p: PlayerId, units: &[Unit]) -> Vec<Unit> {
    if owner(g, src) != p || cauldrons(g, p).next() != Some(src) {
        return vec![];
    }
    let person = crate::human::is_human(g, p); // (a person pays from their pool: these units are only offered to tap)
    let mut out = vec![];
    for m in my_creatures(g, p) {
        let own: Vec<Unit> = units.iter().copied().filter(|u| u.src == Source::Perm(m)).collect();
        if g.perm(m).tapped
            || crate::engine::combat::tap_sick(g, m)
            || crate::cardcode::ability_locked(g, m, p)
            || (!person && !own.is_empty())
        {
            continue;
        }
        // a Disruptor Flute leaves mana abilities alone, whatever it names
        let mut borrowed: Vec<Unit> = donors(g, p, m).into_iter().filter_map(|cd| borrowed_mana(g, p, m, cd)).collect();
        if person {
            borrowed.sort_by_key(|u| std::cmp::Reverse(u.amt)); // stable: equals in the Cauldron's order
            let mut cols = own.iter().fold(Colors::NONE, |a, u| a.union(u.cols));
            let mut most = own.iter().map(|u| u.amt).max().unwrap_or(0);
            for u in borrowed {
                if u.cols.union(cols) != cols || u.amt > most {
                    cols = cols.union(u.cols);
                    most = most.max(u.amt);
                    out.push(u);
                }
            }
            continue;
        }
        // the AI: the ability that makes the most mana (equals give the choice of colour)
        let mut best: Option<Unit> = None;
        for u in borrowed {
            best = Some(match best {
                Some(mut b) if b.amt == u.amt && b.act.is_none() && u.act.is_none() => {
                    b.cols = b.cols.union(u.cols);
                    if b.shape != u.shape {
                        b.shape = Shape::Free;
                    }
                    b
                }
                Some(b) if b.amt > u.amt => b,
                _ => u,
            });
        }
        out.extend(best);
    }
    out
}

/// creature m's mana abilities are listed one for each, and it taps once for one of them
pub fn one_tap(g: &Game, p: PlayerId, m: PermId) -> bool {
    !donors(g, p, m).is_empty()
}

/// what creature m taps for with the mana ability of the exiled creature card cd: the amount that card's own code
/// works out for m (Priest of Titania's Elves, Bloom Tender's colours, Marwyn's power)
fn borrowed_mana(g: &Game, p: PlayerId, m: PermId, cd: CardId) -> Option<Unit> {
    let d = g.db.get(cd);
    let dork = d.tags.str(Tag::Dork)?;
    if d.mana_restr != Restr::None {
        return None;
    }
    // an ability that costs mana (Selvala's): as the engine makes its own card's
    if d.activation.is_some_and(|s| s.plain == Plain::None) {
        return crate::engine::mana::borrowed_activation(g, p, m, cd);
    }
    let amt = match g.registry.get(cd).and_then(|i| i.dyn_mana_perm) {
        Some(f) => f(g, p, m),
        None => d.tags.int(Tag::Amt).unwrap_or(1).max(0) as u32,
    };
    let tagged = match dork {
        "A" => g.player(p).ident,
        "C" => Colors::NONE,
        s => Colors::from_letters(s),
    };
    let (cols, shape) = if &*d.name == "Bloom Tender" {
        let each = crate::impls::t5::bloom_tender_colours(g, p);
        let cols = if each.is_empty() { tagged } else { each };
        (cols, if cols.count() == amt && amt >= 2 { Shape::Each } else { Shape::Free })
    } else {
        (tagged, if d.tags.has(Tag::Oneclr) && amt >= 2 { Shape::One } else { Shape::Free })
    };
    (amt > 0).then_some(Unit::shaped(Source::Perm(m), cols, amt, shape))
}

// ================================================================== Deadpool, Trading Card
/// **Deadpool, Trading Card**: at the beginning of your upkeep you lose 3 life (compiled from the Oracle text);
/// {3}, sacrifice it: each other player draws a card. The AI sacrifices it only to stop the drain from killing it
/// (life 6 or less) with {3} spare. Not modeled: "as it enters, you may exchange its text box and another creature's"
/// (see engine-needs-legends1.md).
fn deadpool_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post == Some(true) || !live(g, src) || owner(g, src) != p || g.player(p).life > 6 || !can_pay(g, p, 3, "", false)
    {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 4.0,
        label: "sacrifice Deadpool (each other player draws)".into(),
        act: Some(Action::Ability { src, f: deadpool_go, arg: 0 }),
    }])
}

fn deadpool_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !live(g, src) || owner(g, src) != p || !pay(g, p, 3, "", false)?.ok() {
        return Ok(false);
    }
    crate::glog!(g, "  {} sacrifices Deadpool", g.player(p).name);
    die(g, src, "sac")?;
    for q in g.opps(p).collect::<Vec<_>>() {
        draw(g, q, 1, false)?;
    }
    Ok(true)
}

pub fn register(r: &mut Registry, db: &crate::cards::CardDb) -> Result<(), String> {
    let c = r.card(db, "Derevi, Empyrial Tactician")?;
    c.etb = Some(derevi_etb);
    c.combat_damage = Some(derevi_hit);
    let c = r.card(db, "Emiel the Blessed")?;
    c.etb = Some(emiel_etb);
    c.tokens_enter = Some(emiel_tokens);
    *c = c.enter_queues(Event::TokensEnter); // queues the real triggers once per token; blanked as a trigger
    let c = r.card(db, "Selvala, Heart of the Wilds")?;
    c.etb = Some(selvala_etb);
    let c = r.card(db, CAULDRON)?;
    c.options = Some(cauldron_options);
    c.extra_mana = Some(cauldron_mana);
    r.card(db, "Deadpool, Trading Card")?.options = Some(deadpool_options);
    Ok(())
}
