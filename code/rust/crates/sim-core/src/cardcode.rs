//! Card code outside the hook table: Python's `cardimpl.py` dispatch helpers and the shared functions of
//! `cards/impl/*.py` that the engine calls by name (Blood Moon, Plaza of Heroes, regeneration, Treasures ...).
//! The engine calls these exactly where the Python does; each delegates to the ported card code (`impls/*`, `ai/*`).

use crate::ai::hand_key; // --- phase4-hand-off
use crate::engine::cost::Cost;
use crate::engine::hooks;
use crate::engine::repl;
use crate::flow::Res;
use crate::hooks::{CardImpl, Event, Opt};
use crate::ids::{CardId, PermId, PlayerId};
use crate::pysum::PySum;
use crate::state::{DataKey, Game, Val};
use crate::sym::{Sym, intern};

/// cardimpl.blood_moon: Blood Moon / Magus of the Moon in play (nonbasic lands tap for R)
pub fn blood_moon(g: &Game) -> bool {
    crate::impls::common::blood_moon(g)
}

/// rules.dryad_colors: Dryad of the Ilysian Grove: p's lands tap for any colour in its identity
pub fn dryad_colors(g: &Game, p: PlayerId) -> bool {
    crate::impls::rules::dryad_colors(g, p)
}

/// a card's code, if it has any
fn imp_of(g: &Game, c: CardId) -> Option<CardImpl> {
    g.registry.get(c).copied()
}

/// a land with its own colour rules (CI.LAND_COLS: Plaza of Heroes, Unclaimed Territory, Vivid lands, Gemstone
/// Mine ...). None: the land's `c` tag decides.
pub fn land_colors(g: &Game, p: PlayerId, l: PermId) -> Option<crate::cards::Colors> {
    imp_of(g, g.perm(l).card())?.land_cols.map(|f| f(g, p, l))
}

/// CI.DYN_MANA, the mana a land makes now (Gaea's Cradle). None: its tag's amount.
pub fn dyn_mana_land(g: &Game, p: PlayerId, l: PermId) -> Option<u32> {
    // (a source whose ability costs mana: what one tap of it adds)
    if let Some(spec) = g.db.get(g.perm(l).card()).activation {
        return Some(crate::engine::mana::net_tap(g, p, l, spec));
    }
    imp_of(g, g.perm(l).card())?.dyn_mana_land.map(|f| f(g, p, l))
}

/// CI.DYN_MANA for a nonland permanent (Priest of Titania)
pub fn dyn_mana_perm(g: &Game, p: PlayerId, m: PermId) -> Option<u32> {
    if let Some(spec) = g.perm(m).cd.and_then(|c| g.db.get(c).activation) {
        return Some(crate::engine::mana::net_tap(g, p, m, spec));
    }
    imp_of(g, g.perm(m).cd?)?.dyn_mana_perm.map(|f| f(g, p, m))
}

/// CI.locked(g, m, kind) (zur.locked): an Aura locks m (Arrest: no activated abilities; Pacify: can't attack).
/// zur.py's lock Auras: Arrest, Prison Sentence, Luminous Bonds, Bound in Silence, Encrust.
pub fn locked(g: &Game, m: PermId, kind: &str) -> bool {
    crate::impls::zur::locked(g, m, kind)
}

/// rules.halfling_colors: Delighted Halfling's coloured mana only pays for legendary spells (None: colourless)
pub fn halfling_colors(g: &Game, p: PlayerId) -> Option<crate::cards::Colors> {
    crate::impls::rules::halfling_colors(g, p)
}

/// mine.is_legendary: a legendary card, or your Ring-bearer (Champion's Helm's hexproof needs a legendary creature)
pub fn is_legendary(g: &Game, m: PermId) -> bool {
    crate::impls::mine::is_legendary(g, m)
}

/// CI.attached_prot (common.attached_prot): colours m's Auras give it protection from
pub fn attached_prot(g: &Game, m: PermId) -> crate::cards::Colors {
    crate::impls::common::attached_prot(g, m)
}

/// CI.garland_check (legends.garland_check): Garland's steals end when their player loses the crown or leaves
pub fn garland_check(g: &mut Game) {
    crate::impls::legends::garland_check(g)
}

/// your own Auras on m (common.auras_on, excluding locks: CI.LOCKS)
pub fn own_auras_on(g: &Game, m: PermId) -> usize {
    crate::impls::common::own_auras_on(g, m)
}

/// how close a planeswalker is to its ultimate (common.ult_pressure, from its WALKERS entry)
pub fn ult_pressure(g: &Game, m: PermId) -> f64 {
    crate::impls::common::ult_pressure(g, m)
}

/// cardimpl.threat_value: what a permanent is worth removing beyond its tags (its card code and compiled abilities,
/// and the value of a combo piece)
pub fn threat_value(g: &Game, m: PermId) -> f64 {
    let Some(c) = g.perm(m).cd else { return 0.0 };
    crate::ai::pool::card_threat_value(g, c) + piece_threat(g, m) + crate::impls::marchesa::monument_threat(g, m)
}

/// how much of m's value is left under the Auras locking it (zur.lock_factor; zur.py's lock Auras only)
pub fn lock_factor(g: &Game, m: PermId) -> f64 {
    crate::impls::zur::lock_factor(g, m)
}

/// partials.hand_mana, Elvish Spirit Guide and kin: exile from hand for mana
pub fn hand_mana(g: &Game, p: PlayerId) -> Vec<crate::engine::mana::Unit> {
    crate::impls::partials::hand_mana(g, p)
}

/// partials.special_unit_paid, paying with a Scion (sacrifice it) or a card in hand (exile it)
pub fn special_unit_paid(g: &mut Game, p: PlayerId, u: crate::engine::mana::Unit) -> crate::flow::Res {
    crate::impls::partials::special_unit_paid(g, p, u)
}

/// CI.ON_TAP for a land (Vivid lands' charge counters ...)
pub fn on_tap_land(g: &mut Game, p: PlayerId, l: PermId, n: u32) -> crate::flow::Res {
    match imp_of(g, g.perm(l).card()).and_then(|i| i.on_tap_land) {
        Some(f) => f(g, p, l, n),
        None => Ok(()),
    }
}

/// CI.ON_TAP for a permanent (Heritage Druid, Mana Vault's damage ...)
pub fn on_tap_perm(g: &mut Game, p: PlayerId, m: PermId, n: u32) -> crate::flow::Res {
    match g.perm(m).cd.and_then(|c| imp_of(g, c)).and_then(|i| i.on_tap_perm) {
        Some(f) => f(g, p, m, n),
        None => Ok(()),
    }
}

/// engine.SELF_COST, a card's own cost change: Emry's affinity for artifacts. Embercleave (rules2); Draco's domain and
/// delve register `self_cost` on their cards (partials)
pub fn self_cost(g: &Game, p: PlayerId, c: crate::ids::CardId) -> i32 {
    match &*g.db.get(c).name {
        "Emry, Lurker of the Loch" => crate::impls::alela::emry_cost(g, p, c),
        "Embercleave" => crate::impls::rules2::embercleave_cost(g, p),
        _ => imp_of(g, c).and_then(|i| i.self_cost).map_or(0, |f| f(g, p, c)),
    }
}

/// the X the AI casts c for when `cost_of` prices it (`CardImpl::auto_x`): None when the card has no such slot, Some(None)
/// when it has one and cannot pay for any X
pub fn auto_x(g: &Game, p: PlayerId, c: crate::ids::CardId) -> Option<Option<i32>> {
    g.registry.get(c).and_then(|i| i.auto_x).map(|f| f(g, p, c))
}

/// rules.revolt: a permanent of p's left the battlefield this turn
pub fn revolt(g: &Game, p: PlayerId) -> bool {
    g.player(p).left_turn == Some(g.turn_stamp())
}

