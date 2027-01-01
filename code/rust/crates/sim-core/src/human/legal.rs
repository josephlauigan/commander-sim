//! What the person may do by the rules (Python's `play/legal.py`): legality checks with Python's wording, the
//! legal targets of a spell, and how a target is described to the person.

use super::{Target, mana};
use crate::cards::Types;
use crate::engine::cost::Cost;use crate::engine::values::{colors_of, epow, etgh};
use crate::engine::{self, cast, hooks};
use crate::hooks::Event;
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{Game, Perm, Step};
use crate::tag::Tag;
use std::sync::OnceLock;

type Guesser = fn(&Game, &Perm) -> Option<String>;
static GUESSER: OnceLock<Guesser> = OnceLock::new();

/// The practice crate registers Python's `view.guess_token` (it needs the token catalog of `images.py`).
pub fn set_token_guesser(f: Guesser) {
    let _ = GUESSER.set(f);
}

/// A token's name as players say it: 'Orc Army', 'Goblin token', 'Treasure' (Python's `view.token_name`).
pub fn token_name(g: &Game, m: &Perm) -> String {
    if m.army {
        return "Orc Army".into();
    }
    if !m.name.is_empty() && m.name != "Token" {
        return m.name.to_string();
    }
    let mut kinds: Vec<&str> = m.ttypes.iter().copied().filter(|t| !t.is_empty()).collect();
    kinds.sort_unstable();
    if !kinds.is_empty() {
        let words: Vec<String> = kinds.iter().map(|k| title(k)).collect();
        return format!("{} token", words.join(" "));
    }
    match GUESSER.get().and_then(|f| f(g, m)) {
        Some(guess) => format!("{guess} token"),
        None => "Token".into(),
    }
}

/// Python's `str.title()` for a lower-case word: first letter up, the rest down, after every non-letter.
pub fn title(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut up = true;
    for ch in s.chars() {
        if ch.is_alphabetic() {
            if up {
                out.extend(ch.to_uppercase());
            } else {
                out.extend(ch.to_lowercase());
            }
            up = false;
        } else {
            out.push(ch);
            up = true;
        }
    }
    out
}

/// 'Sheoldred, the Apocalypse (Prosper, tapped)' / 'Krenko (player, 31 life)'.
pub fn describe_target(g: &Game, p: PlayerId, x: Target) -> String {
    match x {
        Target::Player(q) => {
            let pl = g.player(q);
            format!("{} (player, {} life){}", pl.name, pl.life, if q == p { " (you)" } else { "" })
        }
        Target::Perm(id) => {
            let m = g.perm(id);
            let name = if m.token { token_name(g, m) } else { m.name.to_string() };
            let mut bits = vec![if m.owner == p { "you".to_string() } else { g.player(m.owner).name.to_string() }];
            if g.is_creature(id) {
                bits.push(format!("{}/{}", epow(g, id), etgh(g, id)));
            }
            if m.tapped {
                bits.push("tapped".into());
            }
            format!("{name} ({})", bits.join(", "))
        }
    }
}

// ------------------------------------------------------------------ timing
/// land drops p has this turn (Exploration, Azusa and similar add more)
pub fn land_drops(g: &Game, p: PlayerId) -> i32 {
    1 + if g.hooks.is_empty() { 0 } else { hooks::total_count(g, Event::ExtraLands, p) }
        + g.player(p).extra_land_now as i32
}

/// None if p may do sorcery-speed things now (its own main phase), else why not
pub fn sorcery_timing(g: &Game, p: PlayerId) -> Option<String> {
    if g.active != Some(p) {
        return Some("It isn't your turn.".into());
    }
    if !matches!(g.step, Step::Main1 | Step::Main2) {
        return Some("You can only do that in one of your main phases.".into());
    }
    if g.responding > 0 {
        return Some("You can only do that when nothing is waiting to resolve (not in response).".into());
    }
    None
}

fn nm(g: &Game, c: CardId) -> &str {
    &g.db.get(c).name
}

pub fn check_land(g: &Game, p: PlayerId, c: CardId) -> Option<String> {
    if !g.player(p).hand.contains(&c) {
        return Some(format!("{} isn't in your hand.", nm(g, c)));
    }
    if !g.db.get(c).land {
        return Some(format!("{} isn't a land.", nm(g, c)));
    }
    if let Some(why) = sorcery_timing(g, p) {
        return Some(why.replace("do that", "play a land"));
    }
    if g.player(p).lands_played as i32 >= land_drops(g, p) {
        return Some(if land_drops(g, p) == 1 {
            "You've already played a land this turn.".into()
        } else {
            "You've used all your land drops this turn.".into()
        });
    }
    None
}

pub fn instant_speed(g: &Game, p: PlayerId, c: CardId) -> bool {
    let d = g.db.get(c);
    d.instant || d.tag(Tag::Flash) || d.has_kw("flash") || cast::grants_flash(g, p, c)
}

/// the colours of c's Phyrexian mana symbols ({B/P}: 'B'), from its printed mana cost; '' if none
pub fn phyrexian(g: &Game, p: PlayerId, c: CardId) -> String {
    crate::impls::krrik::life_pips(g, p, c) // K'rrik out: every {B} of a black spell too
}

/// For messages: the permanents that change what c costs p right now (Trinisphere, Thalia, Defense Grid ...), as
/// ' Trinisphere changes its cost.', or '' when none do
pub fn cost_changers(g: &Game, p: PlayerId, c: CardId) -> String {
    let printed = g.db.get(c).generic as i32 + g.db.get(c).pips.chars().count() as i32;
    let mut names: Vec<String> = vec![];
    for (m, imp) in hooks::hooked(g, Event::Cost) {
        if (imp.cost.unwrap())(g, m, p, c) != 0 {
            names.push(g.perm(m).name.to_string());
        }
    }
    for (m, imp) in hooks::hooked(g, Event::MinCost) {
        if (imp.min_cost.unwrap())(g, m, p, c) > printed {
            names.push(g.perm(m).name.to_string());
        }
    }
    names.dedup();
    match names.len() {
        0 => String::new(),
        1 => format!(" {} changes its cost.", names[0]),
        _ => format!(" {} change its cost.", names.join(", ")),
    }
}

/// The shared pipeline leaves every symbol in a person's quote; choices are made by `payment_ways`.
pub fn quoted<T>(g: &Game, _p: PlayerId, _c: CardId, price: impl Fn(&Game) -> T) -> T {
    price(g)
}

/// Compatibility for a legacy override that omitted a Phyrexian symbol. Current printed symbol data, including
/// Gitaxian Probe, enters the shared pipeline before any minimum is computed.
pub fn unwritten_symbols(g: &Game, p: PlayerId, c: CardId, pips: &mut String) {
    let d = g.db.get(c);
    if !engine::mana::x_free(g, p, c) {
        pips.extend(d.phyrexian.chars().filter(|&x| !d.pips.contains(x)));
    }
}

