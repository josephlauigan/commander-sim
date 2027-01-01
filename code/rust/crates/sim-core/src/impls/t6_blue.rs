//! Tier 6 batch `blue` (rust/agents/archive/t6-batches.md): the blue and small utility cards of the Kraum & Tymna,
//! Rograkh & Silas and Kinnan decks. Cards only: no engine file is touched; what needs the engine is listed in
//! rust/agents/engine-needs-blue.md.
//!
//! - Borne Upon a Wind: draw, and the one-turn "cast spells as though they had flash" flag (`t6_lands::FLASH_FLAG`).
//! - Mnemonic Betrayal: opponents' graveyards are exiled and their nonland cards held in hand (any mana type) for the turn.
//! - Timetwister: every player's hand and graveyard shuffled into their library, then seven cards drawn.
//! - Demonic Counsel: a Demon search, or any card with delirium (four card types in the graveyard).
//! - Rain of Filth: sets the one-turn flag (`rain_of_filth_active`); `mana::Source::SacLand` is the lands' {B}.
//! - Sevinne's Reclamation: the best permanent card of mana value 3 or less returns; from the graveyard it is copied.
//! - Exhibition Tidecaller: Opus on the cast hook; the old compiled mill-3 trigger is removed (dsl = []).
//! - Voice of Victory: Mobilize 2 on its attack hook (the tokens carry `EotSac`); opponents' casts refused on its controller's turn (`can_cast`).
//! - Drift of Phantasms: Transmute {1}{U}{U} as a hand option (sorcery speed); defender, flying and the 0/5 body are data.
//! - Emrakul, the Promised End: costs {1} less per card type in your graveyard (`self_cost`); control of an opponent's turn, the extra turn and protection from instants are engine needs.
//! - Silas Renn: the combat damage trigger marks the best artifact card in the graveyard for the turn (a per-player turn flag); an option casts it from the graveyard in a main phase.
//! - Hidden Strings: untaps two of its own tapped mana sources (else taps down two opposing creatures); cipher
//!   (card_models3::cipher_encode / cipher_hit).
//! - Valley Floodcaller: the cast trigger pumps and untaps its Birds, Frogs, Otters and Rats; the noncreature flash is `static_flash`.

use crate::cards::{CardDb, Colors, Types};
use crate::engine::cast::{cast_card, castable};
use crate::engine::choice::{self, Slot, Spec, Tgt, TrigChoice};
use crate::engine::mana::{can_pay, can_pay_price, can_pay_spell, cost_of, pay, pay_price};
use crate::engine::stack::{ability_run, target_window, trigger_window};
use crate::engine::tutors::shuffle_only;
use crate::engine::tutors::{card_worth, shuffle_library, tutor};
use crate::engine::values::untargetable;
use crate::engine::values::{colors_of, has_type, pval};
use crate::engine::zones::{Enter, Tokens, discard_cards, draw, enter, make_tokens, max_by, mill, searchable};
use crate::flow::Res;
use crate::hooks::{Action, Opt, Registry, Src};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{Ctx, DataKey, Game, Val};
use crate::sym::{Sym, intern};
use crate::tag::Tag;

fn set_turn_flag(g: &mut Game, p: PlayerId, key: Sym) {
    let stamp = g.turn_stamp();
    g.player_mut(p).flag_turn.insert(key, stamp);
}

/// does p hold the one-turn grant "you may cast spells this turn as though they had flash"? (Borne Upon a Wind;
/// shared with Emergence Zone). `cast::grants_flash` reads it.
pub fn flash_turn_grant(g: &Game, p: PlayerId) -> bool {
    g.player(p).flag_turn.get(crate::impls::t6_lands::FLASH_FLAG) == Some(&g.turn_stamp())
}

// ================================================================== Borne Upon a Wind
/// Borne Upon a Wind: you may cast spells this turn as though they had flash; draw a card
fn borne_resolve(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    set_turn_flag(g, p, crate::impls::t6_lands::FLASH_FLAG);
    draw(g, p, 1, false)?;
    Ok("gy")
}

