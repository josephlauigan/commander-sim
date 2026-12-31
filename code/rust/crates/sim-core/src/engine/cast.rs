//! Casting: costs beyond mana, what may be cast, what happens on a cast (cast triggers, magecraft, copies), casting a
//! card through the stack, and resolving it (engine.py's "casting" section, cast_card, resolve).

use crate::ai;
use crate::cardcode;
use crate::cards::Types;
use crate::engine::hooks::{self, fire_trigger};
use crate::engine::life::{check_state, gain, lose_life, lose_life_dealt};
use crate::engine::mana::{can_pay, total_mana};
use crate::engine::pool::Kind;
use crate::engine::removal::{apply_removal, apply_wipe, copy_legal_targets};
use crate::engine::repl;
use crate::engine::stack::{carry_targets, counterable, flush_since, push_item, trigger_window, window_pushed};
use crate::engine::tutors::{ad_nauseam, card_worth, jeskas_will, pile_tutor, tutor, tutor_to_top};
use crate::engine::values::*;
use crate::engine::zones::*;
use crate::flow::Res;
use crate::hooks::{Call, CardUse, Event};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{CastLock, Ctx, DataKey, Game, LockEnd, LockKind, StackItem, StackKind, Val};
use crate::sym::{Sym, intern};
use crate::tag::Tag;

// ------------------------------------------------------------------ costs and permission
/// What p would sacrifice for a cost ('creature', 'artifact', 'artifact or creature', 'green creature', 'permanent'):
/// the cheapest permanent, or a Treasure.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fodder {
    Perm(PermId),
    Treasure,
}

pub fn sac_fodder(g: &Game, p: PlayerId, what: &str, exclude: Option<PermId>) -> Option<Fodder> {
    let art = what.contains("artifact") || what == "permanent";
    let cre = what.contains("creature") || what == "permanent";
    let mut cands: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            Some(m) != exclude
                && !x.phased
                && !x.is_cmd
                && !no_sac(g, m)
                && ((cre && g.is_creature(m))
                    || (art && crate::engine::values::ptypes(g, m).has(Types::ARTIFACT))
                    || what == "permanent")
        })
        .collect();
    if what.contains("green") {
        cands.retain(|&m| colors_of(g, m).has('G'));
    }
    // --- phase4-values: by the sacrificing player's reading
    let best = crate::ai::values::read_as(g, p, || min_by(&cands, |m| sac_worth(g, m)));
    let worth = |b: PermId| crate::ai::values::read_as(g, p, || sac_worth(g, b));
    if art && g.player(p).treasures > 0 && best.is_none_or(|b| worth(b) > 0.6) {
        return Some(Fodder::Treasure);
    }
    best.map(Fodder::Perm)
}

/// "As an additional cost to cast this spell, sacrifice ... / discard a card" (compiled cards). dry: can it be paid?
/// Otherwise pay it. False when it can't be paid. Python's `additional_cost`.
pub fn additional_cost(g: &mut Game, p: PlayerId, c: CardId, dry: bool) -> Res<bool> {
    let texts: Vec<String> =
        g.db.get(c)
            .abilities
            .iter()
            .filter_map(|a| match a {
                crate::dsl::model::Ability::AdditionalCost { text } => Some(text.clone()),
                _ => None,
            })
            .collect();
    enum Choice {
        Land(crate::ids::PermId),
        Sac(Fodder),
        Discard,
        Tap(PermId),
        Behold(crate::impls::t12_lathril::Behold),
    }
    for t in texts {
        // March of Otherworldly Light: "you may exile any number of white cards": paying nothing is allowed (the
        // exile, and the {2} less each would take off, is not offered)
        if t.contains("you may exile any number of") {
            continue;
        }
        let mut choice = None;
        if t.contains("sacrifice a land") {
            let lands = g.player(p).lands.clone();
            // a tapped basic first
            let key = |l: crate::ids::PermId| {
                let basic = BASIC_LANDS.contains(&&*g.db.get(g.perm(l).card()).name);
                (!g.perm(l).tapped as i32 as f64) * 2.0 + (!basic as i32 as f64)
            };
            if let Some(l) = min_by(&lands, key) {
                choice = Some(Choice::Land(l));
            }
        } else if crate::human::is_human(g, p)
            && let Some(what) = sac_phrase(&t)
        {
            // practice mode: the person chooses what to sacrifice (Natural Order's green creature ...), any permanent
            // of the kind but one that can't be sacrificed; a Treasure counts for an artifact cost
            let art = what.contains("artifact") || what == "permanent";
            let cre = what.contains("creature") || what == "permanent";
            let mut cands: Vec<PermId> = g
                .player(p)
                .perms
                .iter()
                .copied()
                .filter(|&m| {
                    let x = g.perm(m);
                    !x.phased
                        && !no_sac(g, m)
                        && ((cre && g.is_creature(m))
                            || (art && crate::engine::values::ptypes(g, m).has(Types::ARTIFACT))
                            || what == "permanent")
                })
                .collect();
            if what.contains("green") {
                cands.retain(|&m| colors_of(g, m).has('G'));
            }
            let treasure = art && g.player(p).treasures > 0;
            // "sacrifice a creature or discard a card" (Bone Shards): discarding is the other way to pay
            let discard_too =
                t.contains("discard a card") && crate::engine::values::hand_proper(g, p).iter().any(|&x| x != c);
            if cands.is_empty() && !treasure {
                // nothing to sacrifice: the cost can't be paid (unless it can be discarded for: the code below)
            } else if dry {
                choice = Some(Choice::Sac(if cands.is_empty() { Fodder::Treasure } else { Fodder::Perm(cands[0]) }));
            } else {
                let mut labels: Vec<String> = cands
                    .iter()
                    .map(|&m| crate::human::legal::describe_target(g, p, crate::human::Target::Perm(m)))
                    .collect();
                if treasure {
                    labels.push("a Treasure token".into());
                }
                if discard_too {
                    labels.push("discard a card".into());
                }
                let or = if discard_too { " (or discard a card)" } else { "" };
                let prompt = format!("{}: sacrifice which permanent{or}?", g.db.get(c).name);
                // cancelling stops the cast: the person's cast pays this before its mana (`human::cast_inner`)
                let Some(k) = crate::human::choices::choose(g, p, "choose", &prompt, &labels, Some("cancel"), None)?
                else {
                    return Ok(false);
                };
                choice = Some(if discard_too && k == labels.len() - 1 {
                    Choice::Discard
                } else {
                    Choice::Sac(if k == cands.len() && treasure { Fodder::Treasure } else { Fodder::Perm(cands[k]) })
                });
            }
        } else if let Some(what) = sac_phrase(&t)
            && let Some(f) = sac_fodder(g, p, &what, None)
            && (f == Fodder::Treasure || matches!(f, Fodder::Perm(m) if pval(g, m) < 4.0) || !t.contains("discard"))
            // a discard payoff is out (Bone Shards: "sacrifice a creature or discard a card"): the discard pays
            && !(t.contains("discard a card") && crate::impls::gix_outlets::prefer_discard_but(g, p, Some(c)))
        {
            choice = Some(Choice::Sac(f));
        }
        if choice.is_none()
            && t.contains("discard a card")
            && crate::engine::values::hand_proper(g, p).iter().any(|&x| x != c)
        {
            choice = Some(Choice::Discard);
        }
        // --- Tiers 4/5 (edgar): "tap an untapped Vampire you control" (New Blood): a summoning-sick one first, then
        // the least valuable
        if choice.is_none()
            && let Some(ty) = t.strip_prefix("as an additional cost to cast ~, tap an untapped ")
            && let Some(ty) = ty.strip_suffix(" you control")
        {
            let ty = ty.trim_end_matches(" creature");
            let ok = |m: PermId| {
                let x = g.perm(m);
                x.on_bf && !x.phased && !x.tapped && g.is_creature(m) && (ty == "creature" || has_type(g, m, ty))
            };
            let cands: Vec<PermId> = g.player(p).perms.iter().copied().filter(|&m| ok(m)).collect();
            if let Some(m) = min_by(&cands, |m| pval(g, m) - if g.perm(m).sick { 2.0 } else { 0.0 }) {
                choice = Some(Choice::Tap(m));
            }
        }
        // --- Tiers 1/2 (lathril): "behold an Elf and exile it" (Champions of the Perfect)
        if choice.is_none()
            && let Some(ty) = crate::impls::t12_lathril::behold_type(&t)
        {
            choice = crate::impls::t12_lathril::behold_pick(g, p, c, ty).map(Choice::Behold);
        }
        let Some(choice) = choice else { return Ok(false) };
        if dry {
            continue;
        }
        match choice {
            Choice::Land(l) => {
                let cd = g.perm(l).card();
                crate::engine::turn::remove_land(g, p, l, Some(crate::engine::zones::Zone::Gy));
                if !g.hooks.is_empty() {
                    let what = Call::Sacrifice { p, what: crate::hooks::Sacrificed::Card(cd) };
                    crate::engine::hooks::fire_trigger_for_land(g, l, Event::Sacrifice, what)?;
                }
            }
            Choice::Sac(Fodder::Treasure) => {
                g.player_mut(p).sac_treasure();
                if !g.hooks.is_empty() {
                    fire_trigger(
                        g,
                        Event::Sacrifice,
                        Call::Sacrifice { p, what: crate::hooks::Sacrificed::Token("Treasure") },
                    )?;
                }
            }
            Choice::Sac(Fodder::Perm(m)) => {
                g.sac_snapshot = Some((crate::engine::values::mv_of(g, m), etgh(g, m)));
                die(g, m, "sac")?;
            }
            Choice::Tap(m) => g.perm_mut(m).tapped = true,
            Choice::Behold(b) => crate::impls::t12_lathril::behold_pay(g, p, c, b)?,
            Choice::Discard if crate::human::is_human(g, p) => {
                // practice mode: the person chooses the card they discard as the additional cost
                let others: Vec<CardId> =
                    crate::engine::values::hand_proper(g, p).into_iter().filter(|&x| x != c).collect();
                let prompt = format!("{}: discard a card as an additional cost", g.db.get(c).name);
                let x = crate::human::choices::pick_cards(g, p, &others, 1, &prompt, "choose")?[0];
                discard_cards(g, p, &[x])?;
            }
            Choice::Discard => {
                let x = cost_discard_pick(g, p, c);
                discard_cards(g, p, &[x])?;
            }
        }
    }
    Ok(true)
}

/// the card the AI discards as an additional cost of the spell `c` (c itself is never the card; the hand has another
/// card): with a discard payoff out the card whose discard pays most (`discard_engine::pick_discards`), else a spare
/// land, else the least valuable spell
pub fn cost_discard_pick(g: &Game, p: PlayerId, c: CardId) -> CardId {
    let others: Vec<CardId> = crate::engine::values::hand_proper(g, p).into_iter().filter(|&x| x != c).collect();
    if crate::impls::discard_engine::engine_on(g, p) {
        return crate::impls::discard_engine::pick_discards(g, p, &others, 1)[0];
    }
    let others = crate::ai::rules::spare_tutored(g, p, &others).unwrap_or(others); // --- phase4-rules
    let lands: Vec<CardId> = others.iter().copied().filter(|&x| g.db.get(x).land).collect();
    let spells: Vec<CardId> = others.iter().copied().filter(|&x| !g.db.get(x).land).collect();
    if lands.len() > 2 || spells.is_empty() {
        lands[0]
    } else {
        min_by(&spells, |y| card_worth(g, p, y, false)).unwrap()
    }
}

/// the permanent kind an additional cost sacrifices ("sacrifice a creature" -> "creature")
fn sac_phrase(t: &str) -> Option<String> {
    let i = t.find("sacrifice ")? + "sacrifice ".len();
    let rest = &t[i..];
    let rest =
        rest.strip_prefix("an ").or_else(|| rest.strip_prefix("a ")).or_else(|| rest.strip_prefix("another "))?;
    for kind in [
        "green artifact or creature",
        "green creature or artifact",
        "green creature",
        "green artifact",
        "green permanent",
        "artifact or creature",
        "creature or artifact",
        "creature",
        "artifact",
        "permanent",
    ] {
        if rest.starts_with(kind) {
            return Some(kind.to_string());
        }
    }
    None
}

/// Is the cast lock (a `CastLock` on a player) still in force?
fn lock_in_force(g: &Game, l: &CastLock) -> bool {
    match l.end {
        LockEnd::Turn(st) => st == g.turn_stamp(),
        LockEnd::TurnOf(q, t) => {
            if g.player(q).alive {
                g.player(q).turns == t
            } else {
                before_departed_turn(g, q)
            }
        }
        // --- Tiers 1/2 (lightpaws): Single Combat
        LockEnd::ThroughNextTurn(q, t) => {
            if g.player(q).alive {
                g.player(q).turns == t || (g.player(q).turns == t + 1 && g.active == Some(q))
            } else {
                before_departed_turn(g, q)
            }
        }
    }
}

fn before_departed_turn(g: &Game, q: PlayerId) -> bool {
    let next = g.player(q).begun_round.unwrap_or(0).saturating_add(1);
    g.turn_round < next || (g.turn_round == next && g.active.is_none_or(|a| a.0 < q.0))
}

/// Put a cast lock on player p (Silence: every opponent, `AllSpells` until the end of the turn ...). Expired locks of
/// p are dropped as it goes.
pub fn add_cast_lock(g: &mut Game, p: PlayerId, kind: LockKind, end: LockEnd) {
    g.locks_used = true;
    let old = std::mem::take(&mut g.player_mut(p).cast_locks);
    let mut keep: Vec<CastLock> = old.into_iter().filter(|l| lock_in_force(g, l)).collect();
    keep.push(CastLock { kind, end });
    g.player_mut(p).cast_locks = keep;
}

/// "Lock p out of `kind` until the end of this turn."
pub fn lock_this_turn(g: &mut Game, p: PlayerId, kind: LockKind) {
    let st = g.turn_stamp();
    add_cast_lock(g, p, kind, LockEnd::Turn(st));
}

/// does a player-level lock stop p from casting c (a land is never a spell)
pub fn spell_locked(g: &Game, p: PlayerId, c: CardId) -> bool {
    if g.player(p).cast_locks.is_empty() {
        return false;
    }
    let d = g.db.get(c);
    if d.land {
        return false;
    }
    g.player(p).cast_locks.iter().filter(|l| lock_in_force(g, l)).any(|l| match l.kind {
        LockKind::AllSpells => true,
        LockKind::Noncreature => !d.creature,
        LockKind::InstSorcAbilities => d.instant || d.sorcery,
        // --- Tiers 1/2 (lightpaws): Single Combat
        LockKind::CreatureWalker => d.creature || d.types.has(crate::cards::Types::PLANESWALKER),
    })
}

/// is p stopped from activating abilities that aren't mana abilities (Abeyance)
pub fn abilities_locked(g: &Game, p: PlayerId) -> bool {
    g.player(p).cast_locks.iter().any(|l| l.kind == LockKind::InstSorcAbilities && lock_in_force(g, l))
}

/// is a split-second spell on the stack: nobody can cast spells or activate non-mana abilities (or respond) until it
/// resolves
pub fn split_second_up(g: &Game) -> bool {
    g.stack.iter().any(|it| it.kind == StackKind::Spell && it.card.is_some_and(|c| g.db.get(c).has_kw("split second")))
}

/// does something let p cast c as though it had flash: Quicksilver / Captain Mar-Vell, High Fae Trickster / Valley
/// Floodcaller, Borne Upon a Wind / Emergence Zone's one-turn grant, Scout's Warning (creature cards only), Gandalf the
/// White (legendary and artifact spells)
pub fn grants_flash(g: &Game, p: PlayerId, c: CardId) -> bool {
    let d = g.db.get(c);
    if d.land {
        return false;
    }
    crate::impls::t0_captain::as_flash(g, p)
        || crate::impls::karn_cards::liberator_flash(g, p, c)
        || crate::impls::t6_blue::static_flash(g, p, d.creature)
        || (d.creature && crate::impls::t6_redirects::scout_flash_active(g, p))
        || crate::impls::t3_marwyn::yeva_flash(g, p, c) // --- Tier 3 (marwyn): Yeva, Nature's Herald
        || (d.sorcery && crate::impls::doomsday::teferi_flash(g, p)) // Teferi, Time Raveler +1: sorceries
        || crate::impls::yoshimaru_cards::gandalf_flash(g, p, c)
}

