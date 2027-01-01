//! Practice mode: every activated ability of the Karn deck's cards (JD, 10/21). Most of these were AI card code that
//! only offered an ability when the AI wanted it (a wipe worth it, a fate counter on its best permanent ...); the
//! person decides for themselves, so each is listed whenever the rules allow it, its cost is paid from the pool, and
//! the choices (targets, which artifacts to sacrifice, X, which card to take) are asked of the person. Where the
//! engine already has the effect (`impls/karn_cards.rs`, `karn_engines.rs`, `karn.rs`) the ability calls it.
//!
//! Cards the engine never modelled (Bonders' Enclave, Buried Ruin, Treasure Vault, Urza's Factory) are written here.
//! Pithing Needle does not stop a person (as for the other practice abilities).

use super::abilities::{LandAbility, PermAbility, Why, ability};
use super::{Target, cards, choices, legal, mana};
use crate::cards::{Colors, Types};
use crate::engine::repl;
use crate::engine::stack;
use crate::engine::values::{epow, untargetable};
use crate::engine::zones::{self, Tokens, die};
use crate::flow::Res;
use crate::hooks::Action;
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{DataKey, Game, Val};

const PERMS: [&str; 21] = [
    "Expedition Map",
    "Planar Bridge",
    "Urza's Tome",
    "Thrasios, Triton Hero",
    "Grim Monolith",
    "Liquimetal Torque",
    "Mazemind Tome",
    "Mishra's Bauble",
    "Urza's Bauble",
    "Nevinyrral's Disk",
    "Oblivion Stone",
    "Ratchet Bomb",
    "Soul-Guide Lantern",
    "Steel Hellkite",
    "Steel Overseer",
    "Unstable Obelisk",
    "Kuldotha Forgemaster",
    "Walking Ballista",
    "Batterskull",
    "Endless Atlas",
    "Mishra's Factory",
];
const LANDS: [&str; 10] = [
    "Urza's Cave",
    "Urza's Saga",
    "Bonders' Enclave",
    "Buried Ruin",
    "Inventors' Fair",
    "Mishra's Factory",
    "Mishra's Foundry",
    "Treasure Vault",
    "Urza's Factory",
    "War Room",
];

/// A permanent whose abilities are all listed here (the AI's hook options for it are left out, so nothing shows twice).
pub fn owns_perm(g: &Game, m: PermId) -> bool {
    let n = &*g.perm(m).name;
    PERMS.contains(&n) || n == "Mishra's Foundry"
}

/// A land whose abilities are all listed here.
pub fn owns_land(g: &Game, l: PermId) -> bool {
    LANDS.contains(&&*g.db.get(g.perm(l).card()).name)
}

// ------------------------------------------------------------------ helpers
fn live(g: &Game, m: PermId) -> bool {
    g.perm(m).on_bf && !g.perm(m).phased
}

fn need(g: &Game, p: PlayerId, gn: u32, pips: &str, what: &str) -> Why {
    mana::cost_problem(g, p, gn, pips).map(|why| format!("Can't activate {what}. {why}"))
}

/// the generic cost of artifact m's activation (printed `base`) as p pays it: Forensic Gadgeteer's and Power Artifact's
/// reductions together, never under {1} (`act_cost`)
fn cost_of(g: &Game, p: PlayerId, m: PermId, base: u32) -> u32 {
    crate::impls::t45_urza_yawgmoth::act_cost(g, p, m, base, 0)
}

/// a label's generic cost: what the person is charged (`cost_of`), and the note when a Power Artifact is what lowers it
fn shown(g: &Game, p: PlayerId, m: PermId, base: u32) -> (u32, &'static str) {
    (cost_of(g, p, m, base), crate::impls::power_artifact::label_note(g, p, m, base, 0))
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
        Some(format!("{} is tapped.", lname(g, l)))
    } else if crate::engine::combat::tap_sick(g, l) {
        Some(format!("{} is a summoning-sick creature: it can't use a {{T}} ability.", lname(g, l)))
    } else {
        None
    }
}

fn lname(g: &Game, l: PermId) -> String {
    g.db.get(g.perm(l).card()).name.to_string()
}

/// the engine's own code for the ability, run for the person; Some(why) if it refused
fn run(g: &mut Game, p: PlayerId, a: Action, what: &str) -> Res<Why> {
    if !crate::ai::act::perform(g, p, &a)? {
        return Ok(Some(format!("{what}: that can't be done right now.")));
    }
    crate::engine::life::check_state(g)?;
    Ok(None)
}

fn via_ability(g: &mut Game, p: PlayerId, src: PermId, f: crate::hooks::AbilityFn, arg: i64, what: &str) -> Res<Why> {
    run(g, p, Action::Ability { src, f, arg }, what)
}

/// every nonland permanent p may target (hexproof and shroud respected for the others')
pub(crate) fn targets(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.players
        .iter()
        .filter(|q| q.alive)
        .flat_map(|q| q.perms.iter().copied())
        .filter(|&m| live(g, m) && !(g.perm(m).owner != p && untargetable(g, m)))
        .collect()
}

/// `targets` and the lands: what "target permanent" takes
fn any_permanent(g: &Game, p: PlayerId) -> Vec<PermId> {
    let mut v = targets(g, p);
    let lands = g.players.iter().filter(|q| q.alive).flat_map(|q| q.lands.iter().copied());
    let lands: Vec<PermId> =
        lands.filter(|&m| !v.contains(&m) && live(g, m) && !(g.perm(m).owner != p && untargetable(g, m))).collect();
    v.extend(lands);
    v
}

/// the mana in the pool (and floating), the most an X can be paid with
fn mana_in_pool(g: &Game, p: PlayerId) -> u32 {
    g.player(p).pool.total() + g.player(p).mana.plain_but_white()
}

fn pick_n(g: &Game, p: PlayerId, what: &str, lo: u32, hi: u32) -> Res<Option<u32>> {
    if hi < lo {
        return Ok(None);
    }
    let xs: Vec<u32> = (lo..=hi).collect();
    let labels: Vec<String> = xs.iter().map(|x| format!("X = {x}")).collect();
    let prompt = format!("{what}: X = ? (your pool has {} mana)", mana_in_pool(g, p));
    Ok(choices::choose(g, p, "choose", &prompt, &labels, Some("cancel"), None)?.map(|k| xs[k]))
}

fn art_perm(g: &Game, m: PermId) -> bool {
    crate::impls::karn_cards::is_art(g, m)
}

fn assembly_worker(g: &Game, m: PermId) -> bool {
    live(g, m) && g.is_creature(m) && crate::engine::chars::has_subtype(g, m, "assembly-worker")
}

// ------------------------------------------------------------------ permanents
/// the abilities of p's permanent m that this module lists (the animated Mishra's Factory / Foundry is a token)
pub fn perm_abilities(g: &Game, p: PlayerId, m: PermId) -> Vec<PermAbility> {
    perm_abilities_for(g, p, m, m)
}

