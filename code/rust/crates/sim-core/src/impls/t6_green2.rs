//! Tier 6 batch `green2`: the green and small utility cards of the Rograkh & Thrasios and Kinnan decks
//! (rust/agents/archive/t6-batches.md). Cards only: no engine file is touched; what needs the engine is listed in
//! rust/agents/engine-needs-green2.md.
//!
//! - Chatterstorm: the Squirrel token is the compiled spell; storm is `t0_stella::storm_copies` on the cast.
//! - Cloud of Faeries: ETB untaps two lands; cycling {2} is a hand option.
//! - Noxious Revival: resolve puts the best of the caster's own graveyard cards on top of its library.
//! - Sowing Mycospawn: the cast trigger fetches a land; kicked, `mycospawn_kicked` exiles target land.
//! - Endurance: flash is the card's tag; the enters effect and evoke (exile a green card, sacrificed) are here.
//! - Enduring Vitality: every creature taps for any colour (extra_mana); dies as a creature: back as an enchantment.
//! - Shifting Woodland: enters tapped unless you control a Forest and {T}: {G} are data; the delirium copy is a land option.
//! - Invasion of Ikoria: the enters search (library and/or graveyard, non-Human, X) is the resolve; battle rules are an engine need.
//! - The Cabbage Merchant: Food on opposing noncreature casts, Food sacrificed on combat damage to you, two Foods tap for
//!   one mana (the tapped count lives on the Merchant, DataKey::Burden, reset at its controller's upkeep).

use crate::cards::{CardDb, Colors, Types};
use crate::engine::altcost;
use crate::engine::cast::castable;
use crate::engine::choice::{self, Slot, Spec, Tgt, TrigChoice};
use crate::engine::mana::{Source, Unit, can_pay, can_pay_spell, cost_of, land_colors_added, pay, total_mana_spell};
use crate::engine::stack::{ability_window, target_window, target_window_card, trigger_window};
use crate::engine::tutors::{card_worth, shuffle_library};
use crate::engine::zones::searchable;
use crate::engine::zones::{Enter, die, discard_cards, draw, enter, make_artifact_tokens, max_by, min_by};
use crate::flow::Res;
use crate::hooks::{Action, Opt, Registry, Src};
use crate::ids::{CardId, PermId, PlayerId};
use crate::impls::common::sac_food;
use crate::state::{Ctx, DataKey, Game, Val};
use crate::sym::{Sym, intern};
use crate::tag::Tag;

fn cname(g: &Game, c: CardId) -> &str {
    &g.db.get(c).name
}

fn remove_card(v: &mut Vec<CardId>, c: CardId) {
    if let Some(i) = v.iter().position(|&x| x == c) {
        v.remove(i);
    }
}

fn pname(g: &Game, p: PlayerId) -> Sym {
    g.player(p).name
}

// ================================================================== Chatterstorm
/// Storm: when you cast it, copy it for each spell cast before it this turn
fn chatterstorm_cast(g: &mut Game, p: PlayerId, c: CardId) -> Res {
    crate::impls::t0_stella::storm_copies(g, p, c)
}

// ================================================================== Cloud of Faeries
/// When this creature enters, untap up to two lands: the AI untaps two tapped lands of its own (it always takes the
/// full two when it has them).
fn cloud_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let o = g.perm(src).owner;
    if m != src || !trigger_window(g, o, Some(src), "untap up to two lands", Some(3.0))? {
        return Ok(());
    }
    let tapped: Vec<_> = g.player(o).lands.iter().copied().filter(|&l| g.perm(l).tapped).take(2).collect();
    for l in &tapped {
        g.perm_mut(*l).tapped = false;
    }
    crate::glog!(g, "    {} untaps {} land(s) (Cloud of Faeries)", pname(g, o), tapped.len());
    Ok(())
}

/// Cycling {2}: the AI cycles it in an opponent's end step or after combat when it has the two mana to spare.
fn cloud_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if !g.player(p).hand.contains(&c) || !(post.is_none() && g.active != Some(p) || post == Some(true)) {
        return Ok(vec![]);
    }
    if !can_pay(g, p, 2, "", false) {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 0.9,
        label: "cycle Cloud of Faeries".into(),
        act: Some(Action::Use { how: crate::hooks::CardUse::Ability, f: cloud_cycle, arg: c.0 as i64 }),
    }])
}

fn cloud_cycle(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    if !g.player(p).hand.contains(&c) || !can_pay(g, p, 2, "", false) {
        return Ok(false);
    }
    if !pay(g, p, 2, "", false)?.ok() {
        return Ok(false);
    }
    crate::glog!(g, "  {} cycles Cloud of Faeries", pname(g, p));
    discard_cards(g, p, &[c])?;
    draw(g, p, 1, false)?;
    Ok(true)
}

// ================================================================== Noxious Revival
/// the nonland card in one of p's own graveyard worth putting back on top: the best by `card_worth`, a creature
/// counting a little more and mana value breaking ties (Oboro, Eternal Witness); None if there is none. Never another
/// Noxious Revival: its value is this same pick, so valuing it here would recurse without end
pub fn revival_pick(g: &Game, p: PlayerId) -> Option<CardId> {
    if let Some(o) = super::doomsday::revival_target(g, p) {
        return Some(o); // a Doomsday pile: the Thassa's Oracle that was countered
    }
    let gy: Vec<CardId> = g
        .player(p)
        .gy
        .iter()
        .copied()
        .filter(|&c| !g.db.get(c).land && &*g.db.get(c).name != "Noxious Revival")
        .collect();
    max_by(&gy, |c| {
        let d = g.db.get(c);
        card_worth(g, p, c, true) + if d.creature { 5.0 } else { 0.0 } + 0.1 * d.cmc as f64
    })
}