/// What c costs to cast (before target-dependent extras), with every printed symbol counted as its mana (the person
/// chooses mana or life as they cast it: `payment_ways`)
pub fn base_cost(g: &Game, p: PlayerId, c: CardId) -> (u32, String) {
    base_cost_with(g, p, c, 0, "")
}

/// `base_cost` with `more` generic mana and `syms` symbols of additional cost in the total (`cast::price_with`)
pub fn base_cost_with(g: &Game, p: PlayerId, c: CardId, more: u32, syms: &str) -> (u32, String) {
    let (gn, mut pips) = quoted(g, p, c, |g| cast::price_with(g, p, c, more, syms).parts());
    unwritten_symbols(g, p, c, &mut pips);
    (gn, pips)
}

/// the symbols of the price `pips` of c that p may pay with 2 life each: its printed Phyrexian ones, with K'rrik out
/// every {B} in the price, an additional cost's too, and a {U} for each Defiler of Dreams a blue permanent spell meets
pub fn life_symbols(g: &Game, p: PlayerId, c: CardId, pips: &str) -> String {
    let d = g.db.get(c);
    let krrik = !d.land && crate::impls::krrik::out(g, p);
    let mut left = pips.to_string();
    let mut out = String::new();
    for col in d.phyrexian.chars().filter(|&col| !(krrik && col == 'B')) {
        if let Some(i) = left.find(col) {
            left.remove(i);
            out.push(col);
        }
    }
    for _ in 0..crate::impls::blue_cards::defilers(g, p, c) {
        if let Some(i) = left.find('U') {
            left.remove(i);
            out.push('U');
        }
    }
    if krrik {
        out.extend(left.chars().filter(|&col| col == 'B'));
    }
    out
}

/// every way to pay this price of c now, [(life paid for its symbols, pips left for mana)]: the mana from the pool, 2 life
/// for each symbol that takes it (`life_symbols`), and `besides` more life for the cast's other costs (Toxic Deluge's X, a
/// graveyard permission's life). Nothing is paid. X and kickers are offered against these, and the payment is one of them
pub fn payment_ways(g: &Game, p: PlayerId, c: CardId, gn: u32, pips: &str, besides: i32) -> Vec<(i32, String)> {
    let phy = life_symbols(g, p, c, pips);
    engine::mana::symbol_payments(g, p, c, gn, pips, &phy, besides)
        .into_iter()
        .filter(|w| mana::card_cost_problem(g, p, c, w.generic, &w.pips).is_none())
        .map(|w| (w.life, w.pips))
        .collect()
}

/// `payment_ways` for a cast whose mana is still to be made: the pips p's sources are tapped for, with as few symbols
/// left to life as they allow (None: they can't pay it any way)
pub fn tap_way(g: &Game, p: PlayerId, c: CardId, gn: u32, pips: &str, besides: i32) -> Option<String> {
    let phy = life_symbols(g, p, c, pips);
    engine::mana::symbol_payments(g, p, c, gn, pips, &phy, besides)
        .into_iter()
        .find(|w| mana::can_tap_to_pay_for(g, p, c, w.generic, &w.pips))
        .map(|w| w.pips)
}

/// The ways to pay c's Phyrexian symbols you can afford now: [(life paid, pips left to pay with mana)], each symbol
/// paid with its colour or with 2 life (and you need that much life to pay it).
pub fn phyrexian_ways(g: &Game, p: PlayerId, c: CardId, gn: u32, pips: &str) -> Vec<(i32, String)> {
    mana::phyrexian_ways_cost(g, p, gn, pips, &phyrexian(g, p, c), Some(c))
}

/// Can p cast c from `zone` ('hand' or 'cmd') now? Checks where it is, timing, locks and the mana in the pool.
pub fn check_cast(g: &mut Game, p: PlayerId, c: CardId, zone: &str) -> Option<String> {
    let d = g.db.get(c).clone();
    let pl = g.player(p);
    let name = d.name.to_string();
    if zone == "hand" && !pl.hand.contains(&c) {
        return Some(format!("{name} isn't in your hand."));
    }
    if zone == "cmd" && !pl.cmd_zone_of(c) {
        return Some("Your commander is not in the command zone.".into());
    }
    if d.land {
        return Some(format!("{name} is a land: play it as your land drop instead."));
    }
    use crate::human::redirect::{BOLT_BEND, COMMANDEER, IMPS, MISDIRECTION, REDIRECT_LIGHTNING};
    if matches!(&*d.name, COMMANDEER | MISDIRECTION | IMPS | BOLT_BEND | REDIRECT_LIGHTNING) {
        return Some(format!("{} targets a spell: cast it in response to one.", d.name));
    }
    let split = !crate::impls::split::ways(g, c).is_empty();
    // (Icy Reception and Amazing Acrobatics have a mode that counters nothing)
    if d.tag(Tag::Ctr) && !d.creature && !matches!(&*name, "Icy Reception" | "Amazing Acrobatics") {
        if zone == "hand" && super::modes::has_other_way(g, p, c) {
            // a card with another use (Pyroblast's destroy mode), asked by `modes::play`
            return super::modes::may_cast(g, p, c);
        }
        return Some(format!("{name} counters a spell: cast it when a spell you can counter is cast."));
    }
    if engine::values::silenced(g, p) {
        return Some("You can't cast spells during this player's turn (Conqueror's Flail).".into());
    }
    if name == "Return the Favor" {
        return Some("Return the Favor targets a spell: cast it in response to one.".into());
    }
    if name == "Deflecting Swat" && g.stack.is_empty() {
        // its target is a spell or ability on the stack; in response to one it is `human::protect::deflecting_swat`
        return Some("Deflecting Swat changes the target of a spell or ability: cast it in response to one.".into());
    }
    if !instant_speed(g, p, c) && name != "Necromancy" {
        // Necromancy: "as though it had flash"
        if let Some(why) = sorcery_timing(g, p) {
            return Some(why.replace("do that", &format!("cast {name}")));
        }
    }
    if let Some(why) = cast_blocked(g, p, c, zone) {
        return Some(why);
    }
    if split {
        // each half has its own cost and targets
        let pays = |g: &Game, half: &Cost| mana::card_cost_problem(g, p, c, half.generic(), half.pips()).is_none();
        if !crate::impls::split::open(g, p, c, &pays).is_empty() {
            return None;
        }
        let way = crate::impls::split::open(g, p, c, &|_, _| true).first().copied();
        let why = way.and_then(|w| {
            let half = crate::impls::split::cost(g, p, c, w);
            mana::card_cost_problem(g, p, c, half.generic(), half.pips())
        });
        return Some(match why {
            Some(why) => format!("Can't cast {name}. {why}{}", cost_changers(g, p, c)),
            None => format!("{name} has no legal target right now."),
        });
    }
    let (gn, pips) = base_cost(g, p, c);
    // "... or pay {n}" with nothing to sacrifice: the {n} is part of the price
    if let Some((what, n)) = cast::sac_or_pay(g, c)
        && {
            let (perms, treasure) = cast::person_sacrifices(g, p, &what);
            perms.is_empty() && !treasure
        }
        && let Some(why) = {
            let (xg, xp) = cast::price_with(g, p, c, n, "").parts();
            mana::card_cost_problem(g, p, c, xg, &xp)
        }
    {
        return Some(format!("Can't cast {name} with no {what} to sacrifice. {why}"));
    }
    let phy = life_symbols(g, p, c, &pips);
    if !payment_ways(g, p, c, gn, &pips, 0).is_empty() {
        return None; // mana, life, or a mix
    }
    if let Some(why) = mana::card_cost_problem(g, p, c, gn, &pips) {
        let overload = || crate::engine::mana::named_cost(g, p, c, 2, "WW").parts();
        if name == "Damn" && zone == "hand" && {
            let (og, op) = overload();
            mana::card_cost_problem(g, p, c, og, &op).is_none()
        } {
            return None; // its overload, which needs no {B}
        }
        if zone == "hand" && (spell_alt_label(g, p, c).is_some() || !super::cards::flare_fodder(g, p, c).is_empty()) {
            return None; // its alternative cost (asked as it is cast)
        }
        let extra = if phy.is_empty() {
            String::new()
        } else {
            let syms: Vec<String> = phy.chars().map(|x| format!("{x}/P")).collect();
            format!(" Its {{{}}} can be paid with 2 life each instead.", syms.join("}{"))
        };
        return Some(format!("Can't cast {name}. {why}{}{extra}", cost_changers(g, p, c)));
    }
    None
}