/// `perm_abilities` of `m` with the costs of `src` (Marvin, Murderous Mimic pays for the ability he borrows from `m`: his
/// own Aura and Gadgeteer count, not the donor's)
pub fn perm_abilities_for(g: &Game, p: PlayerId, m: PermId, src: PermId) -> Vec<PermAbility> {
    let x = g.perm(m);
    if !x.on_bf || x.phased {
        return vec![];
    }
    if x.cd.is_none() {
        if matches!(x.data.get(DataKey::Land), Some(Val::Land(_))) {
            return match &*x.name {
                "Mishra's Factory" => {
                    vec![ability("{T}: target Assembly-Worker gets +1/+1 until end of turn", factory_pump)]
                }
                "Mishra's Foundry" => vec![ability(
                    "{1}, {T}: target attacking Assembly-Worker gets +2/+2 until end of turn",
                    foundry_pump,
                )],
                _ => vec![],
            };
        }
        return vec![];
    }
    match &*x.name {
        "Grim Monolith" => {
            let (n, note) = shown(g, p, src, 4);
            vec![ability(format!("{{{n}}}: untap Grim Monolith{note}"), monolith)]
        }
        "Liquimetal Torque" => {
            vec![ability("{T}: target nonland permanent becomes an artifact until end of turn", torque)]
        }
        "Mazemind Tome" => vec![
            ability("{T}, put a page counter: scry 1", |g, p, m| tome(g, p, m, false)),
            ability("{2}, {T}, put a page counter: draw a card", |g, p, m| tome(g, p, m, true)),
        ],
        "Mishra's Bauble" => vec![ability(
            "{T}, sacrifice: look at the top card of target player's library; draw a card at the next upkeep",
            |g, p, m| bauble(g, p, m, false),
        )],
        "Urza's Bauble" => vec![ability(
            "{T}, sacrifice: look at a random card in target player's hand; draw a card at the next upkeep",
            |g, p, m| bauble(g, p, m, true),
        )],
        "Nevinyrral's Disk" => {
            vec![ability("{1}, {T}: destroy all artifacts, creatures and enchantments", disk)]
        }
        "Oblivion Stone" => vec![
            ability("{4}, {T}: put a fate counter on target permanent", stone_mark),
            ability(
                "{5}, {T}, sacrifice: destroy each nonland permanent without a fate counter, then remove all fate counters",
                stone_wipe,
            ),
        ],
        "Ratchet Bomb" => vec![
            ability("{T}: put a charge counter on Ratchet Bomb", bomb_tick),
            ability(
                format!(
                    "{{T}}, sacrifice: destroy each nonland permanent with mana value {} (its charge counters)",
                    crate::impls::karn_cards::charges(g, m)
                ),
                bomb_blow,
            ),
        ],
        "Soul-Guide Lantern" => vec![
            ability("{T}, sacrifice: exile each opponent's graveyard", lantern_exile),
            ability("{1}, {T}, sacrifice: draw a card", lantern_draw),
        ],
        "Steel Hellkite" => vec![
            ability(
                format!(
                    "{{{}}}: Steel Hellkite gets +1/+0 until end of turn{}",
                    shown(g, p, src, 2).0,
                    shown(g, p, src, 2).1
                ),
                hellkite_pump,
            ),
            ability(
                "{X}: destroy each nonland permanent with mana value X whose controller was dealt combat damage by it this turn (once each turn)",
                hellkite_x,
            ),
        ],
        // {T}, pay 1 life: exile the top card (the AI uses it only on a land; you may on anything)
        "Mystic Forge" => {
            let mut v = vec![ability("{T}, pay 1 life: exile the top card of your library", forge)];
            // You may cast artifact spells and colorless spells from the top of your library (a counterspell there in response)
            if let Some(top) = crate::impls::karn_engines::forge_top_card(g, p) {
                let label = format!("cast {} from the top of your library", g.db.get(top).name);
                v.push(ability(label, move |g, p, _m| forge_cast(g, p, top)));
            }
            v
        }
        "Steel Overseer" => {
            vec![ability("{T}: put a +1/+1 counter on each artifact creature you control", overseer)]
        }
        "Unstable Obelisk" => {
            let (n, note) = shown(g, p, src, 7);
            vec![ability(format!("{{{n}}}, {{T}}, sacrifice: destroy target permanent{note}"), obelisk)]
        }
        "Kuldotha Forgemaster" => vec![ability(
            "{T}, sacrifice three artifacts: search your library for an artifact card, put it onto the battlefield",
            forgemaster,
        )],
        "Thrasios, Triton Hero" => vec![
            ability(
                "{4}: scry 1, then reveal the top card: a land goes onto the battlefield tapped, else draw it",
                |g, p, m| thrasios(g, p, m, 1),
            ),
            ability("{4}, again and again: activate it N times", |g, p, m| thrasios_many(g, p, m)),
        ],
        "Walking Ballista" => vec![
            ability(
                format!(
                    "{{{}}}: put a +1/+1 counter on Walking Ballista{}",
                    shown(g, p, src, 4).0,
                    shown(g, p, src, 4).1
                ),
                ballista_grow,
            ),
            ability("remove a +1/+1 counter: 1 damage to any target", ballista_ping),
        ],
        "Batterskull" => {
            let (n, note) = shown(g, p, src, 3);
            vec![ability(format!("{{{n}}}: return Batterskull to its owner's hand{note}"), skull)]
        }
        "Endless Atlas" => vec![ability("{2}, {T}: draw a card (three or more lands with the same name)", atlas)],
        "Planar Bridge" if x.neutered => vec![], // it has lost its abilities
        "Planar Bridge" => {
            let (n, note) = shown(g, p, src, crate::impls::kr_bridge::COST);
            vec![ability(
                format!(
                    "{{{n}}}, {{T}}: search your library for a permanent card, put it onto the battlefield, then shuffle{note}"
                ),
                planar_bridge,
            )]
        }
        "Expedition Map" => {
            let (n, note) = shown(g, p, src, 2);
            vec![ability(
                format!("{{{n}}}, {{T}}, sacrifice: search your library for a land card, put it into your hand{note}"),
                expedition_map,
            )]
        }
        "Urza's Tome" => vec![ability(
            "{3}, {T}: draw a card, then discard a card unless you exile a historic card from your graveyard",
            urzas_tome,
        )],
        _ => vec![],
    }
}

fn monolith(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if !g.perm(m).tapped {
        return Ok(Some("Grim Monolith is already untapped.".into()));
    }
    let cost = cost_of(g, p, m, 4);
    if let Some(why) = need(g, p, cost, "", "Grim Monolith") {
        return Ok(Some(why));
    }
    if let Some(why) = mana::pay_from_pool(g, p, cost, "") {
        return Ok(Some(why));
    }
    crate::glog!(g, "  {} activates Grim Monolith: untap it", g.player(p).name);
    // an ability on the stack: the Rings of Brighthearth copy untaps it too
    stack::ability_run(g, p, Some(m), None, "untap Grim Monolith", None, None, |g| {
        if live(g, m) {
            g.perm_mut(m).tapped = false;
        }
        Ok(())
    })?;
    Ok(None)
}

fn torque(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if let Some(why) = tap_ok(g, m, false) {
        return Ok(Some(why));
    }
    let tg: Vec<PermId> = targets(g, p).into_iter().filter(|&x| !g.perm(x).ttypes.contains(&"land")).collect();
    let Some(t) = cards::pick_perm(
        g,
        p,
        "target",
        "Liquimetal Torque: which permanent becomes an artifact?",
        &tg,
        Some("cancel"),
    )?
    else {
        return Ok(None);
    };
    via_ability(g, p, m, crate::impls::karn_engines::torque_go, t.0 as i64, "Liquimetal Torque")
}

fn tome(g: &mut Game, p: PlayerId, m: PermId, draw: bool) -> Res<Why> {
    if let Some(why) = tap_ok(g, m, false) {
        return Ok(Some(why));
    }
    if draw && let Some(why) = need(g, p, 2, "", "Mazemind Tome") {
        return Ok(Some(why));
    }
    via_ability(g, p, m, crate::impls::karn_engines::mazemind_go, draw as i64, "Mazemind Tome")
}