/// can p cast c right now as far as locks go (Rule of Law, Drannith Magistrate, Grand Abolisher ...), and does the AI
/// expect it to get through (Vexing Bauble, Chalice of the Void, Void Mirror: `ai_cast_countered`)
pub fn castable(g: &Game, p: PlayerId, c: CardId, zone: &str) -> bool {
    cast_allowed(g, p, c, zone) && (g.hooks.is_empty() || crate::human::is_human(g, p) || !ai_cast_countered(g, p, c))
}

/// `castable` without the AI's counter estimate: only what forbids the cast (the locks, split second, Silence and the
/// `allowed` hooks). For a caller whose mana is not known yet, which the estimate reads from `cost_of` (a Walking Ballista
/// cast for X >= 1 from a loop's coloured mana is not countered by a Chalice of the Void on 0 or a Vexing Bauble)
pub fn cast_allowed(g: &Game, p: PlayerId, c: CardId, zone: &str) -> bool {
    // a split card is cast as one of its halves: it is off only when every half is (the half chosen is asked about
    // again, before it is paid)
    (!forbidden(g, p, c, c, zone)
        || crate::impls::faces::halves(g, c).is_some_and(|h| h.iter().any(|&s| !forbidden(g, p, c, s, zone))))
        && !crate::impls::common::lavinia_free_off(g, p, c)
        // Liesa's commander tax is paid with life, which must be there to pay (CR 119.4, 119.8)
        && !(zone == "cmd"
            && &*g.db.get(c).name == "Liesa, Shroud of Dusk"
            && !crate::engine::mana::can_pay_life(g, p, g.player(p).tax_of(c) as i32))
        // an Aura whose host is a target (Power Artifact) with no legal artifact to enchant
        && (!g.db.get(c).perm || crate::impls::common::cast_host_available(g, p, c))
}

/// what forbids p to cast c, whatever it would target: a lock, split second, Silence or an `allowed` hook. `spell` is
/// what goes on the stack (a split card's half, an adventure), whose types and mana value the lock judges; `zone` is where
/// the card is cast from
pub fn forbidden(g: &Game, p: PlayerId, c: CardId, spell: CardId, zone: &str) -> bool {
    let d = g.db.get(c);
    // Serra Avenger: not on your first three turns; Mandate of Peace: only during combat
    crate::impls::t0_giada::cast_locked(g, p, c)
        || crate::impls::card_models3::cast_restricted(g, c)
        || crate::engine::values::silenced(g, p) // Conqueror's Flail
        || spell_locked(g, p, spell)
        || split_second_up(g)
        || (!d.creature && !d.land && g.silence.is_some_and(|(st, q)| st == g.turn_stamp() && q != p))
        || (!g.hooks.is_empty() && !hooks::allowed(g, p, spell, lies_in(g, p, c, zone)))
}

/// May p make this use of card `c` (in `zone`) now, as far as locks go? The one place every lock on a use of a card is
/// asked, for the AI and a person, from hand, graveyard, exile, the top of the library and the command zone. `how` None:
/// a cast of the card
pub fn use_allowed(g: &Game, p: PlayerId, c: CardId, zone: &str, how: Option<CardUse>) -> bool {
    use CardUse::{Ability, Foretell, Land, Plot, SorceryAbility, Suspend};
    match how {
        // a cast, and a suspend (the same permission, CR 702.62a)
        None | Some(Suspend) => castable(g, p, c, zone),
        // an activated ability: Pithing Needle, Abeyance and split second; nothing that stops casting
        Some(Ability | SorceryAbility) => {
            !crate::impls::t6_stax::needle_stops(g, &g.db.get(c).name)
                && !(abilities_locked(g, p) || split_second_up(g))
        }
        // special actions and land drops: none of these
        Some(Foretell | Plot | Land) => true,
    }
}

/// is anything in force that may forbid p a cast this turn
pub fn casting_restricted(g: &Game, p: PlayerId) -> bool {
    !g.player(p).cast_locks.is_empty()
        || crate::engine::values::silenced(g, p)
        || split_second_up(g)
        || g.silence.is_some_and(|(st, q)| st == g.turn_stamp() && q != p)
        || (!g.hooks.is_empty() && !hooks::hooked(g, Event::CanCast).is_empty())
}

/// the watch of `ai::guards::locked_as_made`: p makes (or is refused) a cast of c; only the first one is kept
fn watch_cast(g: &mut Game, p: PlayerId, c: CardId, spell: CardId) {
    if let Some((q, first)) = g.cast_watch.as_mut()
        && *q == p
    {
        first.get_or_insert((c, spell));
    }
}

/// the zone the rules say c is cast from, for what forbids a cast from a zone (Drannith Magistrate, Soulless Jailer):
/// a cast from a graveyard by any way, a madness cast and a copy are from the graveyard or exile, and a card p holds
/// only as an exiled card it may play (an impulse draw, a card taken from an opponent) is in exile
fn lies_in<'a>(g: &Game, p: PlayerId, c: CardId, zone: &'a str) -> &'a str {
    match zone {
        "escape" | "mgy" => "gy",
        "madness" | "copy" => "exile",
        "hand" => {
            // (an adventure's spell is asked about before it is cast: its card is what lies somewhere)
            let held = &g.player(p).hand;
            let c = if held.contains(&c) { c } else { crate::impls::faces::real(g, c) };
            // (a card on an adventure is in exile, though held with the hand: `adv_done`)
            if held.contains(&c)
                && (g.player(p).adv_done.contains(&c) || !crate::engine::values::hand_proper(g, p).contains(&c))
            {
                "exile"
            } else {
                zone
            }
        }
        _ => zone,
    }
}

/// The AI does not cast a spell that Vexing Bauble, Chalice of the Void or Void Mirror would counter as it is cast. The
/// mana it would spend is estimated from the cost; a card with an alternative cost it can only use because the mana
/// cost is out of reach spends none (a free Force of Will into a Bauble is a wasted card). A person may cast it anyway.
fn ai_cast_countered(g: &Game, p: PlayerId, c: CardId) -> bool {
    if g.db.get(c).land {
        return false;
    }
    let (gn, pips) = crate::engine::mana::cost_of(g, p, c);
    let mut spent = gn + pips.chars().count() as u32;
    // a {C} pip is paid with colourless mana only (E3a): it is no coloured mana, a coloured pip is
    let mut colored = pips.chars().any(|ch| ch != 'C')
        || (gn > 0 && "WUBRG".chars().any(|ch| crate::engine::mana::can_pay_spell(g, p, c, 0, &ch.to_string(), false)));
    if crate::engine::altcost::slot(g, c).is_some() && !crate::engine::mana::can_pay_price(g, p, c, gn, &pips, false) {
        (spent, colored) = (0, false);
    }
    hooks::would_be_cast_countered(g, p, c, spent, colored)
}

/// spells p has cast during the current turn (anyone's turn)
pub fn casts_this_turn(g: &Game, p: PlayerId) -> i32 {
    match &g.player(p).turn_casts {
        Some((st, cs)) if *st == g.turn_stamp() => cs.len() as i32,
        _ => 0,
    }
}

/// Could p pay this pact cost, on top of pacts already owed, from its mana sources at the next upkeep (everything
/// untapped)? Python untaps and re-taps in place; a copy of the game does the same without touching it.
pub fn pact_affordable(g: &Game, p: PlayerId, cost: &str) -> bool {
    let (mut gn, mut pips) = parse_cost(cost);
    for (dg, dp) in &g.player(p).pact_debts {
        gn += dg;
        pips.push_str(dp);
    }
    let mut g2 = g.clone();
    for l in g2.player(p).lands.clone() {
        g2.perm_mut(l).tapped = false;
    }
    for m in g2.player(p).perms.clone() {
        g2.perm_mut(m).tapped = false;
    }
    can_pay(&g2, p, gn, &pips, false)
}

// ------------------------------------------------------------------ casting triggers
/// p casts c by a route other than the normal cast path (an evoke, a flash cast in combat): it counts as a spell cast
/// this turn, in the `spells_cast` stat and in `cast_names`, exactly as the normal path records it
pub fn record_cast(g: &mut Game, p: PlayerId, c: CardId) {
    let pl = g.player_mut(p);
    pl.spells_this_turn += 1;
    pl.stat("spells_cast", 1);
    pl.cast_names.insert(c);
}

/// what happens when p casts c (cast triggers of tagged cards, magecraft, copies). Python's `on_cast`.
pub fn on_cast(g: &mut Game, p: PlayerId, c: CardId) -> Res {
    watch_cast(g, p, c, c);
    crate::t6stats::cast(g, p, c);
    crate::holdstats::cast(g, p, c);
    crate::gf_audit::cast(g, p, c); // --- ai-audit
    if g.db.get(c).creature && crate::impls::t6_redirects::scout_flash_active(g, p) {
        crate::impls::t6_redirects::scout_flash_used(g, p); // Scout's Warning covers the next creature card only
    }
    let st = g.turn_stamp();
    if g.player(p).mistrise_next == Some(st) {
        g.player_mut(p).mistrise_next = None; // Mistrise Village: this spell can't be countered
        g.unc_cast = Some((c, st));
    }
    let d = g.db.get(c);
    let (instant_or_sorcery, creature, artifact) = (d.instant || d.sorcery, d.creature, d.types.has(Types::ARTIFACT));
    let cmc = d.cmc;
    if let Some(cost) = d.tags.str(Tag::Pactpay) {
        let pc = parse_cost(cost); // Slaughter Pact: pay at your next upkeep or lose the game
        g.player_mut(p).pact_debts.push(pc);
    }
    if !g.player(p).emblems.is_empty() {
        cardcode::emblem_cast(g, p, c)?;
    }
    if g.player(p).glimpse {
        cardcode::glimpse_draw(g, p, c)?;
    }
    let pl = g.player_mut(p);
    match &mut pl.turn_casts {
        Some((s, cs)) if *s == st => cs.push(c),
        tc => *tc = Some((st, vec![c])),
    }
    for q in g.opps(p).collect::<Vec<_>>() {
        for src in sources(g, q, Tag::Sauron) {
            if trigger_window(g, q, Some(src), "amass 1", None)? {
                amass(g, q, 1)?;
            }
        }
        for src in sources(g, q, Tag::Rhystic) {
            if !crate::ai::guards::may_draw(g, q, 1) {
                break;
            }
            if crate::engine::stack::may_window(g, q, Some(src), "draw unless they pay {1}", None)? {
                // --- ai-flow: the tax decision, counted (stats only)
                let unpaid = cardcode::rhystic_unpaid(g, p)?;
                crate::t6stats::flow_tax(g, q, "Rhystic Study", !unpaid);
                if unpaid {
                    draw(g, q, 1, false)?;
                }
            }
        }
        for src in sources(g, q, Tag::Kaervek) {
            if cmc > 0 && trigger_window(g, q, Some(src), "damage", None)? {
                crate::impls::noncombat_damage::dealing(g, Some(src), |g| cardcode::kaervek(g, q, p, c, src))?;
            }
        }
    }
    if instant_or_sorcery {
        count_is_cast(g, p);
        magecraft(g, p, Some(c), false)?;
    }
    reservoir(g, p, instant_or_sorcery)?;
    if g.dsl_on {
        crate::dsl::fire(g, "cast", crate::dsl::Fired { caster: Some(p), spell: Some(c), ..Default::default() })?;
    }
    cardcode::self_cast(g, p, c)?; // "when you cast this spell" (cascade)
    if !creature {
        for m in g.player(p).perms.clone() {
            if g.perm(m).on_bf && g.perm(m).data.truthy(DataKey::WeirdToken) {
                repl::put_plus(g, m, 1); // Spellgorger Weird made by Ral and the Implicit Maze
            }
        }
    }
    if !g.hooks.is_empty() {
        fire_trigger(g, Event::Cast, Call::Cast { caster: p, c })?;
    }
    crate::impls::lands::sanctum_cast(g, p, c)?;
    crate::impls::t45_urza_yawgmoth::spell_crime(g, p, c)?; // --- Tiers 4/5 (urza-yawgmoth): Forsaken Miner
    crate::impls::t45_edgar::eminence(g, p, c)?; // --- Tiers 4/5 (edgar): Edgar Markov, from the command zone too
    if has(g, p, Tag::Jin) && (artifact || instant_or_sorcery) {
        let name = format!("copy {}", g.db.get(c).name);
        for src in sources(g, p, Tag::Jin) {
            // each Jin-Gitaxias has its own once-each-turn trigger
            if once_for(g, src, DataKey::Once) && trigger_window(g, p, Some(src), &name, Some(5.0))? {
                copy_spell(g, p, c, None, false)?; // Jin-Gitaxias copies your first artifact/instant/sorcery each turn
            }
        }
    }
    if instant_or_sorcery && &*g.db.get(c).name != "Galvanic Iteration" && g.player(p).galvanic == Some(st) {
        g.player_mut(p).galvanic = None; // Galvanic Iteration: copy the next instant or sorcery
        let name = format!("Galvanic Iteration: copy {}", g.db.get(c).name);
        if trigger_window(g, p, None, &name, Some(4.0))? {
            copy_spell(g, p, c, None, false)?;
        }
    }
    if instant_or_sorcery && g.player(p).ral_copy == Some(st) {
        g.player_mut(p).ral_copy = None; // Ral, Storm Conduit -2: copy the next instant/sorcery
        let name = format!("Ral, Storm Conduit: copy {}", g.db.get(c).name);
        if trigger_window(g, p, None, &name, Some(5.0))? {
            copy_spell(g, p, c, None, false)?;
        }
    }
    crate::impls::t0_stella::on_cast_next(g, p, c)?; // Tier 0 Stella: "the next instant or sorcery spell you cast" effects
    if !creature {
        prowess(g, p);
        crate::impls::kuja::wizard_pings(g, p)?; // Kuja's Wizard tokens
    }
    if instant_or_sorcery {
        if !crate::human::is_human(g, p) {
            cardcode::hand_cast(g, p, c)?; // Return the Favor copies your spell
        }
        for q in g.opps(p).collect::<Vec<_>>() {
            if crate::human::is_human(g, q) {
                continue; // the person copies it in their window
            }
            cardcode::hand_opp_cast(g, q, c)?; // Dualcaster Mage copies anyone's
        }
    }
    if g.player(p).spells_this_turn == 3 {
        // Emeritus of Conflict: third spell each turn -> prepared
        for x in find(g, p, Tag::Conflict) {
            g.perm_mut(x).data.set(DataKey::Prepared, Val::Bool(true));
        }
    }
    let second = g.player(p).spells_this_turn == 2;
    for src in sources(g, p, Tag::Eris) {
        if second && trigger_window(g, p, Some(src), "a 4/4 Dragon", None)? {
            let n = 1 + if instant_or_sorcery { sources(g, p, Tag::Veyran).len() as u32 } else { 0 };
            for x in make_tokens(g, p, Tokens { fly: true, ..Tokens::new(n, 4) })? {
                g.perm_mut(x).data.set(DataKey::Prowess, Val::Bool(true)); // Eris: a 4/4 flying Dragon with prowess
            }
        }
    }
    let birgis = sources(g, p, Tag::Birgi).len();
    if birgis > 0 {
        // Birgi: add R whenever you cast a spell; an instant/sorcery trigger is doubled by Veyran
        let times = 1 + if instant_or_sorcery { sources(g, p, Tag::Veyran).len() } else { 0 };
        g.player_mut(p).mana.add_kept(Kind::R, (birgis * times) as _); // "you don't lose this mana as steps and phases end"
    }
    check_state(g)
}

/// prowess: +1/+1 until end of turn for each creature with it whenever you cast a noncreature spell
pub fn prowess(g: &mut Game, p: PlayerId) {
    for m in g.player(p).perms.clone() {
        let x = g.perm(m);
        if x.phased || !g.is_creature(m) {
            continue;
        }
        let has_it = x.cd.is_some_and(|c| g.db.get(c).has_kw("prowess") || cardcode::is_prowess_card(g, c))
            || x.data.truthy(DataKey::Prowess);
        if has_it {
            let y = g.perm_mut(m);
            y.eot_pt = (y.eot_pt.0 + 1, y.eot_pt.1 + 1);
        }
    }
}

pub const MAGECRAFT_TAGS: [Tag; 7] =
    [Tag::Ping, Tag::Dragoncaller, Tag::Mystic, Tag::Spelltok, Tag::Spelldraw, Tag::Kiln, Tag::Spellloot];