/// why the spell c can't be cast from `zone` for want of a legal target, another cost or a permission, or None: all of
/// `check_cast` but the timing and the mana (what a priority stop asks, with the price it works out itself)
pub(super) fn cast_blocked(g: &mut Game, p: PlayerId, c: CardId, zone: &str) -> Option<String> {
    let d = g.db.get(c).clone();
    let name = d.name.to_string();
    if let Some(spec) = crate::impls::common::cast_target_spec(g, c)
        && crate::impls::common::cast_hosts(g, p, c, spec).is_empty()
    {
        return Some(format!("{name} has no {} to enchant right now.", spec.host.noun()));
    }
    if !cast::unlocked(g, p, c, zone) {
        return Some(format!("Something on the battlefield stops you casting {name} right now."));
    }
    if d.tag(Tag::Needsac) && cast::person_sacrifices(g, p, "creature").0.is_empty() {
        return Some(format!("{name} needs a creature to sacrifice as you cast it, and you control none."));
    }
    if cast::has_compiled_cost(g, c) && !cast::additional_cost(g, p, c, true).unwrap_or(false) {
        return Some(format!("You can't pay {name}'s additional cost."));
    }
    if let Some(why) = crate::impls::slotted::lacks_target(g, p, c) {
        return Some(why);
    }
    // (a modal spell needs one mode it can be cast in)
    let modes = crate::dsl::open_modes(g, p, c);
    if modes.as_ref().is_some_and(|m| m.is_empty()) {
        return Some(format!("{name} has no legal target right now."));
    }
    let tg = spell_targets(g, p, c);
    let commands = [crate::impls::t6_redirects::KOZILEK, crate::impls::t6_redirects::CONFLUENCE];
    if let Some(t) = &tg
        && modes.is_none()
        && !commands.contains(&name.as_str())
        && t.is_empty()
        && !d.tag(Tag::Wipe)
        && !crate::impls::slotted::may_cast_none(g, c)
    {
        return Some(format!("{name} has no legal target right now."));
    }
    if let Some(kind) = d.tags.str(Tag::Rean)
        && super::choices::rean_candidates(g, p, kind).is_empty()
    {
        return Some(format!("{name} has no creature card to return."));
    }
    if name == "Deadly Dispute"
        && crate::engine::values::artifact_count(g, p) == 0
        && !g.player(p).perms.iter().any(|&m| g.is_creature(m) && !g.perm(m).phased)
    {
        return Some("Deadly Dispute needs an artifact or creature to sacrifice as you cast it.".into());
    }
    if let Some(why) = super::cards::needs(g, p, c) {
        return Some(why);
    }
    if let Some(why) = super::specs::problem(g, p, c) {
        return Some(why);
    }
    // an additional cost none of the messages above names ("sacrifice or pay", a discard with no other card)
    if !cast::extra_payable(g, p, c) {
        return Some(format!("You can't pay {name}'s additional cost."));
    }
    None
}

// ------------------------------------------------------------------ targets
fn ty_has(g: &Game, m: PermId, t: Types) -> bool {
    crate::engine::values::ptypes(g, m).has(t)
}

fn tgt_ok(g: &Game, kind: &str, m: PermId) -> bool {
    let cr = g.is_creature(m);
    let (a, pw, e) =
        (ty_has(g, m, Types::ARTIFACT), ty_has(g, m, Types::PLANESWALKER), ty_has(g, m, Types::ENCHANTMENT));
    match kind {
        "cp" => cr || pw,
        "cap" => cr || a || pw,
        "ce" => cr || e,
        "cep" => cr || e || pw, // --- card-models-3: Get Lost
        "nl" | "p" => true,
        "a" => a,
        "e" => e, // Tear (the face of Wear // Tear)
        "cna" => cr && !a,
        "cae" => cr || a || e,
        "pw" => pw,
        "ae" => a || e,
        "blue" => colors_of(g, m).has('U'),
        "c1" => cr && (engine::values::epow(g, m) <= 1 || etgh(g, m) <= 1), // Warping Wail
        "ac" => cr || a,
        // Crushing Canopy, Glorious Decay, Carnivorous Canopy: "creature with flying" or an artifact, enchantment
        "fe" | "fa" | "fae" => {
            let flies = cr && (g.perm(m).fly || crate::dsl::has_kw(g, m, "flying"));
            flies || (kind != "fe" && a) || (kind != "fa" && e)
        }
        _ => cr, // 'c' and anything unknown
    }
}

/// may spell c of p's target permanent m (the card's kind of target, hexproof, protection and its own limits)?
pub fn perm_allowed(g: &Game, p: PlayerId, c: CardId, m: PermId) -> bool {
    let d = g.db.get(c);
    let t = &d.tags;
    let tgt = t.str(Tag::Tgt).unwrap_or("c");
    let pips = d.colors;
    let x = g.perm(m);
    // the card's `tgt`, or what another of its modes names (Abrade's artifact, Rip Apart's enchantment)
    let any_target = t.has(Tag::Face) && tgt == "c" && ty_has(g, m, Types::PLANESWALKER);
    let fits = (tgt_ok(g, tgt, m) || any_target) && crate::engine::removal::in_target_filter(g, p, c, m, None);
    let other = t.has(Tag::Alsoart) && ty_has(g, m, Types::ARTIFACT)
        || crate::engine::removal::spell_modes(d).is_some_and(|(modes, _)| {
            modes.iter().any(|x| crate::engine::removal::mode_reach(g, p, c, x, m) == Some(true))
        });
    if x.phased || !(fits || other) {
        return false;
    }
    if !engine::values::may_target(g, p, pips, m) {
        return false;
    }
    // "nonland, nontoken permanent you don't control" (Skyclave Apparition)
    if &*d.name == "Skyclave Apparition" && (x.token || x.owner == p) {
        return false;
    }
    if t.has(Tag::Nonblack) && colors_of(g, m).has('B') {
        return false;
    }
    if t.has(Tag::Evil) && !(ty_has(g, m, Types::ENCHANTMENT) || (g.is_creature(m) && etgh(g, m) >= 4)) {
        return false; // Destroy Evil
    }
    if t.has(Tag::Verdict) && !crate::engine::removal::fighting(g, m) {
        return false; // Divine Verdict
    }
    if t.has(Tag::Mv4) && crate::engine::values::mv_of(g, m) > 4 {
        return false;
    }
    if t.has(Tag::Newonly) && !engine::removal::entered_since_last_turn(g, p, m) {
        return false;
    }
    let mv = crate::engine::values::mv_of(g, m);
    if &*d.name == "Fatal Push" && mv > 2 && (mv > 4 || !crate::cardcode::revolt(g, p)) {
        return false;
    }
    true
}