/// {G/P}, instant: put target card from a graveyard on top of its owner's library. The AI aims it at its own best
/// card (the engine's Phyrexian mana lets it pay 2 life); with nothing worth it, it fizzles to the graveyard.
fn revival_resolve(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    if let Some(t) = revival_pick(g, p) {
        let pl = g.player_mut(p);
        remove_card(&mut pl.gy, t);
        pl.library.push(t);
        crate::glog!(g, "    {} puts {} on top of its library (Noxious Revival)", pname(g, p), cname(g, t));
    }
    Ok(intern("gy"))
}

/// cast only to set up a draw: when the graveyard holds a card worth drawing
fn revival_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    if super::doomsday::active(g, p) && super::doomsday::revival_target(g, p).is_none() {
        return 0; // a Doomsday pile is played: Revival is held for a countered Oracle
    }
    if revival_pick(g, p).is_some() { 30 } else { 0 }
}

// ================================================================== Sowing Mycospawn
/// the land card the AI fetches: Gaea's Cradle once it has two creatures, else the land adding the most colours it
/// lacks (then the one making the most colours), else the first land
pub fn mycospawn_pick(g: &Game, p: PlayerId) -> Option<CardId> {
    let lands: Vec<CardId> = searchable(g, p).into_iter().filter(|&c| g.db.get(c).land).collect();
    // the deck's wish list first (Gaea's Cradle, then Talon Gates once Cradle is out)
    if crate::impls::t6_plans::is_t6(g, p)
        && let Some(&w) = crate::ai::plans::wish_list(g, p).iter().find(|w| lands.contains(w))
    {
        return Some(w);
    }
    let creatures = g.player(p).perms.iter().filter(|&&m| g.perm(m).on_bf && g.is_creature(m)).count();
    let have = g.player(p).lands.iter().fold(Colors::NONE, |a, &l| a.union(land_colors_added(g, p, l)));
    max_by(&lands, |c| {
        let d = g.db.get(c);
        let cols = match d.tags.str(Tag::C).unwrap_or("") {
            "A" | "I" => g.player(p).ident,
            "C" | "" => Colors::NONE,
            s => Colors::from_letters(s),
        };
        let new_cols = "WUBRG".chars().filter(|&ch| cols.has(ch) && !have.has(ch)).count() as f64;
        let cradle = if &*d.name == "Gaea's Cradle" && creatures >= 2 { 2000.0 } else { 0.0 };
        cradle + new_cols * 100.0 + cols.count() as f64
    })
}

/// When you cast this spell, search your library for a land card, put it onto the battlefield, then shuffle; if it was
/// kicked ({1}{C}), exile target land. Cast triggers, so both happen even if the spell is countered. A person chose the
/// kicker as they paid (`human::specs`) and chooses both lands; the AI pays it here when an opposing nonbasic land is
/// worth exiling and the mana is spare.
fn mycospawn_cast(g: &mut Game, p: PlayerId, c: CardId) -> Res {
    let human = crate::human::is_human(g, p);
    let kicked = if human {
        g.cur_cast.as_ref().is_some_and(|x| x.0 == c && x.1.kicks > 0)
    } else if crate::impls::fixes::best_opp_land(g, p).is_some() && can_pay(g, p, 1, "C", false) {
        // the kicker is part of this spell's cost, paid late: it must not be read as the next spell's mana
        let record = crate::engine::cast::take_mana_record(g, p);
        let paid = pay(g, p, 1, "C", false)?.ok();
        crate::engine::cast::put_mana_record(g, record);
        paid
    } else {
        false
    };
    if trigger_window(g, p, None, "Sowing Mycospawn: search for a land", Some(3.0))? {
        let found = if human {
            let land = |g: &Game, x: CardId| g.db.get(x).land;
            let prompt = "Search your library for a land card to put onto the battlefield";
            crate::human::choices::search(g, p, &land, 1, prompt, true)?.first().copied()
        } else {
            let lands: Vec<CardId> = searchable(g, p).into_iter().filter(|&c| g.db.get(c).land).collect();
            let found = if crate::engine::zones::agent_search(g, p, &lands, 1, "search for a land card", false)? {
                None
            } else {
                mycospawn_pick(g, p)
            };
            if let Some(x) = found {
                remove_card(&mut g.player_mut(p).library, x);
            }
            crate::engine::zones::searched(g, p, found.into_iter().collect()).first().copied()
        };
        if let Some(x) = found {
            crate::glog!(g, "    {} fetches {} (Sowing Mycospawn)", pname(g, p), cname(g, x));
            crate::impls::common::put_land(g, p, x)?;
        }
    }
    if kicked {
        mycospawn_kicked(g, p)?;
    }
    Ok(())
}

/// the kicked half of the cast trigger: exile target land (any land; the AI takes the best opposing one)
pub fn mycospawn_kicked(g: &mut Game, p: PlayerId) -> Res {
    let Some(c) = g.db.id("Sowing Mycospawn") else { return Ok(()) };
    let land = |g: &Game, x: PermId| crate::impls::common::is_land_object(g, x);
    let cands = |g: &Game| choice::perms_where(g, p, None, &land);
    let legal = |g: &Game, t: Tgt| matches!(t, Tgt::Perm(x) if choice::perm_legal(g, p, None, x, &land));
    let slot = Slot::one("Sowing Mycospawn (kicked): exile which land?", &cands, &legal);
    let ai = |g: &Game| crate::impls::fixes::best_opp_land(g, p).map(|(_, l)| TrigChoice::of_perm(l));
    let name = "exile target land";
    let Some(ch) = target_window_card(g, p, c, name, Some(4.0), &Spec::single(&slot), &ai, false)? else {
        return Ok(());
    };
    let Some(l) = ch.perm(0) else { return Ok(()) };
    let q = g.perm(l).owner;
    let cd = g.perm(l).card();
    crate::engine::turn::remove_land(g, q, l, Some(crate::engine::zones::Zone::Exile));
    crate::glog!(g, "    {} is exiled (Sowing Mycospawn, kicked)", cname(g, cd));
    Ok(())
}