/// Mishra's Bauble / Urza's Bauble: {T}, sacrifice: look at the top card of a player's library (or a random card of
/// their hand); draw a card at the beginning of the next upkeep
fn bauble(g: &mut Game, p: PlayerId, m: PermId, hand: bool) -> Res<Why> {
    if let Some(why) = tap_ok(g, m, false) {
        return Ok(Some(why));
    }
    let who: Vec<PlayerId> = crate::engine::values::target_players(g, p, crate::cards::Colors::NONE)
        .into_iter()
        .filter(|&q| !hand || !g.player(q).hand.is_empty())
        .collect();
    if who.is_empty() {
        return Ok(Some("No player you can target has a card to look at.".into()));
    }
    let labels: Vec<String> = who.iter().map(|&q| legal::describe_target(g, p, Target::Player(q))).collect();
    let nm = g.perm(m).name.to_string();
    let prompt = format!(
        "{nm}: look at {} of which player?",
        if hand { "a random card in the hand" } else { "the top card of the library" }
    );
    let Some(k) = choices::choose(g, p, "target", &prompt, &labels, Some("cancel"), None)? else { return Ok(None) };
    let q = who[k];
    g.perm_mut(m).tapped = true;
    die(g, m, "sac")?;
    crate::glog!(g, "  {} sacrifices {} (draws at the next upkeep)", g.player(p).name, nm);
    let cd = g.perm(m).cd.unwrap();
    stack::ability_run_w(
        g,
        p,
        None,
        Some(cd),
        "look at a card; draw at the next upkeep",
        None,
        None,
        0.0,
        |g, is_copy| {
            let mut q = q;
            if is_copy {
                // "you may choose a new target for the copy"
                let labels: Vec<String> =
                    who.iter().map(|&x| legal::describe_target(g, p, Target::Player(x))).collect();
                let prompt = format!(
                    "The copy of {nm}'s ability: look at {} of which player?",
                    if hand { "a random card in the hand" } else { "the top card of the library" }
                );
                if let Some(k) = choices::choose(g, p, "target", &prompt, &labels, Some("keep the target"), None)? {
                    q = who[k];
                }
            }
            let seen = if hand {
                let h = g.player(q).hand.clone();
                (!h.is_empty()).then(|| h[g.rng.below(h.len() as u64) as usize])
            } else {
                g.player(q).library.last().copied()
            };
            let qn = g.player(q).name.to_string();
            let text = match seen {
                Some(c) => format!(
                    "{nm}: {}'s {} is {}. You draw a card at the beginning of the next upkeep.",
                    qn,
                    if hand { "random card" } else { "top card" },
                    g.db.get(c).name
                ),
                None => format!("{nm}: {qn} has no card there. You draw a card at the beginning of the next upkeep."),
            };
            choices::choose_one(g, p, "choose", &text, &["OK".to_string()])?;
            g.player_mut(p).delayed_draws += 1;
            Ok(())
        },
    )?;
    Ok(None)
}

fn disk(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if let Some(why) = tap_ok(g, m, false).or_else(|| need(g, p, 1, "", "Nevinyrral's Disk")) {
        return Ok(Some(why));
    }
    via_ability(g, p, m, crate::impls::karn_cards::disk_go, 0, "Nevinyrral's Disk")
}

fn stone_mark(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if let Some(why) = tap_ok(g, m, false).or_else(|| need(g, p, 4, "", "Oblivion Stone")) {
        return Ok(Some(why));
    }
    let tg = targets(g, p);
    let Some(t) = cards::pick_perm(
        g,
        p,
        "target",
        "Oblivion Stone: put a fate counter on which permanent?",
        &tg,
        Some("cancel"),
    )?
    else {
        return Ok(None);
    };
    via_ability(g, p, m, crate::impls::karn_cards::stone_mark, t.0 as i64, "Oblivion Stone")
}

fn stone_wipe(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if let Some(why) = tap_ok(g, m, false).or_else(|| need(g, p, 5, "", "Oblivion Stone")) {
        return Ok(Some(why));
    }
    via_ability(g, p, m, crate::impls::karn_cards::stone_wipe, 0, "Oblivion Stone")
}

fn bomb_tick(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if let Some(why) = tap_ok(g, m, false) {
        return Ok(Some(why));
    }
    via_ability(g, p, m, crate::impls::karn_cards::bomb_tick, 0, "Ratchet Bomb")
}

fn bomb_blow(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if let Some(why) = tap_ok(g, m, false) {
        return Ok(Some(why));
    }
    via_ability(g, p, m, crate::impls::karn_cards::bomb_blow, 0, "Ratchet Bomb")
}

fn lantern_exile(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if let Some(why) = tap_ok(g, m, false) {
        return Ok(Some(why));
    }
    g.perm_mut(m).tapped = true;
    die(g, m, "sac")?;
    let cd = g.perm(m).cd.unwrap();
    crate::glog!(g, "  {} sacrifices Soul-Guide Lantern", g.player(p).name);
    stack::ability_run(g, p, None, Some(cd), "exile each opponent's graveyard", None, None, |g| {
        for q in g.opps(p).collect::<Vec<_>>() {
            let gy = std::mem::take(&mut g.player_mut(q).gy);
            g.player_mut(q).exile.extend(gy);
        }
        crate::glog!(g, "    each opponent's graveyard is exiled");
        Ok(())
    })?;
    Ok(None)
}

fn lantern_draw(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if let Some(why) = tap_ok(g, m, false).or_else(|| need(g, p, 1, "", "Soul-Guide Lantern")) {
        return Ok(Some(why));
    }
    if let Some(why) = mana::pay_from_pool(g, p, 1, "") {
        return Ok(Some(why));
    }
    g.perm_mut(m).tapped = true;
    die(g, m, "sac")?;
    let cd = g.perm(m).cd.unwrap();
    crate::glog!(g, "  {} sacrifices Soul-Guide Lantern", g.player(p).name);
    stack::ability_run(g, p, None, Some(cd), "draw a card", None, None, |g| zones::draw(g, p, 1, false))?;
    crate::engine::life::check_state(g)?;
    Ok(None)
}

fn hellkite_pump(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    let cost = cost_of(g, p, m, 2);
    if let Some(why) = need(g, p, cost, "", "Steel Hellkite") {
        return Ok(Some(why));
    }
    if let Some(why) = mana::pay_from_pool(g, p, cost, "") {
        return Ok(Some(why));
    }
    crate::glog!(g, "  {} pumps Steel Hellkite (+1/+0)", g.player(p).name);
    stack::ability_run(g, p, Some(m), None, "+1/+0", None, None, |g| {
        if live(g, m) {
            g.perm_mut(m).eot_pt.0 += 1;
        }
        Ok(())
    })?;
    Ok(None)
}

fn hellkite_x(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if g.perm(m).data.get(DataKey::Used) == Some(&Val::Stamp(g.turn_stamp())) {
        return Ok(Some("Steel Hellkite's {X} ability can be activated only once each turn.".into()));
    }
    if crate::impls::karn_cards::hit_players(g, m).is_empty() {
        return Ok(Some("Steel Hellkite hasn't dealt combat damage to a player this turn.".into()));
    }
    let hi = mana_in_pool(g, p);
    let Some(x) = pick_n(g, p, "Steel Hellkite", 0, hi)? else { return Ok(None) };
    if let Some(why) = need(g, p, x, "", "Steel Hellkite") {
        return Ok(Some(why));
    }
    via_ability(g, p, m, crate::impls::karn_cards::hellkite_go, x as i64, "Steel Hellkite")
}

/// Mystic Forge: cast the top card of the library (a counterspell in response to a spell on the stack, as from the hand)
fn forge_cast(g: &mut Game, p: PlayerId, top: crate::ids::CardId) -> Res<Why> {
    if g.db.get(top).tag(crate::tag::Tag::Ctr) {
        return super::human::cast_counterspell(g, p, top);
    }
    if let Some(why) = super::legal::check_cast_top(g, p, top) {
        return Ok(Some(why));
    }
    super::human::cast(g, p, top, "lib")
}