/// could card `it`, once on the battlefield as a creature, be a target of p's spell c?
pub fn could_target(g: &Game, p: PlayerId, c: CardId, it: CardId) -> bool {
    let d = g.db.get(c);
    let (t, x) = (&d.tags, g.db.get(it));
    let kind = t.str(Tag::Tgt).unwrap_or("c");
    !matches!(kind, "a" | "ae" | "e")
        && (kind != "blue" || x.colors.has('U'))
        && (kind != "cna" || !x.types.has(Types::ARTIFACT))
        && !(t.has(Tag::Nonblack) && x.colors.has('B'))
        && !(t.has(Tag::Evil) && x.tgh < 4)
        && !t.has(Tag::Verdict) // only attacking or blocking creatures
        && !(t.has(Tag::Mv4) && x.cmc > 4)
        && !(&*d.name == "Fatal Push" && x.cmc > 2 && (x.cmc > 4 || !crate::cardcode::revolt(g, p)))
}

/// What spell c may target, by the rules (not by what the AI would pick): a list of permanents and players, or None
/// if c doesn't target. Your own permanents count too; hexproof, shroud and protection are respected.
pub fn spell_targets(g: &Game, p: PlayerId, c: CardId) -> Option<Vec<Target>> {
    // (a spell card code carries out, whose tags don't say what it targets)
    if let Some(t) = crate::impls::aimed::candidates(g, p, c) {
        return Some(t);
    }
    let d = g.db.get(c);
    let t = &d.tags;
    let slot = crate::dsl::spell_slot(g, c, None);
    if !t.has(Tag::Rem) {
        return slot.map(|s| crate::dsl::slot_targets(g, p, &s, None, Some(c)));
    }
    if &*d.name == "Prayer of Binding" {
        return None; // the enchantment is cast with no target: its enters trigger asks for the permanent (and it may take none)
    }
    let tgt = t.str(Tag::Tgt).unwrap_or("c");
    let pips = d.colors;
    let mut out = vec![];
    for q in g.players.iter().filter(|q| q.alive) {
        let lands = engine::removal::reached_lands(g, q.id, tgt, t.has(Tag::Alsoart));
        for m in q.perms.iter().copied().chain(lands) {
            if !perm_allowed(g, p, c, m) {
                continue;
            }
            if slot.as_ref().is_some_and(|s| !crate::dsl::slot_takes(g, p, s, m, None, Some(c))) {
                continue; // the words of the card ("mana value 4 or greater")
            }
            out.push(Target::Perm(m));
        }
    }
    if t.has(Tag::Face) {
        out.extend(
            g.players
                .iter()
                .filter(|q| crate::engine::values::may_target_player(g, p, q.id, pips))
                .map(|q| Target::Player(q.id)),
        );
    }
    Some(out)
}

/// the permanents one mode of card c may target (None: the mode targets no permanent)
pub fn mode_targets(g: &Game, p: PlayerId, c: CardId, mode: &[crate::dsl::model::Effect]) -> Option<Vec<Target>> {
    let mut out = vec![];
    for &m in g.players.iter().filter(|q| q.alive).flat_map(|q| q.perms.iter()) {
        match crate::engine::removal::mode_reach(g, p, c, mode, m) {
            None => return None,
            Some(true) if perm_allowed(g, p, c, m) => out.push(Target::Perm(m)),
            Some(_) => {}
        }
    }
    // (an empty battlefield answers nothing: the mode is asked what it targets)
    let targets = mode.iter().any(|e| {
        let to = match &e.to {
            Some(crate::dsl::model::To::Sel(s)) => Some(&**s),
            _ => None,
        };
        e.what.as_ref().or(to).is_some_and(|s| s.sel.as_deref() == Some("target"))
    });
    targets.then_some(out)
}

/// the new targets a spell or a copy of it may be given: what c may target, within the modes chosen and the X paid
pub fn new_targets(g: &Game, p: PlayerId, c: CardId, ctx: &crate::state::Ctx) -> Option<Vec<Target>> {
    let modes = crate::engine::removal::cast_modes(g, c).map(|x| x.0);
    let keeps = |m: PermId| {
        crate::engine::removal::x_allows(g, c, ctx.x, m)
            && modes.is_none_or(|all| {
                ctx.modes.as_ref().is_none_or(|ms| {
                    ms.is_empty()
                        || ms.iter().any(|&i| crate::engine::removal::mode_reach(g, p, c, &all[i], m) == Some(true))
                })
            })
    };
    spell_targets(g, p, c).map(|t| t.into_iter().filter(|x| !matches!(x, Target::Perm(m) if !keeps(*m))).collect())
}

/// What this target adds to the spell's mana cost (Bloodchief's Thirst's kicker, the {X} of Disembowel and the like),
/// for `cast::price_with`: never added to a price already worked out. Ward is paid separately, at its trigger.
pub fn target_extra_cost(g: &Game, p: PlayerId, c: CardId, x: Target) -> (u32, String) {
    match x {
        Target::Perm(m) => crate::engine::removal::target_add(g, p, c, m).unwrap_or_default(),
        Target::Player(_) => Default::default(),
    }
}

// ------------------------------------------------------------------ equipment
/// the equip cost of equipment m, or None if m isn't equipment
pub fn equip_cost(g: &Game, m: PermId) -> Option<u32> {
    let cd = g.db.get(g.perm(m).cd?);
    for a in cd.abilities.iter() {
        if let crate::dsl::model::Ability::Static { kind, mana, .. } = a
            && kind == "equip_cost"
        {
            return Some(mana.unwrap_or(0));
        }
    }
    let t = &cd.tags;
    if t.str(Tag::Prot) == Some("boots") {
        return Some(if &*cd.name == "Lightning Greaves" { 0 } else { 1 });
    }
    for (tag, v) in
        [(Tag::Sword, 2), (Tag::Flail, 2), (Tag::Cloak, 2), (Tag::Animist, 2), (Tag::Helm, 1), (Tag::Nim, 4)]
    {
        if t.has(tag) {
            return Some(v);
        }
    }
    None
}