// ================================================================== Endurance
const ENDURANCE: &str = "Endurance";

/// whose graveyard the AI puts on the bottom of the library: its own with Faerie Mastermind out (the decking line
/// wants a longer library to refill), else the opponent with the biggest graveyard of at least four cards (it
/// shuts off their recursion and delve); None otherwise
pub fn endurance_target(g: &Game, p: PlayerId) -> Option<PlayerId> {
    let mastermind = g.player(p).perms.iter().any(|&m| g.perm(m).on_bf && &*g.perm(m).name == "Faerie Mastermind");
    if mastermind && !g.player(p).gy.is_empty() && crate::engine::choice::player_legal(g, p, p, &|_, _| true) {
        return Some(p);
    }
    let mut opps = crate::engine::choice::target_opps(g, p);
    opps.retain(|&q| g.player(q).gy.len() >= 4);
    max_by(&opps, |q| g.player(q).gy.len() as f64)
}

/// Flash, reach. When this creature enters, up to one target player puts all the cards from their graveyard on the
/// bottom of their library in a random order. A person targets any player or none; the AI takes `endurance_target`.
fn endurance_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let o = g.perm(src).owner;
    if m != src {
        return Ok(());
    }
    if !crate::human::is_human(g, o) && !g.ttgt_full && endurance_target(g, o).is_none() {
        return Ok(()); // the AI has no use for it: no window
    }
    let cands = |g: &Game| choice::players_where(g, o, &|_: &Game, _: PlayerId| true);
    let legal = |g: &Game, t: Tgt| matches!(t, Tgt::Player(q) if choice::player_legal(g, o, q, &|_, _| true));
    let slot = Slot::up_to(1, "Endurance: whose graveyard goes to the bottom of their library?", &cands, &legal);
    let ai = |g: &Game| endurance_target(g, o).map(TrigChoice::of_player);
    let name = "a graveyard goes to the bottom of its library";
    let Some(ch) = target_window(g, o, Some(src), name, Some(3.0), &Spec::single(&slot), &ai)? else { return Ok(()) };
    let Some(q) = ch.player(0) else { return Ok(()) };
    let mut gy = std::mem::take(&mut g.player_mut(q).gy);
    g.rng.shuffle(&mut gy);
    crate::glog!(
        g,
        "    {}'s graveyard ({} cards) goes to the bottom of its library (Endurance)",
        pname(g, q),
        gy.len()
    );
    g.player_mut(q).library.splice(0..0, gy);
    Ok(())
}

/// Evoke: exile a green card from hand (instant speed, with flash). The AI does it when the full cost isn't payable
/// and the enters effect is wanted; a person whenever they hold another green card.
fn endurance_evoke(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if !g.player(p).hand.contains(&c) || evoke_pitch(g, p, c).is_none() || !castable(g, p, c, "hand") {
        return Ok(vec![]);
    }
    if !crate::human::is_human(g, p) {
        let cost = cost_of(g, p, c);
        if (post.is_some() && can_pay_spell(g, p, c, &cost, false))
            || endurance_target(g, p).is_none()
            || crate::engine::cast::free_cast_countered(g, p, c, 0)
            || !altcost::tax_payable(g, p, c)
        {
            return Ok(vec![]);
        }
    }
    Ok(vec![Opt {
        utility: 1.5,
        label: "evoke Endurance".into(),
        act: Some(Action::Plan { f: endurance_evoke_go, arg: c.0 as i64 }),
    }])
}

/// the other green cards in hand that evoke may exile
fn evoke_pitches(g: &Game, p: PlayerId, c: CardId) -> Vec<CardId> {
    g.player(p).hand.iter().copied().filter(|&x| x != c && g.db.get(x).colors.has('G')).collect()
}

/// the green card the AI exiles: the least wanted other green card in hand
fn evoke_pitch(g: &Game, p: PlayerId, c: CardId) -> Option<CardId> {
    min_by(&evoke_pitches(g, p, c), |x| card_worth(g, p, x, false))
}

/// cast it for the evoke cost: a spell like any other (it can be countered); it is sacrificed once it has entered
fn endurance_evoke_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    if !g.player(p).hand.contains(&c) || !castable(g, p, c, "hand") || !altcost::tax_payable(g, p, c) {
        return Ok(false);
    }
    if !crate::human::is_human(g, p) && crate::engine::cast::free_cast_countered(g, p, c, 0) {
        return Ok(false);
    }
    let pitch = if crate::human::is_human(g, p) {
        let cs = evoke_pitches(g, p, c);
        let labels: Vec<String> = cs.iter().map(|&x| crate::human::choices::card_label(g, x)).collect();
        let prompt = "Evoke Endurance: exile which green card?";
        crate::human::choices::choose(g, p, "choose", prompt, &labels, Some("cancel"), None)?.map(|k| cs[k])
    } else {
        evoke_pitch(g, p, c)
    };
    let Some(x) = pitch else { return Ok(false) };
    // cost increases are paid on top of an alternative cost, and are the mana spent on the spell
    if !crate::engine::cast::pay_free(g, p, c, "hand")?.ok() {
        return Ok(false);
    }
    remove_card(&mut g.player_mut(p).hand, x);
    g.player_mut(p).exile.push(x);
    remove_card(&mut g.player_mut(p).hand, c);
    crate::glog!(g, "  {} evokes Endurance (exiling {})", pname(g, p), cname(g, x));
    g.player_mut(p).spells_this_turn += 1;
    let Some((who, _)) = crate::engine::stack::cast_window(g, p, c, "hand", Ctx::default(), 3.0, vec![])? else {
        return Ok(true);
    };
    let m = enter(g, who, c, Enter { was_cast: true, orig: (who != p).then_some(p), ..Enter::default() })?;
    if g.perm(m).on_bf {
        die(g, m, "sac")?;
    }
    Ok(true)
}