/// Each magecraft ability triggers once, +1 with Veyran, +1 more with Harmonic Prodigy if the source is a Shaman or
/// Wizard. copy: a copied spell (only "cast or copy" abilities trigger).
pub fn magecraft(g: &mut Game, p: PlayerId, c: Option<CardId>, copy: bool) -> Res {
    crate::impls::t0_stella::magecraft_extra(g, p, copy)?; // Octavia, Living Thesis
    let vey = sources(g, p, Tag::Veyran).len() as u32;
    let prod = sources(g, p, Tag::Prodigy).len() as u32;
    let base_mult = 1 + vey;
    let opps: Vec<PlayerId> = g.opps(p).collect();
    if opps.is_empty() {
        return Ok(());
    }
    for m in g.player(p).perms.clone() {
        let x = g.perm(m);
        let Some(cd) = x.cd else { continue };
        if x.phased {
            continue;
        }
        let d = g.db.get(cd);
        let t = d.tags.clone();
        let name = d.name.to_string();
        if copy && ![Tag::Spelldraw, Tag::Kiln, Tag::Ral].iter().any(|&k| t.has(k)) {
            continue; // copies only trigger "cast or copy" abilities (Archmage Emeritus, Storm-Kiln Artist, Ral)
        }
        let mult = base_mult + if t.has(Tag::Shaman) || t.has(Tag::Wizard) { prod } else { 0 };
        if MAGECRAFT_TAGS.iter().any(|&k| t.has(k)) && !trigger_window(g, p, Some(m), "magecraft", None)? {
            continue;
        }
        if let Some(mut base) = t.int(Tag::Ping) {
            if t.has(Tag::Opus3) && c.is_some_and(|c| g.db.get(c).cmc >= 5) {
                base = 3; // Thunderdrum Soloist, 5+ mana spell
            }
            // one trigger, one damage event: each has m as its source
            for _ in 0..mult {
                crate::impls::noncombat_damage::dealing(g, Some(m), |g| {
                    if !t.has(Tag::Ral) {
                        for &q in &opps {
                            lose_life(g, q, base, Some(p), "burn", None)?;
                        }
                        return Ok(());
                    }
                    if crate::human::is_human(g, p) {
                        let mname = g.perm(m).name.to_string();
                        let by = crate::human::choices::by(g, Some(m));
                        return crate::human::choices::deal_damage_by(g, p, base, &mname, "burn", by);
                    }
                    let legal = crate::engine::choice::target_opps(g, p);
                    match max_by(&legal, |o| threat(g, p, o)) {
                        Some(tgt) => lose_life(g, tgt, base, Some(p), "burn", None),
                        None => Ok(()),
                    }
                })?;
            }
        }
        if t.has(Tag::Dragoncaller) {
            make_tokens(
                g,
                p,
                Tokens { fly: true, color: Some(crate::cards::Colors::from_letters("R")), ..Tokens::new(mult, 5) },
            )?;
        }
        if t.has(Tag::Mystic) {
            make_tokens(
                g,
                p,
                Tokens { fly: true, color: Some(crate::cards::Colors::from_letters("U")), ..Tokens::new(mult, 1) },
            )?;
        }
        if let Some(pw) = t.int(Tag::Spelltok) {
            // Talrand, Young Pyromancer, Third Path Iconoclast
            let fly = t.has(Tag::Spelltokfly);
            let color = if fly {
                "U"
            } else if name.contains("Iconoclast") {
                ""
            } else {
                "R"
            };
            make_tokens(
                g,
                p,
                Tokens { fly, color: Some(crate::cards::Colors::from_letters(color)), ..Tokens::new(mult, pw) },
            )?;
        }
        if t.has(Tag::Spelldraw) {
            draw(g, p, mult, false)?;
        }
        if t.has(Tag::Kiln) {
            add_treasure(g, p, mult as i32)?; // Storm-Kiln Artist: a Treasure per trigger
        }
        if t.has(Tag::Spellloot) {
            // Muse Seeker: draw, then discard unless 5+ mana spent
            draw(g, p, mult, false)?;
            if !c.is_some_and(|c| g.db.get(c).cmc >= 5) {
                discard_worst(g, p, mult)?;
            }
        }
        if t.has(Tag::Veyran) {
            let y = g.perm_mut(m); // Veyran's own magecraft +1/+1 (it doubles itself)
            y.eot_pt = (y.eot_pt.0 + mult as i32, y.eot_pt.1 + mult as i32);
        }
        if t.has(Tag::Sanar) && !copy && !g.perm(m).tapped {
            g.perm_mut(m).tapped = true; // Sanar: tap for a Treasure once you've cast an instant or sorcery
            add_treasure(g, p, 1)?;
        }
    }
    Ok(())
}

/// Aetherflux Reservoir: "Whenever you cast a spell, you gain 1 life for each spell you've cast this turn" (every spell,
/// not only those magecraft sees; Veyran doubles what an instant or sorcery triggers)
pub(crate) fn reservoir(g: &mut Game, p: PlayerId, instant_or_sorcery: bool) -> Res {
    let out = sources(g, p, Tag::Aether).len();
    if out > 0 {
        let times = 1 + if instant_or_sorcery { sources(g, p, Tag::Veyran).len() } else { 0 };
        // each trigger gains on its own
        let n = g.player(p).spells_this_turn;
        for _ in 0..out * times {
            gain(g, p, n as i32)?;
        }
    }
    Ok(())
}

/// p discards its n least useful cards (outside decks keep combo pieces and wished cards), as ONE discard event: all n
/// are chosen first (each choice sees the hand without the earlier ones, as a one-card-at-a-time discard did), then one
/// `discard_cards` call moves them
pub fn discard_worst(g: &mut Game, p: PlayerId, n: u32) -> Res {
    if crate::human::is_human(g, p) {
        return crate::human::choices::discard(g, p, n as usize, "Discard a card");
    }
    if crate::impls::discard_engine::engine_on(g, p) {
        // a discard payoff is out: what discarding a card gets is weighed (the old choice stays exact for every other deck)
        let hand = crate::engine::values::hand_proper(g, p);
        let picks = crate::impls::discard_engine::pick_discards(g, p, &hand, n as usize);
        return discard_cards(g, p, &picks);
    }
    let keep = ai::discard_keep(g, p);
    let picks =
        crate::engine::zones::choose_discards(g, p, n as usize, |g, hand| Some(worst_discard(g, p, hand, &keep)));
    discard_cards(g, p, &picks)
}

/// the card an AI player discards first from `hand` (cards really in the hand, not empty)
fn worst_discard(g: &Game, p: PlayerId, hand: &[CardId], keep: &[CardId]) -> CardId {
    let hand = ai::rules::spare_tutored(g, p, hand).unwrap_or_else(|| hand.to_vec()); // --- phase4-rules: not a card just tutored
    // Tergrid, God of Fright takes a discarded permanent card: an instant or sorcery goes first, else the cheapest
    if g.opps(p).any(|q| crate::engine::values::has(g, q, crate::tag::Tag::Tergrid)) {
        let spells: Vec<CardId> = hand.iter().copied().filter(|&x| !g.db.get(x).perm && !g.db.get(x).land).collect();
        let pick =
            |v: &[CardId]| min_by(v, |x: CardId| g.db.get(x).cmc as f64 + if keep.contains(&x) { 100.0 } else { 0.0 });
        if let Some(x) = pick(&spells).or_else(|| pick(&hand)) {
            return x;
        }
    }
    let lands: Vec<CardId> = hand.iter().copied().filter(|&x| g.db.get(x).land).collect();
    let nonl: Vec<CardId> = hand.iter().copied().filter(|&x| !g.db.get(x).land).collect();
    let cmc = |x: CardId| g.db.get(x).cmc as f64;
    if !keep.is_empty() {
        let spare: Vec<CardId> = nonl.iter().copied().filter(|x| !keep.contains(x)).collect();
        if spare.len() + lands.len() > 0 {
            return if lands.len() > 2 || spare.is_empty() {
                lands.first().copied().unwrap_or_else(|| min_by(&nonl, cmc).unwrap())
            } else {
                max_by(&spare, cmc).unwrap()
            };
        }
    }
    if lands.len() > 2 || nonl.is_empty() {
        lands[0]
    } else if ai::values::on(g, p) {
        min_by(&nonl, |x| ai::values::worth(g, p, x, true)).unwrap() // --- phase4-values: the least worth
    } else {
        max_by(&nonl, cmc).unwrap()
    }
}

/// what the AI aims `dmg` damage of a red spell (or of permanent `from`) at: the best opposing creature it kills (worth
/// at least 3), else the opponent with the least life; only what may be targeted
pub(crate) fn bolt_pick(
    g: &Game,
    p: PlayerId,
    dmg: i32,
    from: Option<PermId>,
) -> Option<(Option<PermId>, Option<PlayerId>)> {
    let red = crate::cards::Colors::from_letters("R");
    let eff = |q: PlayerId| crate::engine::damage::amount(g, Some(p), from, q, dmg);
    let tg: Vec<PermId> = g
        .opps(p)
        .flat_map(|q| g.player(q).perms.iter().copied())
        .filter(|&m| {
            g.is_creature(m) && crate::engine::values::may_target(g, p, red, m) && etgh(g, m) <= eff(g.perm(m).owner)
        })
        .collect();
    let best = max_by(&tg, |m| pval(g, m));
    if let Some(b) = best.filter(|&b| pval(g, b) >= 3.0) {
        Some((Some(b), None))
    } else {
        let mut opps = crate::engine::choice::target_opps(g, p);
        opps.retain(|&q| crate::engine::values::may_target_player(g, p, q, red));
        crate::engine::life::lowest_face(g, &opps).map(|q| (None, Some(q)))
    }
}

/// burn: kill a worthwhile creature if possible, otherwise go face on the weakest opponent
pub fn bolt_something(g: &mut Game, p: PlayerId, dmg: i32) -> Res {
    bolt_something_from(g, p, dmg, None)
}

/// `bolt_something` for damage a permanent deals
pub fn bolt_something_from(g: &mut Game, p: PlayerId, dmg: i32, from: Option<PermId>) -> Res {
    match bolt_pick(g, p, dmg, from) {
        Some((Some(b), _)) => crate::engine::life::removal_damage(g, p, from, b, dmg, None).map(|_| ()),
        Some((None, Some(q))) => {
            let prev = std::mem::replace(&mut g.damage_src, from);
            let r = lose_life(g, q, dmg, Some(p), "burn", None);
            g.damage_src = prev;
            r
        }
        _ => Ok(()),
    }
}

/// the AI's targets as it casts Crackle with Power (`impls::slotted`): up to X of the opponents (a lethal one first)
/// and of their creatures worth killing with 5X
pub(crate) fn crackle_picks(
    g: &Game,
    p: PlayerId,
    _c: CardId,
    ctx: &Ctx,
) -> (Vec<usize>, Vec<crate::impls::slotted::Pick>) {
    let x = ctx.x.max(0);
    let dmg = 5 * x;
    let red = crate::cards::Colors::from_letters("R");
    let mut cands: Vec<(f64, crate::impls::slotted::Pick)> = vec![];
    for q in crate::engine::choice::target_opps(g, p) {
        let life = g.player(q).life;
        let v = if crate::engine::life::damage_kills(g, Some(p), None, q, dmg) {
            100.0 + (60 - life) as f64
        } else {
            0.4 * dmg as f64
        };
        cands.push((v, (None, Some(q))));
    }
    for q in g.opps(p).collect::<Vec<_>>() {
        for &m in &g.player(q).perms {
            if g.is_creature(m)
                && etgh(g, m) <= dmg
                && pval(g, m) >= 3.0
                && crate::engine::values::may_target(g, p, red, m)
            {
                cands.push((1.5 * pval(g, m), (Some(m), None)));
            }
        }
    }
    cands.sort_by(|a, b| b.0.total_cmp(&a.0)); // stable, highest first
    // one spell: only the permanents whose wards it can pay together
    let perms: Vec<PermId> = cands.iter().filter_map(|c| c.1.0).collect();
    let paid = crate::engine::ward::pick_n(g, p, &perms, x as usize);
    cands.retain(|c| c.1.0.is_none_or(|m| paid.contains(&m)));
    (vec![], cands.into_iter().take(x as usize).map(|x| x.1).collect())
}

/// Crackle with Power as it resolves: 5X damage to each of its targets
fn crackle_damage(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res {
    let dmg = 5 * ctx.x.max(0);
    let targets: Vec<PermId> = ctx.slots.iter().filter_map(|x| x.0).filter(|&m| g.perm(m).on_bf).collect();
    // one spell: its wards are all settled before any damage (CR 702.21a)
    crate::engine::damage::with_targets(g, p, &targets, |g| {
        for &(m, q) in &ctx.slots {
            let q = q.filter(|&q| g.player(q).alive);
            let m = m.filter(|&m| g.perm(m).on_bf);
            if crate::human::is_human(g, p) {
                let t = m.map(crate::human::Target::Perm).or(q.map(crate::human::Target::Player));
                if let Some(t) = t {
                    crate::human::choices::apply_damage(g, p, t, dmg, "Crackle with Power", "burn")?;
                }
            } else if let Some(q) = q {
                lose_life(g, q, dmg, Some(p), "burn", None)?;
            } else if let Some(m) = m {
                apply_removal(g, Some(p), m, &format!("dmg{dmg}"), Some(c))?;
            }
        }
        Ok(())
    })?;
    check_state(g)
}

/// how much a spell matters: (to everyone, to particular players). Python's `spell_imp`.
pub fn spell_imp(g: &Game, p: PlayerId, c: CardId, ctx: &Ctx) -> (f64, Vec<(PlayerId, f64)>) {
    let d = g.db.get(c);
    let t = &d.tags;
    if let Some(tg) = ctx.target
        && crate::impls::common::cast_target_spec(g, c).is_none()
        && (!crate::impls::slotted::has(g, c) || crate::impls::slotted::aimed_at(g, p, c, ctx))
    {
        // every permanent it is aimed at, each once, summed by its controller
        let mut aff = vec![(g.perm(tg).owner, pval(g, tg))];
        for (i, &m) in ctx.perms.iter().enumerate() {
            if m == tg || ctx.perms[..i].contains(&m) {
                continue;
            }
            let owner = g.perm(m).owner;
            match aff.iter_mut().find(|x| x.0 == owner) {
                Some(x) => x.1 += pval(g, m),
                None => aff.push((owner, pval(g, m))),
            }
        }
        return (0.0, aff);
    }
    // (an Aura that is cast with its host as a target, Power Artifact, keeps the importance it has with no target: the
    // importance of a spell that aims at a permanent is that permanent's, which it is not)
    if let Some(w) = t.str(Tag::Wipe) {
        let aff = g
            .opps(p)
            .map(|q| {
                let v: f64 = g
                    .player(q)
                    .perms
                    .iter()
                    .filter(|&&m| g.is_creature(m) || matches!(w, "rift" | "rebuke"))
                    .map(|&m| pval(g, m))
                    .sum();
                (q, 0.8 * v)
            })
            .collect();
        return (0.0, aff);
    }
    if ctx.rean_target.is_some() {
        return (ctx.rean_value, vec![]);
    }
    let key = g.player(p).key;
    if g.player(p).is_commander(c) {
        let v = match key {
            "najeela" => 6.0,
            "yshtola" | "omnath" | "sheoldred" | "cloud" => 7.0,
            _ => CMD_IMP,
        };
        return (v, vec![]);
    }
    let pair = |other: Tag| if has(g, p, other) { 9.0 } else { 4.0 };
    if t.has(Tag::Vkitten) {
        return (pair(Tag::Vfire), vec![]);
    }
    if t.has(Tag::Vfire) {
        return (pair(Tag::Vkitten), vec![]);
    }
    if t.has(Tag::Sword) {
        return (pair(Tag::Assault), vec![]);
    }
    if t.has(Tag::Assault) {
        return (pair(Tag::Sword), vec![]);
    }
    if t.has(Tag::Skate) {
        let big = army_of(g, p).is_some_and(|a| g.perm(a).plus >= 6);
        return (if big { 7.0 } else { 3.0 }, vec![]);
    }
    for (k, v) in [
        (Tag::Aether, 6.0),
        (Tag::Crusade, 6.0),
        (Tag::Rhystic, 5.0),
        (Tag::Tithe, 5.0),
        (Tag::Mirror, 5.0),
        (Tag::Witchking, 5.0),
        (Tag::Dragoncaller, 5.0),
        (Tag::Normgc, 7.0),
        (Tag::Mother, 7.0),
        (Tag::Onering, 6.0),
        (Tag::Sphinx, 6.0),
        (Tag::Breach, 5.0),
        (Tag::Panoptic, 5.0),
    ] {
        if t.has(k) {
            return (v, vec![]);
        }
    }
    if t.has(Tag::Tokx) && ctx.x >= 4 {
        return (5.0, vec![]);
    }
    (ai::combo_imp(g, p, c).max(ai::spell_importance(g, p, c)), vec![])
}

/// importance of an outside deck's commander spell (counter decisions)
pub const CMD_IMP: f64 = 6.0;

/// what casting c costs p with `more` generic mana and the symbols `syms` beyond its mana cost: the {X} a target asks, a
/// kicker, strive, a spree mode, another additional cost. All of it is in the total before any increase, reduction or
/// Trinisphere's minimum (CR 601.2f), so the whole price goes through the pipeline at once: never add to `cost_of`. A card
/// cast without paying its mana cost still pays its additional costs (118.9d)
pub fn price_with(g: &Game, p: PlayerId, c: CardId, more: u32, syms: &str) -> (u32, String) {
    use crate::engine::mana::{cost_of, cost_of_alt, cost_of_with, x_free};
    if more == 0 && syms.is_empty() {
        return cost_of(g, p, c);
    }
    if x_free(g, p, c) {
        return cost_of_alt(g, p, c, more, syms);
    }
    // (the pipeline adds its x to the printed generic part)
    cost_of_with(g, p, c, more.min(i32::MAX as u32) as i32, &format!("{}{syms}", g.db.get(c).pips))
}

pub fn parse_cost(s: &str) -> (u32, String) {
    let digits: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
    (digits.parse().unwrap_or(0), s[digits.len()..].to_string())
}

pub fn is_casts(g: &Game, p: PlayerId) -> i32 {
    match g.player(p).is_cast_n {
        Some((st, n)) if st == g.turn_stamp() => n,
        _ => 0,
    }
}

pub fn count_is_cast(g: &mut Game, p: PlayerId) {
    let st = g.turn_stamp();
    let n = is_casts(g, p);
    g.player_mut(p).is_cast_n = Some((st, n + 1));
}

// ------------------------------------------------------------------ casting a card
/// the graveyard a spell goes to: its owner's (a card cast from an opponent's deck goes back to theirs)
pub fn gy_of(ctx: &Ctx, p: PlayerId) -> PlayerId {
    ctx.owner.unwrap_or(p)
}

/// What became of a cast (`cast_held`)
#[must_use]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CastOutcome {
    /// nothing was cast (forbidden, no target, refused, the card gone): the card is where it was and nothing was paid
    NotCast,
    /// cast, then countered or stopped: the card has gone where a countered spell goes
    Countered,
    /// cast, and resolved
    Resolved,
}