fn forge(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if let Some(why) = tap_ok(g, m, false) {
        return Ok(Some(why));
    }
    if !crate::engine::mana::can_pay_life(g, p, 1) {
        return Ok(Some("You can't pay 1 life.".into()));
    }
    via_ability(g, p, m, crate::impls::karn_engines::forge_exile, 0, "Mystic Forge")
}

fn overseer(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if let Some(why) = tap_ok(g, m, true) {
        return Ok(Some(why));
    }
    via_ability(g, p, m, crate::impls::karn_cards::overseer_go, 0, "Steel Overseer")
}

fn obelisk(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    let cost = cost_of(g, p, m, 7);
    if let Some(why) = tap_ok(g, m, false).or_else(|| need(g, p, cost, "", "Unstable Obelisk")) {
        return Ok(Some(why));
    }
    let tg = any_permanent(g, p);
    let Some(t) = cards::pick_perm(g, p, "target", "Unstable Obelisk: destroy which permanent?", &tg, Some("cancel"))?
    else {
        return Ok(None);
    };
    if let Some(why) = mana::pay_from_pool(g, p, cost, "") {
        return Ok(Some(why));
    }
    g.perm_mut(m).tapped = true;
    die(g, m, "sac")?;
    crate::glog!(g, "  {} activates Unstable Obelisk", g.player(p).name);
    let at = std::cell::Cell::new(t);
    stack::ability_run_w(
        g,
        p,
        Some(m),
        None,
        "destroy target permanent",
        Some(6.0),
        crate::engine::stack::aim_cell(&at, crate::engine::stack::rule::permanent),
        0.0,
        |g, is_copy| {
            let mut t = at.get();
            if is_copy {
                // "you may choose a new target for the copy"
                let now = any_permanent(g, p);
                let prompt = "The copy of Unstable Obelisk's ability: destroy which permanent?";
                if !now.is_empty()
                    && let Some(x) = cards::pick_perm(g, p, "target", prompt, &now, Some("keep the target"))?
                {
                    t = x;
                }
            }
            if live(g, t) && !(g.perm(t).owner != p && untargetable(g, t)) {
                crate::engine::removal::apply_removal(g, Some(p), t, "destroy", None)?;
            }
            Ok(())
        },
    )?;
    crate::engine::life::check_state(g)?;
    Ok(None)
}

fn forgemaster(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if let Some(why) = tap_ok(g, m, true) {
        return Ok(Some(why));
    }
    let mut arts: Vec<PermId> = g.player(p).perms.iter().copied().filter(|&x| live(g, x) && art_perm(g, x)).collect();
    if arts.len() < 3 {
        return Ok(Some("You need three artifacts to sacrifice.".into()));
    }
    let mut fodder = vec![];
    for i in 0..3 {
        let prompt = format!("Kuldotha Forgemaster: sacrifice which artifact? ({} of 3)", i + 1);
        let Some(x) = cards::pick_perm(g, p, "choose", &prompt, &arts, Some("cancel"))? else { return Ok(None) };
        arts.retain(|&y| y != x);
        fodder.push(x);
    }
    g.perm_mut(m).tapped = true;
    for x in fodder {
        crate::glog!(g, "  {} sacrifices {} to Kuldotha Forgemaster", g.player(p).name, g.perm(x).name);
        die(g, x, "sac")?;
    }
    stack::ability_run(g, p, Some(m), None, "search for an artifact", Some(6.0), None, |g| {
        let art = |g: &Game, c: CardId| {
            let d = g.db.get(c);
            d.types.has(Types::ARTIFACT) && !d.land
        };
        let got = choices::search(g, p, &art, 1, "Kuldotha Forgemaster: search for an artifact card", true)?;
        for c in got {
            crate::glog!(g, "    Kuldotha Forgemaster fetches {}", g.db.get(c).name);
            zones::enter(g, p, c, zones::Enter::default())?;
        }
        Ok(())
    })?;
    crate::engine::life::check_state(g)?;
    Ok(None)
}

/// Planar Bridge: {8}, {T}: search your library for a permanent card (any card but an instant or a sorcery), put it onto the
/// battlefield (it is not cast: no cast trigger), then shuffle. The {8} comes from the pool, Karn's mana included.
fn planar_bridge(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    let cost = cost_of(g, p, m, crate::impls::kr_bridge::COST);
    if g.perm(m).neutered {
        return Ok(Some("Planar Bridge has lost its abilities.".into()));
    }
    if let Some(why) = tap_ok(g, m, true).or_else(|| need(g, p, cost, "", "Planar Bridge")) {
        return Ok(Some(why));
    }
    if let Some(why) = mana::pay_from_pool(g, p, cost, "") {
        return Ok(Some(why));
    }
    g.perm_mut(m).tapped = true;
    crate::glog!(g, "  {} activates Planar Bridge", g.player(p).name);
    stack::ability_run(g, p, Some(m), None, "search for a permanent card", Some(7.0), None, |g| {
        let perm = |g: &Game, c: CardId| crate::impls::kr_bridge::is_permanent_card(g, c);
        let got = choices::search(g, p, &perm, 1, "Planar Bridge: search for a permanent card", true)?;
        for c in got {
            crate::impls::kr_bridge::put_onto_battlefield(g, p, c)?;
        }
        Ok(())
    })?;
    crate::engine::life::check_state(g)?;
    Ok(None)
}

fn ballista_grow(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    let cost = cost_of(g, p, m, 4);
    if let Some(why) = need(g, p, cost, "", "Walking Ballista") {
        return Ok(Some(why));
    }
    if let Some(why) = mana::pay_from_pool(g, p, cost, "") {
        return Ok(Some(why));
    }
    crate::glog!(g, "  {} activates Walking Ballista (+1/+1 counter)", g.player(p).name);
    stack::ability_run(g, p, Some(m), None, "+1/+1 counter", None, None, |g| {
        if live(g, m) {
            repl::put_plus(g, m, 1);
        }
        Ok(())
    })?;
    Ok(None)
}

fn ballista_ping(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if g.perm(m).plus < 1 {
        return Ok(Some("Walking Ballista has no +1/+1 counter to remove.".into()));
    }
    let tg = choices::damage_targets(g, p, Colors::NONE);
    if tg.is_empty() {
        return Ok(Some("There is no target.".into()));
    }
    let labels: Vec<String> = tg.iter().map(|&x| legal::describe_target(g, p, x)).collect();
    let Some(k) =
        choices::choose(g, p, "target", "Walking Ballista: 1 damage to which target?", &labels, Some("cancel"), None)?
    else {
        return Ok(None);
    };
    let t = tg[k];
    // several counters at once (a table shortcut: that many separate activations, one after another)
    let plus = g.perm(m).plus as u32;
    let n = if plus > 1 {
        let xs: Vec<u32> = choices::amount_choices(plus).into_iter().filter(|&x| x >= 1).collect();
        let labels: Vec<String> =
            xs.iter().map(|x| format!("{x} counter{}: {x} damage", if *x == 1 { "" } else { "s" })).collect();
        let prompt = format!(
            "Walking Ballista: remove how many counters (it has {plus}; each is a separate activation dealing 1 damage to {})?",
            legal::describe_target(g, p, t)
        );
        let Some(i) = choices::choose(g, p, "choose", &prompt, &labels, Some("cancel"), None)? else {
            return Ok(None);
        };
        xs[i]
    } else {
        1
    };
    // Rings of Brighthearth: one answer for all of the activations ({2} for each copy)
    let auto = if n > 1 && !stack::rings_of(g, p).is_empty() {
        let q = format!(
            "Rings of Brighthearth: pay {{2}} to copy each of the {n} activations (2 damage for each counter)?"
        );
        Some(choices::yes_no(g, p, &q)?)
    } else {
        None
    };
    stack::with_rings_auto(auto, || -> Res {
        for _ in 0..n {
            let alive = match t {
                Target::Player(q) => g.player(q).alive,
                Target::Perm(x) => live(g, x),
            };
            if g.perm(m).plus < 1 || !live(g, m) || !alive || g.over {
                break;
            }
            ping_once(g, p, m, t)?;
        }
        Ok(())
    })?;
    Ok(None)
}