/// what equipping e onto `target` costs p: the printed equip cost, less what p's Puresteel Paladin (equip {0} with metalcraft),
/// Auriok Steelshaper and the like take off (the bots use the same table, `cloud::equip_cost`)
pub fn equip_cost_to(g: &Game, p: PlayerId, e: PermId, target: PermId) -> Option<u32> {
    Some(crate::impls::cloud::equip_cost(g, p, e, target, equip_cost(g, e)?))
}

pub fn check_equip(g: &Game, p: PlayerId, e: PermId, target: PermId) -> Option<String> {
    if equip_cost(g, e).is_none() || !g.player(p).perms.contains(&e) {
        return Some("That isn't equipment you control.".into());
    }
    if !crate::impls::cloud::forge_instant(g, p)
        && let Some(why) = sorcery_timing(g, p)
    {
        return Some(why.replace("do that", "equip")); // (Forge Anew: equip at instant speed on your turn)
    }
    if !g.player(p).perms.contains(&target) || !g.is_creature(target) || g.perm(target).phased {
        return Some("Equip only onto a creature you control.".into());
    }
    if g.perm(e).attached == Some(target) {
        return Some(format!("{} is already on {}.", g.perm(e).name, g.perm(target).name));
    }
    if !engine::stack::may_equip(g, p, e, target) {
        return Some(format!("{} can't be targeted by {}.", g.perm(target).name, g.perm(e).name));
    }
    let cost = equip_cost_to(g, p, e, target).unwrap_or(0);
    mana::cost_problem(g, p, cost, "").map(|why| format!("Can't equip {}. {why}", g.perm(e).name))
}

// ------------------------------------------------------------------ counterspells
/// does p control a land that is a Swamp now (a person's Snuff Out)? The land's current types: Urborg makes every land
/// one, Blood Moon makes a nonbasic land a Mountain only (`chars::land_types`); a phased-out land is not there
pub fn human_swamp_land(g: &Game, p: PlayerId) -> bool {
    crate::impls::lands::controlled(g, p).any(|l| {
        let x = g.perm(l);
        x.on_bf && !x.phased && engine::chars::land_types(g, l).has('B')
    })
}

/// Snuff Out's 4 life is open to a person: a Swamp, 4 life to pay, and a life total that can change (Flare of
/// Fortitude, Teferi's Protection: nothing is lost, so the "payment" would be free). The tax is checked apart.
pub fn snuff_alt_open(g: &Game, p: PlayerId, c: CardId) -> bool {
    let pl = g.player(p);
    g.db.get(c).tag(Tag::Snuff) && pl.life >= 4 && !pl.life_locked && human_swamp_land(g, p)
}

/// The alternative cost a person may pay for c, a spell that isn't a counterspell, cast from hand now, as a label (a
/// counterspell's: `engine::stack::counter_alt_label`). "If you control a commander, you may cast this spell without
/// paying its mana cost" (Deadly Rollick), or the card's alternative-cost slot (Snapback's blue card, Baleful
/// Mastery's {1}{B}), or Snuff Out's 4 life with a Swamp. None: none.
pub fn spell_alt_label(g: &Game, p: PlayerId, c: CardId) -> Option<String> {
    let d = g.db.get(c);
    let gy = || crate::engine::gycast::gyp(g, p, c).is_some_and(|gp| !crate::engine::gycast::counter_mana_only(&gp));
    // (a spell cast without paying its mana cost takes no other alternative cost, CR 118.9a)
    if d.tag(Tag::Ctr) || !(g.player(p).hand.contains(&c) || gy()) || g.waived == Some((p, c)) {
        return None;
    }
    if d.tag(Tag::Freecmd) && engine::values::commander_out(g, p) && engine::altcost::tax_payable(g, p, c) {
        return Some("cast it without paying its mana cost (you control your commander)".into());
    }
    if snuff_alt_open(g, p, c) && engine::altcost::tax_payable(g, p, c) {
        return Some("pay 4 life instead (you control a Swamp)".into());
    }
    if &*d.name == "Flare of Fortitude"
        && !crate::impls::t45_winota::flare_sacrifices(g, p).is_empty()
        && engine::altcost::tax_payable(g, p, c)
    {
        return Some("sacrifice a nontoken white creature instead".into());
    }
    if engine::altcost::available(g, p, c, None) {
        let label = match &*d.name {
            "Baleful Mastery" => "pay {1}{B} instead (an opponent draws a card)",
            "Snapback" | "Misdirection" => "exile a blue card from your hand instead",
            "Commandeer" => "exile two blue cards from your hand instead",
            n => crate::impls::vivi_spells::alt_label(n).unwrap_or("its alternative cost"),
        };
        return Some(label.into());
    }
    None
}

/// is the alternative cost `spell_alt_label` offers paid with life? (Snuff Out's 4)
pub fn alt_takes_life(g: &Game, p: PlayerId, c: CardId) -> bool {
    let free = g.db.get(c).tag(Tag::Freecmd) && engine::values::commander_out(g, p);
    !free && snuff_alt_open(g, p, c)
}

/// can p counter `spell` (on the stack) with ctr from hand now?
pub fn check_counter(g: &Game, p: PlayerId, ctr: CardId, spell: CardId) -> Option<String> {
    check_counter_by(g, p, ctr, (spell, engine::stack::topmost(g, spell)), false)
}

/// `check_counter` for the spell that is stack item `it`
pub fn check_counter_at(g: &Game, p: PlayerId, ctr: CardId, it: &crate::state::StackItem) -> Option<String> {
    check_counter_by(g, p, ctr, (it.card?, Some(it)), false)
}

/// the price of a counterspell whose "or pay {n}" the person replaces by a sacrifice (Louisoix's Sacrifice), when they
/// control something to give
pub(crate) fn sacrificed_instead(g: &Game, p: PlayerId, ctr: CardId) -> Option<engine::cost::Cost> {
    let (what, _) = cast::sac_or_pay(g, ctr)?;
    let d = g.db.get(ctr);
    let has = !cast::person_sacrifices(g, p, &what).0.is_empty();
    has.then(|| engine::mana::named_cost(g, p, ctr, d.generic, &d.pips))
}