// ================================================================== Mnemonic Betrayal
/// Mnemonic Betrayal: exile every opponent's graveyard; p may cast spells from among those cards this turn with mana
/// of any type (the cards are held in p's hand like Opposition Agent's, `yshtola::take_card`, and listed in
/// `impulse` so the end step clears what was not cast); Betrayal itself is exiled.
/// At the beginning of the next end step the cards not cast go back to their owners' graveyards (`betrayal_return`).
fn betrayal_resolve(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    for q in g.opps(p).collect::<Vec<_>>() {
        let gy = std::mem::take(&mut g.player_mut(q).gy);
        let n = gy.len();
        for c in gy {
            if g.db.get(c).land {
                g.player_mut(q).exile.push(c); // a land can't be cast
            } else {
                crate::impls::yshtola::take_card(g, p, c, q, "Mnemonic Betrayal");
                g.player_mut(p).impulse.push(c);
                g.player_mut(p).betrayed.push(c); // --- card-models-2
            }
        }
        crate::glog!(g, "    Mnemonic Betrayal exiles {} card(s) from {}'s graveyard", n, g.player(q).name);
    }
    Ok("exile")
}

// ================================================================== Timetwister
/// Timetwister: each player shuffles their hand and graveyard into their library, then draws seven cards; Timetwister
/// itself goes to the graveyard afterwards (it is not shuffled in). A card held from an opponent (Opposition Agent
/// style) goes into its owner's library.
fn timetwister_resolve(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    twister_all(g, p)?;
    Ok("gy")
}

/// "Each player shuffles their hand and graveyard into their library, then draws seven cards": Timetwister's resolution,
/// and Arzakon's -7 (impls/arzakon.rs). `p` (the controller) goes first, then the others in turn order. A card held from an
/// opponent (Opposition Agent style) goes into its owner's library; a commander card in a hand goes to the command zone
/// instead (CR 903.9b: its owner may, and the AI always does).
pub(crate) fn twister_all(g: &mut Game, p: PlayerId) -> Res {
    let mut order = vec![p];
    order.extend(g.after(p).filter(|&q| g.player(q).alive));
    for &q in &order {
        let hand = std::mem::take(&mut g.player_mut(q).hand);
        let gy = std::mem::take(&mut g.player_mut(q).gy);
        for c in hand.into_iter().chain(gy) {
            let owner = g.player_mut(q).stolen.swap_remove(&c).unwrap_or(q);
            g.player_mut(q).end_taken(c);
            g.player_mut(q).impulse.retain(|&x| x != c);
            if g.player(owner).is_commander(c) {
                g.player_mut(owner).set_cmd_zone(c, true); // 903.9b
            } else {
                g.player_mut(owner).library.push(c);
            }
        }
    }
    for &q in &order {
        shuffle_only(g, q);
    }
    for &q in &order {
        draw(g, q, 7, false)?;
        if g.over {
            break;
        }
    }
    Ok(())
}

// ================================================================== Demonic Counsel
/// Demonic Counsel: search for a Demon card (any card with delirium: four or more card types in your graveyard),
/// reveal it, put it into your hand, then shuffle. Delirium searches use the deck's own tutor pick; a plain Demon
/// search takes the Demon the deck would value most (a card taken by Opposition Agent follows its rule).
fn counsel_resolve(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    if crate::impls::t6_green2::delirium(g, p) {
        tutor(g, p, "any", "")?; // with delirium the card isn't revealed
        return Ok("gy");
    }
    let is_demon = |g: &Game, c: CardId| g.db.get(c).has_subtype("demon");
    if crate::human::is_human(g, p) {
        let found = crate::human::choices::search(
            g,
            p,
            &|g: &Game, c: CardId| is_demon(g, c),
            1,
            "Search your library for a Demon",
            true,
        )?;
        for c in found {
            let pl = g.player_mut(p);
            pl.hand.push(c);
            pl.stat("tutored", 1);
            pl.seen.insert(c);
        }
        return Ok("gy");
    }
    let cands: Vec<CardId> = searchable(g, p).into_iter().filter(|&c| is_demon(g, c)).collect();
    if crate::engine::zones::agent_search(g, p, &cands, 1, "search for a Demon card", false)? {
        return Ok("gy");
    }
    if let Some(c) = max_by(&cands, |c| card_worth(g, p, c, false)) {
        if crate::engine::zones::take_found(g, p, c) {
            let pl = g.player_mut(p);
            pl.hand.push(c);
            pl.stat("tutored", 1);
            pl.seen.insert(c);
            crate::glog!(g, "    {} tutors {} (Demonic Counsel)", g.player(p).name, g.db.get(c).name);
            crate::ai::rules::mark_tutored(g, p, c); // --- phase4-rules
        }
    }
    shuffle_library(g, p);
    Ok("gy")
}