// ================================================================== Enduring Vitality
const VITALITY: &str = "Enduring Vitality";

/// has this Enduring Vitality already come back as an enchantment (DataKey::Final marks it)
fn returned_enchantment(g: &Game, m: PermId) -> bool {
    g.perm(m).data.truthy(DataKey::Final)
}

/// Creatures you control have "{T}: Add one mana of any color." Every untapped creature that is not summoning sick
/// and does not already make mana (the engine's own `rite` path covers the creatures tagged noatk) gets a unit of
/// mana in any colour. The returned enchantment gives the ability but is not a creature itself.
fn vitality_mana(g: &Game, src: Src, p: PlayerId, units: &[Unit]) -> Vec<Unit> {
    if g.perm(src).owner != p || !g.perm(src).on_bf || g.perm(src).phased {
        return vec![];
    }
    g.player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            x.on_bf
                && !x.phased
                && g.is_creature(m)
                && !(m == src && returned_enchantment(g, m))
                && !x.tapped
                && !x.sick
                && !units.iter().any(|u| u.src == Source::Perm(m) || matches!(u.src, Source::Priest(pm, _) if pm == m))
        })
        .map(|m| Unit::free(Source::Perm(m), Colors::from_letters("WUBRG"), 1))
        .collect()
}

/// When Enduring Vitality dies, if it was a creature, return it to the battlefield under its owner's control. It's an
/// enchantment (not a creature). The engine has no way to take the creature type off a creature card, so the card
/// comes back marked (DataKey::Final) and `vitality_mana` ignores it as a creature (engine need). It is not flagged noatk: that would let the engine's `rite` mana path tap it.
fn vitality_dies(g: &mut Game, src: Src, m: PermId, _cause: Sym) -> Res {
    if m != src || returned_enchantment(g, m) {
        return Ok(());
    }
    let (Some(cd), owner) = (g.perm(m).cd, g.perm(m).orig) else { return Ok(()) };
    if !g.player(owner).gy.contains(&cd) {
        return Ok(()); // exiled or otherwise gone
    }
    if !trigger_window(g, owner, Some(m), "Enduring Vitality returns as an enchantment", Some(4.0))? {
        return Ok(());
    }
    remove_card(&mut g.player_mut(owner).gy, cd);
    // --- Tiers 4/5 (chulane-kinnan): an enchantment, not a creature (marked as it enters)
    let n = enter(g, owner, cd, Enter { not_creature: true, ..Enter::default() })?;
    g.perm_mut(n).data.set(DataKey::Final, Val::Bool(true));
    crate::glog!(g, "    {} returns as an enchantment (Enduring Vitality)", pname(g, owner));
    Ok(())
}

// ================================================================== The Cabbage Merchant
const MERCHANT: &str = "The Cabbage Merchant";

/// the Foods tapped for mana so far (kept on the Merchant; the engine counts Foods only as `Player::foods`)
fn foods_tapped(g: &Game, m: PermId) -> u32 {
    g.perm(m).data.get(DataKey::Burden).map_or(0, Val::int).max(0) as u32
}

/// the Foods p could tap now
pub fn foods_untapped(g: &Game, m: PermId) -> u32 {
    g.player(g.perm(m).owner).foods.saturating_sub(foods_tapped(g, m))
}

/// Whenever an opponent casts a noncreature spell, create a Food token.
fn merchant_cast(g: &mut Game, src: Src, caster: PlayerId, c: CardId) -> Res {
    let o = g.perm(src).owner;
    let d = g.db.get(c);
    if caster == o || d.creature || d.land || !g.perm(src).on_bf {
        return Ok(());
    }
    if trigger_window(g, o, Some(src), "create a Food", Some(2.0))? {
        make_artifact_tokens(g, o, "Food", 1)?;
    }
    Ok(())
}

/// Whenever a creature deals combat damage to you, sacrifice a Food token (not optional; nothing happens without
/// one).
fn merchant_damage(g: &mut Game, src: Src, _p: PlayerId, _a: PermId, d: PlayerId, dmg: i32) -> Res {
    let o = crate::engine::hooks::trigger_controller(g, src); // whoever controlled it as it triggered (CR 603.3a)
    // the Food is sacrificed whether or not the Merchant is still there (CR 113.7a): no `on_bf` check
    if d != o || dmg <= 0 {
        return Ok(());
    }
    // "sacrifice a Food": the trigger exists whether or not there is one (the Foods are read as it resolves)
    if trigger_window(g, o, Some(src), "sacrifice a Food", Some(2.0))? && g.player(o).foods > 0 {
        sac_food(g, o, 1)?;
        let t = foods_tapped(g, src).min(g.player(o).foods);
        g.perm_mut(src).data.set(DataKey::Burden, Val::Int(t as i64));
    }
    Ok(())
}