/// `check_counter`; `tapping`: the mana is still to be made (Emet-Selch's trigger taps the person's sources as it resolves), so
/// the price must be payable by tapping, not only from the pool
pub(super) fn check_counter_by(
    g: &Game,
    p: PlayerId,
    ctr: CardId,
    (spell, it): (CardId, Option<&crate::state::StackItem>),
    tapping: bool,
) -> Option<String> {
    if let Some(why) = counter_barred(g, p, ctr, spell, it) {
        return Some(why);
    }
    let gp = if g.player(p).hand.contains(&ctr) { None } else { engine::gycast::counter_permission(g, p, ctr) };
    // "sacrifice (a legend) or pay {2}": with one to sacrifice the {2} is not asked for
    let (gn, pips) = match sacrificed_instead(g, p, ctr) {
        Some(c) if !tapping => c.parts(),
        _ => engine::stack::counter_cost(g, ctr, Some(spell), Some(p)).parts(),
    };
    let problem = if tapping {
        tap_way(g, p, ctr, gn, &pips, 0)
            .is_none()
            .then(|| format!("You can't pay {} by tapping your sources.", mana::cost_text(gn, &pips)))
    } else if payment_ways(g, p, ctr, gn, &pips, 0).is_empty() {
        Some(mana::card_cost_problem(g, p, ctr, gn, &pips).unwrap_or_else(|| "You can't pay its life.".into()))
    } else {
        None
    };
    let mana_only = gp.as_ref().is_some_and(engine::gycast::counter_mana_only);
    match problem {
        None => None,
        // every alternative the person's payment offers (Force of Will's pitch, Pact, Mindbreak Trap's {0} ...)
        Some(_) if !mana_only && engine::stack::counter_alt_label(g, p, ctr, Some(spell)).is_some() => None,
        Some(why) => Some(format!("Can't cast {}. {why}", nm(g, ctr))),
    }
}

/// why p can't cast ctr at `spell` whatever their mana: the card, the target, the timing and locks
pub(super) fn counter_barred(
    g: &Game,
    p: PlayerId,
    ctr: CardId,
    spell: CardId,
    it: Option<&crate::state::StackItem>,
) -> Option<String> {
    let top = engine::stack::counter_on_top(g, p) == Some(ctr); // (Mystic Forge: cast from the top of the library)
    // --- gycast P2c: or from the graveyard under a permission (a mana-only mark: no alternative cost)
    let gp = if g.player(p).hand.contains(&ctr) { None } else { engine::gycast::counter_permission(g, p, ctr) };
    if !g.player(p).hand.contains(&ctr) && !top && gp.is_none() {
        return Some(format!("{} isn't in your hand.", nm(g, ctr)));
    }
    // (Venser, a creature, returns a spell as it enters: it carries no counterspell tag)
    if !g.db.get(ctr).tag(Tag::Ctr) && &*g.db.get(ctr).name != "Venser, Shaper Savant" {
        return Some(format!("{} isn't a counterspell.", nm(g, ctr)));
    }
    if !engine::stack::additional_counter_cost_ok(g, p, ctr) {
        return Some(match nm(g, ctr) {
            "Deprive" => format!("{} needs a land of yours to return.", nm(g, ctr)),
            _ => format!("You can't pay {}'s additional cost.", nm(g, ctr)),
        });
    }
    // (Pyroblast may be aimed at any spell: it does nothing unless it is blue)
    // (the spell asked about, not the topmost one of its card: two copies may have different controllers)
    let kind_ok = || match it {
        Some(it) => engine::stack::counter_ok_item(g, p, ctr, it),
        None => engine::stack::counter_ok_by(g, p, ctr, spell),
    };
    if nm(g, ctr) != "Pyroblast" && !kind_ok() || it.is_some_and(|it| !engine::stack::counter_aim_ok(g, p, ctr, it)) {
        return Some(format!("{} can't counter {}.", nm(g, ctr), nm(g, spell)));
    }
    if engine::values::silenced(g, p) {
        return Some("You can't cast spells during this player's turn (Conqueror's Flail).".into());
    }
    let zone = match &gp {
        Some(gp) => engine::gycast::gyp_zone(gp),
        None if top => "lib",
        None => "hand",
    };
    if g.cast_checks() && !cast::castable(g, p, ctr, zone) {
        return Some(format!("Something on the battlefield stops you casting {} right now.", nm(g, ctr)));
    }
    None
}

// ------------------------------------------------------------------ casting from the graveyard
/// How p may cast a card from their graveyard.
#[derive(Debug, Clone, PartialEq)]
pub enum GyKind {
    /// Normal-cost graveyard permission (Yawgmoth's Will, Emry or Rivaz).
    Yawg,
    Flashback,
    Sac3,
    Escape,
    Muldrotha,
    /// --- urdragon: Wrenn and Six's emblem, retrace: the normal cost and a land card from the hand discarded
    Retrace,
    /// --- gycast: a permission that adds to the cost and the spell (`engine::gycast`: Lurrus, Noctis, Rona); the price is
    /// the cheapest way's, the person picks the way as they cast when several apply
    Way,
}

/// How p may cast card c from their graveyard now: (kind, generic, pips), or None. Yawgmoth's Will: the normal
/// cost; flashback: its own cost; Dread Return: sacrifice three creatures; Underworld Breach: the normal cost plus
/// three other cards from your graveyard exiled.
pub fn gy_mode(g: &Game, p: PlayerId, c: CardId) -> Option<(GyKind, u32, String)> {
    gy_mode_with(g, p, c, 0, "")
}

/// `gy_mode` with `more` generic mana and `syms` symbols of additional cost in the price (CR 601.2f: with the flashback
/// or mana cost they are one total, before any increase, reduction or Trinisphere's minimum)
pub fn gy_mode_with(g: &Game, p: PlayerId, c: CardId, more: u32, syms: &str) -> Option<(GyKind, u32, String)> {
    let priced = || base_cost_with(g, p, c, more, syms);
    let alt = |gn: u32, pips: &str| {
        quoted(g, p, c, |g| engine::mana::cost_of_alt(g, p, c, gn + more, &format!("{pips}{syms}")).parts())
    };
    // --- gycast: the price (at X = 0: a person chooses X as they cast, capped by the way) when some permission lets p cast
    // c from the graveyard now (`engine::gycast::ways`: Lurrus, Noctis, Rona). It does not depend on the way
    let way = || (!engine::gycast::ways(g, p, c).is_empty()).then(priced);
    let pl = g.player(p);
    let d = g.db.get(c);
    if !pl.gy.contains(&c) || d.land {
        return None;
    }
    // --- gycast: Emet-Selch's trigger is resolving: its way first (the cast stamps its once-each-turn permission)
    if engine::gycast::emet_now(g, p, c)
        && let Some((gn, pips)) = way()
    {
        return Some((GyKind::Way, gn, pips));
    }
    if (pl.yawg && pl.yawg_gy.contains(&c)) || super::gaps_c::emry_permits(g, p, c) {
        // Yawgmoth's Will, or a person's Emry this turn: the normal cost
        let (gn, pips) = priced();
        return Some((GyKind::Yawg, gn, pips));
    }
    if rivaz_source(g, p, c).is_some() {
        let (gn, pips) = priced();
        return Some((GyKind::Yawg, gn, pips));
    }
    // flashback costs the engine's tags leave out
    let mut fb: Option<String> = d.tags.str(Tag::Fb).filter(|s| !s.is_empty()).map(String::from);
    let mut fb_cost: Option<(u32, String)> = None;
    match &*d.name {
        "Unburial Rites" if fb.is_none() => fb_cost = Some((3, "W".into())),
        "Dread Return" if fb.is_none() => fb = Some("sac3".into()),
        _ => {}
    }
    if fb.as_deref() == Some("sac3") {
        // the flashback cost is the three sacrifices; the mana the pipeline adds to it (a tax) is still paid (601.2f)
        let (gn, pips) = alt(0, "");
        return Some((GyKind::Sac3, gn, pips));
    }
    // a flashback cost is the base of the cost pipeline: every tax and reduction applies to it (601.2f); a card with a
    // printed flashback that was also given flashback (Snapcaster Mage) takes the cheaper of the two
    let granted = (d.instant || d.sorcery) && super::cards::granted_flashback(g, p, c);
    if let Some((gn, pips)) = fb_cost {
        let (gn, pips) = alt(gn, &pips);
        return Some((GyKind::Flashback, gn, pips));
    }
    if fb.is_some() || granted {
        let (gn, pips) = engine::gycast::flashback_price_with(g, p, c, more, syms)?.parts();
        return Some((GyKind::Flashback, gn, pips));
    }
    // --- gycast: a permission with its own extra cost (Lurrus, Noctis, Rona)
    if let Some((gn, pips)) = way() {
        return Some((GyKind::Way, gn, pips));
    }
    if engine::values::has(g, p, Tag::Breach) && pl.gy.len() >= 4 {
        let (gn, pips) = priced();
        return Some((GyKind::Escape, gn, pips));
    }
    if crate::cardcode::muld_types(g, p, c) {
        // Muldrotha: a permanent of an unused type
        let (gn, pips) = priced();
        return Some((GyKind::Muldrotha, gn, pips));
    }
    if pl.emblems.contains(&crate::impls::t12_windgrace::WRENN_EMBLEM)
        && (d.instant || d.sorcery)
        && pl.hand.iter().any(|&h| g.db.get(h).land)
    {
        let (gn, pips) = priced();
        return Some((GyKind::Retrace, gn, pips));
    }
    None
}