impl CastOutcome {
    pub fn was_cast(self) -> bool {
        self != CastOutcome::NotCast
    }
    pub fn resolved(self) -> bool {
        self == CastOutcome::Resolved
    }
}

/// will `cast_card` cast c for p: nothing forbids casting it from `from`, the zone it really lies in, it has the targets
/// it must, its questions are answered (into `ctx`) and, for the AI, it does not kill its caster? An effect that does
/// something else with a card that is not cast, and a caller that pays first, ask this before they move or pay
/// anything (`zone` and `ctx`: what `cast_card` will be given)
pub fn will_cast(g: &mut Game, p: PlayerId, c: CardId, zone: Sym, from: &str, ctx: &mut Ctx) -> Res<bool> {
    let idle = !crate::human::is_human(g, p) && crate::impls::slotted::nothing_to_aim(g, p, c);
    Ok(!idle
        && cast_allowed(g, p, c, from)
        && crate::impls::vivi_cards::free_choices(g, p, c, zone, ctx)?
        && !hostless_aura(g, p, c, zone, ctx)
        && !lacks_targets(g, p, spell_face(g, c, ctx), ctx)
        && !crate::ai::guards::kills_caster(g, p, c, |h| cast_card(h, p, c, zone, ctx.clone())))
}

/// what a card's targets are read from as it is cast: an adventure's spell is the face that goes on the stack (CR
/// 715.3b); the halves of a split card are read from the card, by its chosen mode
fn spell_face(g: &Game, c: CardId, ctx: &Ctx) -> CardId {
    if g.db.get(c).perm { crate::impls::faces::cast_as(g, c, ctx) } else { c }
}

/// an Aura spell that targets its host, with none chosen and none to choose: it cannot be cast (CR 601.2c)
fn hostless_aura(g: &Game, p: PlayerId, c: CardId, zone: Sym, ctx: &Ctx) -> bool {
    let Some(spec) = crate::impls::common::cast_target_spec(g, c) else { return false };
    zone != "copy"
        && ctx.target.is_none()
        && match crate::human::is_human(g, p) {
            true => crate::impls::common::cast_hosts(g, p, c, spec).is_empty(),
            false => crate::impls::common::ai_cast_host(g, p, c, spec).is_none(),
        }
}

/// p casts c, which still lies where an effect or a permission holds it, or is still to be paid for. `from` is the zone
/// it really lies in ("hand", "lib", "exile", "gy", "their_hand"); `zone` is what `cast_card` is given ("hand" for a
/// card lent to p through its hand). Whether anything forbids the cast is asked first, then c's questions and targets,
/// then the whole cast is tried out, `take` included, and only then does `take` run: c out of where it lies and whatever
/// the cast costs; false from it: it could not. `NotCast`: nothing moved or paid. `Countered` and `Resolved`: c was
/// taken and cast, and lies where the stack put it
pub fn cast_held(
    g: &mut Game,
    p: PlayerId,
    c: CardId,
    zone: Sym,
    from: &str,
    ctx: Ctx,
    take: impl Fn(&mut Game) -> Res<bool>,
) -> Res<CastOutcome> {
    let mut ctx = ctx;
    if !cast_allowed(g, p, c, from)
        || zone != "copy" && !crate::impls::vivi_cards::free_choices(g, p, c, zone, &mut ctx)?
    {
        return Ok(CastOutcome::NotCast);
    }
    // (a cast from exile is for nothing or for another cost, never overloaded as well, CR 118.9a: it needs its target.
    // Asked before the card is taken; a free cast that does not come this way is asked in `cast_card_inner`)
    let dry = from == "exile" && !ctx.overload && crate::engine::required::overload_target_missing(g, p, c);
    if dry || hostless_aura(g, p, c, zone, &ctx) || lacks_targets(g, p, spell_face(g, c, &ctx), &ctx) {
        return Ok(CastOutcome::NotCast);
    }
    ctx.lent = from != "hand";
    let go = |h: &mut Game| -> Res<CastOutcome> {
        clear_mana_record(h); // what is spent from here on is spent on this spell
        if !take(h)? {
            return Ok(CastOutcome::NotCast);
        }
        h.cleared = Some(c); // tried out here: `cast_card` does not try it again
        cast_outcome(h, p, c, zone, ctx.clone())
    };
    if zone != "copy" && crate::ai::guards::kills_caster(g, p, c, |h| go(h).map(CastOutcome::resolved)) {
        return Ok(CastOutcome::NotCast);
    }
    go(g)
}

/// p casts card c (already paid for) from zone ('hand', 'gy', 'cmd', 'escape', 'mgy', 'lib'). It goes on the stack;
/// true if it resolved. Python's `cast_card`.
/// p casts c from `zone`: its triggers, the responses and its resolution. True: it resolved for p. False: it was countered
/// or not cast, or a response took it (Commandeer: it resolved for someone else), so card code that carries part of the
/// effect out afterwards does nothing for p.
pub fn cast_card(g: &mut Game, p: PlayerId, c: CardId, zone: Sym, ctx: Ctx) -> Res<bool> {
    Ok(cast_outcome(g, p, c, zone, ctx)?.resolved())
}

/// c was not cast. A card its caller already took out of its zone stays exiled (a copy is no card: CR 707.10a), and
/// what the payment spent is not the next spell's
fn not_cast(g: &mut Game, p: PlayerId, c: CardId, zone: Sym, ctx: &Ctx) {
    let _ = (std::mem::take(&mut g.mana_spent), std::mem::take(&mut g.mana_colored));
    let _ = std::mem::take(&mut g.treasure_paid);
    if !matches!(zone, "hand" | "gy" | "mgy" | "escape" | "cmd" | "copy") {
        g.player_mut(ctx.owner.unwrap_or(p)).exile.push(c);
    }
}

pub(crate) fn cast_outcome(g: &mut Game, p: PlayerId, c: CardId, zone: Sym, ctx: Ctx) -> Res<CastOutcome> {
    // a spell cast by a card's effect with its questions unanswered (modes, targets ...): they are answered now
    let mut ctx = ctx;
    // (the AI's own casting code has tried this one out already: not twice)
    let tried = g.cleared.take() == Some(c);
    let refused = zone != "copy"
        && (!crate::impls::vivi_cards::free_choices(g, p, c, zone, &mut ctx)?
            || !tried && crate::ai::guards::kills_caster_paid(g, p, c, |h| cast_card(h, p, c, zone, ctx.clone())));
    if refused {
        not_cast(g, p, c, zone, &ctx);
        return Ok(CastOutcome::NotCast);
    }
    // Payment has finished. Responses, triggers and resolution pay their own costs.
    let spending = g.player_mut(p).pool.spending.take();
    let paying = g.pay_for.take();
    g.cast_depth += 1;
    let result = cast_card_inner(g, p, c, zone, ctx);
    g.cast_depth = g.cast_depth.saturating_sub(1);
    g.player_mut(p).pool.spending = spending;
    g.pay_for = paying;
    result
}

fn cast_card_inner(g: &mut Game, p: PlayerId, c: CardId, zone: Sym, ctx: Ctx) -> Res<CastOutcome> {
    g.tick()?;
    // the spell on the stack: one half of a split card, an adventure, else the card itself
    let mut spell = crate::impls::faces::cast_as(g, c, &ctx);
    watch_cast(g, p, c, spell);
    if forbidden(g, p, c, spell, zone) {
        // the backstop: whoever pays for the cast asks `castable` first, and a card's own play is asked about before
        // it pays (`ai::guards::locked_as_made`)
        not_cast(g, p, c, zone, &ctx);
        return Ok(CastOutcome::NotCast);
    }
    crate::impls::t12_brago_meren::note_cast(g, c, zone); // --- Tiers 1/2 (brago-meren): Twilight Diviner's record
    if g.db.get(c).has_kw("split second") {
        g.locks_used = true; // from now on `castable` looks at the stack for it
    }
    let mut ctx = ctx;
    let stamp = g.turn_stamp();
    ctx.hasty = g.haste_cast.take_if(|x| *x == (c, stamp)).is_some();
    if let Some(spec) = crate::impls::common::cast_target_spec(g, c)
        && zone != "copy"
        && ctx.target.is_none()
    {
        // an Aura whose host is a target (Power Artifact) reaching here with no target chosen (a free cast, or one by card
        // code that did not ask): choose it now, before anything leaves its zone; with none the card is not cast. (A target
        // that was chosen and is gone by now, an artifact that paid for the spell, is not chosen again: the spell goes on
        // the stack with it and fizzles as it resolves.)
        ctx.target = if crate::human::is_human(g, p) {
            crate::human::choices::aura_cast_target(g, p, c, spec, false)?
        } else {
            crate::impls::common::ai_cast_host(g, p, c, spec)
        };
        if ctx.target.is_none() {
            not_cast(g, p, c, zone, &ctx);
            return Ok(CastOutcome::NotCast);
        }
    }
    if zone != "copy" || !ctx.announced {
        if lacks_targets(g, p, spell_face(g, c, &ctx), &ctx) {
            not_cast(g, p, c, zone, &ctx); // CR 601.2c, whatever permits the cast
            return Ok(CastOutcome::NotCast);
        }
        if !ctx.overload && g.mana_spent == 0 && crate::engine::required::overload_target_missing(g, p, c) {
            not_cast(g, p, c, zone, &ctx); // (cast for nothing it can't be overloaded, CR 118.9a: it needs its target)
            return Ok(CastOutcome::NotCast);
        }
        // (CR 702.102a: only a card cast from the hand is fused, not an exiled one held there or lent to it)
        let from_hand = zone == "hand" && !ctx.lent && !crate::engine::zones::held_from_exile(g, p, c);
        announce(g, p, c, &mut ctx, from_hand)?;
        // (what was announced may name the other half of a split card)
        let now = crate::impls::faces::cast_as(g, c, &ctx);
        if now != spell {
            spell = now;
            if forbidden(g, p, c, spell, zone) {
                not_cast(g, p, c, zone, &ctx);
                return Ok(CastOutcome::NotCast);
            }
        }
    }
    let typed = right_kind(g, p, spell_face(g, c, &ctx), &ctx); // asked again as it resolves
    if zone != "gy" && zone != "copy" {
        crate::impls::snapcaster::forget(g, p, c); // a card cast from another zone is a new object: no flashback from a mark
    }
    // what the payment spent (altcost.rs and mana::pay keep the record); a free cast spent nothing
    ctx.mana_spent = std::mem::take(&mut g.mana_spent);
    ctx.mana_colored = std::mem::take(&mut g.mana_colored);
    // an AI cast by card code that paid `cost_of` (an {X}{X} permanent is priced at the AI's X, `CardImpl::auto_x`) and
    // recorded no X: it is the X that was priced (a cast for nothing has X = 0, 107.3b)
    if let Some((pc, x)) = g.priced_x.take()
        && pc == c
        && ctx.x == 0
        && ctx.mana_spent > 0
        && !crate::engine::mana::x_free(g, p, c)
    {
        ctx.x = x;
    }
    match zone {
        "hand" => {
            let pl = g.player_mut(p);
            let Some(i) = pl.hand.iter().position(|&x| x == c) else { return Ok(CastOutcome::NotCast) }; // paying moved it
            pl.hand.remove(i);
        }
        "gy" | "escape" | "mgy" => {
            let st = g.turn_stamp();
            let pl = g.player_mut(p);
            if let Some(i) = pl.gy.iter().position(|&x| x == c) {
                pl.gy.remove(i);
                pl.gy_left = Some(st); // Living History
            }
            if zone == "mgy"
                && let Some(t) = ctx.muld_type
            {
                cardcode::muld_mark(g, p, t)?; // cast from the graveyard by permission (Muldrotha)
            }
        }
        "cmd" => {
            if &*g.db.get(c).name == "Liesa, Shroud of Dusk" && g.player(p).tax_of(c) > 0 {
                let tax = g.player(p).tax_of(c) as i32;
                lose_life(g, p, tax, Some(p), "other", None)?;
            }
            let pl = g.player_mut(p);
            pl.set_cmd_zone(c, false);
            pl.add_tax(c);
        }
        _ => {} // 'lib': Bolas's Citadel, already off the top of the library
    }
    // Casting is the commit point: failed payments and cancelled choices never get here.
    if let Some(src) = ctx.rivaz_permission {
        let st = g.turn_stamp();
        g.perm_mut(src).data.set(DataKey::T45Dragon, Val::Stamp(st));
    }
    // --- gycast: a once-each-turn graveyard permission (Lurrus) is used by the cast; a countered spell still used it
    crate::engine::gycast::spend(g, &ctx);
    if (g.player(p).agent_ids.contains(&c) || g.player(p).stolen.contains_key(&c)) && !g.player(p).hand.contains(&c) {
        // (`stolen` alone: Ragavan's card, cast with ordinary mana)
        // the card taken from an opponent is cast: other copies cost as usual
        g.player_mut(p).agent_ids.retain(|&x| x != c);
        if let Some(owner) = g.player_mut(p).stolen.swap_remove(&c)
            && owner != p
        {
            ctx.owner = Some(owner); // Gonti, Hostage Taker: still theirs
        }
    }
    if zone == "hand" {
        // an exiled card held in the hand (impulse, Prosper ...) is the copy cast: its mark is used up, and it counts as
        // cast from exile (before `on_cast`: Prosper's Treasure)
        played_from_hand(g, p, c);
    }
    if spell == c {
        crate::impls::faces::leave_adventure(g, p, c); // the card itself is cast: it left the adventure
    }
    let c = spell;
    let card = crate::impls::faces::real(g, c);
    let pl = g.player_mut(p);
    pl.spells_this_turn += 1;
    pl.stat("spells_cast", 1);
    pl.cast_names.insert(card);
    crate::glog!(
        g,
        "  {} casts {}{}",
        g.player(p).name,
        g.db.get(c).name,
        ctx.target.map_or(String::new(), |t| format!(" -> {} ({})", g.perm(t).name, g.player(g.perm(t).owner).name))
    );
    g.cast_treasure = Some((c, std::mem::take(&mut g.treasure_paid))); // Kalain: Treasure mana paid for this spell
    let prev = g.cur_cast.replace((c, ctx.clone(), zone)); // cast triggers see its targets and X
    // the item as it goes on the stack: it is there before its cast triggers, which go on above it (CR 601.2a, 601.2i)
    let (imp, aff) = spell_imp(g, p, c, &ctx);
    let item = StackItem {
        id: g.stack_pushes + 1,
        controller: p,
        card: Some(c),
        ctx: ctx.clone(),
        zone,
        imp,
        aff,
        generic: true,
        kind: StackKind::Spell,
        name: g.db.get(c).name.to_string(),
        passed: vec![],
        countered: false,
        countered_by: None,
    };
    let mark = g.trig_queue.len();
    let id = push_item(g, item);
    let sent = ctx.clone();
    let mut left: Option<StackItem> = None; // the item as it left the stack (countered, stolen, re-aimed)
    let r = (|| -> Res<Option<bool>> {
        let grants = crate::impls::t45_urdragon::rivaz_cast(g, p, card, zone)?;
        if let Some((_, current, _)) = g.cur_cast.as_mut() {
            current.rivaz_exile += grants;
        }
        ctx.rivaz_exile += grants;
        on_cast(g, p, c)?;
        crate::impls::card_models3::spell_targeted(g, &ctx)?; // --- card-models-3: becomes the target of a spell
        flush_since(g, mark)?; // (cast while another effect resolves: the cast's triggers don't wait for it)
        if g.over || !g.player(p).alive {
            return Ok(None);
        }
        if g.stack.iter().any(|x| x.id == id && x.countered) {
            return Ok(Some(false)); // answered while its cast triggers waited
        }
        let (imp, aff) = spell_imp(g, p, c, &ctx);
        let d = g.db.get(c);
        let jin_kind = d.types.has(Types::ARTIFACT) || d.instant || d.sorcery;
        let mut jin = false; // every opponent's Jin-Gitaxias that has not triggered this turn does now
        if jin_kind {
            for q in g.opps(p).collect::<Vec<_>>() {
                for src in sources(g, q, Tag::Jin) {
                    jin |= once_for(g, src, DataKey::Once2);
                }
            }
        }
        g.last_counter = None;
        let Some(item) = g.stack.iter_mut().find(|x| x.id == id) else { return Ok(Some(true)) };
        (item.imp, item.aff) = (imp, aff.clone());
        let item = item.clone();
        if jin && counterable(g, &item) {
            crate::glog!(g, "    Jin-Gitaxias counters {}", g.db.get(c).name);
            // where it goes (its owner's graveyard, exile after flashback, the command zone): below, as for any
            // countered spell. Moving it here too put a second copy in the graveyard.
            return Ok(Some(false));
        }
        // a permanent that counters a spell as it is cast (Vexing Bauble, Chalice of the Void, Void Mirror): the cast
        // and its triggers happened; the spell goes to its owner's graveyard like any countered spell
        if crate::engine::hooks::cast_countered(g, p, c, &ctx) && counterable(g, &item) {
            crate::glog!(g, "    {} is countered as it is cast", g.db.get(c).name);
            return Ok(Some(false));
        }
        let human_near = g.humans.any()
            && (g.players.iter().any(|q| q.id != p && crate::human::is_human(g, q.id))
                || crate::human::human::copy_window(g, p, Some(c))
                // a person's own Teferi's Protection with Necropotence to pay down (the Near-Death Experience line): they get
                // priority on it though its importance is 0 and no other seat is a person (`near_death::person_spell_window`)
                || (crate::human::is_human(g, p) && crate::impls::near_death::person_spell_window(g, p, &item)));
        let judged = crate::impls::cloud::judgment_watch(g, &ctx); // --- cloud-gaps: Judgment of Alexander in hand
        // (a spell that can't be countered keeps the window open: Mindbreak Trap still exiles it)
        let open = crate::engine::stack::trap_exilable(g, &item);
        let answered = imp > 0.0 || !aff.is_empty() || judged;
        if !(answered || human_near) || !open {
            return Ok(Some(true)); // nobody would answer it
        }
        if !answered {
            crate::engine::stack::only_people(g, id);
        }
        let done = window_pushed(g, p, id, false)?;
        let ok = !done.countered;
        left = Some(done);
        Ok(Some(ok))
    })();
    if let Some(i) = g.stack.iter().position(|x| x.id == id) {
        left = Some(g.stack.remove(i)); // no window of its own: it resolves (or was countered) as it is
    }
    let ctx_now = g.cur_cast.take().map(|x| x.1);
    g.cur_cast = prev;
    let Some(ok) = r? else { return Ok(CastOutcome::Countered) }; // cast, and the game or the caster ended
    let mut ctx = ctx_now.unwrap_or(ctx);
    // a response changed the spell: Misdirection re-aimed it, Commandeer / Sudden Substitution gave it a new controller
    // (it resolves under them, new targets chosen; the card still goes to its owner's zones: `ctx.owner`)
    let mut rp = p; // who resolves it
    let mut by = None;
    if let Some(f) = left {
        carry_targets(&mut ctx, &sent, &f.ctx);
        rp = f.controller;
        by = f.countered_by;
    }
    if !ok {
        crate::t6stats::flow_countered(g, p, c); // --- ai-flow
        g.last_counter = by.or(g.last_counter); // --- c1-t6-lines: keep the card the stack window named
        countered_to_zone(g, p, c, &zone, &ctx, by)?;
        return Ok(CastOutcome::Countered);
    }
    // CR 608.2b: a spell whose targets are all gone or illegal does not resolve
    if fizzles(g, rp, c, &ctx, typed) || all_lost(g, rp, c, &ctx) {
        crate::glog!(g, "    {} fizzles (its target is gone or no longer legal)", g.db.get(c).name);
        to_gy_or_exile(g, rp, c, &ctx, zone, false);
        crate::engine::stack::flush_gy_shuffles(g)?;
        return Ok(CastOutcome::Countered);
    }
    resolve(g, rp, c, &ctx, zone)?;
    check_state(g)?;
    // (taken by a response, it resolved for someone else: not for p)
    Ok(if rp == p { CastOutcome::Resolved } else { CastOutcome::Countered })
}