/// one activation of Walking Ballista's ping: the counter is the cost (it shrinks, and dies at 0/0, whatever happens to
/// the ping), 1 damage for the ability and for each Rings of Brighthearth copy
fn ping_once(g: &mut Game, p: PlayerId, m: PermId, t: Target) -> Res {
    let by = choices::by(g, Some(m)); // lifelink as the ability is activated: last known information if it leaves
    g.perm_mut(m).plus -= 1;
    g.bf_ver += 1;
    super::combos::die_if_lethal(g, m)?; // 0/0: it dies before anyone has priority, and the ping still resolves
    crate::glog!(g, "  {} removes a counter from Walking Ballista", g.player(p).name);
    // (the ability's source is its card once the permanent is gone)
    let (src, cd) = if live(g, m) { (Some(m), None) } else { (None, g.perm(m).cd) };
    stack::ability_run_at(g, p, src, cd, "1 damage", None, &[t], stack::any_target(), |g, ts, _| {
        for &t in ts {
            choices::apply_damage_by(g, p, t, 1, "Walking Ballista", "burn", by)?;
        }
        Ok(())
    })?;
    crate::engine::life::check_state(g)
}

fn skull(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    // the payment is `skull_go`'s (the one the AI uses, with the same reductions): only the check is here
    if let Some(why) = need(g, p, cost_of(g, p, m, 3), "", "Batterskull") {
        return Ok(Some(why));
    }
    via_ability(g, p, m, crate::impls::karn_engines::skull_go, 0, "Batterskull")
}

fn atlas(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if let Some(why) = tap_ok(g, m, false) {
        return Ok(Some(why));
    }
    if !crate::impls::karn_engines::atlas_ready(g, p) {
        return Ok(Some("Endless Atlas needs three or more lands with the same name.".into()));
    }
    if let Some(why) = need(g, p, 2, "", "Endless Atlas") {
        return Ok(Some(why));
    }
    via_ability(g, p, m, crate::impls::karn_engines::atlas_go, 0, "Endless Atlas")
}

/// {T} of Mishra's Factory (animated): target Assembly-Worker gets +1/+1 until end of turn
fn factory_pump(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if let Some(why) = tap_ok(g, m, true) {
        return Ok(Some(why));
    }
    let tg: Vec<PermId> = targets(g, p).into_iter().filter(|&x| assembly_worker(g, x)).collect();
    let Some(t) =
        cards::pick_perm(g, p, "target", "Mishra's Factory: which Assembly-Worker gets +1/+1?", &tg, Some("cancel"))?
    else {
        return Ok(None);
    };
    g.perm_mut(m).tapped = true;
    pump(g, p, Some(m), None, t, (1, 1), &tg)
}

/// {1}, {T} of Mishra's Foundry (animated): target attacking Assembly-Worker gets +2/+2 until end of turn
fn foundry_pump(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if let Some(why) = tap_ok(g, m, true).or_else(|| need(g, p, 1, "", "Mishra's Foundry")) {
        return Ok(Some(why));
    }
    let tg: Vec<PermId> =
        targets(g, p).into_iter().filter(|&x| assembly_worker(g, x) && g.in_combat.contains(&x)).collect();
    if tg.is_empty() {
        return Ok(Some("There is no attacking Assembly-Worker to target.".into()));
    }
    let prompt = "Mishra's Foundry: which attacking Assembly-Worker gets +2/+2?";
    let Some(t) = cards::pick_perm(g, p, "target", prompt, &tg, Some("cancel"))? else { return Ok(None) };
    if let Some(why) = mana::pay_from_pool(g, p, 1, "") {
        return Ok(Some(why));
    }
    g.perm_mut(m).tapped = true;
    pump(g, p, Some(m), None, t, (2, 2), &tg)
}

/// the pump on the stack with its chosen target; a copy (Rings, Camera) chooses a new one from `cands`
fn pump(
    g: &mut Game,
    p: PlayerId,
    src: Option<PermId>,
    card: Option<CardId>,
    t: PermId,
    by: (i32, i32),
    cands: &[PermId],
) -> Res<Why> {
    let what = format!("{} gets +{}/+{}", g.perm(t).name, by.0, by.1);
    let at = std::cell::Cell::new(t);
    stack::ability_run_w(
        g,
        p,
        src,
        card,
        &what,
        None,
        crate::engine::stack::aim_cell(&at, crate::engine::stack::rule::among(cands)),
        0.0,
        |g, is_copy| {
            let mut t = at.get();
            if is_copy {
                let now: Vec<PermId> = cands.iter().copied().filter(|&x| live(g, x)).collect();
                let prompt = format!("The copy of the ability: which Assembly-Worker gets +{}/+{}?", by.0, by.1);
                if !now.is_empty()
                    && let Some(x) = cards::pick_perm(g, p, "target", &prompt, &now, Some("keep the target"))?
                {
                    t = x;
                }
            }
            if live(g, t) {
                g.perm_mut(t).eot_pt.0 += by.0;
                g.perm_mut(t).eot_pt.1 += by.1;
                g.bf_ver += 1;
                crate::glog!(g, "    {} gets +{}/+{} until end of turn", g.perm(t).name, by.0, by.1);
            }
            Ok(())
        },
    )?;
    Ok(None)
}

// ------------------------------------------------------------------ lands
/// the abilities of p's land l that this module lists
pub fn land_abilities(g: &Game, _p: PlayerId, l: PermId) -> Vec<LandAbility> {
    match &*lname(g, l) {
        "Bonders' Enclave" => {
            vec![ability("{3}, {T}: draw a card (you control a creature with power 4 or greater)", enclave)]
        }
        "Buried Ruin" => {
            vec![ability("{2}, {T}, sacrifice: return target artifact card from your graveyard to your hand", ruin)]
        }
        "Inventors' Fair" => vec![ability(
            "{4}, {T}, sacrifice: search your library for an artifact card, put it in your hand (three or more artifacts)",
            fair,
        )],
        "Mishra's Factory" => vec![
            ability("{1}: becomes a 2/2 Assembly-Worker artifact creature until end of turn", |g, p, l| {
                animate(g, p, l)
            }),
            ability("{T}: target Assembly-Worker gets +1/+1 until end of turn", |g, p, l| {
                land_pump(g, p, l, 0, (1, 1))
            }),
        ],
        "Mishra's Foundry" => vec![
            ability("{2}: becomes a 2/2 Assembly-Worker artifact creature until end of turn", |g, p, l| {
                animate(g, p, l)
            }),
            ability("{1}, {T}: target attacking Assembly-Worker gets +2/+2 until end of turn", |g, p, l| {
                land_pump(g, p, l, 1, (2, 2))
            }),
        ],
        "Treasure Vault" => vec![ability("{X}{X}, {T}, sacrifice: create X Treasure tokens", vault)],
        "Urza's Factory" => {
            vec![ability("{7}, {T}: create a 2/2 colorless Assembly-Worker artifact creature token", urza_factory)]
        }
        "Urza's Cave" => vec![ability(
            "{3}, {T}, sacrifice: search your library for a land card, put it onto the battlefield tapped",
            urzas_cave,
        )],
        "Urza's Saga" => vec![ability(
            "{2}, {T}: create a 0/0 Construct artifact creature that gets +1/+1 for each artifact you control (chapter II onward)",
            saga_construct,
        )],
        "War Room" => {
            vec![ability("{3}, {T}, pay life equal to the colors in your commander's identity: draw a card", war_room)]
        }
        _ => vec![],
    }
}