/// rules.spare_after: can p pay a tax of n (Rhystic Study, Smothering Tithe) and still cast the most expensive spell
/// it could cast now (any spell on its own turn, an instant or flash card on someone else's)? Cards it can't afford
/// anyway don't stop it paying.
pub fn spare_after(g: &Game, p: PlayerId, n: u32) -> bool {
    use crate::engine::mana::{can_pay, cost_of, total_mana};
    // (nor what a line under way still has to pay: `reserve::keeping`)
    if !can_pay(g, p, n, "", false) || !crate::engine::reserve::spares(g, p, n) {
        return false;
    }
    let avail = total_mana(g, p, false);
    let own = g.active == Some(p);
    let need = g
        .player(p)
        .hand
        .iter()
        .filter(|&&c| {
            let d = g.db.get(c);
            !d.land && (own || d.instant || d.tag(crate::tag::Tag::Flash) || crate::engine::cast::grants_flash(g, p, c))
        })
        .map(|&c| {
            let cost = cost_of(g, p, c);
            cost.total()
        })
        .filter(|&mv| mv <= avail)
        .max()
        .unwrap_or(0);
    avail >= n + need
}

/// rules.tithe_unpaid: Smothering Tithe: p pays {2} when it can spare the mana; true: unpaid, so the Tithe's owner
/// gets a Treasure.
pub fn tithe_unpaid(g: &mut Game, p: PlayerId) -> Res<bool> {
    let prev = g.pay_for.take();
    let result = crate::engine::mana::not_for_ability(g, |g| tithe_unpaid_inner(g, p));
    g.pay_for = prev;
    result
}

fn tithe_unpaid_inner(g: &mut Game, p: PlayerId) -> Res<bool> {
    if crate::human::is_human(g, p) {
        let paid = crate::human::choices::pay_tax(g, p, 2, "Smothering Tithe (or its owner gets a Treasure)")?;
        return Ok(!paid);
    }
    if spare_after(g, p, 2) {
        return Ok(!crate::engine::mana::pay(g, p, 2, "", false)?.checked());
    }
    Ok(true)
}

/// rules.rhystic_unpaid, as tithe_unpaid for Rhystic Study's {1}.
pub fn rhystic_unpaid(g: &mut Game, p: PlayerId) -> Res<bool> {
    let prev = g.pay_for.take();
    let result = crate::engine::mana::not_for_ability(g, |g| rhystic_unpaid_inner(g, p));
    g.pay_for = prev;
    result
}

fn rhystic_unpaid_inner(g: &mut Game, p: PlayerId) -> Res<bool> {
    if crate::human::is_human(g, p) {
        let paid = crate::human::choices::pay_tax(g, p, 1, "Rhystic Study (or its owner draws a card)")?;
        return Ok(!paid);
    }
    if spare_after(g, p, 1) {
        return Ok(!crate::engine::mana::pay(g, p, 1, "", false)?.checked());
    }
    Ok(true)
}

/// topdeck.scry: scry n, or surveil n (the AI's ordering is ai::topdeck)
pub fn scry(g: &mut Game, p: PlayerId, n: i32, surveil: bool) -> Res {
    crate::ai::topdeck::scry(g, p, n, surveil)
}

/// marchesa.marchesa_dies: creature m that p controlled died (Marchesa's return trigger)
pub fn marchesa_dies(g: &mut Game, p: PlayerId, m: PermId) -> Res {
    crate::impls::marchesa::marchesa_dies(g, p, m)
}

/// CI.apply_lock (zur.apply_lock: Arrest, Encrust ...): the entering lock Aura enchants m
pub fn apply_lock(g: &mut Game, actor: Option<PlayerId>, m: PermId, kind: Sym) -> Res {
    crate::impls::zur::apply_lock(g, actor, m, kind)
}

/// CI.muld_mark (mine.muld_mark): Muldrotha's permanent type `kind` was played from the graveyard this turn
pub fn muld_mark(g: &mut Game, p: PlayerId, kind: Sym) -> Res {
    crate::impls::mine::muld_mark(g, p, kind);
    Ok(())
}

/// rules.emblem_draw: Teferi's emblem exiles an opposing permanent whenever p draws
pub fn emblem_draw(g: &mut Game, p: PlayerId) -> Res {
    crate::impls::rules::emblem_draw(g, p)
}

/// sheoldred.seph_emblem_dies: Sephiroth's emblem drains whenever any creature dies
pub fn emblem_dies(g: &mut Game) -> Res {
    crate::impls::sheoldred::seph_emblem_dies(g)
}

/// rules2.chatterfang_squirrels: Chatterfang makes that many Squirrels whenever p makes tokens
pub fn chatterfang_squirrels(g: &mut Game, p: PlayerId, n: i32) -> Res {
    crate::impls::rules2::chatterfang_squirrels(g, p, n)
}

/// partials.bestow_fall: a bestowed Eidolon on m becomes a creature when m leaves
pub fn bestow_fall(g: &mut Game, m: PermId) -> Res {
    crate::impls::partials::bestow_fall(g, m)
}

/// partials.answer_ability: counter an opponent's important ability on top of the stack (Tishana's Tidebinder,
/// Azorius Guildmage), then the flash cards written for the Tier 6 engine pass: Ertai Resurrected, Louisoix's
/// Sacrifice; `item` is the stack item's id
pub fn answer_ability(g: &mut Game, q: PlayerId, item: u32) -> Res {
    crate::impls::partials::answer_ability(g, q, item)?;
    let open = |g: &Game| g.stack.iter().any(|x| x.id == item && !x.countered);
    if open(g) {
        crate::impls::t6_legends2::ertai_answer(g, q, item)?;
    }
    if open(g) {
        crate::impls::t6_counters::louisoix_answer(g, q, item)?;
    }
    Ok(())
}

/// the AI q copies its own triggered ability on the stack (Peter Parker's Camera)
pub fn copy_ability(g: &mut Game, q: PlayerId, item: u32) -> Res {
    if !crate::impls::t6_copies::camera_copy(g, q, item)? {
        crate::impls::t12_brago_meren::resonator_copy(g, q, item)?; // --- Tiers 1/2 (brago-meren): Strionic Resonator
    }
    Ok(())
}

/// rules.emblem_cast: Chandra's and Venser's emblems on each spell p casts
pub fn emblem_cast(g: &mut Game, p: PlayerId, c: CardId) -> Res {
    crate::impls::rules::emblem_cast(g, p, c)
}

/// rules2.glimpse_draw: Glimpse of Nature draws for each creature spell
pub fn glimpse_draw(g: &mut Game, p: PlayerId, c: CardId) -> Res {
    crate::impls::rules2::glimpse_draw(g, p, c)
}

/// rules.transform_away: becomes a 3/3 Elk, a 0/1 Insect (mutate) or a Forest, with no abilities
pub fn transform_away(g: &mut Game, m: PermId, kind: Sym) -> Res {
    crate::impls::rules::transform_away(g, m, kind)
}

/// rules.ezuri_regen: Ezuri regenerates another valuable Elf for {G}
pub fn ezuri_regen(g: &mut Game, m: PermId) -> Res<bool> {
    crate::impls::rules::ezuri_regen(g, m)
}

/// partials.tidebinder_response: an outside deck flashes in Tishana's Tidebinder to counter m's enters trigger
pub fn tidebinder_response(g: &mut Game, p: PlayerId, m: PermId) -> Res<bool> {
    crate::impls::partials::tidebinder_response(g, p, m)
}

/// rules2.hullbreaker_counter: Hullbreaker Horror bounces spell c when q casts a cheap instant
pub fn hullbreaker_counter(g: &mut Game, q: PlayerId, c: CardId) -> Res<bool> {
    crate::impls::rules2::hullbreaker_counter(g, q, c)
}