/// Tap two untapped Foods you control: Add one mana of any color. Offered as a source of mana worth one per pair of
/// untapped Foods. The engine pays through the Merchant (it is the source the unit names), so `merchant_tapped` taps the
/// Foods and gives the Merchant its untap back: the ability does not tap it.
fn merchant_mana(g: &Game, src: Src, p: PlayerId, _units: &[Unit]) -> Vec<Unit> {
    if g.perm(src).owner != p || !g.perm(src).on_bf || g.perm(src).phased || g.perm(src).tapped {
        return vec![];
    }
    let pairs = foods_untapped(g, src) / 2;
    if pairs == 0 {
        return vec![];
    }
    vec![Unit::free(Source::Perm(src), Colors::from_letters("WUBRG"), pairs)]
}

fn merchant_tapped(g: &mut Game, p: PlayerId, m: PermId, used: u32) -> Res {
    if used == 0 || foods_untapped(g, m) < 2 * used {
        return Ok(()); // tapped some other way (convoke): not the Food ability
    }
    let t = foods_tapped(g, m) + 2 * used;
    g.perm_mut(m).data.set(DataKey::Burden, Val::Int(t as i64));
    g.perm_mut(m).tapped = false;
    crate::glog!(g, "    {} taps {} Foods for mana (The Cabbage Merchant)", pname(g, p), 2 * used);
    Ok(())
}

/// the Foods untap with everything else
fn merchant_untap(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if g.perm(src).owner == p {
        g.perm_mut(src).data.set(DataKey::Burden, Val::Int(0));
    }
    Ok(())
}

// ================================================================== Shifting Woodland
const WOODLAND: &str = "Shifting Woodland";

/// Delirium: four or more card types among the cards in p's graveyard
pub fn delirium(g: &Game, p: PlayerId) -> bool {
    let mut types = 0u8;
    for &c in &g.player(p).gy {
        let d = g.db.get(c);
        for (on, bit) in [
            (d.land, 1u8),
            (d.creature, 2),
            (d.instant, 4),
            (d.sorcery, 8),
            (d.types.has(Types::ARTIFACT), 16),
            (d.types.has(Types::ENCHANTMENT), 32),
            (d.types.has(Types::PLANESWALKER), 64),
        ] {
            if on {
                types |= bit;
            }
        }
    }
    types.count_ones() >= 4
}

/// can Shifting Woodland become a copy of card c (a permanent card in p's graveyard): any permanent card but a
/// planeswalker (no loyalty counters: it would die at once), a battle or an Aura (nothing to enchant), and not a legend
/// p already controls (the legend rule would take one)
pub fn woodland_can_copy(g: &Game, p: PlayerId, c: CardId) -> bool {
    let d = g.db.get(c);
    d.perm
        && !d.types.has(Types::PLANESWALKER)
        && !d.has_subtype("aura")
        && !d.has_subtype("siege")
        && !(d.tag(Tag::Leg)
            && g.player(p)
                .perms
                .iter()
                .chain(g.player(p).lands.iter())
                .any(|&m| g.perm(m).on_bf && g.perm(m).cd.is_some_and(|x| g.db.get(x).name == d.name)))
}

/// the permanent card in p's graveyard the AI has Shifting Woodland copy: the best creature card (Oboro Breezecaller
/// first: recursion for the Cradle line), else the best artifact or enchantment card; never a land card (copying one
/// gives up the {2}{G}{G} for one more land at best)
pub fn woodland_pick(g: &Game, p: PlayerId) -> Option<CardId> {
    let cands: Vec<CardId> =
        g.player(p).gy.iter().copied().filter(|&c| !g.db.get(c).land && woodland_can_copy(g, p, c)).collect();
    max_by(&cands, |c| {
        let d = g.db.get(c);
        let oboro = if &*d.name == "Oboro Breezecaller" { 100.0 } else { 0.0 };
        let creature = if d.creature { 10.0 } else { 0.0 };
        oboro + creature + card_worth(g, p, c, true) + d.cmc as f64
    })
}

/// Delirium {2}{G}{G}: this land becomes a copy of target permanent card in your graveyard until end of turn. The AI
/// does it in its first main phase when the delirium is there, the mana is spare and a card is worth copying.
fn woodland_options(g: &mut Game, l: PermId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post != Some(false) || g.active != Some(p) || !g.player(p).lands.contains(&l) {
        return Ok(vec![]);
    }
    if !delirium(g, p) || !can_pay(g, p, 2, "GG", false) {
        return Ok(vec![]);
    }
    let Some(t) = woodland_pick(g, p) else { return Ok(vec![]) };
    if &*g.db.get(t).name != "Oboro Breezecaller" && card_worth(g, p, t, true) < 20.0 {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 2.0,
        label: format!("Shifting Woodland becomes {}", cname(g, t)),
        act: Some(Action::Plan { f: woodland_go, arg: ((l.0 as i64) << 32) | t.0 as i64 }),
    }])
}

/// {2}{G}{G} can be paid without tapping the Woodland itself (it is about to stop being a land that makes {G})
fn can_pay_besides(g: &mut Game, p: PlayerId, l: PermId) -> bool {
    let was = std::mem::replace(&mut g.perm_mut(l).tapped, true);
    let ok = can_pay(g, p, 2, "GG", false);
    g.perm_mut(l).tapped = was;
    ok
}