// ================================================================== Rain of Filth
const RAIN_FLAG: &str = "rain_of_filth";

/// have p's lands "Sacrifice this land: Add {B}" until end of turn (Rain of Filth)? The mana code (`total_mana`, the
/// unit list `pay` uses) adds one {B} unit per land p controls, tapped or not, paid by sacrificing the land.
pub fn rain_of_filth_active(g: &Game, p: PlayerId) -> bool {
    g.player(p).flag_turn.get(RAIN_FLAG) == Some(&g.turn_stamp())
}

/// Rain of Filth: until end of turn, lands you control gain "Sacrifice this land: Add {B}" (sets the turn flag; the
/// lands' {B} is `mana::Source::SacLand`)
fn rain_resolve(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    set_turn_flag(g, p, RAIN_FLAG);
    Ok("gy")
}

/// --- card-models-2: the card in p's hand Rain of Filth would let p cast now: one worth casting (the deck's priority
/// 50 or more) that p can't pay for, but could with the lands' {B} (Rain's own {B} paid first)
pub fn rain_enables(g: &mut Game, p: PlayerId, rain: CardId) -> Option<CardId> {
    if rain_of_filth_active(g, p) || g.player(p).lands.is_empty() {
        return None;
    }
    let hand: Vec<CardId> = g.player(p).hand.iter().copied().filter(|&c| c != rain && !g.db.get(c).land).collect();
    let mut best: Option<(CardId, i32)> = None;
    for c in hand {
        let cost = cost_of(g, p, c);
        if can_pay_price(g, p, c, cost.generic(), cost.pips(), false) || !castable(g, p, c, "hand") {
            continue;
        }
        let pr = crate::ai::pool::generic_prio(g, p, c);
        if pr < 50 || best.is_some_and(|b| b.1 >= pr) {
            continue;
        }
        set_turn_flag(g, p, RAIN_FLAG);
        let ok = can_pay_spell(g, p, c, &cost.plus(0, "B"), false);
        g.player_mut(p).flag_turn.swap_remove(RAIN_FLAG);
        if ok {
            best = Some((c, pr));
        }
    }
    best.map(|b| b.0)
}

/// --- card-models-2: the AI casts Rain of Filth in its main phase when it turns its lands into the mana for a card
/// worth casting it can't pay for otherwise (`rain_enables`); then that card is cast as usual, the lands' {B} paid
/// last (`mana::Source::SacLand`)
fn rain_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_none()
        || g.active != Some(p)
        || !castable(g, p, c, "hand")
        || !crate::engine::mana::can_pay_cast(g, p, c, 0, "B")
    {
        return Ok(vec![]);
    }
    let Some(t) = rain_enables(g, p, c) else { return Ok(vec![]) };
    Ok(vec![Opt {
        utility: 4.0,
        label: format!("Rain of Filth for {}", g.db.get(t).name),
        act: Some(Action::Cast { card: c, zone: None }),
    }])
}

/// the AI casts Rain of Filth only through `rain_options`
fn rain_prio(_g: &Game, _p: PlayerId, _c: CardId) -> i32 {
    0
}

// ================================================================== Sevinne's Reclamation
/// the permanent card with mana value 3 or less in p's graveyard the AI returns: creatures by power, then other
/// permanents by mana value; a land only when nothing else is there
fn reclaim_pick(g: &Game, p: PlayerId) -> Option<CardId> {
    let cs: Vec<CardId> = g
        .player(p)
        .gy
        .iter()
        .copied()
        .filter(|&c| (g.db.get(c).perm || g.db.get(c).land) && g.db.get(c).cmc <= 3)
        .collect();
    let key = |c: CardId| {
        let d = g.db.get(c);
        (!d.land) as i32 as f64 * 10000.0 + d.creature as i32 as f64 * 1000.0 + d.pow as f64 * 10.0 + d.cmc as f64
    };
    max_by(&cs, key)
}

/// put the chosen permanent card from p's graveyard onto the battlefield (a land enters like a played one, without
/// using the land drop)
fn reclaim_return(g: &mut Game, p: PlayerId) -> Res<bool> {
    let Some(x) = reclaim_pick(g, p) else { return Ok(false) };
    let gy = &mut g.player_mut(p).gy;
    let i = gy.iter().position(|&c| c == x).unwrap();
    gy.remove(i);
    if g.db.get(x).land {
        let how = crate::engine::turn::PutIn::default();
        crate::engine::turn::land_put_in(g, p, x, how)?;
    } else {
        enter(g, p, x, Enter::default())?;
    }
    crate::glog!(g, "    Sevinne's Reclamation returns {}", g.db.get(x).name);
    Ok(true)
}