/// rules.veil_respond: q answers a counterspell aimed at its spell with Veil of Summer
pub fn veil_respond(g: &mut Game, q: PlayerId, counter_item: u32) -> Res<bool> {
    crate::impls::rules::veil_respond(g, q, counter_item)
}

/// t1.tutor_named for Auras (Three Dreams): k Auras with different names to hand
pub fn tutor_auras(g: &mut Game, p: PlayerId, k: usize) -> Res {
    crate::impls::t1::tutor_named(g, p, &|g, c| g.db.get(c).has_subtype("aura"), k, "hand", "Three Dreams")?;
    Ok(())
}

/// common.AURA, for t1's Light-Paws and Flickering Ward: c has an entry in the Aura table (`c.name in IC.AURA`)
pub fn aura_known(g: &Game, c: CardId) -> bool {
    crate::impls::common::aura_spec(g, c).is_some()
}

/// common.AURA, for t1's Light-Paws: c's entry enchants your own creatures (`AURA[c]['target'] == 'own'`) and its
/// `host_ok` (if any) accepts host for player p
pub fn aura_own_fits(g: &Game, p: PlayerId, c: CardId, host: PermId) -> bool {
    crate::impls::common::aura_spec(g, c)
        .is_some_and(|a| a.target == "own" && a.host_ok.is_none_or(|ok| ok(g, p, host)))
}

/// common.SELF_PT for m (Kor Spiritdancer, Eidolon of Countless Battles ...): its own power/toughness rule, while
/// `g.selfpt` is on and its controller is in the game; (0, 0) without one. For common.attached_bonus.
pub fn self_pt(g: &Game, m: PermId) -> (i32, i32) {
    let x = g.perm(m);
    if !g.selfpt || !g.player(x.owner).alive {
        return (0, 0);
    }
    match x.cd.and_then(|c| imp_of(g, c)).and_then(|i| i.self_pt) {
        Some(f) => f(g, x.owner, m),
        None => (0, 0),
    }
}

/// mine.kindred_enter: Kindred Discovery draws when a creature of the named type entered without `enter` (an Orc
/// Army)
pub fn kindred_enter(g: &mut Game, p: PlayerId, m: PermId) -> Res {
    crate::impls::mine::kindred_enter(g, p, m)
}

/// CI.kaervek (mine.kaervek): Kaervek the Merciless's damage, q's, for p's spell c
pub fn kaervek(g: &mut Game, q: PlayerId, p: PlayerId, c: CardId, src: PermId) -> Res {
    crate::impls::mine::kaervek(g, q, p, c, src)
}

/// CI.ring_tempt (mine.ring_tempt): the Ring tempts p
pub fn ring_tempt(g: &mut Game, p: PlayerId) -> Res {
    crate::impls::mine::ring_tempt(g, p)
}

/// mine.proliferate_all: proliferate everything worth it (your counters and loyalty, opponents' poison and -1/-1)
pub fn proliferate_all(g: &mut Game, p: PlayerId) -> Res {
    crate::impls::mine::proliferate_all(g, p)
}

/// common.aura_fall: Auras on a permanent that left go to the graveyard (or back to hand)
pub fn aura_fall(g: &mut Game, m: PermId) -> Res {
    crate::impls::common::aura_fall(g, m)
}

/// common.umbra_save: umbra armor: an umbra on m is destroyed instead of m
pub fn umbra_save(g: &mut Game, m: PermId) -> Res<bool> {
    crate::impls::common::umbra_save(g, m)
}

/// lands.try_regenerate: a land that regenerates (Yavimaya Hollow) saves m from destruction
pub fn try_regenerate(g: &mut Game, m: PermId) -> Res<bool> {
    // --- Tiers 4/5 (krenko): Goblin Chirurgeon
    Ok(crate::impls::lands::try_regenerate(g, m)? || crate::impls::t45_krenko::chirurgeon_regen(g, m)?)
}

/// CI.gy_cards(owner, 'gy_dies'): cards in owner's graveyard see owner's creature m die (Nether Traitor)
pub fn gy_dies(g: &mut Game, owner: PlayerId, m: PermId) -> Res {
    let own = g.perm(m).cd;
    for c in g.player(owner).gy.clone() {
        if Some(c) != own
            && let Some(f) = imp_of(g, c).and_then(|i| i.gy_dies)
        {
            f(g, c, owner, m)?;
        }
    }
    Ok(())
}

/// CI.AS_ENTERS: as m enters, before any trigger (naming a creature type)
pub fn as_enters(g: &mut Game, p: PlayerId, m: PermId) -> Res {
    match g.perm(m).cd.and_then(|c| imp_of(g, c)).and_then(|i| i.as_enters) {
        Some(f) => f(g, p, m),
        None => Ok(()),
    }
}

/// CI.gy_cards(p, 'gy_landfall'): cards in p's graveyard see a land enter under p's control
pub fn gy_landfall(g: &mut Game, p: PlayerId) -> Res {
    for c in g.player(p).gy.clone() {
        if let Some(f) = imp_of(g, c).and_then(|i| i.gy_landfall) {
            f(g, c, p)?;
        }
    }
    Ok(())
}

/// each upkeep: cards in any graveyard see it (Command the Stage returns itself); f(g, card, owner)
pub fn gy_upkeep(g: &mut Game) -> Res {
    for q in 0..g.players.len() {
        let q = PlayerId(q as u8);
        for c in g.player(q).gy.clone() {
            if let Some(f) = imp_of(g, c).and_then(|i| i.gy_upkeep) {
                f(g, c, q)?;
            }
        }
    }
    Ok(())
}

/// CI.SELF_CAST: "when you cast this spell" (cascade)
pub fn self_cast(g: &mut Game, p: PlayerId, c: CardId) -> Res {
    match imp_of(g, c).and_then(|i| i.self_cast) {
        Some(f) => f(g, p, c),
        None => Ok(()),
    }
}

/// CI.hand_cards(p, 'hand_cast'): cards in p's hand see p cast c (Return the Favor)
pub fn hand_cast(g: &mut Game, p: PlayerId, c: CardId) -> Res {
    for x in g.player(p).hand.clone() {
        if let Some(f) = imp_of(g, x).and_then(|i| i.hand_cast) {
            f(g, x, p, c)?;
        }
    }
    Ok(())
}

/// CI.hand_cards(q, 'hand_opp_cast'): cards in q's hand see an opponent cast c (Dualcaster Mage)
pub fn hand_opp_cast(g: &mut Game, q: PlayerId, c: CardId) -> Res {
    for x in g.player(q).hand.clone() {
        if let Some(f) = imp_of(g, x).and_then(|i| i.hand_opp_cast) {
            f(g, x, q, c)?;
        }
    }
    Ok(())
}

/// CI.SELF_REGEN: m regenerates instead of being destroyed (the caller checks the cause and Rest in Peace-style
/// `noregen`)
pub fn self_regen(g: &mut Game, m: PermId) -> Res<bool> {
    if g.perm(m).neutered {
        return Ok(false);
    }
    match g.perm(m).cd.and_then(|c| imp_of(g, c)).and_then(|i| i.self_regen) {
        Some(f) => f(g, m),
        None => Ok(false),
    }
}

/// CI.marchesa_sac_worth (marchesa.marchesa_sac_worth): a creature Marchesa will return costs little to sacrifice
pub fn marchesa_sac_worth(g: &Game, m: PermId, v: f64) -> f64 {
    crate::impls::marchesa::marchesa_sac_worth(g, m, v)
}

/// CI.PROWESS: cards with prowess the keywords don't show (hand-tagged in Python's cardimpl)
pub fn is_prowess_card(g: &Game, c: CardId) -> bool {
    matches!(&*g.db.get(c).name, "Eris, Roar of the Storm" | "Harmonic Prodigy")
}