fn enclave(g: &mut Game, p: PlayerId, l: PermId) -> Res<Why> {
    if let Some(why) = land_tap_ok(g, l) {
        return Ok(Some(why));
    }
    let big = g.player(p).perms.iter().any(|&m| live(g, m) && g.is_creature(m) && epow(g, m) >= 4);
    if !big {
        return Ok(Some("Bonders' Enclave: you control no creature with power 4 or greater.".into()));
    }
    if let Some(why) = need(g, p, 3, "", "Bonders' Enclave") {
        return Ok(Some(why));
    }
    if let Some(why) = mana::pay_from_pool(g, p, 3, "") {
        return Ok(Some(why));
    }
    g.perm_mut(l).tapped = true;
    crate::glog!(g, "  {} activates Bonders' Enclave", g.player(p).name);
    let cd = g.perm(l).card();
    stack::ability_run(g, p, None, Some(cd), "draw a card", None, None, |g| zones::draw(g, p, 1, false))?;
    crate::engine::life::check_state(g)?;
    Ok(None)
}

fn ruin(g: &mut Game, p: PlayerId, l: PermId) -> Res<Why> {
    if let Some(why) = land_tap_ok(g, l) {
        return Ok(Some(why));
    }
    let arts: Vec<CardId> =
        g.player(p).gy.iter().copied().filter(|&c| g.db.get(c).types.has(Types::ARTIFACT)).collect();
    if arts.is_empty() {
        return Ok(Some("There is no artifact card in your graveyard.".into()));
    }
    if let Some(why) = need(g, p, 2, "", "Buried Ruin") {
        return Ok(Some(why));
    }
    let labels: Vec<String> = arts.iter().map(|&c| choices::card_label(g, c)).collect();
    let Some(k) =
        choices::choose(g, p, "target", "Buried Ruin: return which artifact card?", &labels, Some("cancel"), None)?
    else {
        return Ok(None);
    };
    let c = arts[k];
    if let Some(why) = mana::pay_from_pool(g, p, 2, "") {
        return Ok(Some(why));
    }
    let cd = g.perm(l).card();
    crate::impls::lands::sac_land(g, p, l)?;
    crate::glog!(g, "  {} sacrifices Buried Ruin", g.player(p).name);
    let what = format!("return {} to hand", g.db.get(c).name);
    stack::ability_run_w(g, p, None, Some(cd), &what, None, None, 0.0, |g, is_copy| {
        let mut c = c;
        if is_copy {
            // "you may choose a new target for the copy"
            let now: Vec<CardId> =
                g.player(p).gy.iter().copied().filter(|&c| g.db.get(c).types.has(Types::ARTIFACT)).collect();
            let labels: Vec<String> = now.iter().map(|&c| choices::card_label(g, c)).collect();
            let prompt = "The copy of Buried Ruin's ability: return which artifact card?";
            if let Some(k) = choices::choose(g, p, "target", prompt, &labels, Some("keep the target"), None)? {
                c = now[k];
            }
        }
        let pl = g.player_mut(p);
        if let Some(i) = pl.gy.iter().position(|&x| x == c) {
            pl.gy.remove(i);
            pl.hand.push(c);
        }
        Ok(())
    })?;
    Ok(None)
}

fn fair(g: &mut Game, p: PlayerId, l: PermId) -> Res<Why> {
    if let Some(why) = land_tap_ok(g, l) {
        return Ok(Some(why));
    }
    if crate::engine::values::artifact_count(g, p) < 3 {
        return Ok(Some("Inventors' Fair: you control fewer than three artifacts.".into()));
    }
    if let Some(why) = need(g, p, 4, "", "Inventors' Fair") {
        return Ok(Some(why));
    }
    run(g, p, Action::Plan { f: crate::impls::karn_engines::fair_go, arg: l.0 as i64 }, "Inventors' Fair")
}

fn war_room(g: &mut Game, p: PlayerId, l: PermId) -> Res<Why> {
    if let Some(why) = land_tap_ok(g, l) {
        return Ok(Some(why));
    }
    let n = g.player(p).ident.count() as i32;
    if !crate::engine::mana::can_pay_life(g, p, n) {
        return Ok(Some(format!("War Room: you can't pay {n} life.")));
    }
    if let Some(why) = need(g, p, 3, "", "War Room") {
        return Ok(Some(why));
    }
    run(g, p, Action::Plan { f: crate::impls::lands::war_room_go, arg: l.0 as i64 }, "War Room")
}

fn vault(g: &mut Game, p: PlayerId, l: PermId) -> Res<Why> {
    if let Some(why) = land_tap_ok(g, l) {
        return Ok(Some(why));
    }
    let Some(x) = pick_n(g, p, "Treasure Vault ({X}{X})", 0, mana_in_pool(g, p) / 2)? else {
        return Ok(None);
    };
    if let Some(why) = need(g, p, 2 * x, "", "Treasure Vault") {
        return Ok(Some(why));
    }
    if let Some(why) = mana::pay_from_pool(g, p, 2 * x, "") {
        return Ok(Some(why));
    }
    let cd = g.perm(l).card();
    crate::impls::lands::sac_land(g, p, l)?;
    crate::glog!(g, "  {} sacrifices Treasure Vault for {} Treasure(s)", g.player(p).name, x);
    stack::ability_run(g, p, None, Some(cd), &format!("create {x} Treasure tokens"), None, None, |g| {
        zones::add_treasure(g, p, x as i32)
    })?;
    Ok(None)
}

fn urza_factory(g: &mut Game, p: PlayerId, l: PermId) -> Res<Why> {
    if let Some(why) = land_tap_ok(g, l).or_else(|| need(g, p, 7, "", "Urza's Factory")) {
        return Ok(Some(why));
    }
    if let Some(why) = mana::pay_from_pool(g, p, 7, "") {
        return Ok(Some(why));
    }
    g.perm_mut(l).tapped = true;
    crate::glog!(g, "  {} activates Urza's Factory", g.player(p).name);
    let cd = g.perm(l).card();
    stack::ability_run(g, p, None, Some(cd), "create a 2/2 Assembly-Worker", None, None, |g| {
        let mut spec = Tokens::new(1, 2);
        spec.tgh = Some(2);
        spec.color = Some(Colors::NONE);
        spec.types = vec!["artifact", "assembly-worker"];
        zones::make_tokens(g, p, spec).map(|_| ())
    })?;
    Ok(None)
}

/// {1} / {2}: the land becomes a 2/2 Assembly-Worker artifact creature until end of turn (the engine's token standing
/// in for the land). A land that came under your control this turn is summoning sick.
fn animate(g: &mut Game, p: PlayerId, l: PermId) -> Res<Why> {
    let cost = crate::impls::karn::cost_of_land(g, l);
    let nm = lname(g, l);
    if let Some(why) = land_tap_ok(g, l).or_else(|| need(g, p, cost, "", &nm)) {
        return Ok(Some(why));
    }
    let new_land = g.player(p).land_turn == g.player(p).turns as i32 && g.player(p).lands.last() == Some(&l);
    if let Some(why) = mana::pay_from_pool(g, p, cost, "") {
        return Ok(Some(why));
    }
    let cd = g.perm(l).card();
    stack::ability_run(g, p, None, Some(cd), "becomes a creature", None, None, |g| {
        // a copy (Rings, Camera) finds the land already a creature: the creature stands in for the land until the
        // turn ends, so only the first of the copies and the original makes it
        if !g.player(p).lands.contains(&l) && !g.is_creature(l) {
            return Ok(());
        }
        let m = crate::impls::karn::animate(g, p, l);
        if new_land {
            g.perm_mut(m).sick = true;
        }
        Ok(())
    })?;
    Ok(None)
}