/// CR 601.2c: a spell of the ability language with one target takes it as it is cast, however it is cast. One whose
/// caster named it (or card code aimed) keeps that.
/// `from_hand`: a card cast from the hand, which alone may be fused
fn announce(g: &mut Game, p: PlayerId, c: CardId, ctx: &mut Ctx, from_hand: bool) -> Res {
    // the AI kicks when the kicked trigger has something worth taking (a person is asked: `human::specs`)
    if let Some(pips) = crate::engine::zones::kicked_only(g, c)
        && ctx.kicks == 0
        && !crate::human::is_human(g, p)
        && crate::engine::removal::etb_removal_ai(g, p, c).is_some()
        && crate::engine::mana::can_pay(g, p, 0, pips, false)
        && crate::engine::mana::pay(g, p, 0, pips, false)?
    {
        ctx.kicks = 1;
    }
    // card code's second targets ("up to one other", fuse)
    match &*g.db.get(c).name.clone() {
        crate::impls::galadriel::RETURN_TO_DUST => crate::impls::galadriel::dust_second(g, p, c, ctx)?,
        crate::impls::t3_aurelia::WEAR_TEAR if from_hand => crate::impls::t3_aurelia::fuse_second(g, p, c, ctx)?,
        _ => {}
    }
    // card code's spells with several targets or modes (`impls::slotted`)
    if ctx.counter.is_none() && crate::impls::slotted::announce(g, p, c, ctx)? {
        return Ok(());
    }
    // a spell that returns a card from its caster's graveyard: that card is its target
    if !ctx.announced
        && ctx.cards.is_empty()
        && let Some(cs) = crate::dsl::regrow_cands(g, p, c)
        && !cs.is_empty()
    {
        ctx.cards = vec![crate::dsl::regrow_choice(g, p, c, &cs)?];
    }
    // the two commands card code carries out: the AI's modes and targets (a person's are chosen in `human::modes`)
    if ctx.modes.is_none() && ctx.counter.is_none() && !crate::human::is_human(g, p) {
        crate::impls::t6_redirects::ai_command(g, p, c, ctx);
    }
    if ctx.modes.is_none() && ctx.mode.is_none() && ctx.counter.is_none() {
        ctx.modes = crate::dsl::cast_modes(g, p, c, ctx)?;
    }
    let slots = crate::dsl::spell_slots(g, c, ctx.modes.as_deref());
    if slots.len() > 1 {
        if !ctx.announced && ctx.slots.is_empty() {
            announce_each(g, p, c, &slots, ctx)?;
        }
        return Ok(());
    }
    if ctx.announced
        || ctx.target.is_some()
        || ctx.face.is_some()
        || ctx.counter.is_some()
        || !ctx.perms.is_empty()
        || !ctx.faces.is_empty()
        || !ctx.cards.is_empty()
    {
        return Ok(());
    }
    // a spell card code carries out: the AI's target (a person was asked: `legal::spell_targets`)
    if !ctx.overload && !crate::human::is_human(g, p) {
        let (target, face) = crate::impls::aimed::ai_pick(g, p, c, ctx.x);
        if target.is_some() || face.is_some() {
            (ctx.target, ctx.face, ctx.announced) = (target, face, true);
            return Ok(());
        }
    }
    let Some(slot) = crate::dsl::spell_slot(g, c, ctx.modes.as_deref()) else { return Ok(()) };
    (ctx.target, ctx.face) = if crate::human::is_human(g, p) {
        let name = g.db.get(c).name.to_string();
        let t = crate::human::choices::slot_target(g, p, &slot, None, Some(c), &name, None)?;
        t.unwrap_or_default()
    } else {
        crate::dsl::ai_slot_pick(g, p, &slot, ctx.x, None, Some(c))
    };
    ctx.announced = true;
    Ok(())
}

/// several targets, each taken as the spell is cast (CR 601.2c): one the caster already named goes to the first that
/// takes it; a person chooses the others, the AI picks them
fn announce_each(g: &mut Game, p: PlayerId, c: CardId, slots: &[crate::dsl::Slot], ctx: &mut Ctx) -> Res {
    let (mut pre, mut face) = (ctx.target, ctx.face);
    let mut picks = vec![];
    for s in slots {
        let named = if pre.is_some_and(|m| crate::dsl::slot_takes(g, p, s, m, None, Some(c))) {
            Some((pre.take(), None))
        } else {
            face.filter(|&q| crate::dsl::slot_takes_player(g, p, s, q, None, Some(c))).map(|_| (None, face.take()))
        };
        picks.push(match named {
            Some(t) => t,
            None if crate::human::is_human(g, p) => {
                let name = g.db.get(c).name.to_string();
                crate::human::choices::slot_target(g, p, s, None, Some(c), &name, None)?.unwrap_or_default()
            }
            None => crate::dsl::ai_slot_pick(g, p, s, ctx.x, None, Some(c)),
        });
    }
    set_targets(ctx, picks);
    Ok(())
}

/// record several targets on the cast: each in the list its kind is read from, and by slot
pub(crate) fn set_targets(ctx: &mut Ctx, picks: Vec<(Option<PermId>, Option<PlayerId>)>) {
    let perms: Vec<PermId> = picks.iter().filter_map(|x| x.0).collect();
    let faces: Vec<PlayerId> = picks.iter().filter_map(|x| x.1).collect();
    ctx.target = perms.first().copied();
    ctx.face = faces.first().copied();
    ctx.perms = perms.into_iter().skip(1).filter(|m| Some(*m) != ctx.target).collect();
    ctx.faces = faces.into_iter().skip(1).filter(|q| Some(*q) != ctx.face).collect();
    ctx.slots = picks;
    ctx.announced = true;
}

/// is `t`, a permanent spell `c` was aimed at, still one `p` may target: on the battlefield, not phased out, and no
/// hexproof, shroud or protection that stops it (CR 608.2b)
pub fn still_targetable(g: &Game, p: PlayerId, c: CardId, t: PermId) -> bool {
    crate::engine::values::may_target(g, p, g.db.get(c).colors, t)
}

/// c is a removal Aura (Arrest, Kenrith's Transformation) and the target it was cast at may no longer be taken: it
/// does not look for another
fn aura_target_lost(g: &Game, p: PlayerId, c: CardId, ctx: &Ctx) -> bool {
    g.db.get(c).tags.str(Tag::Rem).is_some_and(crate::engine::zones::rem_is_static)
        && ctx.target.is_some_and(|t| !g.perm(t).on_bf || !still_targetable(g, p, c, t))
}

/// does `c`'s kind of target take `t` (`legal::spell_targets`: its type, colour, mana value ...). A spell with modes
/// is not read: its kind is its mode's
fn right_kind(g: &Game, p: PlayerId, c: CardId, ctx: &Ctx) -> bool {
    ctx.mode.is_none()
        && ctx.target.is_some_and(|t| {
            crate::human::legal::spell_targets(g, p, c).is_some_and(|ts| ts.contains(&crate::human::Target::Perm(t)))
        })
}

/// an instant or sorcery all of whose targets are permanents that are gone or illegal. `typed`: its one target was of
/// the right kind as it was aimed, so it must still be
fn fizzles(g: &Game, p: PlayerId, c: CardId, ctx: &Ctx, typed: bool) -> bool {
    if g.db.get(c).perm || ctx.face.is_some() || !ctx.faces.is_empty() || !ctx.cards.is_empty() || ctx.counter.is_some()
    {
        return false;
    }
    let gone = |t: PermId| !still_targetable(g, p, c, t);
    if !ctx.slots.is_empty() {
        return false; // (players too: asked below, `all_lost`)
    }
    if !ctx.perms.is_empty() {
        return ctx.perms.iter().all(|&t| gone(t));
    }
    ctx.target.is_some_and(|t| {
        crate::human::legal::spell_targets(g, p, c).is_some() && (gone(t) || typed && !right_kind(g, p, c, ctx))
    })
}

/// a spell with several targets all of which are illegal by now does nothing (CR 608.2b)
fn all_lost(g: &Game, p: PlayerId, c: CardId, ctx: &Ctx) -> bool {
    if crate::impls::slotted::has(g, c) {
        return crate::impls::slotted::all_lost(g, p, c, ctx);
    }
    // its target was a card in its caster's graveyard, gone by now
    if let Some(&t) = ctx.cards.first()
        && let Some(cs) = crate::dsl::regrow_cands(g, p, c)
    {
        return !cs.contains(&t);
    }
    if ctx.slots.is_empty() || ctx.counter.is_some() {
        return false;
    }
    let slots = crate::dsl::spell_slots(g, c, ctx.modes.as_deref());
    let mut any = false;
    for (s, &(m, q)) in slots.iter().zip(&ctx.slots) {
        if m.is_some_and(|m| crate::dsl::slot_takes(g, p, s, m, None, Some(c)))
            || q.is_some_and(|q| crate::dsl::slot_takes_player(g, p, s, q, None, Some(c)))
        {
            return false;
        }
        any |= m.is_some() || q.is_some();
    }
    any
}

/// Forget what the last payment spent: mana paid for an ability is not mana spent on a spell cast by it (a free cast
/// that follows spent nothing)
pub fn clear_mana_record(g: &mut Game) {
    g.mana_spent = 0;
    g.mana_colored = Default::default();
}