/// rules2.aura_ward: ward {2} from Sheltered by Ghosts
pub fn aura_ward(g: &Game, m: PermId) -> u32 {
    crate::impls::rules2::aura_ward(g, m)
        + crate::impls::green_cards::extra_ward(g, m)
        + crate::impls::t0_stella::boots_ward(g, m)
        + crate::impls::t45_urdragon::rith_ward(g, m) // --- Tiers 4/5 (urdragon): Rith, Liberated Primeval
        + crate::impls::t12_lightpaws::ward(g, m) // --- Tiers 1/2 (lightpaws): Chains of Custody, Thran Power Suit
        + crate::impls::card_models3::innkeeper_ward(g, m) // --- card-models-3: Innkeeper's Talent, level 2
        + crate::impls::karn_gilded_cards::thopteryx_ward(g, m) // Gold-Forged Thopteryx: legendary permanents, ward {2}
}

/// rules.removal_taxes (Terror of the Peaks, Phyrexian Obliterator): false stops the removal
pub fn removal_taxes(g: &mut Game, actor: Option<PlayerId>, m: PermId, kind: Sym) -> Res<bool> {
    crate::impls::rules::removal_taxes(g, actor, m, kind)
}

/// Skyclave Apparition remembers what it exiled (its owner gets an Illusion when it leaves: partials)
pub fn apparition_note(g: &mut Game, src: PermId, cd: Option<CardId>, owner: PlayerId) {
    crate::impls::partials::apparition_note(g, src, cd, owner)
}

/// combos: a modeled combo is ready in p's hand and battlefield (Python: `any(cmb.ready(g, p)[0] for cmb in COMBOS)`)
pub fn combo_ready(g: &Game, p: PlayerId) -> bool {
    crate::impls::combos::combo_ready(g, p)
}

// ------------------------------------------------------------------ M3: combat and the turn
/// rules.evasion_blocked: fear, intimidate, Signal Pest and kin: b can't block a
pub fn evasion_blocked(g: &Game, b: PermId, a: PermId) -> bool {
    if crate::impls::t0_captain::evasion_blocked(g, b, a) {
        return true; // Ant-Man: not by creatures with greater power
    }
    if crate::impls::cloud::evasion_blocked(g, b, a) {
        return true; // Wrecking Ball Arm, Trailblazer's Boots
    }
    if crate::impls::t45_krenko::mountainwalk(g, b, a) {
        return true; // --- Tiers 4/5 (krenko): Goblin King
    }
    if crate::impls::t12_kaalia_sythis::evasion_blocked(g, b, a) {
        return true; // --- Tiers 1/2 (kaalia-sythis): Serra's Emissary (protection from creatures)
    }
    crate::impls::rules::evasion_blocked(g, b, a)
        || crate::impls::bulk_white::exit_blocked(g, b, a)
        || crate::impls::t45_winota::evasion_blocked(g, b, a) // --- Tiers 4/5 (winota): Sundering Eruption
        || crate::impls::t45_heliod_zur::delney_blocked(g, b, a) // --- Tiers 4/5 (heliod-zur): Delney
}

/// CI.granted_kw: a static keyword grant from a hooked permanent (Teysa: tokens have vigilance and lifelink)
pub fn granted_kw(g: &Game, m: PermId, kw: &str) -> bool {
    if g.hooks.is_empty() {
        return false;
    }
    let kw = crate::sym::intern(kw);
    hooks::hooked(g, Event::GrantKw).iter().any(|(src, imp)| (imp.grant_kw.unwrap())(g, *src, m, kw))
}

/// mine.ring_unblockable (the Ring, level 1)
pub fn ring_unblockable(g: &Game, b: PermId, a: PermId) -> bool {
    crate::impls::mine::ring_unblockable(g, b, a)
}

/// mine.ring_blocked (the Ring, level 3)
pub fn ring_blocked(g: &Game, p: PlayerId, a: PermId, b: PermId) -> bool {
    crate::impls::mine::ring_blocked(g, p, a, b)
}

/// rules2.prot_vs (protection from creatures, from Demons and Dragons)
pub fn prot_vs(g: &Game, m: PermId, from: PermId) -> bool {
    crate::impls::rules2::prot_vs(g, m, from)
}

/// CI.kaldra_exile (legends.kaldra_exile: Sword of Kaldra exiles what it damages): true if it exiled
pub fn kaldra_exile(g: &mut Game, src: PermId, m: PermId) -> Res<bool> {
    crate::impls::legends::kaldra_exile(g, src, m)
}

/// mine.necromancer_attack (an attacking token copy of a graveyard creature)
pub fn necromancer_attack(g: &mut Game, p: PlayerId, m: PermId, c: CardId) -> Res<Vec<PermId>> {
    crate::impls::mine::necromancer_attack(g, p, m, c)
}

/// CI.keyword_attack: battle cry, mentor, dethrone (and Marchesa's: other creatures you control have dethrone),
/// exalted; attacking creature lands (Raging Ravine grows, Hive of the Eye Tyrant exiles a card). Returns new
/// attacking creatures (none so far)
pub fn keyword_attack(g: &mut Game, p: PlayerId, atk: &[PermId], d: PlayerId) -> Res<Vec<PermId>> {
    use crate::engine::values::{epow, has};
    use crate::state::DataKey;
    for &m in atk {
        let x = g.perm(m);
        // --- Tiers 4/5 (urza-yawgmoth): Blight Mound's Pests gain their life as they die instead
        if x.token && x.ttypes.contains(&"pest") && !crate::impls::t45_urza_yawgmoth::mound_pest(x) {
            crate::engine::life::gain(g, p, 1)?; // a Pest token: whenever it attacks, you gain 1 life
            continue;
        }
        if !(x.token && x.data.get(DataKey::Land).is_some()) {
            continue;
        }
        if x.name == "Raging Ravine" {
            repl::put_plus(g, m, 1);
        } else if x.name == "Hive of the Eye Tyrant" && !g.player(d).gy.is_empty() {
            let mut best: Option<(CardId, (bool, u32))> = None;
            for &c in &g.player(d).gy {
                let k = (g.db.get(c).creature, g.db.get(c).cmc);
                if best.is_none_or(|b| k > b.1) {
                    best = Some((c, k));
                }
            }
            let c = best.unwrap().0;
            let pl = g.player_mut(d);
            let i = pl.gy.iter().position(|&y| y == c).unwrap();
            pl.gy.remove(i);
            pl.exile.push(c);
        }
    }
    let grant = has(g, p, crate::tag::Tag::Marchesa); // Marchesa: other creatures you control have dethrone
    let any_kws = atk.iter().any(|&m| g.perm(m).cd.is_some_and(|c| !g.db.get(c).kws.is_empty()));
    let exalted = g.player(p).perms.iter().any(|&m| g.perm(m).cd.is_some_and(|c| g.db.get(c).has_kw("exalted")));
    if !grant && !any_kws && !exalted {
        return Ok(vec![]);
    }
    if g.over || !g.players.iter().any(|q| q.alive) {
        return Ok(vec![]); // an earlier attack trigger ended the game
    }
    let top = g.players.iter().filter(|q| q.alive).map(|q| q.life).max().unwrap_or(0);
    for &m in atk {
        if !(g.perm(m).on_bf && g.perm(m).owner == p) {
            continue;
        }
        let leader = g.player(d).life >= top;
        let Some(c) = g.perm(m).cd else {
            if grant && leader {
                repl::put_plus(g, m, 1); // a token attacking the life leader (the Army)
            }
            continue;
        };
        let d_ = g.db.get(c);
        let (dethrone, battle_cry, mentor) = (d_.has_kw("dethrone"), d_.has_kw("battle cry"), d_.has_kw("mentor"));
        if grant && !dethrone && leader {
            repl::put_plus(g, m, 1);
        }
        if battle_cry {
            for &x in atk {
                if x != m {
                    g.perm_mut(x).eot_pt.0 += 1;
                }
            }
        }
        if mentor {
            let pm = epow(g, m);
            let lesser: Vec<PermId> = atk
                .iter()
                .copied()
                .filter(|&x| x != m && g.perm(x).on_bf && g.perm(x).owner == p && epow(g, x) < pm)
                .collect();
            if let Some(x) = crate::engine::zones::max_by(&lesser, |x| epow(g, x) as f64) {
                repl::put_plus(g, x, 1);
            }
        }
        if dethrone && leader {
            repl::put_plus(g, m, 1);
        }
    }
    if atk.len() == 1 {
        let n = g
            .player(p)
            .perms
            .iter()
            .filter(|&&x| !g.perm(x).phased && g.perm(x).cd.is_some_and(|c| g.db.get(c).has_kw("exalted")))
            .count() as i32;
        if n > 0 {
            let e = &mut g.perm_mut(atk[0]).eot_pt;
            *e = (e.0 + n, e.1 + n);
        }
    }
    Ok(vec![])
}