/// the land's own {T} ability (while it is not a creature): pump an Assembly-Worker; `pay` is the generic cost
fn land_pump(g: &mut Game, p: PlayerId, l: PermId, pay: u32, by: (i32, i32)) -> Res<Why> {
    let nm = lname(g, l);
    if let Some(why) = land_tap_ok(g, l).or_else(|| need(g, p, pay, "", &nm)) {
        return Ok(Some(why));
    }
    let attacking = by.0 == 2;
    let tg: Vec<PermId> = targets(g, p)
        .into_iter()
        .filter(|&x| assembly_worker(g, x) && (!attacking || g.in_combat.contains(&x)))
        .collect();
    if tg.is_empty() {
        return Ok(Some(format!(
            "{nm}: there is no {}Assembly-Worker to target.",
            if attacking { "attacking " } else { "" }
        )));
    }
    let prompt = format!("{nm}: which Assembly-Worker gets +{}/+{}?", by.0, by.1);
    let Some(t) = cards::pick_perm(g, p, "target", &prompt, &tg, Some("cancel"))? else { return Ok(None) };
    if pay > 0 {
        if let Some(why) = mana::pay_from_pool(g, p, pay, "") {
            return Ok(Some(why));
        }
    }
    g.perm_mut(l).tapped = true;
    let cd = g.perm(l).card();
    pump(g, p, None, Some(cd), t, by, &tg)
}

// ------------------------------------------------------------------ Thrasios, Triton Hero
/// the cost of Thrasios's ability: {4} (less with Training Grounds, Biomancer's Familiar)
fn thrasios_cost(g: &Game, p: PlayerId) -> u32 {
    crate::impls::t6_green1::creature_ability_cost(g, p, 4)
}

/// {4}: scry 1, then reveal the top card of your library; a land goes onto the battlefield tapped, anything else is put
/// into your hand. `times` activations in a row (each its own ability on the stack, with Rings of Brighthearth's offer)
fn thrasios(g: &mut Game, p: PlayerId, m: PermId, times: u32) -> Res<Why> {
    let cost = thrasios_cost(g, p);
    let mut done = 0;
    while done < times && !g.over && live(g, m) {
        if g.player(p).library.is_empty() {
            return Ok((done == 0).then(|| "Your library is empty.".to_string()));
        }
        if let Some(why) = need(g, p, cost, "", "Thrasios") {
            return Ok((done == 0).then_some(why));
        }
        if let Some(why) = mana::pay_from_pool(g, p, cost, "") {
            return Ok(Some(why));
        }
        crate::glog!(g, "  {} activates Thrasios", g.player(p).name);
        stack::ability_run(g, p, Some(m), None, "scry 1, then a land or a card", None, None, |g| {
            crate::impls::tymna_cards::thrasios_resolve(g, p)
        })?;
        crate::engine::life::check_state(g)?; // between two activations
        done += 1;
    }
    Ok(None)
}

/// Thrasios N times over (a table shortcut for a big pool: that many separate activations, one after another)
fn thrasios_many(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    let cost = thrasios_cost(g, p).max(1);
    let room = (mana_in_pool(g, p) / cost).min(g.player(p).library.len() as u32);
    let xs: Vec<u32> = choices::amount_choices(room).into_iter().filter(|&x| x >= 1).collect();
    if xs.is_empty() {
        return Ok(Some(format!(
            "Can't activate Thrasios. It costs {{{cost}}}; your mana pool has {}.",
            mana_in_pool(g, p)
        )));
    }
    let labels: Vec<String> = xs.iter().map(|x| format!("{x} time{}", if *x == 1 { "" } else { "s" })).collect();
    let prompt = format!("Thrasios: activate it how many times ({{{cost}}} each, from your pool)?");
    let Some(i) = choices::choose(g, p, "choose", &prompt, &labels, Some("cancel"), None)? else { return Ok(None) };
    let n = xs[i];
    let auto = if n > 1 && !stack::rings_of(g, p).is_empty() {
        let q = "Rings of Brighthearth: pay {2} to copy each activation (two reveals for each {4})?";
        Some(choices::yes_no(g, p, q)?)
    } else {
        None
    };
    stack::with_rings_auto(auto, || thrasios(g, p, m, n))
}

// ------------------------------------------------------------------ Expedition Map, Urza's Cave, Urza's Saga, Urza's Tome
/// Expedition Map: {2}, {T}, sacrifice: search your library for a land card, reveal it, put it into your hand
fn expedition_map(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    let cost = cost_of(g, p, m, 2);
    if let Some(why) = tap_ok(g, m, false).or_else(|| need(g, p, cost, "", "Expedition Map")) {
        return Ok(Some(why));
    }
    if let Some(why) = mana::pay_from_pool(g, p, cost, "") {
        return Ok(Some(why));
    }
    g.perm_mut(m).tapped = true;
    die(g, m, "sac")?;
    let cd = g.perm(m).cd.unwrap();
    crate::glog!(g, "  {} sacrifices Expedition Map", g.player(p).name);
    stack::ability_run_w(g, p, None, Some(cd), "search for a land card", None, None, 3.0, |g, _| {
        crate::impls::karn_engines::fetch_land(g, p, true, false).map(|_| ())
    })?;
    Ok(None)
}

/// Urza's Cave: {3}, {T}, sacrifice: search your library for a land card, put it onto the battlefield tapped
fn urzas_cave(g: &mut Game, p: PlayerId, l: PermId) -> Res<Why> {
    if let Some(why) = land_tap_ok(g, l).or_else(|| need(g, p, 3, "", "Urza's Cave")) {
        return Ok(Some(why));
    }
    if crate::engine::mana::moon_land(g, l) {
        return Ok(Some("Urza's Cave has lost its abilities.".into()));
    }
    if let Some(why) = mana::pay_from_pool(g, p, 3, "") {
        return Ok(Some(why));
    }
    g.perm_mut(l).tapped = true;
    let cd = g.perm(l).card();
    crate::glog!(g, "  {} sacrifices Urza's Cave", g.player(p).name);
    crate::impls::lands::sac_land(g, p, l)?;
    stack::ability_run_w(g, p, None, Some(cd), "search for a land card", None, None, 3.0, |g, _| {
        crate::impls::karn_engines::fetch_land(g, p, false, true).map(|_| ())
    })?;
    Ok(None)
}

/// Urza's Saga, chapter II onward: {2}, {T}: create a 0/0 Construct that gets +1/+1 for each artifact you control.
/// (Chapter I gives it {T}: Add {C}, a mana ability. The lore counters are `Player::sagas`; chapter III sacrifices it.)
fn saga_construct(g: &mut Game, p: PlayerId, l: PermId) -> Res<Why> {
    if crate::engine::mana::moon_land(g, l) {
        return Ok(Some("Urza's Saga has lost its abilities.".into()));
    }
    let lore = g.player(p).sagas.iter().find(|x| x.0 == l).map_or(0, |x| x.1);
    if lore < 2 {
        return Ok(Some("Urza's Saga has no lore counter II yet: the Construct ability comes with chapter II.".into()));
    }
    if let Some(why) = land_tap_ok(g, l).or_else(|| need(g, p, 2, "", "Urza's Saga")) {
        return Ok(Some(why));
    }
    if let Some(why) = mana::pay_from_pool(g, p, 2, "") {
        return Ok(Some(why));
    }
    g.perm_mut(l).tapped = true;
    crate::glog!(g, "  {} activates Urza's Saga", g.player(p).name);
    let cd = g.perm(l).card();
    stack::ability_run(g, p, None, Some(cd), "create a Construct token", None, None, |g| {
        let arts = crate::impls::common::construct_arts(g, p);
        crate::impls::common::make_construct(g, p, arts)
    })?;
    Ok(None)
}