/// Sevinne's Reclamation: return target permanent card with mana value 3 or less from your graveyard to the
/// battlefield; cast from a graveyard (flashback), the AI copies it and the copy returns a second card
fn reclamation_resolve(g: &mut Game, p: PlayerId, _c: CardId, ctx: &Ctx) -> Res<Sym> {
    reclaim_return(g, p)?;
    if ctx.from_gy {
        reclaim_return(g, p)?;
    }
    Ok("gy")
}

// ================================================================== Exhibition Tidecaller
/// Exhibition Tidecaller (Opus): whenever you cast an instant or sorcery spell, target player mills three cards; if
/// five or more mana was spent to cast it, that player mills ten instead. The AI aims it at the opposing player it
/// most wants to hurt (the DSL's "target player" rule: highest threat, not hexproof).
fn tidecaller_cast(g: &mut Game, src: Src, caster: PlayerId, c: CardId) -> Res {
    let o = g.perm(src).owner;
    let d = g.db.get(c);
    if caster != o || !(d.instant || d.sorcery) {
        return Ok(());
    }
    let n = if crate::engine::cast::mana_spent_on(g, c) >= 5 { 10 } else { 3 };
    let ok = move |g: &Game, q: PlayerId| {
        g.player(q).alive && (q == o || crate::engine::choice::player_legal(g, o, q, &|_, _| true))
    };
    let cands =
        move |g: &Game| -> Vec<Tgt> { g.players.iter().map(|q| q.id).filter(|&q| ok(g, q)).map(Tgt::Player).collect() };
    let legal = move |g: &Game, t: Tgt| matches!(t, Tgt::Player(q) if ok(g, q));
    let slot = Slot::one("Exhibition Tidecaller: target player?", &cands, &legal);
    let ai = move |g: &Game| {
        let ctx = crate::dsl::DslCtx::default();
        let who = crate::dsl::players_from(g, o, Some("target_player"), &ctx, colors_of(g, src));
        who.first().copied().map(TrigChoice::of_player)
    };
    let name = format!("mill {n}");
    let ch = target_window(g, o, Some(src), &name, Some(2.0), &Spec::single(&slot), &ai)?;
    let Some(t) = ch.and_then(|ch| ch.player(0)) else { return Ok(()) };
    crate::glog!(g, "    Exhibition Tidecaller: {} mills {}", g.player(t).name, n);
    mill(g, t, n)
}

// ================================================================== Voice of Victory
/// Voice of Victory (Mobilize 2): whenever it attacks, two tapped and attacking 1/1 red Warrior tokens, sacrificed at
/// the beginning of the next end step (`DataKey::EotSac`, as Zurgo's, `t0_zurgo::zurgo_attack`)
fn voice_attack(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], d: PlayerId) -> Res<Vec<PermId>> {
    if g.perm(src).owner != p || !atk.contains(&src) || !g.perm(src).on_bf {
        return Ok(vec![]);
    }
    if !trigger_window(g, p, Some(src), "mobilize 2: two tapped and attacking Warriors", Some(4.0))? {
        return Ok(vec![]);
    }
    let dd = g.atk_targets.iter().find(|x| x.0 == src).map_or(d, |x| x.1);
    let spec = Tokens {
        attacking: true,
        sick: false,
        warrior: true,
        color: Some(Colors::from_letters("R")),
        types: vec!["warrior"],
        ..Tokens::new(2, 1)
    };
    crate::glog!(g, "    {} mobilizes: two tapped and attacking Warriors", g.perm(src).name);
    let toks = make_tokens(g, p, spec)?;
    for &t in &toks {
        g.perm_mut(t).data.set(DataKey::EotSac, Val::Bool(true));
        g.atk_targets.push((t, dd));
    }
    Ok(toks)
}

/// Voice of Victory: your opponents can't cast spells during your turn
fn voice_can_cast(g: &Game, src: Src, p: PlayerId, _c: CardId, _zone: Sym) -> bool {
    let o = g.perm(src).owner;
    !(p != o && g.active == Some(o) && g.perm(src).on_bf && !g.perm(src).phased)
}