/// CI.fire(g, 'blocks', p, atk, d, assign): hooks that see or change the blocks (Brimaz's blocking token). They
/// run here rather than through the trigger queue, since they edit `assign`; one with a `trigger_window` still gets
/// its own stack window.
pub fn blocks_hooks(g: &mut Game, p: PlayerId, atk: &[PermId], d: PlayerId, assign: &mut Vec<(PermId, PermId)>) -> Res {
    if g.hooks.is_empty() {
        return Ok(());
    }
    for (src, imp) in hooks::hooked(g, Event::Blocks) {
        (imp.blocks.unwrap())(g, src, p, atk, d, assign)?;
        if g.over {
            break;
        }
    }
    Ok(())
}

/// After blocks (ais.py): cards in the attacker's hand ('hand_blocks'); an outside
/// defender's 'defend' hooks (Yawgmoth), hand answers ('hand_defend') and lands ('land_defend'); an outside attacker's
/// ninjutsu. These are the AI's plays: nothing a person holds is cast, activated or paid here. A person has the declare
/// blockers step's priority for their own (`human::defense` for the cards that need it) and is asked about ninjutsu.
pub fn defend_hooks(
    g: &mut Game,
    p: PlayerId,
    atk: &mut Vec<PermId>,
    d: PlayerId,
    assign: &mut Vec<(PermId, PermId)>,
) -> Res {
    // (the cards these play by themselves are the AI's: a person casts and activates at their own priority, in the
    // declare blockers step: `human::defense`, Talon Gates' {4} in `human::cards`)
    let (person_atk, person_def) = (crate::human::is_human(g, p), crate::human::is_human(g, d));
    if !person_atk {
        for c in g.player(p).hand.clone() {
            if let Some(f) = imp_of(g, c).and_then(|i| i.hand_blocks) {
                f(g, c, p, atk, d, assign)?;
            }
        }
    }
    if !person_def && !crate::ai::is_main(hand_key(g, d)) {
        if !g.hooks.is_empty() {
            for (src, imp) in hooks::hooked(g, Event::Defend) {
                (imp.defend.unwrap())(g, src, d, p, atk, assign)?;
                if g.over {
                    return Ok(());
                }
            }
        }
        for c in g.player(d).hand.clone() {
            if let Some(f) = imp_of(g, c).and_then(|i| i.hand_defend) {
                f(g, c, d, p, atk, assign)?;
            }
        }
        for l in g.player(d).lands.clone() {
            if crate::engine::mana::moon_land(g, l) {
                continue; // Blood Moon: no abilities
            }
            if let Some(f) = imp_of(g, g.perm(l).card()).and_then(|i| i.land_defend) {
                f(g, l, d, p, atk, assign)?;
            }
        }
    }
    if person_atk || !crate::ai::is_main(hand_key(g, p)) {
        ninjutsu(g, p, atk, d, assign)?;
    }
    Ok(())
}

/// t4.ninjutsu (Yuriko's Ninjas swap in for unblocked attackers): changes the attack
pub fn ninjutsu(g: &mut Game, p: PlayerId, atk: &mut Vec<PermId>, d: PlayerId, assign: &mut [(PermId, PermId)]) -> Res {
    crate::impls::t4::ninjutsu(g, p, atk, d, assign)
}

/// Whether a legacy granted damage trigger or emblem has something to resolve for this hit.
pub fn has_combat_damage_cards(g: &Game, p: PlayerId, a: PermId) -> bool {
    g.player(p).insight == Some((g.turn_stamp(), a))
        || g.perm(a).eot_kw.contains(&"heirloom_draw")
        || g.perm(a).data.truthy(crate::state::DataKey::Cipher)
        || g.player(p).emblems.iter().any(|&e| matches!(e, "vraska" | "kaito"))
}

/// partials.insight_draw (Hunter's Insight) and rules.emblem_combat (Vraska's and Kaito's emblems) on combat damage
pub fn combat_damage_cards(g: &mut Game, p: PlayerId, a: PermId, d: PlayerId, dmg: i32) -> Res {
    crate::impls::partials::insight_draw(g, p, a, dmg)?;
    crate::impls::card_models3::cipher_hit(g, p, a)?; // --- card-models-3: cipher (Hidden Strings)
    crate::impls::karn_gilded_cards::heirloom_draw(g, p, a, dmg)?; // Herd Heirloom's grant: draw a card
    if !g.player(p).emblems.is_empty() {
        crate::impls::rules::emblem_combat(g, p, a, d, dmg)?;
    }
    Ok(())
}

/// CI.become_monarch: p becomes the monarch; Garland's steals from the old monarch end; 'monarch' hooks (Garland) run at
/// once; what Palace Jailers exiled returns (`t2::jail_release`)
pub fn become_monarch(g: &mut Game, p: PlayerId) -> Res {
    if g.monarch == Some(p) || !g.player(p).alive {
        return Ok(());
    }
    g.monarch = Some(p);
    crate::glog!(g, "    {} becomes the monarch", g.player(p).name);
    crate::impls::t2::jail_release(g, p)?; // Palace Jailer: what an opponent of its controller's crown frees
    crate::impls::garland::crown_moved(g, p);
    if g.garland {
        garland_check(g);
    }
    if !g.hooks.is_empty() {
        for (src, imp) in hooks::hooked(g, Event::Monarch) {
            (imp.monarch.unwrap())(g, src, p)?;
            if g.over {
                break;
            }
        }
    }
    Ok(())
}

/// mine.ring_damage (the Ring, level 4)
pub fn ring_damage(g: &mut Game, p: PlayerId, a: PermId, d: PlayerId) -> Res {
    crate::impls::mine::ring_damage(g, p, a, d)
}

/// galadriel.vanguard_blocks (CI.vanguard_blocks): each Defiant Vanguard that blocked destroys itself and the attacker
pub fn vanguard_blocks(g: &mut Game, assign: &[(PermId, PermId)]) -> Res {
    crate::impls::galadriel::vanguard_blocks(g, assign)
}

/// rules2.forced_attackers: Goblin Rabblemaster's Goblins and Legion Warboss's tokens attack if able
pub fn forced_attackers(g: &mut Game, p: PlayerId, xs: Vec<PermId>, cand0: &[PermId]) -> Res<Vec<PermId>> {
    crate::impls::rules2::forced_attackers(g, p, xs, cand0)
}

/// rules2.annex_life: Norn's Annex: each attacker at d costs {W} or 2 life
pub fn annex_life(g: &mut Game, p: PlayerId, d: PlayerId, xs: Vec<PermId>) -> Res<Vec<PermId>> {
    crate::impls::rules2::annex_life(g, p, d, xs)
}