/// Urza's Tome: {3}, {T}: draw a card, then discard a card unless you exile a historic card from your graveyard
fn urzas_tome(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if let Some(why) = tap_ok(g, m, false).or_else(|| need(g, p, 3, "", "Urza's Tome")) {
        return Ok(Some(why));
    }
    if let Some(why) = mana::pay_from_pool(g, p, 3, "") {
        return Ok(Some(why));
    }
    g.perm_mut(m).tapped = true;
    crate::glog!(g, "  {} activates Urza's Tome", g.player(p).name);
    let cd = g.perm(m).cd.unwrap();
    stack::ability_run(
        g,
        p,
        None,
        Some(cd),
        "draw a card, then discard unless you exile a historic card",
        None,
        None,
        |g| {
            zones::draw(g, p, 1, false)?;
            let hist: Vec<CardId> =
                g.player(p).gy.iter().copied().filter(|&c| crate::impls::karn_engines::historic(g, c)).collect();
            let mut labels: Vec<String> =
                hist.iter().map(|&c| format!("exile {}", choices::card_label(g, c))).collect();
            let hand = g.player(p).hand.clone();
            if !hand.is_empty() {
                labels.push("discard a card".into());
            }
            if labels.is_empty() {
                return Ok(()); // nothing to exile and nothing to discard
            }
            let k = choices::choose_one(
                g,
                p,
                "choose",
                "Urza's Tome: exile a historic card from your graveyard, or discard a card?",
                &labels,
            )?;
            if k < hist.len() {
                let c = hist[k];
                let pl = g.player_mut(p);
                if let Some(i) = pl.gy.iter().position(|&x| x == c) {
                    pl.gy.remove(i);
                    pl.exile.push(c);
                }
                crate::glog!(g, "    Urza's Tome: {} exiles {} from the graveyard", g.player(p).name, g.db.get(c).name);
            } else {
                let d = choices::pick_cards(g, p, &hand, 1, "Urza's Tome: discard which card?", "choose")?[0];
                zones::discard_cards(g, p, &[d])?;
            }
            Ok(())
        },
    )?;
    crate::engine::life::check_state(g)?;
    Ok(None)
}

// ------------------------------------------------------------------ enter triggers the person answers (Pithing Needle, Soul-Guide Lantern, Spine of Ish Sah)
/// Pithing Needle: "As this enters, choose a card name". The person picks from the names on the table: every permanent,
/// each player's commander and the cards in their own hand. The card, whose name it is (`DataKey::Imprint`).
pub fn name_for_needle(g: &Game, p: PlayerId) -> Res<Option<CardId>> {
    let mut cards: Vec<CardId> = vec![];
    let mut add = |c: CardId, g: &Game| {
        if !cards.iter().any(|&x| g.db.get(x).name == g.db.get(c).name) {
            cards.push(c);
        }
    };
    for q in g.players.iter().filter(|q| q.alive) {
        for &m in q.perms.iter().chain(q.lands.iter()) {
            if let Some(c) = g.perm(m).cd.filter(|_| g.perm(m).on_bf) {
                add(c, g);
            }
        }
        add(q.cmd, g);
        if let Some(c2) = q.cmd2 {
            add(c2, g);
        }
    }
    for &c in &g.player(p).hand {
        add(c, g);
    }
    cards.sort_by(|&a, &b| g.db.get(a).name.cmp(&g.db.get(b).name));
    if cards.is_empty() {
        return Ok(None);
    }
    let labels: Vec<String> = cards.iter().map(|&c| g.db.get(c).name.to_string()).collect();
    let k = choices::choose_one(
        g,
        p,
        "choose",
        "Pithing Needle: choose a card name (activated abilities of sources with that name can't be activated)",
        &labels,
    )?;
    Ok(Some(cards[k]))
}

/// Soul-Guide Lantern: when it enters, exile target card from a graveyard (any graveyard). A triggered ability
/// (model-gaps-b3): it goes through `trigger_window` like the engine's other enter triggers, so the table may respond,
/// a Peter Parker's Camera may copy it (the copy asks for a new target) and Rings of Brighthearth offers no copy
/// (Rings copies activated abilities only). As with Spine of Ish Sah, the card is chosen after the window (the
/// engine's probe run stops at the first window; asking before it asked twice). Its importance is 5, so a person with
/// a Camera ready gets priority on it (`urdragon::camera_window`).
pub fn lantern_enters(g: &mut Game, src: PermId) -> Res {
    let o = g.perm(src).owner;
    let graveyards = |g: &Game| -> Vec<(PlayerId, CardId)> {
        g.players.iter().filter(|q| q.alive).flat_map(|q| q.gy.iter().map(move |&c| (q.id, c))).collect()
    };
    if graveyards(g).is_empty() {
        return Ok(()); // no target: it does not trigger
    }
    if !crate::engine::stack::trigger_window(g, o, Some(src), "exile a card from a graveyard", Some(5.0))? {
        return Ok(());
    }
    let cands = graveyards(g); // (the table may have changed them in response)
    if cands.is_empty() {
        return Ok(());
    }
    let labels: Vec<String> = cands
        .iter()
        .map(|&(q, c)| format!("{} ({}'s graveyard)", choices::card_label(g, c), g.player(q).name))
        .collect();
    let k = choices::choose_one(g, o, "target", "Soul-Guide Lantern: exile which card from a graveyard?", &labels)?;
    let (q, c) = cands[k];
    let pl = g.player_mut(q);
    if let Some(i) = pl.gy.iter().position(|&x| x == c) {
        pl.gy.remove(i);
        pl.exile.push(c);
        crate::glog!(g, "    Soul-Guide Lantern exiles {}", g.db.get(c).name);
    }
    Ok(())
}

/// Spine of Ish Sah: when it enters, destroy target permanent (any permanent, a land too)
pub fn spine_enters(g: &mut Game, src: PermId) -> Res {
    let o = g.perm(src).owner;
    let Some(cd) = g.perm(src).cd else { return Ok(()) };
    // asked after the trigger's window (the engine's probe run stops at the first window: asking before asked twice)
    if !crate::engine::stack::trigger_window(g, o, Some(src), "destroy target permanent", Some(6.0))? {
        return Ok(());
    }
    let mut cands: Vec<(PlayerId, PermId)> = vec![];
    for q in g.players.iter().filter(|q| q.alive) {
        for &m in q.perms.iter().chain(q.lands.iter()) {
            let x = g.perm(m);
            if x.on_bf && !x.phased && !(x.owner != o && untargetable(g, m)) {
                cands.push((q.id, m));
            }
        }
    }
    if cands.is_empty() {
        return Ok(());
    }
    let labels: Vec<String> = cands.iter().map(|&(_, m)| legal::describe_target(g, o, Target::Perm(m))).collect();
    let k = choices::choose_one(g, o, "target", "Spine of Ish Sah: destroy which permanent?", &labels)?;
    let (q, t) = cands[k];
    if g.player(q).lands.contains(&t) {
        crate::impls::fixes::destroy_land(g, q, t)?;
    } else {
        crate::engine::removal::apply_removal(g, Some(o), t, "destroy", Some(cd))?;
    }
    Ok(())
}