// ================================================================== High Fae Trickster / Valley Floodcaller: flash
/// may p cast a spell as though it had flash because of a permanent (High Fae Trickster: every spell; Valley
/// Floodcaller: noncreature spells), or the one-turn grant of Borne Upon a Wind? `creature_spell` says whether the
/// spell is a creature. The engine's cast-timing check and the AI's end-of-turn / in-response casting should read
/// this (engine-needs-blue.md).
pub fn static_flash(g: &Game, p: PlayerId, creature_spell: bool) -> bool {
    flash_turn_grant(g, p)
        || g.player(p).perms.iter().any(|&m| {
            let x = g.perm(m);
            x.on_bf
                && !x.phased
                && match x.cd.map(|c| &*g.db.get(c).name) {
                    Some("High Fae Trickster") => true,
                    Some("Valley Floodcaller") => !creature_spell,
                    _ => false,
                }
        })
}

// ================================================================== Drift of Phantasms
/// the card with mana value 3 in p's library the AI transmutes for: the best by `card_worth` (no land: a land has
/// mana value 0); None if there is none
fn transmute_pick(g: &Game, p: PlayerId, mv: u32) -> Option<CardId> {
    let cs: Vec<CardId> =
        searchable(g, p).into_iter().filter(|&c| !g.db.get(c).land && g.db.get(c).cmc == mv).collect();
    max_by(&cs, |c| card_worth(g, p, c, false))
}

/// Transmute {1}{U}{U} (sorcery speed, from the hand): the AI does it in its own main phase when a card with the same
/// mana value is worth more than the 0/5 wall
fn drift_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_none() || g.active != Some(p) || !g.stack.is_empty() || !g.player(p).hand.contains(&c) {
        return Ok(vec![]);
    }
    if !can_pay(g, p, 1, "UU", false) {
        return Ok(vec![]);
    }
    let mv = g.db.get(c).cmc;
    if crate::human::is_human(g, p) {
        let act = Some(Action::Use { how: crate::hooks::CardUse::SorceryAbility, f: drift_transmute, arg: c.0 as i64 });
        return Ok(vec![Opt { utility: 1.0, label: "transmute Drift of Phantasms".into(), act }]);
    }
    let Some(t) = transmute_pick(g, p, mv) else { return Ok(vec![]) };
    let v = card_worth(g, p, t, false) / 10.0 + 0.2;
    if v < 0.6 {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: v,
        label: "transmute Drift of Phantasms".into(),
        act: Some(Action::Use { how: crate::hooks::CardUse::SorceryAbility, f: drift_transmute, arg: c.0 as i64 }),
    }])
}

/// How much a transmute matters to an opponent deciding whether to answer it. What it finds is hidden: a cEDH deck's
/// search is read as fetching a piece of its combo, another deck's as an ordinary ability
pub(super) fn transmute_imp(g: &Game, p: PlayerId) -> Option<f64> {
    super::t6_plans::is_t6(g, p).then_some(6.0)
}

/// transmute's effect: a card with mana value mv from p's library to their hand, then shuffle
pub(super) fn transmute_search(g: &mut Game, p: PlayerId, mv: u32) -> Res {
    let same = |g: &Game, x: CardId| g.db.get(x).cmc == mv;
    let prompt = format!("Search your library for a card with mana value {mv}");
    let got = crate::engine::zones::search_cards(g, p, 1, &prompt, &same, &mut |g, _| {
        transmute_pick(g, p, mv).into_iter().collect()
    })?;
    for t in got {
        let pl = g.player_mut(p);
        pl.hand.push(t);
        pl.stat("tutored", 1);
        pl.seen.insert(t);
        crate::glog!(g, "    {} reveals {} (transmute)", g.player(p).name, g.db.get(t).name);
        if !crate::human::is_human(g, p) {
            crate::ai::rules::mark_tutored(g, p, t); // --- phase4-rules
        }
    }
    Ok(())
}

fn drift_transmute(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    if !g.player(p).hand.contains(&c) || !can_pay(g, p, 1, "UU", false) {
        return Ok(false);
    }
    if !pay(g, p, 1, "UU", false)?.ok() {
        return Ok(false);
    }
    crate::glog!(g, "  {} transmutes Drift of Phantasms", g.player(p).name);
    discard_cards(g, p, &[c])?;
    // an activated ability: it goes on the stack, and the search happens as it resolves
    let mv = g.db.get(c).cmc;
    ability_run(g, p, None, Some(c), "transmute", transmute_imp(g, p), None, |g| transmute_search(g, p, mv))?;
    Ok(true)
}