/// CI.fire(g, 'combat_start', p) (Helm of the Host, Rionya): the new attackers its triggers made
pub fn combat_start(g: &mut Game, p: PlayerId) -> Res<Vec<PermId>> {
    g.new_attackers.clear();
    hooks::fire_trigger(g, Event::CombatStart, crate::hooks::Call::Player { p })?;
    Ok(std::mem::take(&mut g.new_attackers))
}

/// mine.ring_attack (the Ring, level 2)
pub fn ring_attack(g: &mut Game, p: PlayerId, atk: &[PermId]) -> Res {
    crate::impls::mine::ring_attack(g, p, atk)
}

/// CI.hand_cards(p, 'hand_attack'): cards in p's hand as p attacks d
pub fn hand_attack(g: &mut Game, p: PlayerId, atk: &[PermId], d: PlayerId) -> Res {
    if crate::human::is_human(g, p) {
        return Ok(()); // the AI's plays from hand: a person casts theirs with their own priority
    }
    for c in g.player(p).hand.clone() {
        if let Some(f) = imp_of(g, c).and_then(|i| i.hand_attack) {
            f(g, c, p, atk, d)?;
        }
    }
    Ok(())
}

/// CI.muldrotha_on (mine.muldrotha_on)
pub fn muldrotha_on(g: &Game, p: PlayerId) -> bool {
    crate::impls::mine::muldrotha_on(g, p)
}

/// CI.muld_types (mine.muld_types): a permanent type Muldrotha still allows this turn for graveyard card c
pub fn muld_types(g: &Game, p: PlayerId, c: CardId) -> bool {
    !crate::impls::mine::muld_types(g, p, c).is_empty()
}

/// CI.SAGA's first function (mine.bahamut_wants_lore) for p's permanent m: a Saga creature with card code (Summon:
/// Bahamut) with a lore counter that wants a proliferated one. False for anything else (common.proliferate and Karn's
/// Bastion: `m.data and 'lore' in m.data and m.cd.name in CI.SAGA and CI.SAGA[m.cd.name][0](g, p, m)`).
pub fn saga_wants_lore(g: &Game, p: PlayerId, m: PermId) -> bool {
    crate::impls::mine::saga_wants_lore(g, p, m) == Some(true)
}

/// CI.SAGA's second function (mine._bahamut_proliferated): proliferate gave p's Saga m a lore counter
pub fn saga_proliferated(g: &mut Game, p: PlayerId, m: PermId) -> Res {
    crate::impls::mine::bahamut_proliferated(g, p, m)
}

/// CI.LAND_ETB: a land played as a land drop enters (Bojuka Bog ...)
pub fn land_etb(g: &mut Game, p: PlayerId, l: PermId) -> Res {
    // a card whose printed data is not a land, entering as a land, is its land face (a modal card's back face,
    // Aclazotz's Temple of the Dead): the face is a characteristic, not an ability, so Blood Moon keeps it (CR 305.7
    // takes abilities and land types only)
    if !g.db.get(g.perm(l).card()).land {
        g.perm_mut(l).data.set(DataKey::LandFace, Val::Bool(true));
    }
    if crate::engine::mana::moon_land(g, l) {
        return Ok(()); // Blood Moon: a plain Mountain has no enters ability
    }
    crate::engine::turn::land_entry_triggers(g, p, l)?;
    if !g.perm(l).on_bf {
        return Ok(());
    }
    let Some(i) = imp_of(g, g.perm(l).card()) else { return Ok(()) };
    // (City of Traitors' "when you play another land" is the land play's: `turn::play_land_card_tapped`)
    if crate::impls::t6_lands::is_default_land_etb(&i) {
        return Ok(());
    }
    let Some(f) = i.land_etb else { return Ok(()) };
    // "When this land enters": a triggered ability, which an opponent's Elesh Norn stops (`enter_trigger`). What a land
    // does as it enters (a name or type chosen, a face, a lore counter, untapped) happens anyway; a hook that mixes the
    // two loops `enters_trigger_times` over its trigger part.
    let times =
        if i.is_enter_trigger(Event::LandEtb) { hooks::enters_trigger_times(g, p, Some(l), Some(l)) } else { 1 };
    for _ in 0..times {
        f(g, p, l)?;
    }
    Ok(())
}

/// CI.total(g, 'extra_lands', p): extra land drops (Exploration, Azusa ...)
pub fn extra_lands(g: &Game, p: PlayerId) -> u32 {
    if g.hooks.is_empty() { 0 } else { hooks::total_count(g, Event::ExtraLands, p).max(0) as u32 }
}

/// CI.total(g, 'lands_from_top', p) > 0 (Oracle of Mul Daya)
pub fn lands_from_top(g: &Game, p: PlayerId) -> bool {
    !g.hooks.is_empty() && hooks::total_count(g, Event::LandsFromTop, p) > 0
}

/// CI.total(g, 'lands_from_gy', p) > 0 (Crucible of Worlds)
pub fn lands_from_gy(g: &Game, p: PlayerId) -> bool {
    !g.hooks.is_empty() && hooks::total_count(g, Event::LandsFromGy, p) > 0
}

/// CI.suspend_upkeep (legends.suspend_upkeep): a time counter off each suspended card; at zero it's cast free
pub fn suspend_upkeep(g: &mut Game, p: PlayerId) -> Res {
    crate::impls::legends::suspend_upkeep(g, p)
}

/// ais.braids_sacrifice (Braids, Cabal Minion's upkeep sacrifice)
pub fn braids_sacrifice(g: &mut Game, p: PlayerId) -> Res {
    crate::ai::decks::braids_sacrifice(g, p)
}

/// ais.necro_deliver (Necropotence's cards at the end step)
pub fn necro_deliver(g: &mut Game, p: PlayerId) -> Res {
    crate::ai::decks::necro_deliver(g, p)
}

/// ais.necro_pay
pub fn necro_pay(g: &mut Game, p: PlayerId) -> Res {
    crate::ai::decks::necro_pay(g, p, None)
}

/// alela.opposition_precombat (CI.opposition_precombat): Opposition's taps before another player's combat
pub fn opposition_precombat(g: &mut Game, q: PlayerId) -> Res {
    crate::impls::alela::opposition_precombat(g, q)
}

/// the delayed end-step effects, in Python's order: Marchesa's returns, The Eternal Wanderer (zur.zur_end_step),
/// Eerie Interlude (galadriel.eot_returns), Memory Jar (legends.jar_end)
pub fn delayed_end_step(g: &mut Game, p: PlayerId) -> Res {
    if !g.marchesa_due.is_empty() {
        crate::impls::marchesa::marchesa_return(g)?; // Marchesa: 'at the beginning of the next end step'
    }
    if !g.zur_due.is_empty() {
        crate::impls::zur::zur_end_step(g, p)?; // The Eternal Wanderer
    }
    crate::impls::yoshimaru_p7::end_step_returns(g)?; // Eerie Interlude, Flickerwisp, Ennis (a land card returns as a land)
    crate::impls::t0_captain::end_returns(g)?; // Gift of Immortality
    crate::impls::t12_lightpaws::flicker_returns(g)?; // --- Tiers 1/2 (lightpaws): Flickerform
    if !g.jar_due.is_empty() {
        crate::impls::legends::jar_end(g)?; // Memory Jar
    }
    if !g.t45_due.is_empty() {
        crate::impls::t45_urza_yawgmoth::revival_returns(g)?; // --- Tiers 4/5 (urza-yawgmoth): Nine-Lives Familiar
    }
    if !g.t12_due.is_empty() {
        crate::impls::t12_kaalia_sythis::end_returns(g)?; // --- Tiers 1/2 (kaalia-sythis): Avacyn, Liesa
    }
    Ok(())
}

/// ais.mirror_upkeep (Panoptic Mirror)
pub fn mirror_upkeep(g: &mut Game, p: PlayerId) -> Res {
    crate::impls::mine::mirror_upkeep(g, p)
}