/// Where a countered spell goes (cast from `zone` with `ctx`, countered by `by`, `p` its caster): its owner's graveyard, unless
/// it was cast from a graveyard or exiles itself (flashback), or the counter sends it elsewhere (exile, the library, the hand,
/// Desertion's controller), or the spell was cast under a permission that exiles it instead of reaching the graveyard (`gy_exile`,
/// which gives way to the counter's own destination). `cast_card` and card code that puts its own spell on the stack through
/// `stack::counter_window_by` both end a countered spell here.
pub fn countered_to_zone(g: &mut Game, p: PlayerId, c: CardId, zone: &str, ctx: &Ctx, by: Option<CardId>) -> Res {
    if zone == "copy" {
        return crate::engine::stack::flush_gy_shuffles(g); // a countered copy ceases to exist
    }
    let lt = by.map(|x| g.db.get(x));
    let o = gy_of(ctx, p); // its owner: a card cast from another player's deck goes back to their zones
    let c = crate::impls::faces::real(g, c); // the spell was countered; what moves is the card
    if g.player(o).is_commander(c) {
        // a countered commander that would go to the graveyard is put into it first (CR 903.9a), so its "put into a
        // graveyard from anywhere" trigger (Ulamog, the Infinite Gyre's) happens; to exile, hand or library (903.9b) it
        // goes to the command zone directly
        let to_gy = countered_to_gy(g, zone, ctx, by);
        if to_gy {
            crate::engine::zones::gy_arrival(g, o, c, false);
        }
        g.player_mut(o).set_cmd_zone(c, true);
    } else if zone == "gy" || ctx.exile_after {
        g.player_mut(o).exile.push(c);
    } else if lt.is_some_and(|x| x.tag(Tag::Lapse)) {
        // Sudden Setback: its owner chooses the top or the bottom (bulk_blue.rs); Lapse of Certainty: the top
        let choose = lt.is_some_and(|x| &*x.name == "Sudden Setback");
        crate::impls::bulk_blue::spell_to_library(g, o, c, choose)?;
    } else if lt.is_some_and(returns_to_hand) {
        g.player_mut(o).hand.push(c); // Fatehold Charm, Hullbreaker Horror: back to its owner's hand
    } else if g.bounced_spell {
        g.bounced_spell = false;
        g.player_mut(o).hand.push(c);
    } else if let Some(q) = ctx.desert_to.filter(|&q| g.player(q).alive) {
        enter(g, q, c, Enter { orig: Some(o), ..Enter::default() })?; // Desertion
        crate::glog!(g, "    {} enters under {}'s control (Desertion)", g.db.get(c).name, g.player(q).name);
    } else if lt.is_some_and(|x| x.tag(Tag::Ctrexile) || x.tag(Tag::Fon)) {
        g.player_mut(o).exile.push(c); // Dissipate; Force of Negation ("exile it instead")
    } else if ctx.gy_exile {
        g.player_mut(o).exile.push(c); // --- gycast: "if that spell would be put into your graveyard, exile it instead"
    } else {
        put_in_gy(g, o, c); // (a Colossus is shuffled into the library; a Kozilek queues its shuffle trigger)
    }
    crate::engine::stack::flush_gy_shuffles(g)?; // what the graveyard arrival queued goes on the stack now
    Ok(())
}

/// Flashback (the card): recast the best affordable instant/sorcery from your graveyard
pub fn flashback_grant(g: &mut Game, p: PlayerId) -> Res {
    if crate::human::is_human(g, p) && crate::human::cards::flashback_target(g, p)? {
        return Ok(());
    }
    let cs: Vec<CardId> = g
        .player(p)
        .gy
        .iter()
        .copied()
        .filter(|&x| {
            let d = g.db.get(x);
            (d.instant || d.sorcery)
                && ![Tag::Ctr, Tag::Fbgrant, Tag::Rem, Tag::Wipe].iter().any(|&k| d.tag(k))
                && castable(g, p, x, "gy")
                && {
                    // the card's mana cost as the base of the pipeline (601.2f: taxes, Emet-Selch's reduction)
                    let w = crate::engine::mana::alternative_payment(g, p, x, d.generic, &d.pips);
                    crate::engine::mana::can_pay_spell_with_life(g, p, x, w.generic, &w.pips, false, w.life)
                }
        })
        .collect();
    let Some(x) = max_by(&cs, |c| {
        let d = g.db.get(c);
        d.tags.int(Tag::Draw).unwrap_or(0) as f64 * 100.0 + d.cmc as f64
    }) else {
        return Ok(());
    };
    let d = g.db.get(x);
    let (gn, pips) = (d.generic, d.pips.to_string());
    let mut ctx = Ctx::default();
    let paid = |h: &mut Game| {
        if !crate::engine::mana::pay_alternative(h, p, x, gn, &pips, 0)? {
            return Ok(false);
        }
        cast_card(h, p, x, "gy", Ctx::default())
    };
    // nothing is paid for a card that is then not cast
    if !crate::impls::vivi_cards::free_choices(g, p, x, "gy", &mut ctx)?
        || crate::ai::guards::kills_caster(g, p, x, paid)
    {
        return Ok(());
    }
    if !crate::engine::mana::pay_alternative(g, p, x, gn, &pips, 0)? {
        return Ok(());
    }
    cast_card(g, p, x, "gy", ctx)?;
    Ok(())
}

/// does this card take the spell it stops back to its owner's hand (Remand, Venser, Hullbreaker Horror)
pub(crate) fn returns_to_hand(d: &crate::cards::CardDef) -> bool {
    matches!(&*d.name, "Venser, Shaper Savant" | "Hullbreaker Horror") || d.tag(Tag::Remand)
}

/// Does a countered spell (cast from `zone`, with `ctx`, countered by `by`) go to its owner's graveyard? Not when it was
/// cast from a graveyard or exiles itself (flashback), or the counter sends it elsewhere: exile (Dissipate, Force of
/// Negation), the library (Lapse of Certainty), the hand (Remand, a bounced spell) or Desertion's controller. A land is
/// never put there. The live path and the look-ahead (`stack::settle_stack`) share it.
pub fn countered_to_gy(g: &Game, zone: &str, ctx: &Ctx, by: Option<CardId>) -> bool {
    let lt = by.map(|x| g.db.get(x));
    !(zone == "gy"
        || zone == "copy"
        || ctx.exile_after
        || lt.is_some_and(|x| x.tag(Tag::Lapse))
        || lt.is_some_and(returns_to_hand)
        || g.bounced_spell
        || ctx.desert_to.is_some_and(|q| g.player(q).alive)
        || lt.is_some_and(|x| x.tag(Tag::Ctrexile) || x.tag(Tag::Fon))
        || ctx.gy_exile) // --- gycast: exiled instead of reaching the graveyard
}

/// spell c resolves; the abilities it triggers go on the stack once it has finished
pub fn resolve(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx, zone: Sym) -> Res {
    g.resolving += 1;
    let flow_prev = g.player(p).flow_src; // --- ai-flow: the spell's draws are its own
    crate::t6stats::flow_source(g, p, Some(c));
    let dmg_src = g.damage_src.take(); // the spell is the source of its damage, not a permanent
    // A permanent's enter trigger targets independently of the spell that made it. Only an Aura
    // (including a bestow host) targets as a permanent spell; its unpaid ward counters that spell.
    let d = g.db.get(c);
    let mut targets = vec![];
    if !d.perm || d.has_subtype("aura") || ctx.host.is_some() {
        targets.extend(ctx.perms.iter().copied());
        targets.extend(ctx.target);
        targets.extend(ctx.host);
    }
    let mut countered = true;
    let r = crate::engine::damage::targeted(g, p, &targets, |g| {
        countered = false;
        resolve_inner(g, p, c, ctx, zone)
    });
    g.damage_src = dmg_src;
    if countered && r.is_ok() {
        to_gy_or_exile(g, p, c, ctx, zone, false);
    }
    crate::t6stats::flow_source(g, p, flow_prev);
    g.resolving -= 1;
    r?;
    if g.resolving == 0 && !g.trig_queue.is_empty() {
        crate::engine::stack::flush_triggers(g)?;
    }
    if g.resolving == 0 {
        g.cast_treasure = None; // Kalain has seen the Treasure mana paid for this spell
    }
    Ok(())
}

/// where a resolved spell goes
fn to_gy_or_exile(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx, zone: Sym, exile: bool) {
    if zone == "copy" {
        return; // copies move no card
    }
    let exile = exile || crate::impls::t0_stella::foundry_exiles(g, p, c); // Forger's Foundry
    let o = gy_of(ctx, p);
    let c = crate::impls::faces::real(g, c);
    if zone == "gy" || ctx.exile_after || ctx.gy_exile || exile {
        g.player_mut(o).exile.push(c);
    } else {
        g.player_mut(o).gy.push(c);
    }
}