fn woodland_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let (l, t) = (PermId((arg >> 32) as u32), CardId((arg & 0xffff_ffff) as u16));
    if !g.player(p).lands.contains(&l)
        || !g.player(p).gy.contains(&t)
        || !delirium(g, p)
        || !can_pay(g, p, 2, "GG", false)
    {
        return Ok(false);
    }
    // the Woodland's own {G} is not spent on it when other mana can pay (the AI keeps the copy untapped)
    let was = g.perm(l).tapped;
    if !was && can_pay_besides(g, p, l) {
        g.perm_mut(l).tapped = true;
        if !pay(g, p, 2, "GG", false)?.ok() {
            g.perm_mut(l).tapped = was;
            return Ok(false);
        }
        g.perm_mut(l).tapped = false;
    } else {
        if !pay(g, p, 2, "GG", false)?.ok() {
            g.perm_mut(l).tapped = was;
            return Ok(false);
        }
    }
    let label = format!("Shifting Woodland becomes a copy of {}", cname(g, t));
    if !ability_window(g, p, Some(l), &label, Some(3.0), None)? {
        return Ok(true);
    }
    woodland_become(g, p, l, t);
    Ok(true)
}

/// Shifting Woodland (land l of p's) becomes a copy of permanent card t from p's graveyard until end of turn, if both
/// are still there (else the ability does nothing). The permanent itself changes (`alela::set_face`): no enter
/// triggers, the same permanent with its counters and tapped state; the card stays in the graveyard. A copy of a
/// nonland card is no longer a land: it leaves `lands` for `perms` (a creature copy can attack, is counted as a
/// creature, makes no {G}); it is summoning sick only if the Woodland came under p's control this turn. True if it
/// became the copy.
pub fn woodland_become(g: &mut Game, p: PlayerId, l: PermId, t: CardId) -> bool {
    if !g.player(p).lands.contains(&l) || !g.perm(l).on_bf || !g.player(p).gy.contains(&t) {
        return false;
    }
    if !woodland_can_copy(g, p, t) {
        return false;
    }
    land_becomes_copy(g, p, l, t, DataKey::WoodlandCopy)
}

/// A land becomes a copy without entering. Both Woodland and Hall keep the same physical object and tapped state.
pub fn land_becomes_copy(g: &mut Game, p: PlayerId, l: PermId, t: CardId, key: DataKey) -> bool {
    if !g.player(p).lands.contains(&l) || !g.perm(l).on_bf {
        return false;
    }
    let own = g.perm(l).cd;
    let new_this_turn = g.player(p).land_turn == g.player(p).turns as i32 && g.player(p).lands.last() == Some(&l);
    crate::glog!(g, "  {} {} becomes a copy of {}", pname(g, p), g.perm(l).name, cname(g, t));
    crate::impls::alela::set_face(g, l, t);
    let x = g.perm_mut(l);
    x.phys = own;
    x.data.set(key, Val::Bool(true));
    if !g.db.get(t).land {
        g.player_mut(p).lands.retain(|&x| x != l);
        g.player_mut(p).perms.push(l);
        g.perm_mut(l).sick = new_this_turn;
    }
    g.bf_ver += 1;
    true
}

/// engine/turn.rs, before any turn-boundary SBA: a Woodland or Hall copy ends ("until end of turn"): the permanent is
/// the Woodland again, a land (back in its controller's `lands`)
pub fn woodland_revert(g: &mut Game) {
    for i in 0..g.perms.len() {
        let m = PermId(i as u32);
        if !g.perm(m).data.truthy(DataKey::WoodlandCopy) && !g.perm(m).data.truthy(DataKey::HallCopy) {
            continue;
        }
        g.perm_mut(m).data.remove(DataKey::WoodlandCopy);
        g.perm_mut(m).data.remove(DataKey::HallCopy);
        if !g.perm(m).on_bf {
            continue;
        }
        let Some(own) = g.perm(m).phys else { continue };
        // An Equipment can remain attached to the creature copy, but not to the land it becomes (704.5n).
        for i in 0..g.perms.len() {
            let e = PermId(i as u32);
            if g.perm(e).attached == Some(m) && g.perm(e).cd.is_some_and(|c| g.db.get(c).has_subtype("equipment")) {
                g.perm_mut(e).attached = None;
            }
        }
        crate::impls::alela::set_face(g, m, own);
        let o = g.perm(m).owner;
        let x = g.perm_mut(m);
        x.phys = None;
        x.sick = false;
        if !g.player(o).lands.contains(&m) {
            g.player_mut(o).perms.retain(|&x| x != m);
            g.player_mut(o).lands.push(m);
        }
        g.bf_ver += 1;
    }
}

// ================================================================== Invasion of Ikoria // Zilortha, Apex of Ikoria
pub const IKORIA: &str = "Invasion of Ikoria // Zilortha, Apex of Ikoria";

/// the non-Human creature card with mana value X or less the AI finds, in the library or the graveyard: the deck's
/// wish list first, else the most useful (card worth, then mana value). The bool is true for a library card.
pub fn ikoria_pick(g: &Game, p: PlayerId, x: i32) -> Option<(CardId, bool)> {
    let ok = |c: &CardId| {
        let d = g.db.get(*c);
        d.creature && !d.has_subtype("human") && d.cmc as i32 <= x
    };
    let mut cands: Vec<(CardId, bool)> = searchable(g, p).into_iter().filter(ok).map(|c| (c, true)).collect();
    cands.extend(g.player(p).gy.iter().copied().filter(ok).map(|c| (c, false)));
    if cands.is_empty() {
        return None;
    }
    // --- t6-xtutor: the line planner's card, when it meets the restriction
    if g.settings.xtutor
        && let Some(t) = g.player(p).plan_tutor
        && let Some(&b) = cands.iter().find(|(c, _)| *c == t)
    {
        return Some(b);
    }
    // Tier 6: the card that completes one of the deck's lines (Oboro) comes before the wish list's other creatures
    if super::t6_plans::is_t6(g, p) && !crate::human::is_human(g, p) {
        let held = super::t6_pieces::held_names(g, p);
        if let Some(&b) = cands.iter().find(|(c, _)| super::t6_pieces::completes_line(g, p, &g.db.get(*c).name, &held))
        {
            return Some(b);
        }
    }
    let wish = crate::ai::plans::wish_list(g, p);
    if let Some(&b) = cands.iter().find(|(c, _)| wish.contains(c)) {
        return Some(b);
    }
    max_by(&cands, |(c, _)| card_worth(g, p, c, false) * 100.0 + g.db.get(c).cmc as f64)
}