/// The Rivaz supplying a normal-cost cast, unless Will or Emry already provides permission.
pub fn rivaz_source(g: &Game, p: PlayerId, c: CardId) -> Option<PermId> {
    let pl = g.player(p);
    if (pl.yawg && pl.yawg_gy.contains(&c)) || super::gaps_c::emry_permits(g, p, c) {
        return None;
    }
    crate::impls::t45_urdragon::rivaz_permission(g, p, c)
}

pub fn check_cast_gy(g: &Game, p: PlayerId, c: CardId) -> Option<String> {
    check_cast_gy_by(g, p, c, Price::Pool)
}

/// `check_cast_gy` without the mana: what a priority stop asks, with the price it works out itself
pub(super) fn check_cast_gy_unpriced(g: &Game, p: PlayerId, c: CardId) -> Option<String> {
    check_cast_gy_by(g, p, c, Price::Unasked)
}

#[derive(Clone, Copy, PartialEq)]
enum Price {
    Pool,
    Tapping,
    Unasked,
}

/// `check_cast_gy` for a cast whose mana is still to be made: the price must be payable by tapping p's sources (what
/// Emet-Selch's trigger does as it resolves, CR 608.2g), not only from the mana already in the pool
pub fn check_cast_gy_tapping(g: &Game, p: PlayerId, c: CardId) -> Option<String> {
    check_cast_gy_by(g, p, c, Price::Tapping)
}

fn check_cast_gy_by(g: &Game, p: PlayerId, c: CardId, price: Price) -> Option<String> {
    let name = nm(g, c).to_string();
    let Some((kind, gn, pips)) = gy_mode(g, p, c) else {
        if crate::impls::t45_urdragon::rivaz_used(g, p, c) {
            return Some("Each Rivaz of the Claw has already been used this turn.".into());
        }
        if let Some(why) = engine::gycast::hint(g, p, c) {
            return Some(why);
        }
        return Some(format!("You can't cast {name} from your graveyard right now."));
    };
    if g.db.get(c).tag(Tag::Ctr) {
        // --- gycast P2c: a counterspell is cast from the graveyard at a spell on the stack (`human::cast_counterspell`)
        if name == super::confluence::NAME {
            return Some(format!(
                "{name} counters a spell: its modes are not supported from the graveyard (casting it as a counter needs the hand)."
            ));
        }
        let cands = super::human::counter_cands(g, p, c);
        if cands.is_empty() {
            return Some(format!("{name} counters a spell: there is no spell on the stack it can counter."));
        }
        let mut first = None;
        for it in cands {
            let Some(sc) = it.card else { continue };
            let why = check_counter_by(g, p, c, (sc, Some(it)), price == Price::Tapping)?;
            first = first.or(Some(why));
        }
        return first;
    }
    if !instant_speed(g, p, c)
        && !engine::gycast::emet_now(g, p, c) // --- gycast: Emet-Selch's trigger ignores type timing
        && let Some(why) = sorcery_timing(g, p)
    {
        return Some(why.replace("do that", &format!("cast {name}")));
    }
    if engine::values::silenced(g, p) {
        return Some("You can't cast spells during this player's turn (Conqueror's Flail).".into());
    }
    if !cast::castable(g, p, c, "gy") {
        return Some(format!("Something on the battlefield stops you casting {name} right now."));
    }
    let d = g.db.get(c);
    if kind == GyKind::Sac3 && g.player(p).perms.iter().filter(|&&m| g.is_creature(m) && !g.perm(m).phased).count() < 3
    {
        return Some(format!("{name}'s flashback needs three creatures to sacrifice."));
    }
    if let Some(l) = d.tags.int(Tag::Fblife)
        && kind == GyKind::Flashback
        && !engine::mana::can_pay_life(g, p, l)
    {
        return Some(format!("{name}'s flashback costs {l} life, which you don't have to spare."));
    }
    if let Some(k) = d.tags.str(Tag::Rean)
        && super::choices::rean_candidates(g, p, k).is_empty()
    {
        return Some(format!("{name} has no creature card to return."));
    }
    let besides = d.tags.int(Tag::Fblife).filter(|_| kind == GyKind::Flashback).unwrap_or(0);
    match price {
        Price::Tapping => tap_way(g, p, c, gn, &pips, besides)
            .is_none()
            .then(|| format!("Can't cast {name} from your graveyard: your sources can't pay for it.")),
        // (mana, life, or a mix)
        Price::Pool => payment_ways(g, p, c, gn, &pips, besides).is_empty().then(|| {
            let why = mana::card_cost_problem(g, p, c, gn, &pips).unwrap_or_else(|| "You can't pay its life.".into());
            format!("Can't cast {name} from your graveyard. {why}")
        }),
        Price::Unasked => None,
    }
}

/// Why p can't cast the exiled card c now (a Dauthi Voidwalker permission of the turn: no mana cost; the timing of the
/// card's own type), or None.
pub fn check_cast_exile(g: &Game, p: PlayerId, c: CardId) -> Option<String> {
    let name = nm(g, c).to_string();
    if super::gaps_c::exile_permits(g, p, c).is_none() {
        return Some(format!("You can't cast {name} from exile right now."));
    }
    if g.db.get(c).land {
        return Some(format!("{name} is a land: play it as your land drop."));
    }
    if !instant_speed(g, p, c)
        && let Some(why) = sorcery_timing(g, p)
    {
        return Some(why.replace("do that", &format!("cast {name}")));
    }
    if engine::values::silenced(g, p) {
        return Some("You can't cast spells during this player's turn (Conqueror's Flail).".into());
    }
    if !cast::unlocked(g, p, c, "exile") {
        return Some(format!("Something on the battlefield stops you casting {name} right now."));
    }
    // (a counterspell's additional cost is its route's to refuse: `stack::additional_counter_cost_ok`)
    if !g.db.get(c).tag(Tag::Ctr) && !cast::extra_payable(g, p, c) {
        return Some(format!("You can't pay {name}'s additional cost."));
    }
    None
}