fn resolve_inner(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx, zone: Sym) -> Res {
    let from_gy_ctx;
    let ctx = if zone == "gy" && !ctx.from_gy {
        from_gy_ctx = Ctx { from_gy: true, ..ctx.clone() };
        &from_gy_ctx
    } else {
        ctx
    };
    // card code's spells with several targets or modes: the illegal targets are left out (CR 608.2b)
    let slotted_ctx = crate::impls::slotted::resolving(g, p, c, ctx)?;
    let ctx = slotted_ctx.as_ref().unwrap_or(ctx);
    // a person's Teferi's Protection (practice mode): the engine's effect (the AI casts it through its own code);
    // "Exile Teferi's Protection"
    // (one taken from its caster, "copy", protects whoever took it and moves no card: its caster's code exiled it)
    if &*g.db.get(c).name == crate::engine::zones::TEFERIS_PROTECTION
        && (zone == "copy" || crate::human::is_human(g, p))
    {
        crate::engine::zones::teferis_protection(g, p);
        g.player_mut(p).stat("protection_used", 1);
        if zone != "copy" {
            g.player_mut(ctx.owner.unwrap_or(p)).exile.push(c);
        }
        return Ok(());
    }
    // a person's Mystic Confluence cast with no counter mode (practice mode): the modes they chose
    if &*g.db.get(c).name == crate::human::confluence::NAME
        && crate::human::is_human(g, p)
        && let Some((_, _, draws)) = g.confluence.take()
    {
        let bounce: Vec<PermId> = ctx.slots.iter().filter_map(|x| x.0).collect();
        crate::human::confluence::resolve_rest(g, p, &bounce, draws)?;
        to_gy_or_exile(g, p, c, ctx, zone, false);
        return Ok(());
    }
    // a person's Demonic Consultation / Tainted Pact / Grapeshot (practice mode): their choices as it resolves
    if !g.db.get(c).perm && crate::human::is_human(g, p) && crate::human::thanos::resolve_spell(g, p, c, ctx)? {
        to_gy_or_exile(g, p, c, ctx, zone, false);
        return Ok(());
    }
    // a person's Slip Out the Back (practice mode; the AI plays it through its protection code)
    if !g.db.get(c).perm && crate::human::is_human(g, p) && crate::human::gaps_a::resolve_spell(g, p, c, ctx)? {
        to_gy_or_exile(g, p, c, ctx, zone, false);
        return Ok(());
    }
    // a person's Aetherize, Constant Mists, Razorgrass Ambush ... (the AI plays them through hooks of their own)
    if !g.db.get(c).perm
        && crate::human::is_human(g, p)
        && let Some(back) = crate::human::defense::resolve_spell(g, p, c, ctx)?
    {
        if back && zone != "copy" {
            g.player_mut(p).hand.push(c); // bought back
        } else {
            to_gy_or_exile(g, p, c, ctx, zone, false);
        }
        return Ok(());
    }
    // a person's Akroma's Will / Winds of Abandon / Galadriel's Dismissal: the modes and targets they chose as they cast
    if !g.db.get(c).perm && crate::human::is_human(g, p) && crate::human::cloud::resolve_spell(g, p, c, ctx)? {
        to_gy_or_exile(g, p, c, ctx, zone, false);
        return Ok(());
    }
    let d = g.db.get(c);
    let t = d.tags.clone();
    let (perm, has_dsl) = (d.perm, d.has_dsl());
    if !perm && let Some(f) = g.registry.get(c).and_then(|i| i.resolve) {
        // hand-written spell (returns where it goes)
        let dest = f(g, p, c, ctx)?;
        // "shuffle it into its owner's library" (Green Sun's Zenith), unless it was to be exiled instead (cast from a
        // graveyard)
        let shuffles = dest == "shuffle" && zone != "gy" && !ctx.exile_after && !ctx.gy_exile;
        if dest == "adventure" && zone != "copy" {
            crate::impls::faces::to_adventure(g, p, c, ctx, zone);
        } else if shuffles && zone != "copy" && !crate::impls::t0_stella::foundry_exiles(g, p, c) {
            let o = gy_of(ctx, p);
            g.player_mut(o).library.push(c);
            crate::engine::tutors::shuffle_only(g, o);
        } else if dest != "handled" && zone != "copy" {
            to_gy_or_exile(g, p, c, ctx, zone, dest == "exile");
        }
        return Ok(());
    }
    if !perm
        && &*d.name == "Dark Endurance"
        && let Some(t) = ctx.target.filter(|&t| g.perm(t).on_bf)
    {
        // a person chose its target as they cast it (the AI casts it through `endurance_protect`, never here)
        crate::impls::tymna_cards::endurance_apply(g, t);
    }
    if has_dsl && !perm {
        crate::dsl::resolve_spell(g, p, c, ctx)?; // interpreter-driven instant / sorcery
        to_gy_or_exile(g, p, c, ctx, zone, false);
        return Ok(());
    }
    if perm && zone == "copy" {
        return enter_permanent_copy(g, p, c, ctx); // a copy of a permanent spell becomes a token, with its X
    }
    if perm
        && (crate::impls::common::cast_target_spec(g, c)
            .is_some_and(|spec| !crate::impls::common::cast_target_legal(g, p, c, spec, ctx.target))
            || aura_target_lost(g, p, c, ctx))
    {
        // CR 608.2b: an Aura spell whose target is gone or no longer legal (destroyed, bounced, phased out, hexproof,
        // no longer an artifact, protected) does not resolve: it is put into its owner's graveyard and never enters, so
        // nothing enters, leaves or counts as having left
        crate::glog!(g, "    {} fizzles (its target is gone or no longer legal)", g.db.get(c).name);
        to_gy_or_exile(g, p, c, ctx, zone, false);
        return Ok(());
    }
    if perm {
        if t.has(Tag::Moxd) {
            // Mox Diamond: discard a land card instead, or it goes to the graveyard
            if !mox_discard(g, p)? {
                g.player_mut(gy_of(ctx, p)).gy.push(c);
                crate::glog!(g, "    Mox Diamond goes to the graveyard (no land card discarded)");
                return Ok(());
            }
        }
        if g.attach_to.is_some() && ctx.target.is_some() {
            g.attach_to = ctx.target; // an Aura its card code casts onto a permanent: where it is aimed now
        }
        let prev = std::mem::replace(&mut g.cast_target, ctx.target); // an Aura's target, chosen as cast
        let r = enter(
            g,
            p,
            c,
            Enter {
                was_cast: true,
                orig: ctx.owner,
                rivaz_exile: ctx.rivaz_exile,
                x: ctx.x,
                kicked: ctx.kicks > 0,
                finality: ctx.finality,
                ..Enter::default()
            },
        );
        g.cast_target = prev;
        let m = r?;
        // Arena of Glory: mana of its exert paid for this creature spell
        if ctx.hasty && zone != "copy" && g.db.get(c).creature {
            crate::impls::partials::eot_kw(g, m, "haste");
        }
        if g.player(ctx.owner.unwrap_or(p)).is_commander(c) {
            g.perm_mut(m).is_cmd = true;
            let turns = g.player(p).turns;
            g.player_mut(p).milestone.entry("cmd_cast").or_insert(turns); // reports: the commander resolved
        }
        if let Some(n) = t.int(Tag::Lr) {
            land_ramp(g, p, n.max(0) as u32, t.has(Tag::Lrt))?;
        }
        return Ok(());
    }
    if let Some(n) = t.int(Tag::Draw) {
        let n = if zone == "gy" { t.int(Tag::Fbdraw).unwrap_or(n) } else { n };
        // practice mode: Deep Analysis says "target player draws two cards": the person picks the player
        let who = if crate::human::is_human(g, p) && &*g.db.get(c).name == "Deep Analysis" {
            let ps: Vec<PlayerId> = g
                .players
                .iter()
                .filter(|q| crate::engine::values::may_target_player(g, p, q.id, g.db.get(c).colors))
                .map(|q| q.id)
                .collect();
            let labels: Vec<String> = ps
                .iter()
                .map(|&q| crate::human::legal::describe_target(g, p, crate::human::Target::Player(q)))
                .collect();
            ps[crate::human::choices::choose_one(
                g,
                p,
                "target",
                "Deep Analysis: which player draws two cards?",
                &labels,
            )?]
        } else {
            p
        };
        draw(g, who, n.max(0) as u32, false)?;
    }
    if let Some(n) = t.int(Tag::Treas) {
        add_treasure(g, p, n)?;
    }
    if let Some(n) = t.int(Tag::Lr) {
        land_ramp_and_hand(g, p, n.max(0) as u32, t.has(Tag::Lrt), u32::from(t.has(Tag::Lh)))?;
    }
    if t.has(Tag::Ringtempt) {
        cardcode::ring_tempt(g, p)?; // Ringsight: the Ring tempts you first
    }
    if let Some(k) = t.str(Tag::Tut) {
        let by = g.db.get(c).name.to_string();
        let k = crate::ai::decks::tut_kind(g, p, k); // Ringsight: after the tempt, so the Ring-bearer counts
        if t.has(Tag::Top) {
            tutor_to_top(g, p, &k, 0, &by)?; // Mystical Tutor: on top of the library
        } else {
            tutor(g, p, &k, &by)?;
        }
    }
    if t.has(Tag::Gifts) {
        pile_tutor(g, p, 4, 2)?; // Gifts Ungiven: four cards, opponent puts two in the graveyard
    }
    if t.has(Tag::Intuition) {
        pile_tutor(g, p, 3, 1)?; // Intuition: three cards, opponent picks the one you keep
    }
    if t.has(Tag::Jeska) {
        jeskas_will(g, p)?;
    }
    if t.has(Tag::Explore) {
        g.player_mut(p).extra_land_now += 1;
    }
    if t.has(Tag::Loam) {
        let mut ls: Vec<CardId> = g.player(p).gy.iter().copied().filter(|&x| g.db.get(x).land).collect();
        ls.sort_by_key(|&x| std::cmp::Reverse(g.db.get(x).tags.str(Tag::C).map_or(0, |s| s.chars().count())));
        for x in ls.into_iter().take(3) {
            let pl = g.player_mut(p);
            let i = pl.gy.iter().position(|&y| y == x).unwrap();
            pl.gy.remove(i);
            pl.hand.push(x);
        }
    }
    if t.has(Tag::Rishkar) {
        let cr: Vec<PermId> =
            g.player(p).perms.iter().copied().filter(|&m| g.is_creature(m) && !g.perm(m).phased).collect();
        let n = cr.iter().map(|&m| epow(g, m)).max().unwrap_or(0);
        draw(g, p, n.max(0) as u32, false)?;
        let free: Vec<CardId> = g
            .player(p)
            .hand
            .iter()
            .copied()
            .filter(|&x| {
                let d = g.db.get(x);
                !d.land && d.cmc <= 5 && ![Tag::Ctr, Tag::Rem, Tag::Wipe].iter().any(|&k| d.tag(k))
            })
            .collect();
        if let Some(x) = max_by(&free, |x| g.db.get(x).cmc as f64 * 1000.0 + card_worth(g, p, x, false)) {
            clear_mana_record(g);
            cast_card(g, p, x, "hand", Ctx::default())?;
        }
    }
    if t.has(Tag::Threedreams) {
        cardcode::tutor_auras(g, p, 3)?;
    }
    if t.has(Tag::Seal) {
        let by = g.db.get(c).name.to_string();
        tutor_to_top(g, p, "any", 2, &by)?; // Imperial Seal / Vampiric Tutor: card on top, lose 2 life
    }
    if t.has(Tag::Adnaus) {
        if crate::human::is_human(g, p) {
            crate::human::thanos::ad_nauseam(g, p)?; // the person decides after every card
        } else {
            ad_nauseam(g, p, None)?;
        }
    }
    if let Some(n) = t.int(Tag::Lose)
        && !ctx.paid_otherwise
    {
        lose_life(g, p, n, Some(p), "other", None)?;
    }
    if let Some(n) = t.int(Tag::Selfdmg) {
        lose_life_dealt(g, p, n, Some(p), "other", Some(true))?; // damage, not life loss (Orcish Cannonade)
    }
    if t.has(Tag::Discard1) {
        discard_worst(g, p, 1)?;
    }
    let rem = ctx.rem_kind.or_else(|| t.str(Tag::Rem).map(intern));
    if let Some(face) = ctx.face {
        if crate::engine::values::may_target_player(g, p, face, g.db.get(c).colors) {
            // Shalai: the burn has no legal target
            let n: i32 = rem.and_then(|k| k.strip_prefix("dmg")).and_then(|x| x.parse().ok()).unwrap_or(0);
            lose_life(g, face, n, Some(p), "burn", None)?;
        }
    } else if let (Some(kind), Some(tg)) = (rem, ctx.target) {
        apply_removal(g, Some(p), tg, kind, Some(c))?;
    }
    if let Some(w) = t.str(Tag::Wipe)
        && ctx.target.is_none()
        && ctx.face.is_none()
    {
        apply_wipe(g, p, intern(w), Some(c), ctx)?;
    }
    if let Some(f) = t.str(Tag::Fill) {
        ai::seph_fill_resolve(g, p, intern(f), ctx)?;
    }
    if t.has(Tag::Rean) {
        ai::seph_rean_resolve(g, p, c, ctx)?;
    }
    if t.has(Tag::Burn) {
        let opps = crate::engine::choice::target_opps(g, p);
        if let Some(q) = crate::engine::life::lowest_face(g, &opps) {
            let n = 5 + total_mana(g, p, false) as i32;
            lose_life(g, q, n, Some(p), "burn", None)?;
        }
    }
    if t.has(Tag::Tokx) {
        make_tokens(
            g,
            p,
            Tokens {
                warrior: t.has(Tag::Warrior),
                sick: false,
                lifelink: t.has(Tag::Toklife),
                ..Tokens::new(ctx.x.max(0) as u32, 1)
            },
        )?;
    }
    if t.has(Tag::Clue) {
        crate::engine::zones::make_artifact_tokens(g, p, "Clue", 1)?;
    }
    if let Some(spec) = t.str(Tag::Mktok) {
        // auto-tagged token spells  n:power:flying
        let mut parts: Vec<i32> = spec.split(':').map(|x| x.parse().unwrap_or(1)).collect();
        parts.resize(3, 0);
        make_tokens(g, p, Tokens { fly: parts[2] == 1, sick: false, ..Tokens::new(parts[0].max(0) as u32, parts[1]) })?;
    }
    if let Some(n) = t.int(Tag::Drainetb) {
        for q in g.opps(p).collect::<Vec<_>>() {
            lose_life(g, q, n, Some(p), "drain", None)?;
        }
    }
    if t.has(Tag::Edictetb) {
        for q in g.opps(p).collect::<Vec<_>>() {
            edict(g, q, false)?;
        }
    }
    if let Some(n) = t.int(Tag::Pumpall) {
        g.player_mut(p).pumpadd += n;
    }
    if t.has(Tag::Lh) && !t.has(Tag::Lr) {
        land_to_hand(g, p)?;
    }
    if t.has(Tag::Crackle) {
        crackle_damage(g, p, c, ctx)?;
    }
    if t.has(Tag::Drawcre) {
        // Shamanic Revelation
        let cr: Vec<PermId> =
            g.player(p).perms.iter().copied().filter(|&m| g.is_creature(m) && !g.perm(m).phased).collect();
        draw(g, p, cr.len() as u32, false)?;
        let big = cr.iter().filter(|&&m| epow(g, m) >= 4).count() as i32;
        gain(g, p, 4 * big)?;
    }
    if t.has(Tag::Stampede) {
        // Overwhelming Stampede: +X/+X, X = the greatest power
        let cr: Vec<PermId> = g.player(p).perms.iter().copied().filter(|&m| g.is_creature(m)).collect();
        if !cr.is_empty() {
            let x = cr.iter().map(|&m| epow(g, m)).max().unwrap();
            let pl = g.player_mut(p);
            pl.pumpadd += x;
            pl.trample = true;
        }
    }
    if t.has(Tag::Prolif1) {
        cardcode::proliferate_all(g, p)?;
    }
    if t.has(Tag::Unearth) {
        let cs: Vec<CardId> =
            g.player(p).gy.iter().copied().filter(|&x| g.db.get(x).creature && g.db.get(x).cmc <= 3).collect();
        let pick = if cs.is_empty() {
            None
        } else if crate::human::is_human(g, p) {
            let prompt = "Unearth: return which creature card (mana value 3 or less)?";
            Some(crate::human::choices::pick_cards(g, p, &cs, 1, prompt, "choose")?[0])
        } else {
            max_by(&cs, |x| {
                let d = g.db.get(x);
                d.tag(Tag::Bowmasters) as i32 as f64 * 5.0 + d.pow as f64 + ai::card_etb_value(g, p, x)
            })
        };
        if let Some(x) = pick {
            let pl = g.player_mut(p);
            let i = pl.gy.iter().position(|&y| y == x).unwrap();
            pl.gy.remove(i);
            enter(g, p, x, Enter::default())?;
        }
    }
    if t.has(Tag::Fbgrant) {
        flashback_grant(g, p)?;
    }
    if zone == "gy" && t.has(Tag::Fbnib) {
        // Nibelheim Aflame from the graveyard: discard your hand, draw four
        let hand = g.player(p).hand.clone();
        discard_cards(g, p, &hand)?;
        draw(g, p, 4, false)?;
    }
    if t.has(Tag::Yawg) {
        // Yawgmoth's Will: the graveyard as it is now can be played from
        let pl = g.player_mut(p);
        pl.yawg = true;
        pl.yawg_gy = pl.gy.clone();
    }
    if t.has(Tag::Mastery) {
        // Mizzix's Mastery: exile target instant/sorcery from your graveyard (each of them, overloaded); cast copies
        let mut pool: Vec<CardId> = g
            .player(p)
            .gy
            .iter()
            .copied()
            .filter(|&x| x != c && (g.db.get(x).instant || g.db.get(x).sorcery) && !g.db.get(x).tag(Tag::Ctr))
            .collect();
        if let Some(pick) = ctx.mastery_pick {
            // practice mode: the target chosen as it was cast
            pool.retain(|&x| x == pick);
            pool.truncate(1);
        } else if !ctx.overload {
            pool.sort_by(|&a, &b| card_worth(g, p, b, true).total_cmp(&card_worth(g, p, a, true)));
            pool.truncate(1);
        }
        for &x in &pool {
            let pl = g.player_mut(p);
            let i = pl.gy.iter().position(|&y| y == x).unwrap();
            pl.gy.remove(i);
            pl.exile.push(x);
        }
        if !pool.is_empty() {
            crate::glog!(g, "    Mizzix's Mastery casts copies of {} spell(s)", pool.len());
        }
        for x in pool {
            copy_spell(g, p, x, None, true)?;
            if g.over {
                return Ok(());
            }
        }
    }
    to_gy_or_exile(g, p, c, ctx, zone, false);
    Ok(())
}

/// Fresh targets for a copy of spell c ("you may choose new targets for the copy"): the best opposing permanent for
/// removal, the lowest life total for burn that kills nothing worthwhile.
pub fn spell_targets(g: &Game, p: PlayerId, c: CardId, ctx: Option<&Ctx>) -> Ctx {
    let t = &g.db.get(c).tags;
    let mut ctx = ctx.cloned().unwrap_or_default();
    // the two commands' copy keeps the modes and targets it was made with (new targets are optional, CR 707.10c)
    use crate::impls::t6_redirects::{CONFLUENCE, KOZILEK};
    if ctx.modes.is_some() && matches!(&*g.db.get(c).name, KOZILEK | CONFLUENCE) {
        return ctx;
    }
    // card code's spells with several targets or modes: the same modes, new targets where it has them (CR 707.10c)
    if crate::impls::slotted::copy_ai(g, p, c, &mut ctx) {
        return ctx;
    }
    // a spell that took none ("up to") has none to change
    if ctx.announced
        && ctx.target.is_none()
        && ctx.face.is_none()
        && ctx.perms.is_empty()
        && ctx.faces.is_empty()
        && ctx.slots.iter().all(|x| x.0.is_none() && x.1.is_none())
    {
        return ctx;
    }
    let (old, old_face) = (ctx.target, ctx.face);
    ctx.target = None;
    ctx.face = None;
    if &*g.db.get(c).name == "Overture" {
        ctx.face = crate::engine::values::target_opponents(g, p, g.db.get(c).colors)
            .into_iter()
            .max_by_key(|&q| g.player(q).library.len());
        return ctx;
    }
    let slots = crate::dsl::spell_slots(g, c, ctx.modes.as_deref());
    if slots.len() > 1 && (!t.has(Tag::Rem) || !ctx.slots.is_empty()) {
        let was = std::mem::take(&mut ctx.slots);
        let taken = ctx.announced;
        let picks = slots.iter().enumerate().map(|(i, s)| {
            let had = was.get(i).copied().unwrap_or_default();
            if taken && had == (None, None) {
                return had; // (left empty: it stays empty)
            }
            let (m, q) = crate::dsl::ai_slot_pick(g, p, s, ctx.x, None, Some(c));
            if m.is_some() || q.is_some() { (m, q) } else { had }
        });
        let picks = picks.collect();
        set_targets(&mut ctx, picks);
        return ctx;
    }
    ctx.slots.clear();
    if let Some(slot) = crate::dsl::spell_slot(g, c, ctx.modes.as_deref())
        && !t.has(Tag::Rem)
    {
        // "you may choose new targets for the copy": the AI's pick, the original's when it has none
        let (m, q) = crate::dsl::ai_slot_pick(g, p, &slot, ctx.x, None, Some(c));
        (ctx.target, ctx.face) = if m.is_some() || q.is_some() { (m, q) } else { (old, old_face) };
        ctx.announced = true;
    }
    // a spell card code aims as it is cast (`impls::aimed`): the AI's pick for the copy, the original's when it has none
    if !t.has(Tag::Rem) {
        let (m, q) = crate::impls::aimed::ai_pick(g, p, c, ctx.x);
        if m.is_some() || q.is_some() {
            (ctx.target, ctx.face, ctx.announced) = (m, q, true);
        } else if crate::impls::aimed::candidates(g, p, c).is_some() {
            (ctx.target, ctx.face, ctx.announced) = (old, old_face, true);
        }
    }
    if let Some(spec) = crate::impls::common::cast_target_spec(g, c) {
        // an Aura whose host is a target (Power Artifact): the copy keeps its target while it is legal, else one of p's own
        ctx.target = old
            .filter(|&t| crate::impls::common::cast_target_legal(g, p, c, spec, Some(t)))
            .or_else(|| crate::impls::common::ai_cast_host(g, p, c, spec));
    }
    if let Some(r) = t.str(Tag::Rem) {
        let kind = ctx.rem_kind.unwrap_or(r);
        let tg: Vec<PermId> = copy_legal_targets(g, p, kind, c, ctx.x)
            .into_iter()
            .filter(|&m| g.perm(m).owner != p && !ctx.perms.contains(&m))
            .filter(|&m| old.is_none_or(|o| crate::engine::removal::keeps_mode(g, c, o, m)))
            .collect();
        let best = max_by(&tg, |m| pval(g, m));
        let opps = crate::engine::values::target_opponents(g, p, g.db.get(c).colors);
        if let Some(b) = best
            && !(t.has(Tag::Face) && pval(g, b) < 3.0 && !opps.is_empty())
        {
            ctx.target = Some(b);
        } else if t.has(Tag::Face) && !opps.is_empty() {
            ctx.face = crate::engine::life::lowest_face(g, &opps);
        } else {
            (ctx.target, ctx.face) = (old, old_face); // choosing new targets is optional (CR 707.10c)
        }
    }
    ctx
}

/// A copy of a permanent spell c becomes a token under p's control (CR 707.10), with the spell's X. The copy is a
/// spell until it resolves: it goes on the stack, where it can be answered. A copy of an Aura spell whose host is a
/// target (Power Artifact) keeps the spell's target if it is still legal for p, else p may choose another (a person is
/// asked, the AI picks one of its own); with no legal target the copy ceases to exist.
fn copy_permanent_spell(g: &mut Game, p: PlayerId, c: CardId, ctx: Option<&Ctx>) -> Res {
    let mut ctx = ctx.cloned().unwrap_or_default();
    if let Some(spec) = crate::impls::common::cast_target_spec(g, c) {
        let kept = ctx.target.filter(|&t| crate::impls::common::cast_target_legal(g, p, c, spec, Some(t)));
        ctx.target = if crate::human::is_human(g, p) {
            crate::human::choices::aura_copy_target(g, p, c, spec, kept)?
        } else {
            kept.or_else(|| crate::impls::common::ai_cast_host(g, p, c, spec))
        };
        if ctx.target.is_none() {
            crate::glog!(g, "    the copy of {} has no legal target and ceases to exist", g.db.get(c).name);
            return Ok(());
        }
        crate::impls::card_models3::spell_targeted(g, &ctx)?;
    }
    let (imp, aff) = spell_imp(g, p, c, &ctx);
    let Some((who, ctx)) = copy_window_on_stack(g, p, c, ctx, imp, aff)? else { return Ok(()) };
    enter_permanent_copy(g, who, c, &ctx)
}