// ================================================================== Emrakul, the Promised End
/// the number of card types among the cards in p's graveyard (land, creature, instant, sorcery, artifact,
/// enchantment, planeswalker: the engine's card data has no battle or kindred type)
pub fn graveyard_types(g: &Game, p: PlayerId) -> u32 {
    let mut seen = 0u8;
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
                seen |= bit;
            }
        }
    }
    seen.count_ones()
}

/// Emrakul costs {1} less to cast for each card type among cards in your graveyard
fn emrakul_cost(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    -(graveyard_types(g, p) as i32)
}

// ================================================================== Silas Renn, Seeker Adept
fn silas_key(c: CardId) -> Sym {
    intern(&format!("silas_{}", c.0))
}

/// has Silas Renn chosen artifact card c in p's graveyard this turn ("you may cast that card this turn")?
pub fn silas_chosen(g: &Game, p: PlayerId, c: CardId) -> bool {
    g.player(p).flag_turn.get(silas_key(c)) == Some(&g.turn_stamp()) && g.player(p).gy.contains(&c)
}

/// how much the AI wants an artifact card from p's graveyard cast again (the deck's priority, then the card's worth)
fn silas_value(g: &Game, p: PlayerId, c: CardId) -> f64 {
    crate::ai::decks::deck_prio_f(g, p, c) / 10.0 + 0.3 * card_worth(g, p, c, true) / 10.0
}

/// Silas Renn: whenever it deals combat damage to a player, choose target artifact card in your graveyard; you may
/// cast that card this turn. The AI picks the artifact card it values most, a person any of them; it is marked for the
/// turn and `silas_options` casts it from the graveyard in a main phase (artifacts are sorcery speed).
fn silas_damage(g: &mut Game, src: Src, p: PlayerId, a: PermId, _d: PlayerId, _dmg: i32) -> Res {
    if a != src || g.perm(src).owner != p {
        return Ok(());
    }
    let artifact = |g: &Game, c: CardId| g.db.get(c).types.has(Types::ARTIFACT);
    let cands = |g: &Game| -> Vec<Tgt> {
        g.player(p).gy.iter().filter(|&&c| artifact(g, c)).map(|&c| Tgt::Card(c, p)).collect()
    };
    let legal = |g: &Game, t: Tgt| matches!(t, Tgt::Card(c, _) if choice::card_legal(g, p, c) && artifact(g, c));
    let slot = Slot::one("Silas Renn: cast which artifact card in your graveyard this turn?", &cands, &legal);
    let ai = |g: &Game| {
        let cs: Vec<CardId> = g.player(p).gy.iter().copied().filter(|&c| artifact(g, c) && !g.db.get(c).land).collect();
        max_by(&cs, |c| silas_value(g, p, c)).map(|c| TrigChoice::of(Tgt::Card(c, p)))
    };
    let name = "choose an artifact card in your graveyard to cast";
    let Some(ch) = target_window(g, p, Some(src), name, Some(3.0), &Spec::single(&slot), &ai)? else {
        return Ok(());
    };
    let Some(c) = ch.card(0) else { return Ok(()) };
    let st = g.turn_stamp();
    g.player_mut(p).flag_turn.insert(silas_key(c), st);
    crate::glog!(g, "    Silas Renn: {} may cast {} from the graveyard this turn", g.player(p).name, g.db.get(c).name);
    Ok(())
}

fn silas_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_none() || g.active != Some(p) || g.perm(src).owner != p || !g.stack.is_empty() {
        return Ok(vec![]);
    }
    let mut out = vec![];
    for c in g.player(p).gy.clone() {
        if !silas_chosen(g, p, c) || !castable(g, p, c, "gy") {
            continue;
        }
        let (gn, pips) = cost_of(g, p, c).parts();
        if !can_pay_price(g, p, c, gn, &pips, false) {
            continue;
        }
        let v = silas_value(g, p, c);
        if v <= 0.4 && !crate::human::is_human(g, p) {
            continue; // a person is offered whatever they chose
        }
        out.push(Opt {
            utility: v,
            label: format!("Silas Renn: cast {} from the graveyard", g.db.get(c).name),
            act: Some(Action::Plan { f: silas_cast, arg: c.0 as i64 }),
        });
    }
    Ok(out)
}