/// Why p can't play the exiled land c now (Urza's {5}, Triple Triad: "play it this turn"; a land drop, your main phase),
/// or None.
pub fn check_land_exile(g: &Game, p: PlayerId, c: CardId) -> Option<String> {
    let name = nm(g, c).to_string();
    if !g.db.get(c).land || !g.player(p).free_play.contains(&c) || super::gaps_c::exile_permits(g, p, c).is_none() {
        return Some(format!("You can't play {name} from exile right now."));
    }
    if let Some(why) = sorcery_timing(g, p) {
        return Some(why.replace("do that", "play a land"));
    }
    if g.player(p).lands_played as i32 >= land_drops(g, p) {
        return Some("You've already played a land this turn.".into());
    }
    None
}

/// Why p can't play the land c from their graveyard now (Yawgmoth's Will; Crucible of Worlds, Ramunap Excavator, Ancient
/// Greenwarden ...: "you may play lands from your graveyard"; Muldrotha's land a turn), or None.
pub fn check_land_gy(g: &Game, p: PlayerId, c: CardId) -> Option<String> {
    let pl = g.player(p);
    if !pl.gy.contains(&c) || !g.db.get(c).land {
        return Some(format!("{} isn't a land in your graveyard.", nm(g, c)));
    }
    if !(pl.yawg && pl.yawg_gy.contains(&c))
        && !crate::cardcode::lands_from_gy(g, p)
        && !crate::cardcode::muld_types(g, p, c)
    {
        return Some("You can't play lands from your graveyard right now.".into());
    }
    if let Some(why) = sorcery_timing(g, p) {
        return Some(why.replace("do that", "play a land"));
    }
    if pl.lands_played as i32 >= land_drops(g, p) {
        return Some("You've already played a land this turn.".into());
    }
    None
}

/// Why p can't play the land c from the top of their library now (Oracle of Mul Daya: "you may play lands from the top
/// of your library"; a land drop, your main phase), or None.
pub fn check_land_top(g: &Game, p: PlayerId, c: CardId) -> Option<String> {
    let pl = g.player(p);
    if pl.library.last() != Some(&c) || !g.db.get(c).land {
        return Some(format!("{} isn't a land on top of your library.", nm(g, c)));
    }
    if !crate::cardcode::lands_from_top(g, p) {
        return Some("You can't play lands from the top of your library right now.".into());
    }
    if let Some(why) = sorcery_timing(g, p) {
        return Some(why.replace("do that", "play a land"));
    }
    if pl.lands_played as i32 >= land_drops(g, p) {
        return Some("You've already played a land this turn.".into());
    }
    None
}

/// p may see the top card of their library: it is revealed (Oracle of Mul Daya, Courser of Kruphix, Conspicuous Snoop)
/// or p may look at it any time (The Reality Chip, Bolas's Citadel, Mystic Forge, Korlessa, Elven Chorus and the like)
pub fn top_visible(g: &Game, p: PlayerId) -> bool {
    crate::cardcode::lands_from_top(g, p)
        || g.player(p).perms.iter().any(|&m| {
            let x = g.perm(m);
            !x.phased
                && x.cd.is_some_and(|c| {
                    matches!(
                        &*g.db.get(c).name,
                        "Bolas's Citadel"
                            | "Mystic Forge"
                            | "The Reality Chip"
                            | "Conspicuous Snoop"
                            | "Courser of Kruphix"
                            | "Eladamri, Korvecdal"
                            | "Elven Chorus"
                            | "Korlessa, Scale Singer"
                            | "Realmwalker"
                    )
                })
        })
}

/// Why p can't cast the warped card c from their exile now (warp: on a later turn, for its mana cost), or None.
pub fn check_cast_warp(g: &Game, p: PlayerId, c: CardId) -> Option<String> {
    let name = nm(g, c).to_string();
    if !crate::impls::generic_paths::warped_in_exile(g, p).contains(&c) {
        return Some(format!("You can't cast {name} from exile right now."));
    }
    if !instant_speed(g, p, c)
        && let Some(why) = sorcery_timing(g, p)
    {
        return Some(why.replace("do that", &format!("cast {name}")));
    }
    if engine::values::silenced(g, p) {
        return Some("You can't cast spells during this player's turn (Conqueror's Flail).".into());
    }
    if !cast::castable(g, p, c, "exile") {
        return Some(format!("Something on the battlefield stops you casting {name} right now."));
    }
    let (gn, pips) = base_cost(g, p, c);
    if !payment_ways(g, p, c, gn, &pips, 0).is_empty() {
        return None;
    }
    mana::card_cost_problem(g, p, c, gn, &pips).map(|why| format!("Can't cast {name} from exile. {why}"))
}

/// `legal.WHAT`: how a spell's target kind reads in a prompt
pub fn what(kind: &str) -> &'static str {
    match kind {
        "c" => "creature",
        "cp" => "creature or planeswalker",
        "cap" => "creature, artifact or planeswalker",
        "ce" => "creature or enchantment",
        "cep" => "creature, enchantment or planeswalker",
        "nl" => "nonland permanent",
        "p" => "permanent",
        "a" => "artifact",
        "cna" => "nonartifact creature",
        "cae" => "artifact, creature or enchantment",
        "fe" => "enchantment or creature with flying",
        "fa" => "artifact or creature with flying",
        "fae" => "artifact, enchantment or creature with flying",
        "pw" => "planeswalker",
        "ae" => "artifact or enchantment",
        "blue" => "blue permanent",
        "ac" => "artifact or creature",
        _ => "target",
    }
}

/// Why p can't cast the top card of their library c under a Mystic Forge now (the timing and mana of the card's own type
/// from the library), or None.
pub fn check_cast_top(g: &Game, p: PlayerId, c: CardId) -> Option<String> {
    let name = nm(g, c).to_string();
    if g.player(p).library.last() != Some(&c) || crate::impls::karn_engines::forge_top_card(g, p) != Some(c) {
        return Some(format!("You can't cast {name} from the top of your library right now."));
    }
    if !instant_speed(g, p, c)
        && let Some(why) = sorcery_timing(g, p)
    {
        return Some(why.replace("do that", &format!("cast {name}")));
    }
    if engine::values::silenced(g, p) {
        return Some("You can't cast spells during this player's turn (Conqueror's Flail).".into());
    }
    if !cast::castable(g, p, c, "lib") {
        return Some(format!("Something on the battlefield stops you casting {name} right now."));
    }
    None
}
