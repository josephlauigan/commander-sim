//! Would a land that may enter untapped for a price (a shock land, a pay-3 modal land) let p do something this turn
//! that it could not do with the land tapped? The AI pays only then (`turn::pays_for_land`).
//!
//! What counts is what could really be done: a spell (or two) p may legally cast now or later this turn, colours
//! included, paid the way the cast would be paid (convoke, delve, rituals), after casting the mana rocks in hand; a
//! ninjutsu, alone or beside a spell; and an activated ability the AI would be offered.
//!
//! Cost: none when nothing in any zone can be cast or activated. Else the board as it is and, when a play needs them,
//! the boards with the land untapped and tapped, each a copy of the game with one more per rock cast on it (`lines`
//! stops adding once there are more than eight, so it is linear in the hand, never exponential); every spell, and
//! every pair of spells, is tried on each. A player with a permanent or graveyard card that offers abilities also has
//! the AI's activations listed on two more copies.

use crate::cards::Types;
use crate::engine::cast::{additional_cost, castable};
use crate::engine::cost::Cost;
use crate::engine::mana::{self, can_pay_spell, cost_of, cost_of_x, mana_units, plan_pay};
use crate::hooks::{Action, Event};
use crate::human::Target;
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{DataKey, Game, Val};
use crate::sym::Sym;
use crate::tag::Tag;
use std::cell::LazyCell;

/// one spell that might be cast: the card, the zone it would be cast from and its price
struct Spell {
    card: CardId,
    zone: &'static str,
    generic: u32,
    pips: String,
}