/// mine.spider_chapter2
pub fn spider_chapter2(g: &mut Game, p: PlayerId, m: PermId) -> Res {
    crate::impls::mine::spider_chapter2(g, p, m)
}

/// lands.dakmor_dredge: Dakmor Salvage dredges 2 instead of the draw when p has no land in hand
pub fn dakmor_dredge(g: &mut Game, p: PlayerId) -> Res<bool> {
    crate::impls::lands::dakmor_dredge(g, p)
}

/// rules.REPLACED_TAG_ENGINES (engines whose card code replaces the tag's draw)
pub fn replaced_tag_engine(name: &str) -> bool {
    crate::impls::rules::replaced_tag_engine(name)
}

/// galadriel.crackdown_on (CI.crackdown_on)
pub fn crackdown_on(g: &Game) -> bool {
    crate::impls::galadriel::crackdown_on(g)
}

/// galadriel.crackdown_holds (CI.crackdown_holds)
pub fn crackdown_holds(g: &Game, m: PermId) -> bool {
    crate::impls::galadriel::crackdown_holds(g, m)
}

/// CI.total(g, 'skip_draw', p) (Solitary Confinement)
pub fn skip_draw(g: &Game, p: PlayerId) -> bool {
    !g.hooks.is_empty() && hooks::total_count(g, Event::SkipDraw, p) > 0
}

/// cardimpl.turn_start: the start of p's turn: animated lands revert, vehicles stop being crewed,
/// Baubles' delayed draws, lands' upkeep abilities, pact payments, Sagas' chapters, rebound spells
pub fn turn_start(g: &mut Game, p: PlayerId) -> Res {
    crate::impls::lands::revert_animated(g)?;
    crate::human::walkers::karn_revert(g, p); // a person's Karn, the Great Creator: the artifacts stop being creatures
    for q in 0..g.players.len() {
        crate::impls::rules2::uncrew(g, PlayerId(q as u8)); // "until end of turn": every player's vehicles, not only p's
    }
    crate::impls::t0_captain::turn_start(g, p);
    for q in 0..g.players.len() {
        let q = PlayerId(q as u8);
        let (mut n, may) = (g.player(q).delayed_draws, g.player(q).may_draws);
        if n + may > 0 && g.player(q).alive {
            (g.player_mut(q).delayed_draws, g.player_mut(q).may_draws) = (0, 0); // Baubles, Arcane Denial
            // Arcane Denial: "may draw up to two". A person says how many; the AI takes them all
            if may > 0 && crate::human::is_human(g, q) {
                let labels: Vec<String> = (0..=may).rev().map(|k| k.to_string()).collect();
                let prompt = "Arcane Denial: draw how many cards?";
                n += may - crate::human::choices::choose_one(g, q, "choose", prompt, &labels)? as u32;
            } else {
                n += may;
            }
            crate::engine::zones::draw(g, q, n, false)?;
        }
    }
    for l in g.player(p).lands.clone() {
        if g.player(p).lands.contains(&l)
            && !crate::engine::mana::moon_land(g, l)
            && let Some(f) = imp_of(g, g.perm(l).card()).and_then(|i| i.land_upkeep)
        {
            f(g, l, p)?;
        }
    }
    use crate::engine::reserve::Later;
    let pacts = std::mem::take(&mut g.player_mut(p).pacts);
    let owed = |from: usize, debts: &[(u32, String)]| -> Vec<Later> {
        let pacts = (from..pacts as usize).map(|_| Later::ability(3, "UU"));
        pacts.chain(debts.iter().map(|(generic, pips)| Later::ability(*generic, pips))).collect()
    };
    let waiting = g.player(p).pact_debts.clone();
    for i in 0..pacts {
        let rest = owed(i as usize + 1, &waiting);
        if !pay_pact(g, p, 3, "UU", "Pact of Negation", rest)? {
            crate::glog!(g, "  {} can't pay for Pact of Negation and loses", g.player(p).name);
            lose_to_pact(g, p)?;
            break;
        }
    }
    let debts = std::mem::take(&mut g.player_mut(p).pact_debts);
    for (i, (generic, pips)) in debts.iter().enumerate() {
        let (generic, rest) = (*generic, owed(pacts as usize, &debts[i + 1..]));
        if !pay_pact(g, p, generic, pips, "a pact", rest)? {
            crate::glog!(g, "  {} can't pay for a pact and loses", g.player(p).name);
            lose_to_pact(g, p)?;
            break;
        }
    }
    crate::impls::common::saga_step(g, p)?;
    let reb = std::mem::take(&mut g.player_mut(p).rebound);
    for c in reb {
        if g.player(p).exile.contains(&c)
            && let Some(f) = imp_of(g, c).and_then(|i| i.rebound)
        {
            f(g, p, c)?;
        }
    }
    Ok(())
}

/// a pact's "pay at your next upkeep, or lose": a person is asked (and may tap for it); false: not paid
fn pay_pact(
    g: &mut Game,
    p: PlayerId,
    generic: u32,
    pips: &str,
    what: &str,
    rest: Vec<crate::engine::reserve::Later>,
) -> Res<bool> {
    use crate::engine::mana::{can_pay, pay};
    if crate::human::is_human(g, p) {
        let cost = crate::human::mana::cost_text(generic, pips);
        let prompt = format!("{what}: pay {cost}? If you don't, you lose the game.");
        return Ok(crate::human::mana::pay_cost_ask(g, p, generic, pips, what, Some(prompt))?.ok());
    }
    // (the AI leaves what the pacts after this one still ask payable)
    Ok(can_pay(g, p, generic, pips, false)
        && crate::engine::reserve::keeping(g, p, rest, |g| pay(g, p, generic, pips, false))?.ok())
}

fn lose_to_pact(g: &mut Game, p: PlayerId) -> Res {
    let pl = g.player_mut(p);
    pl.life = 0;
    pl.last_src = None;
    crate::engine::life::check_state(g)
}

// ------------------------------------------------------------------ M3: the ability language's card-code calls
/// CI.attached_bonus (common.attached_bonus): Auras' and Elspeth's emblem's power and toughness, and the card
/// code's own rules (TOKEN_PT, SELF_PT, CREATURE_PT)
pub fn attached_bonus(g: &Game, m: PermId) -> (i32, i32) {
    crate::impls::common::attached_bonus(g, m)
}

/// CI.attached_kw (common.attached_kw): keywords from Auras
pub fn attached_kw(g: &Game, m: PermId, kw: &str) -> bool {
    crate::impls::common::attached_kw(g, m, kw)
}

/// rules.ability_locked (Collector Ouphe, Cursed Totem, Grand Abolisher, Arrest ...)
pub fn ability_locked(g: &Game, src: PermId, p: PlayerId) -> bool {
    crate::impls::rules::ability_locked(g, src, p)
}

// ------------------------------------------------------------------ M4: what the AI reads from card code
/// combos.combo_imp: a combo piece's importance for counter decisions (9: completes a combo, 7: one short)
pub fn combo_imp(g: &Game, p: PlayerId, c: CardId) -> f64 {
    crate::impls::combos::combo_imp(g, p, c)
}

/// combos.PIECES: every card that is a piece of a modeled combo
pub fn combo_pieces(g: &Game) -> Vec<CardId> {
    crate::impls::combos::pieces(g)
}

/// c is a piece of a modeled combo (Python: `c.name in impl_combos.PIECES`)
pub fn is_combo_piece(g: &Game, c: CardId) -> bool {
    crate::impls::combos::is_piece_name(&g.db.get(c).name)
}

/// combos.missing_pieces: the pieces of p's closest combo it doesn't have yet (for tutors)
pub fn missing_pieces(g: &Game, p: PlayerId) -> Vec<CardId> {
    crate::impls::combos::missing_pieces(g, p)
}