/// {X}{G}{G}. When this Siege enters, search your library and/or graveyard for a non-Human creature card with mana
/// value X or less and put it onto the battlefield; shuffle if you searched the library. X is all the spare mana.
/// The Siege enters first, a battle with 6 defense counters that an opponent protects (`card_models3::battle_enter`;
/// attacked through `combat::walker_attacks`, defeated: Zilortha, Apex of Ikoria).
fn ikoria_resolve(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Sym> {
    let x = ctx.x.max(0);
    let battle = ctx.owner.is_none_or(|o| o == p);
    let mut times = 1;
    if battle {
        let w = super::card_models3::battle_enter(g, p, c, 6)?;
        // "When this Siege enters": a triggered ability (the defense counters and the protector are setup)
        times = crate::engine::hooks::enters_trigger_times(g, p, Some(w), Some(w));
    }
    for _ in 0..times {
        let (picked, searched_library) =
            if crate::human::is_human(g, p) { ikoria_person(g, p, x)? } else { (ikoria_pick(g, p, x), true) };
        if let Some((c, lib)) = picked {
            if lib {
                // (a person's search ended as they picked)
                if !crate::human::is_human(g, p) {
                    let legal: Vec<CardId> = searchable(g, p)
                        .into_iter()
                        .filter(|&c| {
                            let d = g.db.get(c);
                            d.creature && !d.has_subtype("human") && d.cmc as i32 <= x
                        })
                        .collect();
                    if crate::engine::zones::agent_search(g, p, &legal, 1, "search for a creature card", false)? {
                        continue;
                    }
                    remove_card(&mut g.player_mut(p).library, c);
                    if crate::engine::zones::searched(g, p, vec![c]).is_empty() {
                        continue;
                    }
                }
                g.player_mut(p).stat("tutored", 1);
            } else {
                remove_card(&mut g.player_mut(p).gy, c);
            }
            crate::glog!(
                g,
                "    {} puts {} onto the battlefield (Invasion of Ikoria, X = {x})",
                pname(g, p),
                cname(g, c)
            );
            enter(g, p, c, Enter::default())?;
        } else if searched_library {
            shuffle_library(g, p); // a failed search of the library still shuffles
        }
    }
    Ok(intern(if battle { "handled" } else { "gy" }))
}

/// The person chooses which hidden zone to search, then the card; a graveyard-only search never shuffles.
fn ikoria_person(g: &mut Game, p: PlayerId, x: i32) -> Res<(Option<(CardId, bool)>, bool)> {
    let modes = vec!["library only".to_string(), "graveyard only".to_string(), "library and graveyard".to_string()];
    let mode = crate::human::choices::choose_one(g, p, "search", "Invasion of Ikoria: search which zones?", &modes)?;
    let lib = mode != 1;
    let ok = |c: &CardId| {
        let d = g.db.get(*c);
        d.creature && !d.has_subtype("human") && d.cmc as i32 <= x
    };
    let mut candidates: Vec<_> =
        if lib { searchable(g, p).into_iter().filter(ok).map(|c| (c, true)).collect() } else { vec![] };
    if mode != 0 {
        candidates.extend(g.player(p).gy.iter().copied().filter(ok).map(|c| (c, false)));
    }
    let labels: Vec<_> = candidates
        .iter()
        .map(|&(c, l)| format!("{} ({})", g.db.get(c).name, if l { "library" } else { "graveyard" }))
        .collect();
    let k = crate::human::choices::choose(
        g,
        p,
        "search",
        "Invasion of Ikoria: put which non-Human creature onto the battlefield?",
        &labels,
        Some("find nothing"),
        None,
    )?;
    let pick = k.map(|k| candidates[k]);
    // If both zones were searched but the card came from the graveyard, the library was still searched.
    if lib && pick.is_some_and(|(_, l)| !l) {
        shuffle_library(g, p);
    }
    Ok((pick, lib))
}

/// cast with enough mana for a two-drop: X = spare mana
fn ikoria_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    if total_mana_spell(g, p, _c, false) >= 4
        && ikoria_pick(g, p, total_mana_spell(g, p, _c, false) as i32 - 2).is_some()
    {
        60
    } else {
        0
    }
}

// ================================================================== registration
// ================================================================== Growing Rites of Itlimoc
/// **Growing Rites of Itlimoc** // **Itlimoc, Cradle of the Sun** ({2}{G} legendary enchantment, transforms into a
/// legendary land). When it enters, look at the top four cards: a creature card among them to hand (the most valuable),
/// the rest to the bottom. At the beginning of your end step, with four or more creatures, it transforms: Itlimoc is a
/// land that taps for {G}, or {G} for each creature you control (as Gaea's Cradle; the lines take it as their Cradle,
/// `t6_combos_t6::cradle_land`). Left out: the order of the cards put on the bottom.
pub const RITES: &str = "Growing Rites of Itlimoc // Itlimoc, Cradle of the Sun";

fn creatures_of_count(g: &Game, p: PlayerId) -> u32 {
    g.player(p).perms.iter().filter(|&&m| g.is_creature(m) && !g.perm(m).phased).count() as u32
}