/// the permanent spell copy c resolves: a token, attached to the target an Aura copy has (if that is still legal)
pub fn enter_permanent_copy(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res {
    let spec = crate::impls::common::cast_target_spec(g, c);
    if spec.is_some_and(|s| !ctx.target.is_some_and(|t| crate::impls::common::cast_target_legal(g, p, c, s, Some(t))))
        || aura_target_lost(g, p, c, ctx)
    {
        crate::glog!(g, "    the copy of {} has no legal target and ceases to exist", g.db.get(c).name);
        return Ok(());
    }
    let prev = std::mem::replace(&mut g.aim_intent, ctx.aim);
    // (put onto the battlefield attached to the target: nothing is targeted twice)
    g.attach_to = spec.and(ctx.target);
    let aimed = std::mem::replace(&mut g.cast_target, ctx.target); // a removal Aura takes the spell's target
    let r = crate::engine::zones::enter_spell_copy(g, p, c, ctx.x, ctx.kicks > 0);
    g.cast_target = aimed;
    g.attach_to = None;
    g.aim_intent = prev;
    r?;
    Ok(())
}

/// A copy that is not cast goes on the stack as a spell (`cast_card`'s way), where it can be answered: when an AI would
/// answer it, and for any person's priority. None: it was countered, or its controller is gone (a copy goes to no
/// zone); else who controls it now and its choices
fn copy_window_on_stack(
    g: &mut Game,
    p: PlayerId,
    c: CardId,
    ctx: Ctx,
    imp: f64,
    aff: Vec<(PlayerId, f64)>,
) -> Res<Option<(PlayerId, Ctx)>> {
    let answered = imp > 0.0 || !aff.is_empty() || crate::impls::cloud::judgment_watch(g, &ctx);
    if !(answered || g.humans.any()) {
        return Ok(Some((p, ctx)));
    }
    let mut it = crate::engine::stack::spell_item(g, p, c, ctx, imp);
    (it.zone, it.aff) = ("copy", aff);
    it.name = format!("copy of {}", it.name); // not cast: the prompts say whose copy it is
    let id = crate::engine::stack::push_item(g, it);
    if !answered {
        crate::engine::stack::only_people(g, id);
    }
    let done = crate::engine::stack::window_pushed(g, p, id, false)?;
    if done.countered || g.over || !g.player(done.controller).alive {
        return Ok(None);
    }
    Ok(Some((done.controller, done.ctx)))
}

/// The spell `c` as a copier finds it (CR 707.10: the copy has every choice made for it): as it is on the stack, where a
/// redirect changes it, else as it was cast. (A spell cast by its own card code keeps its choices in `cur_cast` only.)
pub(crate) fn copy_source(g: &Game, c: CardId) -> Option<Ctx> {
    let bare = |x: &Ctx| {
        !x.announced
            && x.target.is_none()
            && x.face.is_none()
            && x.counter.is_none()
            && x.perms.is_empty()
            && x.cards.is_empty()
            && x.x == 0
            && x.modes.is_none()
    };
    let spells = || g.stack.iter().rev().filter(|x| x.kind == StackKind::Spell && x.card == Some(c) && !x.countered);
    // (the spell itself before the copies of it already made)
    let item = spells().find(|x| x.zone != "copy").or_else(|| spells().next());
    let cast = g.cur_cast.as_ref().filter(|x| x.0 == c).map(|x| &x.1);
    match (item, cast) {
        (Some(it), Some(cast)) if bare(&it.ctx) => Some(cast.clone()),
        (Some(it), _) => Some(it.ctx.clone()),
        (None, cast) => cast.cloned(),
    }
}

/// what a copy takes from the spell: its choices, not what became of that one object (whose card goes where, what was
/// spent on it)
fn copied_ctx(x: &Ctx) -> Ctx {
    Ctx {
        owner: None,
        exile_after: false,
        from_gy: false,
        gy_exile: false,
        finality: false,
        gy_once: None,
        muld_type: None,
        desert_to: None,
        rivaz_permission: None,
        rivaz_exile: 0,
        mana_spent: 0,
        mana_colored: false,
        ..x.clone()
    }
}

/// A copy of spell c. cast=false: a copy put on the stack (Thousand-Year Storm, Jin-Gitaxias, Ral), of the spell on the
/// stack: it has that spell's modes, targets, X, kicks and division (CR 707.10), and its controller may change the
/// targets it has (707.10c); only "cast or copy" triggers see it. cast=true: "you may cast the copy" of a card (Isochron
/// Scepter, Mizzix's Mastery): a real cast, its choices made anew (707.12), X = 0 (107.3b). No card moves either way.
/// `ctx`: the choices a copier already holds; None: the spell's own
pub fn copy_spell(g: &mut Game, p: PlayerId, c: CardId, ctx: Option<&Ctx>, cast: bool) -> Res {
    if cast {
        // "you may cast the copy": a lock stops it as it stops any cast
        if forbidden(g, p, c, c, "copy") {
            return Ok(());
        }
        return cast_card_copy(g, p, c, ctx);
    }
    let ctx = ctx.cloned().or_else(|| copy_source(g, c)).map(|x| copied_ctx(&x));
    let ctx = ctx.as_ref();
    if g.db.get(c).perm {
        return copy_permanent_spell(g, p, c, ctx);
    }
    let mut ctx = if crate::human::is_human(g, p) {
        crate::human::choices::copy_targets(g, p, c, &ctx.cloned().unwrap_or_default())?
    } else {
        spell_targets(g, p, c, ctx)
    };
    // cards in "your graveyard" are its own controller's
    if !ctx.cards.is_empty() {
        crate::human::redirect::own_gy_targets(g, p, p, c, &mut ctx)?;
    }
    // a counterspell's copy is aimed at what the spell was, or at a new target its controller chooses (CR 707.10c)
    let counter = ctx.counter.is_some() && g.db.get(c).tags.has(Tag::Ctr);
    if counter {
        ctx.counter = crate::engine::stack::copy_counter_target(g, p, c, ctx.counter)?;
    }
    magecraft(g, p, Some(c), true)?;
    // a copy is a spell too: what it targets "becomes the target of a spell" (Goldspan Dragon)
    crate::impls::card_models3::spell_targeted(g, &ctx)?;
    if crate::human::is_human(g, p) && &*g.db.get(c).name == "Twinflame" {
        // a person's Twinflame has no card code to resolve (the bots' goes through their hand option): its copy
        return crate::human::urdragon::twinflame_copy(g, p, c, &ctx);
    }
    if g.over || copy_does_nothing(g, c, &ctx) {
        return Ok(());
    }
    let (mut imp, aff) = spell_imp(g, p, c, &ctx);
    if counter {
        // (as a counterspell that is cast: worth what it is aimed at)
        let aimed = ctx.counter.and_then(|t| g.stack.iter().find(|x| x.id == t));
        imp = aimed.map_or(6.0, |x| x.imp.max(6.0));
    }
    let typed = right_kind(g, p, c, &ctx);
    let Some((who, ctx)) = copy_window_on_stack(g, p, c, ctx, imp, aff)? else { return Ok(()) };
    resolve_copy(g, who, c, &ctx, typed)
}

/// "you may cast the copy" of card c (CR 707.12): a cast like any other without the mana cost, so its modes and targets
/// are chosen now (601.2b-c) and X is 0. `hint`: what the card that makes the copy aimed it at. With no target it must
/// have, it is not cast
fn cast_card_copy(g: &mut Game, p: PlayerId, c: CardId, hint: Option<&Ctx>) -> Res {
    if !cast_allowed(g, p, c, "copy") {
        return Ok(());
    }
    if crate::human::is_human(g, p) {
        return crate::human::human::cast_copy(g, p, c);
    }
    let Some(ctx) = ai_copy_choices(g, p, c, hint)? else {
        crate::glog!(g, "    the copy of {} has no legal target: it is not cast", g.db.get(c).name);
        return Ok(());
    };
    cast_spell_copy(g, p, c, Some(&ctx)).map(|_| ())
}

/// the AI's choices for a copy of card c it is about to cast. None: a target it must have doesn't exist
fn ai_copy_choices(g: &mut Game, p: PlayerId, c: CardId, hint: Option<&Ctx>) -> Res<Option<Ctx>> {
    let mut ctx = hint.map_or_else(Ctx::default, |h| Ctx {
        target: h.target,
        face: h.face,
        victim: h.victim,
        host: h.host,
        mode: h.mode,
        rem_kind: h.rem_kind,
        ..Ctx::default()
    });
    if g.db.get(c).perm {
        return Ok(Some(ctx));
    }
    // (a copy costs nothing: it can't be overloaded instead, CR 118.9a)
    if lacks_targets(g, p, c, &ctx) || crate::engine::required::overload_target_missing(g, p, c) {
        return Ok(None);
    }
    // removal aims as the AI's copies always have (the best thing its controller may take)
    if g.db.get(c).tags.has(Tag::Rem) && !crate::impls::slotted::has(g, c) {
        ctx = spell_targets(g, p, c, Some(&ctx));
    }
    announce(g, p, c, &mut ctx, false)?;
    if !ctx.announced && ctx.target.is_none() && ctx.face.is_none() && ctx.cards.is_empty() {
        ctx = spell_targets(g, p, c, Some(&ctx));
    }
    if ctx.cards.is_empty() {
        ctx.announced = false; // (its graveyard targets are chosen here)
    }
    crate::human::redirect::own_gy_targets(g, p, p, c, &mut ctx)?;
    if g.db.get(c).tags.has(Tag::Ctr) {
        ctx.counter = crate::engine::stack::copy_counter_target(g, p, c, ctx.counter)?;
    }
    Ok(Some(ctx))
}

/// removal whose tags do not cover everything it can be cast at: another mode, another kind of object after an "or",
/// or no target needed. Card code or the board's other objects decide; the check here would refuse a legal cast
const CASTABLE_ON_AN_EMPTY_BOARD: [&str; 9] = [
    "Eldrazi Confluence",
    "Fatehold Charm",
    "Flame of Anor",
    "Impractical Joke",
    "Kozilek's Command",
    "Mardu Charm",
    "Pyrokinesis",
    "Warping Wail",
    "Windgrace's Judgment",
];

/// CR 601.2c: does spell c lack a target it must have, so that it can't be cast? Asked at every way of casting before
/// anything is moved or paid. `ctx`: the choices already made (an overloaded cast targets nothing; a caller that has
/// chosen its target has had one to choose, and one gone illegal since fizzles as the spell resolves)
pub(crate) fn lacks_targets(g: &Game, p: PlayerId, c: CardId, ctx: &Ctx) -> bool {
    let d = g.db.get(c);
    let chosen = ctx.announced || ctx.counter.is_some() || ctx.target.is_some() || ctx.face.is_some();
    if d.perm || d.land || ctx.overload || chosen {
        return false;
    }
    if crate::impls::slotted::has(g, c) {
        return crate::impls::slotted::lacks_target(g, p, c).is_some();
    }
    if let Some(found) = crate::engine::required::has_targets(g, p, c) {
        return !found;
    }
    if crate::dsl::regrow_cands(g, p, c).is_some_and(|cs| cs.is_empty()) && &*d.name != "Pull from the Grave" {
        return true;
    }
    if let Some(open) = crate::dsl::open_modes(g, p, c) {
        return open.is_empty();
    }
    let slots = crate::dsl::spell_slots(g, c, None);
    if !slots.is_empty() {
        return slots.iter().any(|s| !s.upto && crate::dsl::slot_targets(g, p, s, None, Some(c)).is_empty());
    }
    d.tags.has(Tag::Rem)
        && !d.tags.has(Tag::Wipe)
        && !CASTABLE_ON_AN_EMPTY_BOARD.contains(&&*d.name)
        && ctx.modes.is_none()
        && ctx.mode.is_none()
        && crate::human::legal::spell_targets(g, p, c).is_some_and(|t| t.is_empty())
}

/// a copy of spell c that would do nothing: an X spell (X copies as 0), or a counterspell with no spell to aim at and
/// no other mode chosen
fn copy_does_nothing(g: &Game, c: CardId, ctx: &Ctx) -> bool {
    let t = &g.db.get(c).tags;
    let other_mode = ctx.target.is_some() || ctx.face.is_some() || ctx.mode.is_some();
    (t.has(Tag::Ctr) && ctx.counter.is_none() && !other_mode) || (t.has(Tag::Crackle) && ctx.x == 0)
}

/// a copy of an instant or sorcery resolves under p: a counterspell's at the spell it is aimed at. One all of whose
/// targets are gone or illegal does nothing, like the spell (CR 608.2b). `typed`: as `fizzles`
fn resolve_copy(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx, typed: bool) -> Res {
    match ctx.counter.filter(|_| g.db.get(c).tags.has(Tag::Ctr)) {
        Some(t) => {
            crate::engine::stack::resolve_counter(g, p, c, t)?;
            check_state(g)
        }
        None if fizzles(g, p, c, ctx, typed) || all_lost(g, p, c, ctx) => {
            crate::glog!(g, "    the copy of {} fizzles (its target is gone or no longer legal)", g.db.get(c).name);
            Ok(())
        }
        None => resolve(g, p, c, ctx, "copy"),
    }
}

/// cast a copy of instant/sorcery card c (Panoptic Mirror): a real cast that can be countered; no card moves
pub fn cast_spell_copy(g: &mut Game, p: PlayerId, c: CardId, ctx: Option<&Ctx>) -> Res<bool> {
    if forbidden(g, p, c, c, "copy") {
        return Ok(false);
    }
    let mut ctx = ctx.cloned().unwrap_or_default();
    if lacks_targets(g, p, c, &ctx) {
        return Ok(false); // (CR 601.2c: it is not cast)
    }
    if !ctx.announced && (crate::impls::slotted::has(g, c) || crate::dsl::regrow_cands(g, p, c).is_some()) {
        announce(g, p, c, &mut ctx, false)?;
    }

    let pl = g.player_mut(p);
    pl.spells_this_turn += 1;
    pl.stat("spells_cast", 1);
    crate::glog!(g, "  {} casts a copy of {}", g.player(p).name, g.db.get(c).name);
    let typed = right_kind(g, p, c, &ctx);
    let (imp, aff) = spell_imp(g, p, c, &ctx);
    // (a person at the table gets their round of priority on any copy, whatever the AI rates it; an AI answers it when
    // it would with nobody there)
    let answered = imp > 0.0 || !aff.is_empty() || crate::impls::cloud::judgment_watch(g, &ctx);
    let spell = if answered || g.humans.any() {
        let pending = crate::engine::stack::cast_begin(g, p, c, "copy", ctx.clone(), imp, aff)?;
        if !answered {
            crate::engine::stack::only_people(g, pending.id());
        }
        Some(pending)
    } else {
        on_cast(g, p, c)?;
        crate::impls::card_models3::spell_targeted(g, &ctx)?; // the copy is a spell: its target "becomes the target"
        None
    };
    let (who, ctx) = match spell {
        Some(spell) => match crate::engine::stack::cast_finish(g, p, spell)? {
            Some(x) => x,
            None => return Ok(false),
        },
        None if g.over || !g.player(p).alive => return Ok(false),
        None => (p, ctx),
    };
    if crate::human::is_human(g, who) && &*g.db.get(c).name == "Twinflame" {
        crate::human::urdragon::twinflame_copy(g, who, c, &ctx)?; // (no card code to resolve: see `copy_spell`)
        return Ok(true);
    }
    if g.over || copy_does_nothing(g, c, &ctx) {
        return Ok(true);
    }
    // taken, its card (a copy) still goes where its owner's would
    let owner = ctx.owner.unwrap_or(who);
    let (n_gy, n_ex) = (g.player(owner).gy.len(), g.player(owner).exile.len());
    resolve_copy(g, who, c, &ctx, typed)?;
    // the copy ceases to exist instead of going to a zone
    let pl = g.player_mut(owner);
    if let Some(i) = (n_gy..pl.gy.len()).rev().find(|&i| pl.gy[i] == c) {
        pl.gy.remove(i);
    } else if let Some(i) = (n_ex..pl.exile.len()).rev().find(|&i| pl.exile[i] == c) {
        pl.exile.remove(i);
    }
    check_state(g)?;
    Ok(true)
}