fn silas_cast(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    if crate::human::is_human(g, p) {
        // the person's own cast: targets, X and the pool, as from the hand
        if !silas_chosen(g, p, c) {
            return Ok(false);
        }
        let casts = g.player(p).spells_this_turn;
        if crate::human::human::cast(g, p, c, "mgy")?.is_some() {
            return Ok(false);
        }
        if g.player(p).spells_this_turn == casts {
            return Ok(true); // cancelled: the card may still be cast this turn
        }
        g.player_mut(p).flag_turn.shift_remove(silas_key(c));
        return Ok(true);
    }
    let cost = cost_of(g, p, c);
    if !silas_chosen(g, p, c) || !can_pay_spell(g, p, c, &cost, false) {
        return Ok(false);
    }
    g.player_mut(p).flag_turn.shift_remove(silas_key(c));
    let (gn, pips) = cost.parts();
    let r = pay_price(g, p, c, gn, &pips, false);
    if !r? {
        return Ok(false);
    }
    crate::glog!(g, "  {} casts {} from the graveyard (Silas Renn)", g.player(p).name, g.db.get(c).name);
    cast_card(g, p, c, "mgy", Ctx::default())?;
    Ok(true)
}

// ================================================================== Hidden Strings
/// p's tapped mana sources, the best first: a rock (more mana first), a dork, then lands
fn tapped_mana_sources(g: &Game, p: PlayerId) -> Vec<(Option<PermId>, Option<crate::ids::PermId>)> {
    let mut out = vec![];
    for &m in &g.player(p).perms {
        let x = g.perm(m);
        let Some(cd) = x.cd else { continue };
        let d = g.db.get(cd);
        if x.on_bf && !x.phased && x.tapped && (d.tags.has(Tag::Rock) || d.tags.has(Tag::Dork)) {
            out.push((Some(m), None));
        }
    }
    for &l in &g.player(p).lands {
        if g.perm(l).tapped {
            out.push((None, Some(l)));
        }
    }
    out
}

/// The AI casts it when two of its mana sources are tapped (untapping both pays back the {1}{U} and then some)
fn strings_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    if tapped_mana_sources(g, p).len() >= 3 { 40 } else { 0 }
}

/// the AI's targets as it casts Hidden Strings: two of its own tapped mana sources to untap, else the two best
/// untapped creatures opponents control to tap (`impls::slotted`)
pub(crate) fn strings_picks(
    g: &Game,
    p: PlayerId,
    _c: CardId,
    _ctx: &Ctx,
) -> (Vec<usize>, Vec<crate::impls::slotted::Pick>) {
    let mine = tapped_mana_sources(g, p).into_iter().filter_map(|(m, l)| m.or(l));
    let mut picks: Vec<PermId> = mine.take(2).collect();
    if picks.is_empty() {
        let theirs = g.opps(p).flat_map(|q| g.player(q).perms.clone());
        let mut theirs: Vec<PermId> = theirs
            .filter(|&m| g.perm(m).on_bf && !g.perm(m).tapped && g.is_creature(m) && !untargetable(g, m))
            .collect();
        theirs.sort_by(|&a, &b| pval(g, b).total_cmp(&pval(g, a)));
        picks.extend(theirs.into_iter().take(2));
    }
    (vec![], picks.into_iter().map(|m| (Some(m), None)).collect())
}