fn rites_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let o = g.perm(src).owner;
    if m != src || !trigger_window(g, o, Some(src), "look at the top four, a creature card to hand", Some(3.0))? {
        return Ok(());
    }
    let n = g.player(o).library.len().min(4);
    let top: Vec<CardId> = g.player(o).library[g.player(o).library.len() - n..].to_vec();
    let creatures: Vec<CardId> = top.iter().copied().filter(|&c| g.db.get(c).creature).collect();
    let person = crate::human::is_human(g, o);
    let pick = if person && !creatures.is_empty() {
        let labels: Vec<String> = creatures.iter().map(|&c| crate::human::choices::card_label(g, c)).collect();
        let seen: Vec<&str> = top.iter().rev().map(|&c| &*g.db.get(c).name).collect();
        let prompt = format!("Growing Rites: take a creature card? (top four: {})", seen.join(", "));
        crate::human::choices::choose(g, o, "choose", &prompt, &labels, Some("take nothing"), None)?
            .map(|k| creatures[k])
    } else {
        creatures.iter().copied().max_by(|&a, &b| card_worth(g, o, a, false).total_cmp(&card_worth(g, o, b, false)))
    };
    let mut rest: Vec<CardId> = top.iter().copied().filter(|&c| Some(c) != pick).collect();
    if person {
        // "in any order": each card picked goes to the bottom in turn, so the first picked ends up highest
        let mut left = std::mem::take(&mut rest);
        while left.len() > 1 {
            let labels: Vec<String> = left.iter().map(|&c| crate::human::choices::card_label(g, c)).collect();
            let prompt = "Growing Rites: put which card on the bottom next?";
            rest.push(left.remove(crate::human::choices::choose_one(g, o, "choose", prompt, &labels)?));
        }
        rest.append(&mut left);
    }
    let lib = &mut g.player_mut(o).library;
    lib.truncate(lib.len() - n);
    for c in rest {
        lib.insert(0, c);
    }
    if let Some(c) = pick {
        g.player_mut(o).hand.push(c);
        crate::glog!(g, "    {} takes {} (Growing Rites of Itlimoc)", pname(g, o), g.db.get(c).name);
    }
    Ok(())
}

/// "At the beginning of your end step, if you control four or more creatures, transform Growing Rites of Itlimoc": the
/// condition is checked as the trigger triggers and again as it resolves (an intervening "if"), and the trigger has its
/// window, so it transforms at its own place among the end-step triggers
fn rites_end(g: &mut Game, src: Src, p: PlayerId) -> Res {
    let o = crate::engine::hooks::trigger_controller(g, src); // whoever controlled it as it triggered (CR 603.3a)
    let due = |g: &Game| g.perm(src).on_bf && !g.perm(src).phased && p == o && creatures_of_count(g, o) >= 4;
    if !due(g) || !trigger_window(g, o, Some(src), "transform into Itlimoc, Cradle of the Sun", None)? || !due(g) {
        return Ok(());
    }
    // the condition counted the ability's controller; the land comes under the permanent's current controller
    let (cd, tapped, now) = (g.perm(src).cd.expect("Growing Rites is a card"), g.perm(src).tapped, g.perm(src).owner);
    crate::engine::zones::leave(g, src)?;
    let l = crate::engine::turn::land_in_place(g, now, cd, tapped);
    crate::cardcode::land_etb(g, now, l)?; // the land face: Itlimoc is a land, not the enchantment
    crate::glog!(g, "    Growing Rites of Itlimoc transforms into Itlimoc, Cradle of the Sun");
    Ok(())
}

/// Itlimoc: {G}, or {G} for each creature you control (the larger)
fn itlimoc_mana(g: &Game, p: PlayerId, _l: PermId) -> u32 {
    creatures_of_count(g, p).max(1)
}

fn itlimoc_cols(_g: &Game, _p: PlayerId, _l: PermId) -> Colors {
    Colors::from_letters("G")
}

pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    if db.id(RITES).is_some() {
        let c = r.card(db, RITES)?;
        c.etb = Some(rites_etb);
        c.end_step = Some(rites_end);
        c.dyn_mana_land = Some(itlimoc_mana);
        c.land_cols = Some(itlimoc_cols);
    }
    r.card(db, "Chatterstorm")?.self_cast = Some(chatterstorm_cast);
    let c = r.card(db, "Cloud of Faeries")?;
    c.etb = Some(cloud_etb);
    c.hand_options = Some(cloud_options);
    let c = r.card(db, "Noxious Revival")?;
    c.resolve = Some(revival_resolve);
    c.prio = Some(revival_prio);
    r.card(db, "Sowing Mycospawn")?.self_cast = Some(mycospawn_cast);
    let c = r.card(db, ENDURANCE)?;
    c.etb = Some(endurance_etb);
    c.hand_options = Some(endurance_evoke);
    let c = r.card(db, VITALITY)?;
    c.extra_mana = Some(vitality_mana);
    c.self_dies = Some(vitality_dies);
    let c = r.card(db, MERCHANT)?;
    c.cast = Some(merchant_cast);
    c.combat_damage = Some(merchant_damage);
    c.extra_mana = Some(merchant_mana);
    c.on_tap_perm = Some(merchant_tapped);
    c.upkeep = Some(merchant_untap);
    *c = c.at_once(crate::hooks::Event::Upkeep); // bookkeeping (the Food taps reset), not a triggered ability
    r.card(db, WOODLAND)?.land_options = Some(woodland_options);
    let c = r.card(db, IKORIA)?;
    c.resolve = Some(ikoria_resolve);
    c.prio = Some(ikoria_prio);
    Ok(())
}