/// the board after the rocks in `casts` have been cast from hand
struct Line {
    g: Option<Game>,
    casts: Vec<(CardId, &'static str)>,
    /// cards that left the hand on the way: the rocks, an imprinted card, a discarded land
    gone: Vec<CardId>,
}

std::thread_local! {
    /// the option list is being read for this estimate: an option that asks about a land of its own gets the answer
    /// without the abilities
    static READING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Is there something p can cast or activate this turn with land card cd untapped on its battlefield and cannot
/// with it tapped?
pub(crate) fn untapped_land_casts(g: &Game, p: PlayerId, cd: CardId) -> bool {
    let sorcery_later = g.active == Some(p) && g.step != crate::state::Step::End;
    let spells = spells(g, p, cd, sorcery_later);
    let ninjas = crate::impls::t4::ninjutsu_ahead(g, p);
    let abilities = !READING.get() && !crate::human::is_human(g, p) && has_abilities(g, p);
    if spells.is_empty() && ninjas.is_empty() && !abilities {
        return false;
    }
    if (!spells.is_empty() || !ninjas.is_empty()) && casts_more(g, p, cd, &spells, &ninjas) {
        return true;
    }
    abilities && new_ability(g, p, cd, sorcery_later)
}

/// a copy of the game with land cd on p's battlefield, out of p's hand
fn with_land(g: &Game, p: PlayerId, cd: CardId, tapped: bool) -> Game {
    let mut s = g.clone();
    let hand = &mut s.player_mut(p).hand;
    if let Some(i) = hand.iter().position(|&c| c == cd) {
        hand.remove(i);
    }
    let l = s.add_land(p, cd, tapped);
    if !g.db.get(cd).land {
        s.perm_mut(l).data.set(DataKey::LandFace, Val::Bool(true)); // a modal card as its land face
    }
    s.bf_ver += 1;
    s.log = None;
    s.humans = Default::default();
    s
}

// ------------------------------------------------------------------ the spells
fn spells(g: &Game, p: PlayerId, cd: CardId, sorcery_later: bool) -> Vec<Spell> {
    let pl = g.player(p);
    let in_time = |c: CardId| sorcery_later || crate::human::legal::instant_speed(g, p, c);
    // (the top card under Mystic Forge or Realmwalker and their kind; a card p may cast from exile, warped or held)
    let top = crate::impls::karn_engines::forge_top_card(g, p).or_else(|| crate::impls::t3_marwyn::castable_top(g, p));
    let elsewhere = top.into_iter().chain(crate::impls::generic_paths::warped_in_exile(g, p)).map(|c| (c, "lib"));
    let own = pl.hand.iter().map(|&c| (c, "hand")).chain(pl.cmds_in_zone().map(|c| (c, "cmd"))).chain(elsewhere);
    let mut out = vec![];
    for (c, zone) in own {
        let d = g.db.get(c);
        if d.land || c == cd || !in_time(c) || !castable(g, p, c, zone) || !worth_casting(g, p, c, zone) {
            continue;
        }
        let (generic, pips) = cost_of(g, p, c).parts();
        out.push(Spell { card: c, zone, generic, pips });
    }
    for &c in &pl.gy {
        if g.db.get(c).land || !in_time(c) || !castable(g, p, c, "gy") {
            continue;
        }
        let price = crate::engine::gycast::flashback_price(g, p, c).or_else(|| {
            let may = !crate::engine::gycast::ways(g, p, c).is_empty() || crate::engine::gycast::gyp(g, p, c).is_some();
            may.then(|| crate::engine::gycast::price(g, p, c, 1))
        });
        if let Some((generic, pips)) = price.map(|c| c.parts()) {
            out.push(Spell { card: c, zone: "gy", generic, pips });
        }
    }
    out
}

/// what `do_cast` and the option list would refuse for something other than mana is left out. A target is asked of a
/// spell that must be cast at sorcery speed: an instant is kept up for a target that may yet appear
fn worth_casting(g: &Game, p: PlayerId, c: CardId, zone: Sym) -> bool {
    let d = g.db.get(c);
    if d.tag(Tag::Needsac) && crate::ai::brain::spare_creature(g, p).is_none() {
        return false;
    }
    // (not inside a trial of a cast: each trial that puts a land down would try out every spell again, several trials
    // deep, and a Chulane engine with a punisher out never gets through its turn)
    let cast = |h: &mut Game| crate::ai::brain::do_cast_with(h, p, c, Some(zone), Default::default());
    if !g.tolling && crate::ai::guards::kills_caster(g, p, c, cast) {
        return false;
    }
    if d.has_dsl() && d.abilities.iter().any(|a| matches!(a, crate::dsl::model::Ability::AdditionalCost { .. })) {
        let mut s = g.clone();
        if !additional_cost(&mut s, p, c, true).unwrap_or(false) {
            return false;
        }
    }
    if !crate::human::legal::instant_speed(g, p, c)
        && let Some(ts) = crate::human::legal::spell_targets(g, p, c)
    {
        // (the AI aims its removal at opponents only)
        return ts.iter().any(|t| match *t {
            Target::Perm(m) => g.perm(m).owner != p,
            Target::Player(q) => q != p,
        });
    }
    true
}

/// The price of an {X} spell at an X worth casting it for, or None when the board offers no such X: its own code's
/// choice, the cheapest creature it could fetch, else 1
fn x_price(g: &Game, p: PlayerId, s: &Spell) -> Option<(u32, String)> {
    let d = g.db.get(s.card);
    if d.xcount == 0 || s.zone == "gy" {
        return Some((s.generic, s.pips.clone()));
    }
    let per = d.xcount;
    let convoke = d.tag(Tag::Convoke);
    if let Some(f) = g.registry.get(s.card).and_then(|i| i.cast_x)
        && !d.tag(Tag::Tokx)
        && !d.tag(Tag::Xtutor)
    {
        let spare = crate::ai::brain::max_x(g, p, s.card, per, convoke).max(0) as u32;
        let x = f(g, p, s.card, spare).min(spare);
        return (x > 0).then(|| cost_of_x(g, p, s.card, (x * per) as i32).parts());
    }
    if let Some(chosen) = crate::cardcode::auto_x(g, p, s.card) {
        return chosen.filter(|&x| x > 0).map(|x| cost_of_x(g, p, s.card, x * per as i32).parts());
    }
    let x = if d.tag(Tag::Xtutor) && !d.perm {
        let eligible = crate::ai::planner::xtutor_filter(g, s.card)?;
        crate::engine::zones::searchable(g, p)
            .into_iter()
            .filter(|&c| eligible(c))
            .map(|c| g.db.get(c).cmc as i32)
            .min()?
    } else {
        1
    };
    Some(cost_of_x(g, p, s.card, x * per as i32).parts())
}

// ------------------------------------------------------------------ casting more
fn casts_more(g: &Game, p: PlayerId, cd: CardId, spells: &[Spell], ninjas: &[(u32, String)]) -> bool {
    let now = lines(g, None, p, cd);
    // the boards with the land there, untapped and tapped (it may count for something tapped: a Swamp for Cabal
    // Coffers), each built when a play first needs it
    let untapped = LazyCell::new(|| lines(g, Some(with_land(g, p, cd, false)), p, cd));
    let tapped = LazyCell::new(|| lines(g, Some(with_land(g, p, cd, true)), p, cd));
    // one spell or one ninjutsu first: most answers are one of these, and the pairs cost the most
    if spells.iter().any(|s| !pays_one(g, p, &now, s) && pays_one(g, p, &untapped, s) && !pays_one(g, p, &tapped, s)) {
        return true;
    }
    if ninjas.iter().any(|n| !pays_cost(g, p, &now, n) && pays_cost(g, p, &untapped, n) && !pays_cost(g, p, &tapped, n))
    {
        return true;
    }
    // a spell and a ninjutsu in the same turn
    if spells.iter().any(|s| {
        ninjas.iter().any(|n| {
            !pays_beside(g, p, &now, s, n) && pays_beside(g, p, &untapped, s, n) && !pays_beside(g, p, &tapped, s, n)
        })
    }) {
        return true;
    }
    // two spells only where the second may still be cast after the first (Rule of Law and its kind)
    let pair_legal =
        |a: &Spell, b: &Spell| crate::impls::combos::casts_in_a_row(g, p, &[(a.card, a.zone), (b.card, b.zone)]);
    (0..spells.len()).any(|a| {
        (a + 1..spells.len()).any(|b| {
            let (a, b) = (&spells[a], &spells[b]);
            pair_legal(a, b)
                && !pays_two(g, p, &now, a, b)
                && pays_two(g, p, &untapped, a, b)
                && !pays_two(g, p, &tapped, a, b)
        })
    })
}

fn pays_beside(g: &Game, p: PlayerId, lines: &[Line], s: &Spell, ninja: &(u32, String)) -> bool {
    lines.iter().any(|l| {
        if l.gone.contains(&s.card) {
            return false;
        }
        let b = board(g, l);
        x_price(b, p, s).is_some_and(|(generic, pips)| {
            pays_cost(g, p, std::slice::from_ref(l), &(generic + ninja.0, pips + &ninja.1))
        })
    })
}

fn board<'a>(g: &'a Game, l: &'a Line) -> &'a Game {
    l.g.as_ref().unwrap_or(g)
}

/// can p pay this price for s: its mana, and the life its own symbols cost (a graveyard price is not c's mana cost)
fn affords(g: &Game, p: PlayerId, s: &Spell, generic: u32, pips: &str, convoke: bool) -> bool {
    if s.zone == "gy" {
        can_pay_spell(g, p, s.card, &Cost::new(generic, pips.to_string()), convoke)
    } else {
        mana::can_pay_price(g, p, s.card, generic, pips, convoke)
    }
}

fn pays_one(g: &Game, p: PlayerId, lines: &[Line], s: &Spell) -> bool {
    lines.iter().any(|l| {
        if l.gone.contains(&s.card) {
            return false;
        }
        let b = board(g, l);
        let Some((generic, pips)) = x_price(b, p, s) else { return false };
        if !l.casts.is_empty() {
            let mut casts = l.casts.clone();
            casts.push((s.card, s.zone));
            if !crate::impls::combos::casts_in_a_row(g, p, &casts) {
                return false;
            }
        }
        let convoke = b.db.get(s.card).tag(Tag::Convoke);
        affords(b, p, s, generic, &pips, convoke)
            || (!crate::human::is_human(b, p) && !casts_counted(b) && rituals_pay(b, p, s.card, generic, &pips))
    })
}

/// a permanent that limits or counts spells is out: a ritual would be one more
fn casts_counted(g: &Game) -> bool {
    g.hooks.iter().any(|&m| g.perm(m).cd.and_then(|c| g.registry.get(c)).is_some_and(|i| i.handles(Event::CanCast)))
}

fn rituals_pay(g: &Game, p: PlayerId, c: CardId, generic: u32, pips: &str) -> bool {
    let rituals = mana::rituals_in_hand(g, p, &[c]);
    let situation = crate::ai::brain::Situation::new(g, p);
    if rituals.is_empty() || rituals.iter().any(|&r| crate::ai::brain::card_utility(g, p, &situation, r).is_none()) {
        return false;
    }
    let u = mana_units(g, p, g.db.get(c).tag(Tag::Convoke));
    mana::units_pay_with_rituals(g, p, &u, generic, pips, &[c])
}

fn pays_two(g: &Game, p: PlayerId, lines: &[Line], a: &Spell, b: &Spell) -> bool {
    lines.iter().any(|l| {
        if l.gone.contains(&a.card) || l.gone.contains(&b.card) {
            return false;
        }
        let s = board(g, l);
        let (Some(x), Some(y)) = (x_price(s, p, a), x_price(s, p, b)) else { return false };
        if !l.casts.is_empty() {
            let mut casts = l.casts.clone();
            casts.extend([(a.card, a.zone), (b.card, b.zone)]);
            if !crate::impls::combos::casts_in_a_row(g, p, &casts) {
                return false;
            }
        }
        let sequence = |a: &Spell, b: &Spell, x: &(u32, String), y: &(u32, String)| {
            let mut view = s.clone();
            view.log = None;
            view.humans = Default::default();
            let convoke = s.db.get(a.card).tag(Tag::Convoke);
            let paid = if a.zone == "gy" {
                mana::pay_spell(&mut view, p, a.card, &Cost::new(x.0, x.1.clone()), convoke).map(|p| p.ok())
            } else {
                mana::pay_price(&mut view, p, a.card, x.0, &x.1, convoke)
            };
            paid.unwrap_or(false) && affords(&view, p, b, y.0, &y.1, s.db.get(b.card).tag(Tag::Convoke))
        };
        sequence(a, b, &x, &y) || sequence(b, a, &y, &x)
    })
}

fn pays_cost(g: &Game, p: PlayerId, lines: &[Line], (generic, pips): &(u32, String)) -> bool {
    lines.iter().any(|l| {
        let s = board(g, l);
        plan_pay(s, &mana_units(s, p, false), *generic, pips).is_some()
    })
}

// ------------------------------------------------------------------ rocks cast first
/// The board as it is (`start` None: the game itself), then with each mana rock in hand cast on the one before, its
/// cost paid from that board; Chrome Mox once for each colour set it could imprint
fn lines(g: &Game, start: Option<Game>, p: PlayerId, cd: CardId) -> Vec<Line> {
    let mut out = vec![Line { g: start, casts: vec![], gone: vec![] }];
    if crate::human::is_human(g, p)
        || (!g.hooks.is_empty() && crate::engine::hooks::total_count(g, Event::NoArtifactMana, p) != 0)
    {
        return out;
    }
    let mut rocks: Vec<CardId> = g
        .player(p)
        .hand
        .iter()
        .copied()
        .filter(|&c| {
            let d = g.db.get(c);
            c != cd
                && !d.land
                && !d.creature
                && d.types.has(Types::ARTIFACT)
                && (d.tag(Tag::Rock) || d.tag(Tag::Chromemox))
        })
        .collect();
    rocks.sort_by_key(|&c| g.db.get(c).cmc);
    let mut tip = vec![0usize]; // the lines the next rock is cast on
    for c in rocks {
        let mut next = vec![];
        for &i in &tip {
            let l = &out[i];
            let b = board(g, l);
            if l.gone.contains(&c) {
                next.push(i);
                continue;
            }
            let mut casts = l.casts.clone();
            casts.push((c, "hand"));
            let (generic, pips) = cost_of(b, p, c).parts();
            if !crate::impls::combos::casts_in_a_row(g, p, &casts)
                || !mana::can_pay_price(b, p, c, generic, &pips, false)
            {
                next.push(i);
                continue;
            }
            let mut made = vec![];
            for (colours, extra) in rock_choices(b, p, c, cd) {
                let l = &out[i];
                let mut s = board(g, l).clone();
                s.log = None;
                s.humans = Default::default();
                if !mana::pay_price(&mut s, p, c, generic, &pips, false).unwrap_or(false) {
                    continue;
                }
                let mut gone = l.gone.clone();
                gone.push(c);
                gone.extend(extra);
                let hand = &mut s.player_mut(p).hand;
                for &x in std::iter::once(&c).chain(extra.iter()) {
                    if let Some(k) = hand.iter().position(|&h| h == x) {
                        hand.remove(k);
                    }
                }
                put_rock(&mut s, p, c, colours);
                made.push(Line { g: Some(s), casts: casts.clone(), gone });
            }
            if made.is_empty() {
                next.push(i);
                continue;
            }
            for l in made {
                next.push(out.len());
                out.push(l);
            }
            if out.len() > 8 {
                return out;
            }
        }
        tip = next;
    }
    out
}

/// what else casting rock c takes: the colours it will make and the card from hand it costs. Chrome Mox: one choice
/// for each set of colours it could imprint; Mox Diamond: a land card to discard
fn rock_choices(g: &Game, p: PlayerId, c: CardId, cd: CardId) -> Vec<(crate::cards::Colors, Option<CardId>)> {
    let none = crate::cards::Colors::NONE;
    let d = g.db.get(c);
    let others = || g.player(p).hand.iter().copied().filter(move |&x| x != c && x != cd);
    if d.tag(Tag::Chromemox) {
        let mut out: Vec<(crate::cards::Colors, Option<CardId>)> = vec![];
        for x in others() {
            let e = g.db.get(x);
            if !e.land && !e.types.has(Types::ARTIFACT) && !e.colors.is_empty() && !out.iter().any(|o| o.0 == e.colors)
            {
                out.push((e.colors, Some(x)));
            }
        }
        return out;
    }
    if d.tag(Tag::Moxd) {
        return others().find(|&x| g.db.get(x).land).map(|x| (none, Some(x))).into_iter().collect();
    }
    vec![(none, None)]
}

/// the rock on the battlefield, for the mana code to read (no enters triggers: only its mana is wanted)
fn put_rock(g: &mut Game, p: PlayerId, c: CardId, colours: crate::cards::Colors) -> PermId {
    let m = g.new_perm(p, Some(c), crate::sym::intern(""), 0, 0);
    let x = g.perm_mut(m);
    x.on_bf = true;
    x.sick = false;
    if !colours.is_empty() {
        x.colors = colours;
    }
    g.player_mut(p).perms.push(m);
    g.bf_ver += 1;
    let tapped = crate::engine::repl::enters_tapped(g, p, Some(m));
    g.perm_mut(m).tapped = tapped;
    m
}

// ------------------------------------------------------------------ activated abilities
fn has_abilities(g: &Game, p: PlayerId) -> bool {
    let pl = g.player(p);
    let offers = |c: Option<CardId>| {
        c.is_some_and(|c| !g.db.get(c).abilities.is_empty() || g.registry.get(c).is_some_and(|i| i.options.is_some()))
    };
    pl.perms.iter().chain(pl.lands.iter()).any(|&m| offers(g.perm(m).cd)) || pl.gy.iter().any(|&c| offers(Some(c)))
}

/// the abilities the AI is offered on a board, by label (casts are judged by `casts_more`)
fn abilities(g: &mut Game, p: PlayerId, sorcery_later: bool) -> Vec<String> {
    READING.set(true);
    let opts = crate::ai::brain::activation_options(g, p, sorcery_later);
    READING.set(false);
    let opts = opts.unwrap_or_default();
    opts.into_iter()
        .filter(|o| matches!(&o.act, Some(a) if !matches!(a, Action::Cast { .. })))
        .map(|o| o.label)
        .collect()
}

fn new_ability(g: &Game, p: PlayerId, cd: CardId, sorcery_later: bool) -> bool {
    let with = abilities(&mut with_land(g, p, cd, false), p, sorcery_later);
    if with.is_empty() {
        return false;
    }
    let without = abilities(&mut with_land(g, p, cd, true), p, sorcery_later);
    with.iter().any(|a| !without.contains(a))
}