/// Hidden Strings: you may tap or untap target permanent, then you may tap or untap another target permanent.
/// Cipher: then it is encoded on the creature likeliest to connect (`card_models3::cipher_encode`).
fn strings_resolve(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Sym> {
    let targets: Vec<PermId> = ctx.slots.iter().filter_map(|x| x.0).collect();
    let mut dest = "gy";
    // every ward is settled before the first tap: one unpaid counters the whole spell, cipher included
    crate::engine::damage::with_targets(g, p, &targets, |g| {
        for &m in &targets {
            strings_one(g, p, m)?;
        }
        dest = crate::impls::card_models3::cipher_encode(g, p, c, ctx);
        Ok(())
    })?;
    Ok(dest)
}

/// tap or untap one target, or neither: a person's choice; the AI untaps its own and taps another's creature
fn strings_one(g: &mut Game, p: PlayerId, m: PermId) -> Res {
    if !g.perm(m).on_bf || g.perm(m).phased {
        return Ok(());
    }
    let tapped = g.perm(m).tapped;
    let tap = if crate::human::is_human(g, p) {
        let what = crate::human::legal::describe_target(g, p, crate::human::Target::Perm(m));
        let labels = vec!["tap it".to_string(), "untap it".to_string(), "leave it".to_string()];
        match crate::human::choices::choose_one(g, p, "choose", &format!("Hidden Strings: {what}"), &labels)? {
            0 => true,
            1 => false,
            _ => return Ok(()),
        }
    } else if g.perm(m).owner == p {
        false
    } else if g.is_creature(m) {
        true
    } else {
        return Ok(());
    };
    if tap == tapped {
        return Ok(());
    }
    g.perm_mut(m).tapped = tap;
    g.bf_ver += 1;
    let name = g.perm(m).cd.map_or(g.perm(m).name, |c| &*g.db.get(c).name);
    crate::glog!(g, "    Hidden Strings {} {name}", if tap { "taps" } else { "untaps" });
    Ok(())
}

// ================================================================== Valley Floodcaller
/// Valley Floodcaller: whenever you cast a noncreature spell, Birds, Frogs, Otters and Rats you control get +1/+1
/// until end of turn and untap. (The flash for noncreature spells is `static_flash`; flash itself is data.)
fn floodcaller_cast(g: &mut Game, src: Src, caster: PlayerId, c: CardId) -> Res {
    let o = g.perm(src).owner;
    if caster != o || g.db.get(c).creature {
        return Ok(());
    }
    let mine: Vec<PermId> = g
        .player(o)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            g.perm(m).on_bf && !g.perm(m).phased && ["bird", "frog", "otter", "rat"].iter().any(|t| has_type(g, m, t))
        })
        .collect();
    if mine.is_empty()
        || !trigger_window(g, o, Some(src), "Birds, Frogs, Otters and Rats get +1/+1 and untap", Some(2.0))?
    {
        return Ok(());
    }
    for m in mine {
        let x = g.perm_mut(m);
        x.eot_pt = (x.eot_pt.0 + 1, x.eot_pt.1 + 1);
        x.tapped = false;
    }
    Ok(())
}

// ================================================================== registration
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    r.card(db, "Valley Floodcaller")?.cast = Some(floodcaller_cast);
    let c = r.card(db, "Hidden Strings")?;
    c.resolve = Some(strings_resolve);
    c.prio = Some(strings_prio);
    let c = r.card(db, "Silas Renn, Seeker Adept")?;
    c.combat_damage = Some(silas_damage);
    c.options = Some(silas_options);
    r.card(db, "Emrakul, the Promised End")?.self_cost = Some(emrakul_cost);
    r.card(db, "Drift of Phantasms")?.hand_options = Some(drift_options);
    let c = r.card(db, "Voice of Victory")?;
    c.attack = Some(voice_attack);
    c.can_cast = Some(voice_can_cast);
    r.card(db, "Exhibition Tidecaller")?.cast = Some(tidecaller_cast);
    r.card(db, "Sevinne's Reclamation")?.resolve = Some(reclamation_resolve);
    let c = r.card(db, "Rain of Filth")?;
    c.resolve = Some(rain_resolve);
    c.hand_options = Some(rain_options); // --- card-models-2
    c.prio = Some(rain_prio);
    r.card(db, "Demonic Counsel")?.resolve = Some(counsel_resolve);
    r.card(db, "Timetwister")?.resolve = Some(timetwister_resolve);
    r.card(db, "Borne Upon a Wind")?.resolve = Some(borne_resolve);
    r.card(db, "Mnemonic Betrayal")?.resolve = Some(betrayal_resolve);
    Ok(())
}

/// --- card-models-2: Mnemonic Betrayal's "At the beginning of the next end step, if any of those cards remain exiled,
/// return them to their owners' graveyards": called by the end step (`turn.rs`) before the turn's impulse cards are
/// cleared, for every player who took cards with it
pub fn betrayal_return(g: &mut Game) {
    for i in 0..g.players.len() {
        let p = PlayerId(i as u8);
        let taken = std::mem::take(&mut g.player_mut(p).betrayed);
        let mut back = 0;
        for c in taken {
            let pl = g.player_mut(p);
            let Some(k) = pl.hand.iter().position(|&x| x == c) else { continue }; // cast (or gone) already
            pl.hand.remove(k);
            pl.impulse.retain(|&x| x != c);
            pl.end_taken(c);
            let owner = pl.stolen.swap_remove(&c).unwrap_or(p);
            g.player_mut(owner).gy.push(c);
            back += 1;
        }
        if back > 0 {
            crate::glog!(g, "    Mnemonic Betrayal: {back} card(s) go back to their owners' graveyards");
        }
    }
}