/// search.combo_progress: the share of q's closest combo that q holds, squared
pub fn combo_progress(g: &Game, q: PlayerId) -> f64 {
    crate::impls::combos::combo_progress(g, q)
}

/// `combo_progress` of q as `viewer` reads it (`combos::combo_progress_seen`)
pub fn combo_progress_seen(g: &Game, viewer: PlayerId, q: PlayerId) -> f64 {
    crate::impls::combos::combo_progress_seen(g, viewer, q)
}

/// combos.piece_threat: extra value of m if it's a piece of a combo its controller nearly has
pub fn piece_threat(g: &Game, m: PermId) -> f64 {
    crate::impls::combos::piece_threat(g, m)
}

/// combos.combo_options: go for a ready combo (ctr_risk: the chance a spell in it is countered)
pub fn combo_options(g: &mut Game, p: PlayerId, ctr_risk: f64, post: Option<bool>) -> Res<Vec<Opt>> {
    crate::impls::combos::combo_options(g, p, ctr_risk, post)
}

/// common.aristocrat_options (sacrifice outlets with a payoff out: Grave Pact, Blood Artist ...)
pub fn aristocrat_options(g: &mut Game, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    crate::impls::common::aristocrat_options(g, p, post)
}

/// lands.land_options (lands' activated abilities: Barad-dûr, Urza's Saga ...): each land's `land_options` slot
pub fn land_options(g: &mut Game, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    crate::impls::lands::land_options(g, p, post)
}

/// ais.breach_gc_options: Underworld Breach escapes, Panoptic Mirror imprints, Lion's Eye Diamond, Bolas's Citadel
pub fn breach_gc_options(g: &mut Game, p: PlayerId) -> Res<Vec<Opt>> {
    crate::impls::mine::breach_gc_options(g, p)
}

/// mine.loop_need: the cards that complete one of Sephiroth's loops (with what is on p's battlefield)
pub fn loop_need(g: &Game, p: PlayerId) -> Vec<CardId> {
    crate::impls::mine::loop_need(g, p, &[]).into_iter().filter_map(|n| g.db.id(n)).collect()
}

/// common.sac_in_response: sacrifice the permanent for value before removal resolves
pub fn sac_in_response(g: &mut Game, owner: PlayerId, m: PermId, kind: Sym) -> Res<bool> {
    crate::impls::common::sac_in_response(g, owner, m, kind)
}

/// partials.regen_wipe: regenerate the board against a destroy wipe (Golgari Charm)
pub fn regen_wipe(g: &mut Game, q: PlayerId) -> Res<bool> {
    crate::impls::partials::regen_wipe(g, q)
}

/// the outside decks' card plays: common.adventure_options, t2.evoke_options,
/// common.aristocrat_options, common.food_options, partials.miracle_options and incubator_options (partials, wired in
/// impls::common::pool_card_options)
pub fn pool_card_options(g: &mut Game, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    crate::impls::common::pool_card_options(g, p, post)
}

/// partials.aid_active (Sigarda's Aid: Auras at instant speed)
pub fn aid_active(g: &Game, p: PlayerId) -> bool {
    crate::impls::partials::aid_active(g, p)
}

/// t4.NINJUTSU, ninjutsu_cost: the ninjutsu costs of the Ninjas in p's hand
pub fn ninjutsu_costs(g: &Game, p: PlayerId) -> Vec<(u32, String)> {
    crate::impls::t4::ninjutsu_costs(g, p)
}

/// common.SAC_OUTLET
pub fn is_sac_outlet(name: &str) -> bool {
    crate::impls::common::is_sac_outlet(name)
}

/// common.outlets: p's free sacrifice outlets
pub fn outlets_of(g: &Game, p: PlayerId) -> Vec<PermId> {
    crate::impls::common::outlets(g, p)
}

/// common.sac_before_wipe: sacrifice creatures a wipe will kill anyway through p's free outlets
pub fn sac_before_wipe(g: &mut Game, p: PlayerId, victims: &[PermId]) -> Res<usize> {
    crate::impls::common::sac_before_wipe(g, p, victims)
}

/// CI.gy_response: an opponent answers a reanimation spell aimed at src's graveyard (Tormod's Crypt, Soul-Guide
/// Lantern: common.py's gy_hate hooks)
pub fn gy_response(g: &mut Game, p: PlayerId, value: f64, src: PlayerId) -> Res<bool> {
    crate::impls::common::gy_response(g, p, value, src)
}

/// rules.tithe_prio: Smothering Tithe by the Treasures it will make over the next three rounds (likelier early,
/// while opponents have few lands), worth more when your hand holds more spells than your mana can cast
pub fn tithe_prio(g: &Game, p: PlayerId, c: CardId) -> i32 {
    let opps: Vec<PlayerId> = g.opps(p).collect();
    let lands = if opps.is_empty() {
        0.0
    } else {
        opps.iter().map(|&q| g.player(q).lands.len()).sum::<usize>() as f64 / opps.len() as f64
    };
    let unpaid = if lands <= 4.0 {
        0.65
    } else if lands <= 6.0 {
        0.45
    } else {
        0.3
    };
    let treasures = 3.0 * opps.len() as f64 * unpaid;
    let mana = crate::engine::mana::total_mana(g, p, false).max(1) as f64;
    let backlog: f64 =
        g.player(p).hand.iter().filter(|&&x| x != c && !g.db.get(x).land).map(|&x| g.db.get(x).cmc as f64).psum()
            / mana;
    let need = if backlog >= 2.0 {
        1.2
    } else if backlog >= 1.0 {
        1.0
    } else {
        0.7
    };
    (35.0 + 4.0 * treasures * need).clamp(15.0, 75.0) as i32
}

/// mine.flicker_worth (what flickering Sephiroth's creature m is worth); t2.flicker_worth calls it for Sephiroth's deck
pub fn seph_flicker_worth(g: &Game, p: PlayerId, m: PermId) -> f64 {
    crate::impls::mine::flicker_worth(g, p, m)
}

/// A cost the AI chooses as it casts c (CR 601.2b, 601.2f: an overload, an entwine, 2 life for a Phyrexian symbol it
/// would rather not pay with mana): the whole price it then pays and the mode the spell has on the stack. `cost` is the
/// spell's cost without it. None: cast as priced. A person is asked in their own cast flow (`human::specs`)
pub fn cast_option(g: &Game, p: PlayerId, c: CardId, cost: &Cost) -> Option<(Cost, Option<Sym>)> {
    use crate::engine::mana::{can_pay_spell, named_cost, total_mana_spell};
    let can = |x: &Cost| can_pay_spell(g, p, c, x, false);
    match &*g.db.get(c).name {
        // overload {4}{W}{W}, an alternative cost
        "Winds of Abandon" => Some((named_cost(g, p, c, 4, "WW"), Some(intern("overload")))).filter(|x| can(&x.0)),
        // entwine {1}{R}, an additional cost
        "Savage Beating" => Some((cost.plus(1, "R"), Some(intern("entwine")))).filter(|x| can(&x.0)),
        // {U/P}: the Doomsday pile pays what keeps its line winning; otherwise {U} when three mana is up, else 2 life
        // (the caller charges the life for the symbol left out, `mana::phyrexian_life`)
        "Gitaxian Probe" => {
            if !cost.pips().contains('U') || !crate::engine::mana::can_pay_life(g, p, 2) {
                return None;
            }
            let life = match crate::impls::doomsday::pile_probe_life(g, p) {
                Some(l) => l || !can(cost),
                None => !(can(cost) && total_mana_spell(g, p, c, false) >= 3),
            };
            // (priced again by life: a minimum does not count a Phyrexian symbol paid that way)
            life.then(|| (crate::engine::mana::cost_of_choosing(g, p, c, true), None))
        }
        _ => None,
    }
}
