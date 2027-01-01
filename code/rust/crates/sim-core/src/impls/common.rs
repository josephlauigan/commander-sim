//! Python's `cards/impl/common.py`: card code shared by many pool decks, and the shared machinery the engine calls by
//! name (through `cardcode.rs`): Auras (`aura`, `auras_on`, `attached_bonus`, `aura_fall`, umbra armor), the Oblivion
//! Ring family, sacrifice outlets and death payoffs (`aristocrat_options`, `sac_in_response`), the planeswalker
//! framework (`walker`, `ult_pressure`), Food, adventures and the fixed threat values (`CI.PVAL`).
//!
//! Ported for M5: everything the pilot decks (Sauron and Tier 1) play, and the table-driven entries of the same
//! families (every Aura, the O-Ring family, the death-trigger creatures, the sacrifice outlets, the uncounterable
//! grants). Phase 6: the rest (pillowfort taxes, stax pieces, the four planeswalkers, Urza's Saga, Walking Ballista,
//! graveyard hate, proliferate, the dynamic mana cards ...), registered by `register_phase6`.

use crate::ai::hand_key; // --- phase4-hand-off
use crate::cards::{CardDb, CardDef, Colors, Types};
use crate::engine::cast::castable;
use crate::engine::choice::{Slot, Spec, Tgt, TrigChoice};
use crate::engine::hooks::{fire_trigger, hooked};
use crate::engine::life::{check_state, gain, lose_life};
use crate::engine::mana::{can_pay, can_pay_price, cost_of, pay, pay_price, total_mana, total_mana_spell};
use crate::engine::pool::Kind;
use crate::engine::removal::{apply_removal, legal_targets};
use crate::engine::repl::{self, Ctr, On, Path};
use crate::engine::stack::cast_window;
use crate::engine::stack::target_window;
use crate::engine::stack::{ability_window, ability_window_card, trigger_window};
use crate::engine::tutors::card_worth;
use crate::engine::values::{
    colors_of, epow, etgh, has_type, once_per_turn, protected_from, pval, stopped, untargetable,
};
use crate::engine::zones::{
    Enter, Tokens, Zone, add_treasure, die, draw, edict, enter, exile_perm, exiled_from_bf, leave, make_tokens, max_by,
    mill, min_by, sac_worth, to_zone_card,
};
use crate::flow::Res;
use crate::hooks::{Action, Call, Event, Opt, Registry, Sacrificed, Src};
use crate::human::Target;
use crate::human::{cards, choices, human_of};
use crate::ids::{CardId, PermId, PlayerId};
use crate::pysum::PySum;
use crate::satsum::SatSum;
use crate::state::AimRule;
use crate::state::{Ctx, DataKey, Game, TurnStamp, Val};
use crate::sym::{Sym, intern};
use crate::tag::Tag;

// ------------------------------------------------------------------ small helpers
/// m is on p's battlefield (Python's `m in p.perms`)
fn on(g: &Game, m: PermId, p: PlayerId) -> bool {
    let x = g.perm(m);
    x.on_bf && x.owner == p
}

fn owner(g: &Game, m: PermId) -> PlayerId {
    g.perm(m).owner
}

fn name_of(g: &Game, m: PermId) -> &'static str {
    g.perm(m).name
}

/// the card name of a permanent ("" for a token)
fn card_name(g: &Game, m: PermId) -> &str {
    g.perm(m).cd.map_or("", |c| &g.db.get(c).name)
}

fn def(g: &Game, m: PermId) -> Option<&CardDef> {
    g.perm(m).cd.map(|c| g.db.get(c))
}

fn opps(g: &Game, p: PlayerId) -> Vec<PlayerId> {
    g.opps(p).collect()
}

fn player_name(g: &Game, p: PlayerId) -> &'static str {
    g.player(p).name
}

/// t1.fresh: once_per_turn(g, p, key) would pass; sets nothing (trigger guards run twice: probe, then real)
fn fresh(g: &Game, p: PlayerId, key: Sym) -> bool {
    g.player(p).flag_turn.get(key) != Some(&g.turn_stamp())
}

/// common.best_opp_creature: p's opponents' most valuable targetable creature
pub fn best_opp_creature(g: &Game, p: PlayerId, pred: impl Fn(PermId) -> bool) -> Option<PermId> {
    let cs: Vec<PermId> = g
        .opps(p)
        .flat_map(|q| g.player(q).perms.iter().copied())
        .filter(|&m| g.is_creature(m) && !g.perm(m).phased && !untargetable(g, m) && pred(m))
        .collect();
    max_by(&cs, |m| pval(g, m))
}

/// common.best_opp_nonland: p's opponents' most valuable targetable permanent
pub fn best_opp_nonland(g: &Game, p: PlayerId, pred: impl Fn(PermId) -> bool) -> Option<PermId> {
    let cs: Vec<PermId> = g
        .opps(p)
        .flat_map(|q| g.player(q).perms.iter().copied())
        .filter(|&m| !g.perm(m).phased && !untargetable(g, m) && pred(m))
        .collect();
    max_by(&cs, |m| pval(g, m))
}

/// common.n_ench: p's enchantments (not phased out)
pub fn n_ench(g: &Game, p: PlayerId) -> i32 {
    g.player(p)
        .perms
        .iter()
        .filter(|&&m| !g.perm(m).phased && crate::engine::values::ptypes(g, m).has(Types::ENCHANTMENT))
        .count() as i32
}

/// common.n_auras: p's Auras attached to something
pub fn n_auras(g: &Game, p: PlayerId) -> i32 {
    g.player(p)
        .perms
        .iter()
        .filter(|&&m| def(g, m).is_some_and(|d| d.has_subtype("aura")) && g.perm(m).attached.is_some())
        .count() as i32
}

// ======================================================== Auras
/// (g, p: the Aura's controller, the Aura, the creature it enchants) -> (dp, dt)
pub type AuraBonusFn = fn(&Game, PlayerId, PermId, PermId) -> (i32, i32);
/// on_etb / when_enters(g, p, the Aura, its host): what the Aura does as it enters (an as-enters choice, counters), or
/// its "When this Aura enters" triggered ability (attaching, as the Aura spell resolves, is neither)
pub type AuraEtbFn = fn(&mut Game, PlayerId, PermId, PermId) -> Res;
/// host_ok(g, p, m): m may carry this Aura (Daybreak Coronet: an enchanted creature)
pub type HostOkFn = fn(&Game, PlayerId, PermId) -> bool;
/// host_pick(g, p, the Aura): the deck's own choice of host (Y'shtola's Curiosity)
pub type HostPickFn = fn(&mut Game, PlayerId, PermId) -> Res<Option<PermId>>;

/// what an Aura enchants (its "Enchant ..." line): a creature, (Power Artifact) an artifact, a land (Wild Growth) or a
/// Forest (Utopia Sprawl)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Host {
    Creature,
    Artifact,
    Land,
    Forest,
}

impl Host {
    pub fn noun(self) -> &'static str {
        match self {
            Host::Creature => "creature",
            Host::Artifact => "artifact",
            Host::Land => "land",
            Host::Forest => "Forest",
        }
    }
}

/// what an Aura on a land does for its mana (`mana::units`)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LandMana {
    /// "Whenever enchanted land is tapped for mana, its controller adds an additional ...": these colours ('A': any), this
    /// many (a `dyn_mana_perm` on the Aura replaces the number: Elvish Guidance's Elves)
    Extra(&'static str, u32),
    /// one more mana of the colour chosen as the Aura entered (`DataKey::ChosenColor`)
    Chosen,
    /// "Enchanted land has '{T}: Add one mana of any color.'" (Abundant Growth): no extra mana
    AnyColour,
}

/// picks the AI's host among the legal ones it controls
pub type HostPick = fn(&Game, PlayerId, &[PermId]) -> Option<PermId>;

/// An Aura's static effects (Python's `AURA[name]` dict).
#[derive(Debug, Clone, Copy)]
pub struct AuraSpec {
    pub pow: i32,
    pub tgh: i32,
    /// keywords the enchanted creature has (lower case)
    pub kws: &'static [&'static str],
    pub bonus: Option<AuraBonusFn>,
    /// umbra armor: destroyed instead of the creature
    pub umbra: bool,
    /// colours it gives protection from
    pub prot: &'static str,
    /// whose creature it goes on: 'own', 'opp', 'either'
    pub target: &'static str,
    /// what happens as it enters (a colour chosen, vanishing counters): not a triggered ability, so an opponent's Elesh
    /// Norn leaves it alone
    pub on_etb: Option<AuraEtbFn>,
    /// "When this Aura enters, ...": a triggered ability, run `enters_trigger_times` times
    pub when_enters: Option<AuraEtbFn>,
    pub host_ok: Option<HostOkFn>,
    /// where it goes when it leaves: Some("always") back to hand (Rancor), Some("host_dies") (Angelic Destiny)
    pub back: Option<&'static str>,
    pub host_pick: Option<HostPickFn>,
    /// runs when the enchanted creature dies, with the Aura already gone (Ferocity of the Hunt)
    pub host_dies: Option<AuraEtbFn>,
    /// `host_dies` also runs when the enchanted creature is exiled (Kaya's Ghostform)
    pub host_exiled: bool,
    /// what it enchants: `Creature` for every Aura but Power Artifact
    pub host: Host,
    /// the AI's host for a `cast_target` Aura, from the legal ones it controls (None: `power_artifact::best_host` as it
    /// is cast, `own_host` when it is put onto the battlefield)
    pub cast_pick: Option<HostPick>,
    /// its host is a target chosen as the spell is cast (CR 303.4a, 601.2c): checked again as the spell resolves, and the
    /// spell fizzles (never enters) when the target is gone. False: the host is picked as the Aura enters (every Aura but
    /// Power Artifact)
    pub cast_target: bool,
    /// what it does for the mana of the land it enchants (Auras on lands only)
    pub land_mana: Option<LandMana>,
}

/// common.aura's defaults
pub const AURA: AuraSpec = AuraSpec {
    pow: 0,
    tgh: 0,
    kws: &[],
    bonus: None,
    umbra: false,
    prot: "",
    target: "own",
    on_etb: None,
    when_enters: None,
    host_ok: None,
    back: None,
    host_pick: None,
    host_dies: None,
    host_exiled: false,
    host: Host::Creature,
    cast_target: false,
    land_mana: None,
    cast_pick: None,
};

/// common.aura: register an Aura (its static effects, and the enter hook that attaches it)
pub fn aura(r: &mut Registry, db: &CardDb, name: &str, spec: &'static AuraSpec) -> Result<(), String> {
    let c = r.card(db, name)?;
    c.aura = Some(spec);
    c.etb = Some(aura_etb);
    *c = c.at_once(Event::Etb); // no trigger_window of its own: it attaches as it enters
    // attaching is setup (runs now); `when_enters` is a trigger, and `aura_etb` loops `enters_trigger_times` for it
    Ok(())
}

/// the registered spec of a card (common.AURA[name])
pub fn aura_spec(g: &Game, c: CardId) -> Option<&'static AuraSpec> {
    g.registry.get(c)?.aura
}

/// the current type of m is the kind of permanent spec's Aura enchants (an artifact by its current types: an artifact
/// creature such as Walking Ballista counts; a creature by `is_creature`)
pub fn host_kind_ok(g: &Game, spec: &AuraSpec, m: PermId) -> bool {
    match spec.host {
        Host::Creature => g.is_creature(m),
        Host::Artifact => crate::engine::values::is_artifact_perm(g, m),
        Host::Land => is_land_perm(g, m),
        Host::Forest => is_land_perm(g, m) && crate::engine::chars::land_types(g, m).has('G'),
    }
}

fn is_land_perm(g: &Game, m: PermId) -> bool {
    g.players.iter().any(|q| q.lands.contains(&m))
}

/// the permanents of p an Aura of spec could sit on: its lands for a land Aura, else its other permanents
fn host_pool<'a>(g: &'a Game, spec: &AuraSpec, p: PlayerId) -> &'a [PermId] {
    match spec.host {
        Host::Land | Host::Forest => &g.player(p).lands,
        Host::Creature | Host::Artifact => &g.player(p).perms,
    }
}

/// "can be attached now": m may carry an Aura of spec with these colours: it is on the battlefield, not phased out, the
/// right kind, not the Aura itself, and without protection from the Aura. Hexproof and shroud do not matter (nothing
/// is targeted when an Aura is put onto the battlefield, CR 303.4f)
pub fn can_attach_host(g: &Game, spec: &AuraSpec, colors: Colors, aura: Option<PermId>, m: PermId) -> bool {
    let x = g.perm(m);
    x.on_bf && !x.phased && Some(m) != aura && host_kind_ok(g, spec, m) && !protected_from(g, m, colors)
}

/// "can be targeted by this spell now": `can_attach_host`, and no hexproof, shroud or colour-specific hexproof that stops
/// a spell of `caster`'s with these colours (hexproof stops an opponent's spell only; shroud and a Greaves stop its own
/// controller's too)
pub fn can_target_host(g: &Game, spec: &AuraSpec, caster: PlayerId, colors: Colors, m: PermId) -> bool {
    can_attach_host(g, spec, colors, None, m)
        && if g.perm(m).owner == caster {
            !crate::engine::values::untargetable_by_its_controller(g, m, colors)
        } else {
            !untargetable(g, m) && !crate::impls::tymna_cards::hexproof_from(g, m, colors)
        }
}

/// the permanents Aura card c, cast by p, could target now (p's first, then the others'; the spell's current colours
/// are the card's)
pub fn cast_hosts(g: &Game, p: PlayerId, c: CardId, spec: &AuraSpec) -> Vec<PermId> {
    let colors = g.db.get(c).colors;
    let order = std::iter::once(p).chain(g.players.iter().map(|q| q.id).filter(|&q| q != p));
    order
        .filter(|&q| g.player(q).alive)
        .flat_map(|q| host_pool(g, spec, q).iter().copied())
        .filter(|&m| can_target_host(g, spec, p, colors, m))
        .collect()
}

/// the target chosen for flagged Aura spell c is still legal for `caster` (the spell's controller as it resolves)
pub fn cast_target_legal(g: &Game, caster: PlayerId, c: CardId, spec: &AuraSpec, t: Option<PermId>) -> bool {
    t.is_some_and(|t| can_target_host(g, spec, caster, g.db.get(c).colors, t))
}

/// the AI's choice for a flagged Aura spell it is about to cast: one of its own permanents (a pure function of the
/// game state: the Aura permanent does not exist yet)
pub fn ai_cast_host(g: &Game, p: PlayerId, c: CardId, spec: &AuraSpec) -> Option<PermId> {
    let cands: Vec<PermId> = cast_hosts(g, p, c, spec).into_iter().filter(|&m| g.perm(m).owner == p).collect();
    match spec.cast_pick {
        Some(f) => f(g, p, &cands),
        None => best_for(g, spec, &cands, &[]),
    }
}

/// `ai_cast_host` before the spell is paid for: a land the payment is going to tap counts as tapped, so a land Aura goes
/// on one whose mana is still there to use.
pub fn ai_cast_host_before_paying(g: &mut Game, p: PlayerId, c: CardId, spec: &AuraSpec) -> Option<PermId> {
    let spent = if spec.land_mana.is_some() { crate::engine::mana::lands_a_cast_taps(g, p, c) } else { vec![] };
    let cands: Vec<PermId> = cast_hosts(g, p, c, spec).into_iter().filter(|&m| g.perm(m).owner == p).collect();
    match spec.cast_pick {
        Some(f) => f(g, p, &cands),
        None => best_for(g, spec, &cands, &spent),
    }
}

/// is there a land of p's that land Aura c could go on and still make mana this turn, the lands `spent` being tapped?
pub fn untapped_host(g: &Game, p: PlayerId, c: CardId, spec: &AuraSpec, spent: &[PermId]) -> bool {
    let colors = g.db.get(c).colors;
    g.player(p)
        .lands
        .iter()
        .any(|&l| !g.perm(l).tapped && !spent.contains(&l) && can_target_host(g, spec, p, colors, l))
}

/// the AI's pick among its own legal hosts for an artifact or a land Aura
fn best_for(g: &Game, spec: &AuraSpec, cands: &[PermId], spent: &[PermId]) -> Option<PermId> {
    if spec.host == Host::Artifact {
        return crate::impls::power_artifact::best_host(g, cands);
    }
    // a land that makes mana and stays (no fetch land): an untapped one pays at once, a basic is hardest to destroy
    let score = |m: PermId| {
        let d = g.db.get(g.perm(m).card());
        let dead = d.tag(Tag::F) || d.tags.int(Tag::Amt) == Some(0);
        let used = g.perm(m).tapped || spent.contains(&m);
        (if dead { -10 } else { 0 }) + if used { 0 } else { 2 } + i32::from(d.basic)
    };
    cands.iter().copied().fold(None, |b, m| if b.is_none_or(|b| score(m) > score(b)) { Some(m) } else { b })
}

/// the flagged-Aura spec of card c, if its host is a target chosen as it is cast
pub fn cast_target_spec(g: &Game, c: CardId) -> Option<&'static AuraSpec> {
    aura_spec(g, c).filter(|s| s.cast_target)
}

/// can p cast Aura card c as far as its host goes: a flagged Aura needs a legal target (a person: any artifact; the AI:
/// one of its own that it would pick). Any other card: true
pub fn cast_host_available(g: &Game, p: PlayerId, c: CardId) -> bool {
    let Some(spec) = cast_target_spec(g, c) else { return true };
    if crate::human::is_human(g, p) {
        !cast_hosts(g, p, c, spec).is_empty()
    } else {
        ai_cast_host(g, p, c, spec).is_some()
    }
}

/// common.human_aura_host: practice mode: the person picks the creature an Aura enchants (theirs, or any for an Aura
/// that can go either way)
pub fn human_aura_host(g: &Game, p: PlayerId, spec: &AuraSpec, a: PermId) -> Res<Option<PermId>> {
    let cast = g.last_cast_etb && !g.aura_put;
    let colors = g.perm(a).cd.map_or(Colors::NONE, |c| g.db.get(c).colors);
    let mut cands: Vec<PermId> = host_pool(g, spec, p)
        .iter()
        .copied()
        .filter(|&m| host_kind_ok(g, spec, m) && !g.perm(m).phased && m != a)
        .collect();
    if spec.target != "own" {
        cands.extend(
            g.opps(p)
                .flat_map(|q| host_pool(g, spec, q).iter().copied())
                .filter(|&m| host_kind_ok(g, spec, m) && !g.perm(m).phased),
        );
    }
    cands.retain(|&m| !(cast && g.perm(m).owner != p && untargetable(g, m)));
    if spec.cast_target {
        cands.retain(|&m| can_attach_host(g, spec, colors, Some(a), m)); // protection stops an Aura put onto it too
    }
    if cands.is_empty() {
        return Ok(None);
    }
    let noun = spec.host.noun();
    cards::pick_perm(
        g,
        p,
        "target",
        &format!("{}: enchant which {noun}?", g.db.get(g.perm(a).cd.unwrap()).name),
        &cands,
        None,
    )
}

fn spec_of(g: &Game, a: PermId) -> Option<&'static AuraSpec> {
    aura_spec(g, g.perm(a).cd?)
}

/// common.own_host: the creature an Aura should go on: the commander in a voltron deck, else the best creature
pub fn own_host(g: &Game, p: PlayerId, spec: &AuraSpec, aura_perm: Option<PermId>) -> Option<PermId> {
    if spec.host != Host::Creature {
        // an Aura for an artifact or a land: the best of p's own that can carry it
        let colors = aura_perm.and_then(|a| g.perm(a).cd).map_or(Colors::NONE, |c| g.db.get(c).colors);
        let cands: Vec<PermId> =
            host_pool(g, spec, p).iter().copied().filter(|&m| can_attach_host(g, spec, colors, aura_perm, m)).collect();
        return best_for(g, spec, &cands, &[]);
    }
    let mut cands: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            let cr = g.is_creature(m);
            (cr && !x.phased && Some(m) != aura_perm && x.cd.is_some()) || (cr && x.token && !x.phased)
        })
        .collect();
    if let Some(ok) = spec.host_ok {
        cands.retain(|&m| ok(g, p, m));
    }
    if cands.is_empty() {
        return None;
    }
    let pref = crate::ai::plans::config(g.player(p).key).aura_host;
    for &m in &cands {
        if pref == Some("commander") && g.perm(m).is_cmd {
            return Some(m);
        }
    }
    max_by(&cands, |m| {
        let x = g.perm(m);
        (x.is_cmd as i32 * 2) as f64 + pval(g, m) + if x.fly { 3.0 } else { 0.0 }
    })
}

/// common._aura_etb: the Aura src entered: it enchants the creature it was put onto (g.attach_to), else the best
/// host; with none it goes to the graveyard. An Aura whose host is a target chosen as it was cast (`cast_target`) goes
/// on that target; one put onto the battlefield with a host named for it must have a legal one and never picks another
fn aura_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let Some(spec) = spec_of(g, src) else { return Ok(()) };
    let mut host = g.attach_to;
    if spec.cast_target {
        let colors = g.perm(src).cd.map_or(Colors::NONE, |c| g.db.get(c).colors);
        let legal = |g: &Game, h: PermId| can_attach_host(g, spec, colors, Some(src), h);
        let human = human_of(g, owner(g, src)).is_some();
        host = if g.last_cast_etb && !g.aura_put {
            // the spell resolved (it was checked just before it entered): it goes where it was aimed
            g.cast_target.filter(|&h| legal(g, h))
        } else if let Some(h) = host {
            // put onto the battlefield with a host named for it: that one or none
            Some(h).filter(|&h| legal(g, h))
        } else if human {
            // put onto the battlefield with no host named: the person picks one (nothing is targeted)
            human_aura_host(g, owner(g, src), spec, src)?
        } else if let Some(f) = spec.cast_pick {
            let p = owner(g, src);
            let mine: Vec<PermId> =
                g.player(p).perms.iter().copied().filter(|&h| g.is_creature(h) && legal(g, h)).collect();
            f(g, p, &mine)
        } else {
            own_host(g, owner(g, src), spec, Some(src))
        };
    } else if host.is_none_or(|h| !g.perm(h).on_bf) {
        host = None;
        let human = human_of(g, owner(g, src)).is_some();
        if human {
            host = human_aura_host(g, owner(g, src), spec, src)?;
        } else if let Some(f) = spec.host_pick {
            host = f(g, owner(g, src), src)?;
        }
        if host.is_none() && !human {
            host = own_host(g, owner(g, src), spec, Some(src));
        }
    }
    let Some(host) = host else {
        leave(g, src)?;
        let (o, cd) = (owner(g, src), g.perm(src).cd.unwrap());
        g.player_mut(o).gy.push(cd);
        return Ok(());
    };
    g.perm_mut(src).attached = Some(host);
    crate::engine::chars::ability_timestamp(g, src);
    g.auras.push(src);
    g.dsl_on = true;
    crate::glog!(g, "    {} enchants {}", card_name(g, src), name_of(g, host));
    if let Some(f) = spec.on_etb {
        f(g, owner(g, src), src, host)?;
    }
    if let Some(f) = spec.when_enters {
        for _ in 0..crate::engine::hooks::enters_trigger_times(g, owner(g, src), Some(src), Some(src)) {
            f(g, owner(g, src), src, host)?;
        }
    }
    Ok(())
}

fn auras_on_iter(g: &Game, m: PermId) -> impl Iterator<Item = PermId> + '_ {
    g.auras.iter().copied().filter(move |&a| {
        let x = g.perm(a);
        x.attached == Some(m) && x.on_bf && !x.phased
    })
}

/// common.auras_on: the Auras on m (on the battlefield, not phased out)
pub fn auras_on(g: &Game, m: PermId) -> Vec<PermId> {
    auras_on_iter(g, m).collect()
}

/// engine.pval's count of m's controller's own Auras on m (common.auras_on, without zur.LOCKS)
pub fn own_auras_on(g: &Game, m: PermId) -> usize {
    let p = owner(g, m);
    auras_on_iter(g, m).filter(|&a| owner(g, a) == p && crate::impls::zur::lock_kind(card_name(g, a)).is_none()).count()
}

/// common.attached_bonus: power and toughness from Auras, Elspeth's emblem, and the card code's own rules (TOKEN_PT,
/// SELF_PT, CREATURE_PT)
pub fn attached_bonus(g: &Game, m: PermId) -> (i32, i32) {
    let (mut dp, mut dt) = (0, 0);
    if !g.auras.is_empty() {
        for a in auras_on_iter(g, m) {
            let Some(spec) = spec_of(g, a) else { continue };
            dp += spec.pow;
            dt += spec.tgh;
            if let Some(f) = spec.bonus {
                let (x, y) = f(g, owner(g, a), a, m);
                dp += x;
                dt += y;
            }
        }
    }
    let x = g.perm(m);
    if g.is_creature(m) && g.player(x.owner).elspeth_emblem {
        dp += 2;
        dt += 2;
    }
    if x.cd.is_none() && !x.data.is_empty() {
        for f in &g.registry.token_pt {
            let (a, b) = f(g, m);
            dp += a;
            dt += b;
        }
    }
    if g.selfpt
        && g.player(x.owner).alive
        && let Some(f) = x.cd.and_then(|c| g.registry.get(c)).and_then(|i| i.self_pt)
    {
        let (a, b) = f(g, x.owner, m);
        dp += a;
        dt += b;
    }
    if g.selfpt && g.is_creature(m) {
        for f in &g.registry.creature_pt {
            let (a, b) = f(g, m);
            dp += a;
            dt += b;
        }
        let b = partials_bonus(g, m);
        dp += b;
        dt += b;
    }
    (dp, dt)
}

/// `IP.coat_bonus(g, m) + IP.lineage_bonus(g, m) + IP.bestow_bonus(g, m)` (Coat of Arms, Lord of Lineage, bestowed
/// Eidolons)
fn partials_bonus(g: &Game, m: PermId) -> i32 {
    super::partials::coat_bonus(g, m) + super::partials::lineage_bonus(g, m) + super::partials::bestow_bonus(g, m)
}

/// common.attached_kw: an Aura on m gives it keyword kw
pub fn attached_kw(g: &Game, m: PermId, kw: &str) -> bool {
    auras_on_iter(g, m).any(|a| spec_of(g, a).is_some_and(|s| s.kws.contains(&kw)))
}

/// common.attached_prot: the colours m's Auras give it protection from
pub fn attached_prot(g: &Game, m: PermId) -> Colors {
    auras_on_iter(g, m).fold(Colors::NONE, |s, a| {
        let fixed = spec_of(g, a).map_or(Colors::NONE, |spec| Colors::from_letters(spec.prot));
        s.union(fixed).union(super::bulk_white::chosen_color(g, a)) // Cho-Manno's Blessing: the colour chosen
    })
}

/// common.umbra_save: umbra armor: m would be destroyed: an umbra on it is destroyed instead
/// does m have umbra armor (it survives being destroyed once)?
pub fn umbra_armored(g: &Game, m: PermId) -> bool {
    auras_on(g, m)
        .into_iter()
        .any(|a| spec_of(g, a).is_some_and(|s| s.umbra) || crate::impls::t12_lightpaws::mystic_umbra(g, m))
}

pub fn umbra_save(g: &mut Game, m: PermId) -> Res<bool> {
    for a in auras_on(g, m) {
        // --- Tiers 1/2 (lightpaws): Umbra Mystic gives every Aura on its controller's permanents umbra armor
        if spec_of(g, a).is_some_and(|s| s.umbra) || crate::impls::t12_lightpaws::mystic_umbra(g, m) {
            crate::glog!(g, "    {} is destroyed instead of {} (umbra armor)", card_name(g, a), name_of(g, m));
            g.perm_mut(m).data.remove(DataKey::Marked); // (CR 702.89a: all damage is removed from it)
            die(g, a, "destroy")?;
            return Ok(true);
        }
    }
    Ok(false)
}

/// 704.5m: an Aura on a land goes to the graveyard when that land has left the battlefield (by any path: most land
/// removals never go through `zones::leave`)
pub fn sba_land_auras(g: &mut Game) -> Res {
    let illegal: Vec<(PermId, PermId)> = g
        .auras
        .iter()
        .filter_map(|&a| {
            let spec = spec_of(g, a).filter(|s| s.land_mana.is_some())?;
            let h = g.perm(a).attached?;
            // an animated land is parked while a creature stands in for it: it is the same land still
            let animated = g.animated.iter().any(|&(_, m, l)| l == h && g.perm(m).on_bf);
            (!animated && (!g.perm(h).on_bf || !host_kind_ok(g, spec, h))).then_some((a, h))
        })
        .collect();
    for (a, h) in illegal {
        fall_off(g, a, h)?;
    }
    Ok(())
}

/// common.aura_fall: m left the battlefield: Auras attached to it go to the graveyard (or back to hand). Python's
/// ON_DETACH and ON_HOST_DIES tables are empty (no list runs Kasmina's Transmutation or Gift of Immortality).
pub fn aura_fall(g: &mut Game, m: PermId) -> Res {
    for a in g.auras.clone() {
        if a == m {
            crate::impls::bulk_blue::kasmina_detach(g, a); // Kasmina's Transmutation leaves: the creature is itself again
            crate::impls::garland_cards::coerce_detach(g, a); // Coerced to Kill leaves: control goes back
            crate::impls::rules::transform_detach(g, a); // Kenrith's Transformation ... leaves: itself again
            if let Some(i) = g.auras.iter().position(|&x| x == a) {
                g.auras.remove(i);
            }
            continue;
        }
        if g.perm(a).attached == Some(m) {
            fall_off(g, a, m)?;
        }
    }
    Ok(())
}

/// Aura a, on m, is put into the graveyard (or goes back to hand)
fn fall_off(g: &mut Game, a: PermId, m: PermId) -> Res {
    let back = spec_of(g, a).and_then(|s| s.back);
    // Bug fix (phase 6): Python's `died = m not in m.owner.perms` is always true here, since aura_fall runs once m has
    // left, so a 'host_dies' Aura (Angelic Destiny) went back to hand however its creature left (bounced, exiled ...).
    // It returns only when the creature died: engine.die records it in `g.dying`.
    let died = g.dying == Some(m);
    let host_dies = spec_of(g, a).and_then(|s| s.host_dies);
    let Some(i) = g.auras.iter().position(|&x| x == a) else { return Ok(()) };
    g.auras.remove(i);
    leave(g, a)?;
    if back == Some("always") || (back == Some("host_dies") && died) {
        let (o, cd) = (owner(g, a), g.perm(a).cd.unwrap());
        g.player_mut(o).hand.push(cd);
    } else {
        to_zone_card(g, a, Zone::Gy);
    }
    let exiled = g.exiling == Some(m) && spec_of(g, a).is_some_and(|s| s.host_exiled);
    if (died || exiled)
        && let Some(f) = host_dies
    {
        f(g, owner(g, a), a, m)?;
    }
    Ok(())
}

// ---- the Auras' enter effects
/// Sheltered by Ghosts: O-Ring effect on entry (its enter trigger; attaching is not)
fn sheltered_etb(g: &mut Game, p: PlayerId, a: PermId, _host: PermId) -> Res {
    if !trigger_window(g, p, Some(a), "exile a nonland permanent", Some(5.0))? || !on(g, a, p) {
        return Ok(());
    }
    oring_exile(g, a, p, |g, m| g.perm(m).cd.is_some() || g.perm(m).token, false, false, ExileText::OPPONENTS)
}

/// Cartouche of Solidarity: a 1/1 Warrior
fn cartouche_etb(g: &mut Game, p: PlayerId, a: PermId, _host: PermId) -> Res {
    if trigger_window(g, p, Some(a), "create a 1/1 Warrior", None)? {
        let spec = Tokens { color: Some(Colors::from_letters("W")), types: vec!["warrior"], ..Tokens::new(1, 1) };
        make_tokens(g, p, spec)?;
    }
    Ok(())
}

/// Utopia Sprawl: "As this Aura enters, choose a color." The person is asked; the AI takes the colour its cards want
fn sprawl_colour(g: &mut Game, p: PlayerId, a: PermId, _host: PermId) -> Res {
    let k = crate::engine::mana::pick_one_colour_for(g, p, 1, "Utopia Sprawl: choose a color")?;
    let cols: String = "WUBRG".chars().filter(|&c| k.cols().has(c)).collect();
    g.perm_mut(a).data.set(DataKey::ChosenColor, Val::Str(crate::sym::intern(&cols)));
    Ok(())
}

/// Sage's Reverie: draw a card per Aura you control attached to something
fn reverie_etb(g: &mut Game, p: PlayerId, a: PermId, _host: PermId) -> Res {
    if trigger_window(g, p, Some(a), "draw a card per Aura", None)? {
        let n = n_auras(g, p);
        draw(g, p, n.max(0) as u32, false)?;
    }
    Ok(())
}

fn draw1_etb(g: &mut Game, p: PlayerId, a: PermId, _host: PermId) -> Res {
    if trigger_window(g, p, Some(a), "draw a card", None)? {
        draw(g, p, 1, false)?;
    }
    Ok(())
}

// ---- the Auras' bonuses
fn glitters(g: &Game, p: PlayerId, _a: PermId, _m: PermId) -> (i32, i32) {
    // "for each artifact and/or enchantment you control": each once, enchantment lands and the artifact tokens too
    let pl = g.player(p);
    let both = Types::union(Types::ARTIFACT, Types::ENCHANTMENT);
    let lands = pl.lands.iter().filter(|l| !pl.perms.contains(l));
    let here = pl
        .perms
        .iter()
        .chain(lands)
        .filter(|&&x| g.perm(x).on_bf && !g.perm(x).phased && crate::engine::values::ptypes(g, x).has(both));
    let k = here.count() as i32 + crate::engine::values::artifact_tokens(g, p) as i32;
    (k, k)
}

fn coronet_ok(g: &Game, _p: PlayerId, m: PermId) -> bool {
    g.auras.iter().any(|&a| g.perm(a).attached == Some(m))
}

fn ethereal(g: &Game, p: PlayerId, _a: PermId, _m: PermId) -> (i32, i32) {
    (n_ench(g, p), n_ench(g, p))
}

fn reverie(g: &Game, p: PlayerId, _a: PermId, _m: PermId) -> (i32, i32) {
    (n_auras(g, p), n_auras(g, p))
}

fn ancestral_mask(g: &Game, _p: PlayerId, _a: PermId, _m: PermId) -> (i32, i32) {
    let all: i32 = g.players.iter().filter(|q| q.alive).map(|q| n_ench(g, q.id)).sum();
    let k = 2 * (all - 1);
    (k, k)
}

fn empyrial(g: &Game, p: PlayerId, _a: PermId, _m: PermId) -> (i32, i32) {
    let k = crate::engine::values::hand_count(g, p) as i32;
    (k, k)
}

/// an Aura that enchants a land for mana: its host is a target chosen as it is cast
const LAND_AURA: AuraSpec = AuraSpec { host: Host::Land, cast_target: true, target: "either", ..AURA };

/// common.aura(...) calls
static AURAS: &[(&str, AuraSpec)] = &[
    ("Wild Growth", AuraSpec { land_mana: Some(LandMana::Extra("G", 1)), ..LAND_AURA }),
    ("Fertile Ground", AuraSpec { land_mana: Some(LandMana::Extra("A", 1)), ..LAND_AURA }),
    ("Overgrowth", AuraSpec { land_mana: Some(LandMana::Extra("G", 2)), ..LAND_AURA }),
    ("Elvish Guidance", AuraSpec { land_mana: Some(LandMana::Extra("G", 1)), ..LAND_AURA }),
    (
        "Utopia Sprawl",
        AuraSpec { host: Host::Forest, on_etb: Some(sprawl_colour), land_mana: Some(LandMana::Chosen), ..LAND_AURA },
    ),
    ("Abundant Growth", AuraSpec { land_mana: Some(LandMana::AnyColour), ..LAND_AURA }),
    ("All That Glitters", AuraSpec { bonus: Some(glitters), ..AURA }),
    ("Angelic Destiny", AuraSpec { pow: 4, tgh: 4, kws: &["flying", "first strike"], back: Some("host_dies"), ..AURA }),
    ("Battle Mastery", AuraSpec { kws: &["double strike"], ..AURA }),
    (
        "Cartouche of Solidarity",
        AuraSpec { pow: 1, tgh: 1, kws: &["first strike"], when_enters: Some(cartouche_etb), ..AURA },
    ),
    // Partial: +3/+3; the life-doubling combat trigger is modeled in a hook
    ("Celestial Mantle", AuraSpec { pow: 3, tgh: 3, ..AURA }),
    (
        "Daybreak Coronet",
        AuraSpec { pow: 3, tgh: 3, kws: &["first strike", "vigilance", "lifelink"], host_ok: Some(coronet_ok), ..AURA },
    ),
    ("Ethereal Armor", AuraSpec { kws: &["first strike"], bonus: Some(ethereal), ..AURA }),
    // Approximate: lifelink, umbra armor; moving it is not modeled
    ("Felidar Umbra", AuraSpec { kws: &["lifelink"], umbra: true, ..AURA }),
    // Approximate: protection from black (the most common removal colour) and the bounce-and-recast Light-Paws loop
    ("Flickering Ward", AuraSpec { prot: "B", ..AURA }),
    // Partial: +1/+0 and flying; graveyard recursion not modeled
    ("Gryff's Boon", AuraSpec { pow: 1, kws: &["flying"], ..AURA }),
    ("Hyena Umbra", AuraSpec { pow: 1, tgh: 1, kws: &["first strike"], umbra: true, ..AURA }),
    ("Mammoth Umbra", AuraSpec { pow: 3, tgh: 3, kws: &["vigilance"], umbra: true, ..AURA }),
    ("On Serra's Wings", AuraSpec { pow: 1, tgh: 1, kws: &["flying", "vigilance", "lifelink"], ..AURA }),
    ("Sage's Reverie", AuraSpec { bonus: Some(reverie), when_enters: Some(reverie_etb), ..AURA }),
    // Partial: +1/+1 vigilance; escape not modeled
    ("Sentinel's Eyes", AuraSpec { pow: 1, tgh: 1, kws: &["vigilance"], ..AURA }),
    // Approximate: O-Ring effect on entry; +1/+0 and lifelink; its ward is not modeled
    ("Sheltered by Ghosts", AuraSpec { pow: 1, kws: &["lifelink"], when_enters: Some(sheltered_etb), ..AURA }),
    // Approximate: indestructible; moving it is not modeled
    ("Shielded by Faith", AuraSpec { kws: &["indestructible"], ..AURA }),
    ("Spectra Ward", AuraSpec { pow: 2, tgh: 2, prot: "WUBRG", ..AURA }),
    // Approximate: gains life equal to the enchanted creature's combat damage (hook)
    ("Spirit Link", AURA),
    // Approximate: protection from creatures read as unblockable
    ("Spirit Mantle", AuraSpec { pow: 1, tgh: 1, kws: &["unblockable"], ..AURA }),
    // Approximate: indestructible; flash on a commander not modeled
    ("Timely Ward", AuraSpec { kws: &["indestructible"], ..AURA }),
    // Approximate: draw on entry; protection from creatures read as unblockable
    ("Unquestioned Authority", AuraSpec { kws: &["unblockable"], when_enters: Some(draw1_etb), ..AURA }),
    ("Ancestral Mask", AuraSpec { bonus: Some(ancestral_mask), ..AURA }),
    ("Rancor", AuraSpec { pow: 2, kws: &["trample"], back: Some("always"), ..AURA }),
    // Full: +1/+1, draw on damage to an opponent (hook), umbra armor
    ("Snake Umbra", AuraSpec { pow: 1, tgh: 1, umbra: true, ..AURA }),
    ("Spider Umbra", AuraSpec { pow: 1, tgh: 1, kws: &["reach"], umbra: true, ..AURA }),
    ("Empyrial Armor", AuraSpec { bonus: Some(empyrial), ..AURA }),
];

// ---- the enchanted creature's combat damage (common._host_damage)
/// Celestial Mantle: double your life total
fn mantle(g: &mut Game, src: Src, _p: PlayerId, a: PermId, _d: PlayerId, _dmg: i32) -> Res {
    if g.perm(src).attached == Some(a) && trigger_window(g, owner(g, src), Some(src), "double your life total", None)? {
        let o = owner(g, src);
        let life = g.player(o).life;
        gain(g, o, life)?;
    }
    Ok(())
}

/// Spirit Link reads all of the damage, not only what reaches a player (`host_dealt`); the hook marks it for the AI
fn spirit_link(_g: &mut Game, _src: Src, _p: PlayerId, _a: PermId, _d: PlayerId, _dmg: i32) -> Res {
    Ok(())
}

/// What reads all of the damage a creature deals in a combat damage step, to creatures, players, planeswalkers and
/// battles alike: Spirit Link ("Whenever enchanted creature deals damage, you gain that much life") and The Aetherspark
/// ("Whenever equipped creature deals combat damage during your turn, put that many loyalty counters on The
/// Aetherspark")
pub(crate) fn host_dealt(g: &mut Game, a: PermId, total: i32) -> Res {
    if total <= 0 {
        return Ok(());
    }
    let on_a: Vec<PermId> = g
        .players
        .iter()
        .flat_map(|p| p.perms.iter().copied())
        .filter(|&m| {
            let x = g.perm(m);
            x.attached == Some(a) && !x.phased && !x.neutered
        })
        .collect();
    for m in on_a {
        let o = owner(g, m);
        let (link, spark) = {
            let n = crate::engine::values::card_name(g, m);
            (n == Some("Spirit Link"), n == Some("The Aetherspark"))
        };
        if link && trigger_window(g, o, Some(m), &format!("gain {total} life"), None)? {
            gain(g, o, total)?;
        } else if spark
            && g.active == Some(o)
            && let Some(l) = g.perm(m).loyalty
        {
            g.perm_mut(m).loyalty = Some(l.saturating_add(total));
        }
    }
    Ok(())
}

/// Snake Umbra: draw a card
fn snake_umbra(g: &mut Game, src: Src, _p: PlayerId, a: PermId, _d: PlayerId, _dmg: i32) -> Res {
    if g.perm(src).attached == Some(a) && trigger_window(g, owner(g, src), Some(src), "draw a card", None)? {
        draw(g, owner(g, src), 1, false)?;
    }
    Ok(())
}

// ======================================================== targets of an ability with several, or a person's
/// may p's ability from the permanent `src` target m: on the battlefield and phased in, no shroud, no protection from
/// src's colours and, for another player's, no hexproof
pub(crate) fn may_be_targeted(g: &Game, p: PlayerId, src: PermId, m: PermId) -> bool {
    crate::engine::values::may_target(g, p, colors_of(g, src), m) // (Leyline of the Guildpact recolours the source)
}

/// The person picks up to `n` of `cands` as targets, one at a time; `optional` ("may", "up to"): they may stop, with
/// none. Otherwise a target must be chosen.
pub(crate) fn person_targets(
    g: &Game,
    p: PlayerId,
    prompt: &str,
    cands: &[PermId],
    n: usize,
    optional: bool,
) -> Res<Vec<PermId>> {
    let mut left = cands.to_vec();
    let mut picked: Vec<PermId> = vec![];
    for i in 0..n.min(cands.len()) {
        let pr = if n > 1 { format!("{prompt} ({} of {n})", i + 1) } else { prompt.to_string() };
        let Some(m) = cards::pick_perm(g, p, "target", &pr, &left, optional.then_some("no target"))? else { break };
        left.retain(|&x| x != m);
        picked.push(m);
    }
    Ok(picked)
}

// ======================================================== exile-until-it-leaves (Oblivion Ring family)
/// What an exile-until-it-leaves ability may target, by its card's text. The AI takes opponents' permanents only; a
/// person makes the choice the card gives.
#[derive(Debug, Clone, Copy)]
pub struct ExileText {
    /// "may", "up to one": no target may be taken
    pub optional: bool,
    /// no "an opponent controls": their own permanents are legal targets too
    pub own: bool,
    /// "nonland permanent"
    pub nonland: bool,
}

impl ExileText {
    /// "exile target nonland permanent an opponent controls"
    pub const OPPONENTS: ExileText = ExileText { optional: false, own: false, nonland: true };
    /// "for each opponent, exile up to one target nonland permanent that player controls"
    pub const UP_TO_OPPONENTS: ExileText = ExileText { optional: true, own: false, nonland: true };
    /// "exile up to one target nonland permanent" (anyone's)
    pub const UP_TO_ANY: ExileText = ExileText { optional: true, own: true, nonland: true };
    /// "you may exile another target creature" (anyone's)
    pub const UP_TO_CREATURE: ExileText = ExileText { optional: true, own: true, nonland: false };
}

/// common.oring_exile: exile the best permanent(s) opponents control until src leaves the battlefield (pred: which
/// permanents its text takes). `per_opponent`: one for each of them (for each player, when the text takes their own).
///
/// One ability, so every ward is settled before anything is exiled (CR 702.21a). The AI takes a target only when it
/// can pay its ward on top of those already taken, else the next best (`ward_picks`); it takes nothing worth less than
/// 1. A person chooses (`ExileText`), and is asked each ward.
pub fn oring_exile(
    g: &mut Game,
    src: PermId,
    p: PlayerId,
    pred: impl Fn(&Game, PermId) -> bool,
    per_opponent: bool,
    creature_only: bool,
    text: ExileText,
) -> Res {
    oring_exile_by(g, src, src, p, pred, per_opponent, creature_only, text)
}

/// `oring_exile` by another source's ability (Calix): `source` is what targets (its colours), `src` what the exiled
/// cards are linked to
#[allow(clippy::too_many_arguments)]
pub(crate) fn oring_exile_by(
    g: &mut Game,
    source: PermId,
    src: PermId,
    p: PlayerId,
    pred: impl Fn(&Game, PermId) -> bool,
    per_opponent: bool,
    creature_only: bool,
    text: ExileText,
) -> Res {
    let person = crate::human::is_human(g, p);
    let players: Vec<PlayerId> = if person && text.own {
        g.players.iter().filter(|q| q.alive).map(|q| q.id).collect()
    } else {
        g.opps(p).collect()
    };
    let groups: Vec<Vec<PlayerId>> =
        if per_opponent { players.iter().map(|&q| vec![q]).collect() } else { vec![players] };
    // each group's legal targets ("another": never the source itself)
    let cands: Vec<Vec<PermId>> = groups
        .iter()
        .map(|grp| {
            grp.iter()
                .flat_map(|&o| g.player(o).perms.iter().copied())
                .filter(|&m| {
                    m != src
                        && may_be_targeted(g, p, source, m)
                        && !(text.nonland && is_land_object(g, m))
                        && pred(g, m)
                        && (g.is_creature(m) || !creature_only)
                })
                .collect()
        })
        .collect();
    // `targets` in the order the exiles happen, `wards` in the order the wards are settled
    let (targets, wards) = if person {
        let what = match (text.nonland, creature_only) {
            (true, _) => "nonland permanent",
            (false, true) => "creature",
            _ => "permanent",
        };
        let name = crate::engine::values::card_name(g, src).unwrap_or("Exile").to_string();
        let mut picked = vec![];
        for (grp, cs) in groups.iter().zip(&cands) {
            let whose = match (per_opponent, text.own) {
                (true, _) if grp[0] == p => " you control".to_string(),
                (true, _) => format!(" {} controls", g.player(grp[0]).name),
                (false, false) => " an opponent controls".to_string(),
                _ => String::new(),
            };
            let prompt = format!("{name}: exile which {what}{whose}?");
            picked.extend(person_targets(g, p, &prompt, cs, 1, text.optional)?);
        }
        (picked.clone(), picked)
    } else {
        let mut ranked: Vec<(PermId, usize)> = cands
            .iter()
            .enumerate()
            .flat_map(|(i, cs)| cs.iter().map(move |&m| (m, i)))
            .filter(|&(m, _)| pval(g, m) >= 1.0)
            .collect();
        ranked.sort_by(|a, b| pval(g, b.0).total_cmp(&pval(g, a.0))); // stable: the first of equals
        let wards = crate::engine::ward::ward_picks(g, p, &ranked, &vec![1; cands.len()]);
        let targets = cands.iter().filter_map(|cs| cs.iter().copied().find(|m| wards.contains(m))).collect();
        (targets, wards)
    };
    crate::engine::damage::targeted(g, p, &wards, |g| exile_linked(g, src, p, targets))
}

/// a trigger of p's `src` that exiles the permanent it targets until `src` leaves, the target chosen as it goes on the
/// stack (CR 601.2c): every permanent it may target by `pred`; the AI's the opposing one worth most (at least 1).
/// `may`: "you may", asked of a person as it resolves; `upto`: "up to one". False when nothing was chosen or it is gone
pub fn oring_target_window(
    g: &mut Game,
    src: PermId,
    p: PlayerId,
    name: &str,
    pred: &dyn Fn(&Game, PermId) -> bool,
    may: Option<&str>,
    upto: bool,
) -> Res<bool> {
    let cands = |g: &Game| -> Vec<Tgt> {
        let colors = colors_of(g, src);
        let all = g.players.iter().filter(|x| x.alive).flat_map(|x| x.perms.iter().chain(&x.lands).copied());
        all.filter(|&m| !g.perm(m).phased && pred(g, m) && crate::engine::values::may_target(g, p, colors, m))
            .map(Tgt::Perm)
            .collect()
    };
    let legal = |g: &Game, t: Tgt| cands(g).contains(&t);
    let label = format!("{}: exile which permanent?", g.perm(src).name);
    let slot = match upto {
        true => Slot::up_to(1, &label, &cands, &legal),
        false => Slot::one(&label, &cands, &legal),
    };
    let ai = |g: &Game| {
        let theirs: Vec<PermId> = cands(g)
            .into_iter()
            .filter_map(|t| match t {
                Tgt::Perm(m) if owner(g, m) != p && pval(g, m) >= 1.0 => Some(m),
                _ => None,
            })
            .collect();
        max_by(&theirs, |m| pval(g, m)).map(TrigChoice::of_perm)
    };
    let spec = Spec::single(&slot);
    let ch = match may {
        Some(q) => crate::engine::stack::may_target_window(g, p, Some(src), name, Some(5.0), &spec, &ai, q)?,
        None => target_window(g, p, Some(src), name, Some(5.0), &spec, &ai)?,
    };
    let Some(m) = ch.and_then(|c| c.perm(0)) else { return Ok(false) };
    if g.perm(src).on_bf {
        exile_linked(g, src, p, vec![m])?;
    }
    Ok(true)
}

/// an enters trigger of p's `src` that takes control of its target until end of turn, untaps it and gives it haste
/// (Zealous Conscripts, Loki's Scepter)
pub fn theft_target_window(
    g: &mut Game,
    src: PermId,
    p: PlayerId,
    name: &str,
    pred: &dyn Fn(&Game, PermId) -> bool,
) -> Res {
    let ai = |g: &Game| {
        best_opp_nonland(g, p, |x| g.is_creature(x) && pred(g, x))
            .filter(|&t| pval(g, t) >= 3.0 && !g.perm(t).is_cmd)
            .map(TrigChoice::of_perm)
    };
    let cands = |g: &Game| -> Vec<Tgt> {
        let colors = colors_of(g, src);
        let all = g.players.iter().filter(|x| x.alive).flat_map(|x| x.perms.iter().chain(&x.lands).copied());
        all.filter(|&m| pred(g, m) && crate::engine::values::may_target(g, p, colors, m)).map(Tgt::Perm).collect()
    };
    let legal = |g: &Game, t: Tgt| cands(g).contains(&t);
    let label = format!("{}: gain control of which permanent until end of turn?", g.perm(src).name);
    let slot = Slot::one(&label, &cands, &legal);
    let ch = target_window(g, p, Some(src), name, Some(6.0), &Spec::single(&slot), &ai)?;
    let Some(t) = ch.and_then(|c| c.perm(0)) else { return Ok(()) };
    let (q, cd) = (owner(g, t), g.perm(src).cd);
    if q == p {
        let x = g.perm_mut(t);
        x.tapped = false;
        x.sick = false;
        return Ok(());
    }
    // targeted: can be answered
    if crate::ai::protect_response(g, q, t, "steal", Some(p), cd)? || !g.perm(t).on_bf {
        return Ok(());
    }
    crate::engine::control::steal(g, p, t, crate::engine::control::Duration::EndOfTurn)?;
    Ok(())
}

/// exile `targets` for `src`, each linked to it so that it comes back when `src` leaves
pub(crate) fn exile_linked(g: &mut Game, src: PermId, p: PlayerId, targets: Vec<PermId>) -> Res {
    let src_cd = g.perm(src).cd;
    let mut exiled = vec![];
    for m in targets {
        let o = owner(g, m);
        apply_removal(g, Some(p), m, "exile", src_cd)?;
        let x = g.perm(m);
        if !on(g, m, o) && !x.token {
            let cd = x.phys.or(x.cd).unwrap();
            let orig = x.orig;
            if !g.player(o).is_commander(cd) && g.player(orig).exile.contains(&cd) {
                exiled.push(link_exiled(g, orig, cd, src));
            }
        }
    }
    let mut all = match g.perm(src).data.get(DataKey::Oring) {
        Some(Val::List(v)) => v.clone(),
        _ => vec![],
    };
    all.extend(exiled);
    g.perm_mut(src).data.set(DataKey::Oring, Val::List(all));
    Ok(())
}

/// src has just exiled the card `cd` owned by q (rule 400.7: the newest object of `cd` in q's exile is the one): the
/// object is linked to src ("until src leaves the battlefield"), and the entry `[card, owner, exile id]` src keeps in
/// its data names it (`linked` finds it again: the object, while it is still in exile)
pub fn link_exiled(g: &mut Game, q: PlayerId, cd: CardId, src: PermId) -> Val {
    let ex = &mut g.player_mut(q).exile;
    let mut v = vec![Val::Card(cd), Val::Player(q)];
    if let Some(i) = ex.iter().rposition(|&y| y == cd) {
        ex.obj_mut(i).until = Some(src);
        v.push(Val::Int(ex.obj(i).id.0 as i64));
    }
    Val::List(v)
}

/// an entry `link_exiled` made: the card, its owner and where it is in the owner's exile, if it is still there
pub fn linked(g: &Game, e: &Val) -> Option<(CardId, PlayerId, usize)> {
    let Val::List(v) = e else { return None };
    let (Some(Val::Card(cd)), Some(Val::Player(q))) = (v.first(), v.get(1)) else { return None };
    // the object by its id (rule 400.7): a card with the same `CardId` exiled since by something else isn't it
    let Some(Val::Int(id)) = v.get(2) else { return None };
    let i = g.player(*q).exile.find(crate::engine::exile::ExileId(*id as u32))?;
    Some((*cd, *q, i))
}

/// the permanent is a land: a land card on the battlefield or an animated land (its stand-in lives in `perms` and its land in `lands`)
pub fn is_land_object(g: &Game, m: PermId) -> bool {
    g.players.iter().any(|q| q.lands.contains(&m))
        || g.perm(m).cd.is_some_and(|c| g.db.get(c).land)
        || g.animated.iter().any(|a| a.1 == m)
        || g.perm(m).ttypes.contains(&"land")
}

/// the permanent holds a card that is still in exile until it leaves the battlefield (an Oblivion Ring family exile whose
/// object has not moved on): returning the permanent would free that card
pub fn holds_live_exile(g: &Game, m: PermId) -> bool {
    matches!(g.perm(m).data.get(DataKey::Oring), Some(Val::List(v)) if v.iter().any(|e| linked(g, e).is_some()))
}

/// common.oring_return: src left the battlefield: what it exiled returns (an effect ending, not a trigger)
pub fn oring_return(g: &mut Game, src: PermId) -> Res {
    oring_return_entered(g, src).map(|_| ())
}

/// `oring_return`, with the permanents that came back
pub(crate) fn oring_return_entered(g: &mut Game, src: PermId) -> Res<Vec<PermId>> {
    let mut back = vec![];
    let Some(Val::List(v)) = g.perm(src).data.get(DataKey::Oring).cloned() else { return Ok(back) };
    for e in v {
        let Some((cd, o, i)) = linked(g, &e) else { continue };
        if g.player(o).alive {
            g.player_mut(o).exile.remove(i);
            back.push(enter(g, o, cd, Enter::default())?);
            crate::glog!(g, "    {} returns to the battlefield", g.db.get(cd).name);
        }
    }
    Ok(back)
}

/// common._oring's enter trigger
fn oring_etb(g: &mut Game, src: Src, m: PermId, per_opponent: bool, creature_only: bool) -> Res {
    if m == src
        && trigger_window(g, owner(g, src), Some(src), "exile a permanent", Some(5.0))?
        && on(g, src, owner(g, src))
    {
        use crate::engine::values::card_name;
        let name = card_name(g, src);
        let text = match name {
            Some("Oblivion Ring" | "Journey to Nowhere") => {
                ExileText { optional: false, own: true, nonland: !creature_only }
            }
            Some("Grasp of Fate") => ExileText::UP_TO_OPPONENTS,
            _ => ExileText::OPPONENTS, // Banishing Light, Cast Out
        };
        oring_exile(g, src, owner(g, src), |_, _| true, per_opponent, creature_only, text)?;
    }
    Ok(())
}

/// Oblivion Ring, Banishing Light, Cast Out (cycling not modeled), Detention Sphere (Approximate: exiles the one
/// target; other copies of the same name stay)
fn oring_any(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    oring_etb(g, src, m, false, false)
}

/// Journey to Nowhere: a creature
fn journey(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    oring_etb(g, src, m, false, true)
}

/// Grasp of Fate: one per opponent
fn grasp(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    oring_etb(g, src, m, true, false)
}

/// the O-Ring family's leaves hook (common.oring_return)
fn oring_leaves(g: &mut Game, src: Src, _m: PermId) -> Res {
    oring_return(g, src)
}

// ======================================================== Esper Sentinel
/// Approximate: opponents pay X only with 2 mana to spare after it; otherwise you draw
fn sentinel(g: &mut Game, src: Src, caster: PlayerId, c: CardId) -> Res {
    let o = owner(g, src);
    let d = g.db.get(c);
    if caster == o || d.creature || d.land {
        return Ok(());
    }
    let st = g.turn_stamp();
    let noncreature = match &g.player(caster).turn_casts {
        Some((s, cs)) if *s == st => cs.iter().filter(|&&x| !g.db.get(x).creature).count(),
        _ => 0,
    };
    if noncreature != 1 {
        return Ok(());
    }
    if !trigger_window(g, o, Some(src), &format!("draw a card unless {} pays", player_name(g, caster)), None)? {
        return Ok(());
    }
    let x = epow(g, src);
    if crate::human::is_human(g, caster) {
        // the person decides whether to pay {X}; paying {0} is free
        if x <= 0 || crate::human::choices::pay_tax(g, caster, x as u32, "Esper Sentinel")? {
            return Ok(());
        }
        return draw(g, o, 1, false);
    }
    if x != 0
        && can_pay(g, caster, x.max(0) as u32, "", false)
        && total_mana(g, caster, false) as i32 >= x + 2
        && crate::engine::reserve::spares(g, caster, x.max(0) as u32)
        && pay(g, caster, x.max(0) as u32, "", false)?.ok()
    {
        crate::t6stats::flow_tax(g, o, "Esper Sentinel", true); // --- ai-flow
        return Ok(());
    }
    crate::t6stats::flow_tax(g, o, "Esper Sentinel", false); // --- ai-flow
    draw(g, o, 1, false)
}

// ======================================================== cost reducers
fn danitha(g: &Game, src: Src, caster: PlayerId, c: CardId) -> i32 {
    let d = g.db.get(c);
    if caster == owner(g, src) && (d.has_subtype("aura") || d.has_subtype("equipment")) { -1 } else { 0 }
}

/// Partial: Aura discount; heroic not modeled
fn hero_of_iroas(g: &Game, src: Src, caster: PlayerId, c: CardId) -> i32 {
    if caster == owner(g, src) && g.db.get(c).has_subtype("aura") { -1 } else { 0 }
}

// ======================================================== sacrifice outlets and death payoffs (aristocrats)
/// a sacrifice outlet's effect when used: (g, p, the outlet, what was sacrificed)
type SacFx = fn(&mut Game, PlayerId, PermId, PermId) -> Res;

fn bombard(g: &mut Game, p: PlayerId, _src: PermId, _m: PermId) -> Res {
    let mut os = crate::engine::choice::target_opps(g, p);
    os.retain(|&q| !crate::engine::life::prevents_damage(g, q, Some(p)));
    if os.is_empty() {
        return Ok(());
    }
    let lethal: Vec<PlayerId> =
        os.iter().copied().filter(|&q| crate::engine::life::damage_kills(g, Some(p), None, q, 1)).collect();
    let q = match lethal.first() {
        Some(&q) => q,
        None => crate::engine::life::lowest_face(g, &os).unwrap(),
    };
    lose_life(g, q, 1, Some(p), "triggers", None)
}

fn feeder(g: &mut Game, _p: PlayerId, src: PermId, _m: PermId) -> Res {
    repl::put_plus(g, src, 1);
    Ok(())
}

fn ashnod(g: &mut Game, p: PlayerId, _src: PermId, _m: PermId) -> Res {
    g.player_mut(p).mana.add(Kind::C, 2);
    Ok(())
}

/// Phyrexian Altar: one mana of any colour; Skirk Prospector: {R}
fn altar(g: &mut Game, p: PlayerId, src: PermId, _m: PermId) -> Res {
    let prospector = g.perm(src).cd.is_some_and(|c| &*g.db.get(c).name == "Skirk Prospector");
    g.player_mut(p).mana.add(if prospector { Kind::R } else { Kind::Any }, 1);
    Ok(())
}

/// rules2._seer (it replaces common's None for Viscera Seer and Woe Strider): scry 1
fn seer(g: &mut Game, p: PlayerId, _src: PermId, _m: PermId) -> Res {
    crate::cardcode::scry(g, p, 1, false)
}

/// common.SAC_OUTLET: free sacrifice outlets and their effect when used (None: nothing but the death itself), as
/// the Python leaves it once every module has loaded: rules2 gives Viscera Seer and Woe Strider their scry, t4 adds
/// Skirk Prospector
const SAC_OUTLET: [(&str, Option<SacFx>); 10] = [
    ("Viscera Seer", Some(seer)),
    ("Carrion Feeder", Some(feeder)),
    ("Woe Strider", Some(seer)),
    ("Cartel Aristocrat", None),
    ("Ashnod's Altar", Some(ashnod)),
    ("Phyrexian Altar", Some(altar)),
    ("Goblin Bombardment", Some(bombard)),
    ("Yahenni, Undying Partisan", None),
    ("Spawning Pit", None),
    ("Skirk Prospector", Some(altar)),
];

/// common.DEATH_DRAIN: value per creature death of yours (drains count once per opponent)
const DEATH_DRAIN: [(&str, f64); 12] = [
    ("Blood Artist", 1.0),
    ("Zulaport Cutthroat", 1.0),
    ("Cruel Celebrant", 1.0),
    ("Bastion of Remembrance", 1.0),
    ("Falkenrath Noble", 1.0),
    ("Vindictive Vampire", 1.0),
    ("Syr Konrad, the Grim", 1.0),
    ("Poison-Tip Archer", 1.0),
    ("Elas il-Kor, Sadistic Pilgrim", 1.0),
    ("Mayhem Devil", 0.5),
    ("Goblin Bombardment", 0.3),
    ("Mirkwood Bats", 0.3),
];

/// common.EDICTS: each opponent sacrifices a creature
const EDICTS: [&str; 3] = ["Grave Pact", "Dictate of Erebos", "Butcher of Malakir"];

/// common.DEATH_DRAW
const DEATH_DRAW: [(&str, f64); 7] = [
    ("Grim Haruspex", 1.0),
    ("Midnight Reaper", 1.0),
    ("Morbid Opportunist", 0.5),
    ("Skemfar Avenger", 1.0),
    ("Dark Prophecy", 1.0),
    ("Pitiless Plunderer", 0.6),
    ("Korvold, Fae-Cursed King", 1.0),
];

fn lookup(t: &[(&str, f64)], name: &str) -> f64 {
    t.iter().find(|x| x.0 == name).map_or(0.0, |x| x.1)
}

fn sac_fx(name: &str) -> Option<Option<SacFx>> {
    SAC_OUTLET.iter().find(|x| x.0 == name).map(|x| x.1)
}

/// common.SAC_OUTLET membership (pool_ai casts sacrifice outlets at 50)
pub fn is_sac_outlet(name: &str) -> bool {
    sac_fx(name).is_some()
}

/// --- model-gaps-a3: the name of the sacrifice outlet x is for p: its own, or, for Marvin, Murderous Mimic (it has the
/// activated abilities of the creatures p controls), that of a creature outlet p controls under another name
pub fn outlet_name<'a>(g: &'a Game, p: PlayerId, x: PermId) -> &'a str {
    let n = card_name(g, x);
    if n != super::newcards_b::MARVIN || is_sac_outlet(n) {
        return n;
    }
    g.player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let y = g.perm(m);
            m != x && y.cd.is_some() && y.on_bf && !y.phased && !y.neutered && g.is_creature(m)
        })
        .map(|m| card_name(g, m))
        .find(|&c| is_sac_outlet(c) && !stopped(g, c))
        .unwrap_or(n)
}

/// the bartist / drain hand tags among p's permanents (phased ones too, as the Python counts them)
fn drain_tags(g: &Game, p: PlayerId) -> f64 {
    g.player(p).perms.iter().filter(|&&x| def(g, x).is_some_and(|d| d.tag(Tag::Bartist) || d.tag(Tag::Drain))).count()
        as f64
}

/// common.death_value: what one creature death is worth to p right now (drains, cards, edicts), with copies. m is the
/// creature that dies; with none the estimate is for p's cheapest creature (the doublers answer to what dies: Teysa
/// Karlov and Drivnod to a creature, Gandalf the White to a legendary or artifact permanent)
pub fn death_value(g: &Game, p: PlayerId, m: Option<PermId>) -> f64 {
    let names: Vec<&str> = g
        .player(p)
        .perms
        .iter()
        .filter(|&&x| g.perm(x).cd.is_some() && !g.perm(x).phased)
        .map(|&x| card_name(g, x))
        .collect();
    let drain = names.iter().map(|n| lookup(&DEATH_DRAIN, n)).psum() + drain_tags(g, p);
    let draw_ = names.iter().map(|n| lookup(&DEATH_DRAW, n)).psum();
    let copies = 1 + if g.hooks.is_empty() {
        0
    } else {
        repl::trigger_copies(g, p, "dies", m.or_else(|| cheapest_creature(g, p)))
    };
    let mut edict_v = 0.0;
    let k = names.iter().filter(|n| EDICTS.contains(n)).count() as f64;
    if k > 0.0 {
        // each opponent loses the creature it values least
        for q in g.opps(p) {
            let cr: Vec<PermId> =
                g.player(q).perms.iter().copied().filter(|&x| g.is_creature(x) && !g.perm(x).phased).collect();
            if !cr.is_empty() {
                edict_v += 0.5 + 0.8 * cr.iter().map(|&x| pval(g, x)).fold(f64::INFINITY, f64::min);
            }
        }
    }
    let n = g.opps(p).count() as f64;
    copies as f64 * (drain * n * 0.8 + draw_ * 1.5 + k * edict_v) + super::sheoldred::seph_flip_bonus(g, p)
}

/// p's creature that is worth the least (not phased out)
fn cheapest_creature(g: &Game, p: PlayerId) -> Option<PermId> {
    let cr: Vec<PermId> =
        g.player(p).perms.iter().copied().filter(|&x| g.is_creature(x) && !g.perm(x).phased).collect();
    min_by(&cr, |x| pval(g, x))
}

/// common.outlets: p's free sacrifice outlets
pub fn outlets(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.player(p)
        .perms
        .iter()
        .copied()
        .filter(|&x| {
            let n = outlet_name(g, p, x);
            g.perm(x).cd.is_some() && is_sac_outlet(n) && !g.perm(x).phased && !stopped(g, n)
        })
        .collect()
}

/// common.sac_through: sacrifice m through outlet src
pub fn sac_through(g: &mut Game, p: PlayerId, src: PermId, m: PermId) -> Res {
    let fx = sac_fx(outlet_name(g, p, src)).flatten();
    crate::glog!(g, "  {} sacrifices {} to {}", player_name(g, p), name_of(g, m), card_name(g, src));
    die(g, m, "sac")?;
    if let Some(f) = fx {
        f(g, p, src, m)?;
    }
    Ok(())
}

fn sac_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let m = PermId(arg as u32);
    if !on(g, src, p) || !on(g, m, p) {
        return Ok(false);
    }
    sac_through(g, p, src, m)?;
    Ok(true)
}

/// a creature whose own death or presence is the point of the sacrifice engine: never fodder
pub fn is_payoff(g: &Game, m: PermId) -> bool {
    let n = card_name(g, m);
    lookup(&DEATH_DRAIN, n) > 0.0
        || lookup(&DEATH_DRAW, n) > 0.0
        || n.starts_with("Sephiroth, Fabled SOLDIER")
        || def(g, m).is_some_and(|d| d.tag(Tag::Bartist) || d.tag(Tag::Drain))
}

/// the mana an outlet makes per sacrifice (Phyrexian Altar, Skirk Prospector: 1; Ashnod's Altar: 2)
fn outlet_mana(name: &str) -> u32 {
    match name {
        "Phyrexian Altar" | "Skirk Prospector" => 1,
        "Ashnod's Altar" => 2,
        _ => 0,
    }
}

/// does p hold a spell it can't pay for now but could with `extra` more mana?
pub fn mana_needed_now(g: &Game, p: PlayerId, extra: u32) -> bool {
    if extra == 0 {
        return false;
    }
    let have = total_mana(g, p, false);
    g.player(p).hand.iter().any(|&c| {
        let d = g.db.get(c);
        if d.land {
            return false;
        }
        let cost = crate::engine::mana::cost_of(g, p, c);
        let n = cost.total();
        n > have && n <= have + extra
    })
}

/// what one sacrifice through outlet `o` is worth by itself, beyond the death: a scry, a ping, a counter, or mana when
/// it's p's own turn and a spell in hand waits on it
pub fn outlet_gain(g: &Game, p: PlayerId, o: PermId) -> f64 {
    let n = outlet_name(g, p, o);
    let mana = outlet_mana(n);
    if mana > 0 {
        return if g.active == Some(p) && mana_needed_now(g, p, mana) { 2.0 } else { 0.0 };
    }
    match n {
        "Viscera Seer" | "Woe Strider" => 0.3,
        "Goblin Bombardment" => 1.0,
        "Carrion Feeder" => 0.3,
        _ => 0.0,
    }
}

/// common.aristocrat_options: sacrifice fodder when the death triggers are worth more than the creature, or are
/// lethal (or an outlet's own mana is needed now)
pub fn aristocrat_options(g: &mut Game, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let main = crate::ai::is_main(hand_key(g, p));
    let outs = outlets(g, p);
    if outs.is_empty() {
        return Ok(vec![]);
    }
    // an opposing Tergrid, God of Fright takes each nontoken permanent sacrificed: only tokens go
    let tergrid = g.opps(p).any(|q| crate::engine::values::has(g, q, Tag::Tergrid));
    // --- casual combos (teysa): Teysa keeps her payoffs and loop pieces (Blood Artist, Pitiless Plunderer, her
    // commander) out of the fodder, as JD's decks do: a fresh Blood Artist sacrificed for its own drain loses the loop
    let keep = main || g.player(p).key == super::cc_teysa::DECK;
    let fod_for = |g: &Game, src: PermId| -> Vec<PermId> {
        g.player(p)
            .perms
            .iter()
            .copied()
            .filter(|&m| {
                let x = g.perm(m);
                let cr = g.is_creature(m);
                ((cr && !x.phased && m != src && !x.is_cmd && x.cd.is_some() && !is_sac_outlet(outlet_name(g, p, m)))
                    || (cr && x.token && !x.phased))
                    && (!tergrid || x.token || x.cd.is_none())
                    && !crate::engine::zones::finality(g, m) // a finality counter: it is exiled, no death trigger sees it
                    && (!keep || (!x.is_cmd && !crate::engine::values::no_sac(g, m) && !is_payoff(g, m)))
            })
            .collect()
    };
    // the outlet to use: a mana outlet when its mana is needed now, else the one with the best side effect
    let src = if main {
        *outs.iter().max_by(|&&a, &&b| outlet_gain(g, p, a).partial_cmp(&outlet_gain(g, p, b)).unwrap()).unwrap()
    } else {
        outs[0]
    };
    let fod = fod_for(g, src);
    if fod.is_empty() {
        return Ok(vec![]);
    }
    let per = death_value(g, p, None) + if main { outlet_gain(g, p, src) } else { 0.0 };
    let pl = g.player(p);
    let mut drain_per =
        pl.perms.iter().filter(|&&x| g.perm(x).cd.is_some()).map(|&x| lookup(&DEATH_DRAIN, card_name(g, x))).psum()
            + drain_tags(g, p);
    let m = min_by(&fod, |x| sac_worth(g, x)).unwrap();
    drain_per *= (1 + if g.hooks.is_empty() { 0 } else { repl::trigger_copies(g, p, "dies", Some(m)) }) as f64;
    let lethal = drain_per != 0.0 && g.opps(p).all(|q| g.player(q).life as f64 <= drain_per * fod.len() as f64);
    let x = g.perm(m);
    let busy = if post == Some(false) && !x.sick && !x.tapped { 0.8 } else { 0.0 };
    let gain_ = per - 1.5 * sac_worth(g, m) - busy;
    if !lethal && gain_ < 1.0 {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: if lethal { 9.0 } else { 1.0 + gain_ },
        label: format!("sacrifice {} ({})", name_of(g, m), card_name(g, src)),
        act: Some(Action::Ability { src, f: sac_go, arg: m.0 as i64 }),
    }])
}

/// common.sac_in_response: a creature of p's is about to be exiled / bounced / stolen, or to die to removal or a wipe
/// ("destroy", damage): sacrifice it for value instead. A creature that dies anyway only goes when an outlet gives
/// something by itself.
pub fn sac_in_response(g: &mut Game, p: PlayerId, m: PermId, kind: Sym) -> Res<bool> {
    if crate::ai::table_fixes::steal_cost(g, p, m) > 0.0 {
        return Ok(false); // --- ai-table-fixes: AI_SACSTEAL: an opposing Tergrid would take it
    }
    let dying = crate::ai::is_main(hand_key(g, p)) && (matches!(kind, "destroy" | "wipe") || kind.starts_with("dmg"));
    if !g.is_creature(m) || !(dying || matches!(kind, "exile" | "bounce" | "tuck")) || g.perm(m).is_cmd {
        return Ok(false);
    }
    if human_of(g, p).is_some() {
        return Ok(false); // a person's creature is not sacrificed for them
    }
    let outs: Vec<PermId> = outlets(g, p).into_iter().filter(|&o| o != m).collect();
    let o = if dying { outs.iter().copied().find(|&o| outlet_gain(g, p, o) > 0.0) } else { outs.first().copied() };
    if let Some(o) = o {
        sac_through(g, p, o, m)?;
        return Ok(true);
    }
    Ok(false)
}

/// a wipe of `kind` is about to hit q: sacrifice what it will kill through q's free outlets first (q's commander and
/// anything the wipe spares stay). Returns how many went.
pub fn sac_before_wipe(g: &mut Game, q: PlayerId, victims: &[PermId]) -> Res<usize> {
    let mut n = 0;
    for &m in victims {
        if crate::ai::table_fixes::steal_cost(g, q, m) > 0.0 {
            continue; // --- ai-table-fixes: AI_SACSTEAL
        }
        if !g.perm(m).on_bf || !g.is_creature(m) || g.perm(m).is_cmd || g.perm(m).phased {
            continue;
        }
        let outs: Vec<PermId> = outlets(g, q).into_iter().filter(|&o| o != m).collect();
        let Some(&o) = outs.iter().max_by(|&&a, &&b| outlet_gain(g, q, a).partial_cmp(&outlet_gain(g, q, b)).unwrap())
        else {
            break;
        };
        sac_through(g, q, o, m)?;
        n += 1;
    }
    Ok(n)
}

/// What a sacrifice of one of q's doomed Tombspawn costs q while an opponent still holds doomed tokens: q's edicts (Grave
/// Pact) would resolve now and take those, where the simultaneous end-step destroy leaves the opponents their real
/// creatures. For each edict of q and each opponent holding a doomed token, 0.5 + 0.8 times the value of that opponent's
/// cheapest nontoken creature (0 when it has none). Read by `sac_doomed`.
pub fn edict_penalty(g: &Game, q: PlayerId) -> f64 {
    let edicts =
        g.player(q).perms.iter().filter(|&&x| g.perm(x).cd.is_some() && EDICTS.contains(&card_name(g, x))).count();
    if edicts == 0 {
        return 0.0;
    }
    let mut penalty = 0.0;
    for r in g.opps(q) {
        if !g.player(r).perms.iter().any(|&t| !g.perm(t).phased && super::marchesa::doomed(g, t)) {
            continue;
        }
        let real: Vec<PermId> = g
            .player(r)
            .perms
            .iter()
            .copied()
            .filter(|&x| g.is_creature(x) && !g.perm(x).phased && !g.perm(x).token)
            .collect();
        if let Some(v) = real.iter().map(|&x| pval(g, x)).reduce(f64::min) {
            penalty += 0.5 + 0.8 * v;
        }
    }
    penalty * edicts as f64
}

/// Tombstone Stairwell's end step (`impls/marchesa.rs::stairwell_end`): q sacrifices the doomed tokens it controls
/// (`doomed`: every token the Stairwell made) through its free outlets before they are all destroyed, token by token
/// while that is worth more than the destroy alone. Every death payoff fires for a destroy as well, so only what a
/// sacrifice adds counts: the outlet's own gain (altar mana is worth nothing at an end step) and a Mirkwood Bats drain
/// for each opponent. Against it, an edict of q's (Grave Pact) would resolve while the opponents still hold doomed
/// tokens and take those, where the simultaneous destroy leaves it their real creatures: for each such opponent
/// 0.5 + 0.8 times the value of its cheapest nontoken creature, for each edict. Not `sac_before_wipe`, which
/// sacrifices unconditionally. Returns how many went.
pub fn sac_doomed(g: &mut Game, q: PlayerId, doomed: &[PermId]) -> Res<usize> {
    let mine: Vec<PermId> = doomed
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            x.owner == q && x.on_bf && !x.phased && g.is_creature(m) && super::marchesa::doomed(g, m)
        })
        .collect();
    let mut n = 0;
    for m in mine {
        if !g.perm(m).on_bf {
            continue;
        }
        let outs: Vec<PermId> = outlets(g, q).into_iter().filter(|&o| o != m).collect();
        let gain_of =
            |g: &Game, o: PermId| if outlet_mana(outlet_name(g, q, o)) > 0 { 0.0 } else { outlet_gain(g, q, o) };
        let Some(&o) = outs.iter().max_by(|&&a, &&b| gain_of(g, a).partial_cmp(&gain_of(g, b)).unwrap()) else {
            break;
        };
        let bats = if g
            .player(q)
            .perms
            .iter()
            .any(|&x| g.perm(x).cd.is_some() && !g.perm(x).phased && card_name(g, x) == "Mirkwood Bats")
        {
            g.opps(q).count() as f64
        } else {
            0.0
        };
        let gain = gain_of(g, o) + bats;
        let penalty = edict_penalty(g, q);
        if gain <= 0.0 || gain <= penalty {
            break;
        }
        sac_through(g, q, o, m)?;
        n += 1;
    }
    Ok(n)
}

// ======================================================== simple death-trigger creatures
/// common._dies_other's guard: a creature m died (not src itself if `other`, yours if `yours`, a card if
/// `nontoken`); then the trigger's window
fn dies_guard(g: &mut Game, src: Src, m: PermId, nontoken: bool, other: bool, yours: bool, what: &str) -> Res<bool> {
    let x = g.perm(m);
    if !g.is_creature(m) || (other && m == src) || (yours && x.owner != owner(g, src)) || (nontoken && x.token) {
        return Ok(false);
    }
    trigger_window(g, owner(g, src), Some(src), what, None)
}

fn drain1(g: &mut Game, p: PlayerId) -> Res {
    for q in opps(g, p) {
        lose_life(g, q, 1, Some(p), "drain", None)?;
    }
    let n = g.opps(p).count() as i32;
    gain(g, p, n)
}

fn dmg_each(g: &mut Game, p: PlayerId, n: i32) -> Res {
    for q in opps(g, p) {
        lose_life(g, q, n, Some(p), "triggers", None)?;
    }
    Ok(())
}

fn scion(g: &mut Game, p: PlayerId) -> Res {
    make_tokens(g, p, Tokens { color: Some(Colors::NONE), types: vec!["eldrazi", "scion"], ..Tokens::new(1, 1) })?;
    Ok(())
}

fn celebrant(g: &mut Game, src: Src, m: PermId, _cause: Sym) -> Res {
    if dies_guard(g, src, m, false, false, true, "each opponent loses 1 life")? {
        drain1(g, owner(g, src))?;
    }
    Ok(())
}

fn haruspex(g: &mut Game, src: Src, m: PermId, _cause: Sym) -> Res {
    if dies_guard(g, src, m, true, true, true, "draw a card")? {
        draw(g, owner(g, src), 1, false)?;
    }
    Ok(())
}

fn reaper(g: &mut Game, src: Src, m: PermId, _cause: Sym) -> Res {
    if dies_guard(g, src, m, true, false, true, "draw a card and lose 1 life")? {
        let p = owner(g, src);
        lose_life(g, p, 1, Some(p), "other", None)?;
        draw(g, p, 1, false)?;
    }
    Ok(())
}

/// Approximate: Scion token; its sacrifice-for-mana is not modeled
fn sifter(g: &mut Game, src: Src, m: PermId, _cause: Sym) -> Res {
    if dies_guard(g, src, m, true, true, true, "create a Scion")? {
        scion(g, owner(g, src))?;
    }
    Ok(())
}

/// Approximate: Spawn token; its sacrifice-for-mana is not modeled
fn pawn(g: &mut Game, src: Src, m: PermId, _cause: Sym) -> Res {
    // "this creature or another NONTOKEN creature you control dies": only the "another" clause has the token limit
    if dies_guard(g, src, m, m != src, false, true, "create a Spawn")?
        && (human_of(g, owner(g, src)).is_none()
            || choices::yes_no(g, owner(g, src), "Pawn of Ulamog: create a 0/1 Eldrazi Spawn token?")?)
    {
        let spec =
            Tokens { tgh: Some(1), color: Some(Colors::NONE), types: vec!["eldrazi", "spawn"], ..Tokens::new(1, 0) };
        make_tokens(g, owner(g, src), spec)?;
    }
    Ok(())
}

fn requiem(g: &mut Game, src: Src, m: PermId, _cause: Sym) -> Res {
    if dies_guard(g, src, m, false, true, true, "create a 1/1 Spirit")? && !has_type(g, m, "spirit") {
        let spec =
            Tokens { fly: true, color: Some(Colors::from_letters("W")), types: vec!["spirit"], ..Tokens::new(1, 1) };
        make_tokens(g, owner(g, src), spec)?;
    }
    Ok(())
}

fn prophecy(g: &mut Game, src: Src, m: PermId, _cause: Sym) -> Res {
    if dies_guard(g, src, m, false, false, true, "draw a card and lose 1 life")? {
        let p = owner(g, src);
        draw(g, p, 1, false)?;
        lose_life(g, p, 1, Some(p), "other", None)?;
    }
    Ok(())
}

fn vindictive(g: &mut Game, src: Src, m: PermId, _cause: Sym) -> Res {
    if dies_guard(g, src, m, false, true, true, "1 damage to each opponent")? {
        let p = owner(g, src);
        dmg_each(g, p, 1)?;
        gain(g, p, 1)?;
    }
    Ok(())
}

/// Approximate: any other creature dying deals 1 to each opponent (cards leaving graveyards ignored)
fn konrad(g: &mut Game, src: Src, m: PermId, _cause: Sym) -> Res {
    if dies_guard(g, src, m, false, true, false, "1 damage to each opponent")? {
        dmg_each(g, owner(g, src), 1)?;
    }
    Ok(())
}

fn morbid(g: &mut Game, src: Src, m: PermId, _cause: Sym) -> Res {
    let k = intern(&format!("morbid{}", src.0));
    if g.is_creature(m)
        && m != src
        && fresh(g, owner(g, src), k)
        && trigger_window(g, owner(g, src), Some(src), "draw a card", None)?
        && once_per_turn(g, owner(g, src), k)
    {
        draw(g, owner(g, src), 1, false)?;
    }
    Ok(())
}

/// Approximate: Scion token; its sacrifice-for-mana is not modeled
fn thrall(g: &mut Game, m: Src, _m: PermId, _cause: Sym) -> Res {
    if trigger_window(g, owner(g, m), Some(m), "create a Scion", None)? {
        scion(g, owner(g, m))?;
    }
    Ok(())
}

/// drains on every token sacrifice (a permanent token or a Treasure / Food / Clue / Blood counter); creation is `bats_make`
fn bats_sac(g: &mut Game, src: Src, p: PlayerId, what: Sacrificed) -> Res {
    let token = match what {
        Sacrificed::Token(_) => true,
        Sacrificed::Perm(x) => g.perm(x).token,
        Sacrificed::Card(_) => false,
    };
    if p == owner(g, src) && token && trigger_window(g, p, Some(src), "each opponent loses 1 life", None)? {
        for q in opps(g, p) {
            lose_life(g, q, 1, Some(p), "drain", None)?;
        }
    }
    Ok(())
}

fn revel(g: &mut Game, src: Src, m: PermId, _cause: Sym) -> Res {
    if g.is_creature(m)
        && owner(g, m) != owner(g, src)
        && trigger_window(g, owner(g, src), Some(src), "create a Treasure", None)?
    {
        add_treasure(g, owner(g, src), 1)?;
    }
    Ok(())
}

fn revel_win(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p == owner(g, src)
        && g.player(p).treasures >= 10
        && trigger_window(g, p, Some(src), "you win the game", Some(10.0))?
        && g.player(p).treasures >= 10
    {
        crate::ai::win(g, p, "Revel in Riches", None)?;
    }
    Ok(())
}

// ---- Priest of Forgotten Gods
fn priest_fodder(g: &Game, p: PlayerId, src: PermId) -> Vec<PermId> {
    let mut f: Vec<(PermId, f64)> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| g.is_creature(m) && m != src && !g.perm(m).is_cmd)
        .map(|m| (m, pval(g, m)))
        .filter(|&(m, v)| g.perm(m).token || v < 2.5)
        .collect();
    f.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap()); // stable, as Python's sorted
    f.into_iter().map(|x| x.0).collect()
}

/// Full: sacrifices two spare creatures: each opponent loses 2 and sacrifices, BB, draw
fn priest(g: &mut Game, src: Src, p: PlayerId, _post: Option<bool>) -> Res<Vec<Opt>> {
    if g.perm(src).tapped || g.perm(src).sick {
        return Ok(vec![]);
    }
    if priest_fodder(g, p, src).len() < 2 || g.opps(p).count() == 0 {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 3.5 + 0.5 * g.opps(p).count() as f64,
        label: "Priest of Forgotten Gods".into(),
        act: Some(Action::Ability { src, f: priest_go, arg: 0 }),
    }])
}

fn priest_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    let f2: Vec<PermId> = priest_fodder(g, p, src).into_iter().take(2).collect();
    if f2.len() < 2 || g.perm(src).tapped {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    for m in f2 {
        die(g, m, "sac")?;
    }
    // "any number of target players": each opponent it may target
    let colors = crate::engine::values::colors_of(g, src);
    let aimed = crate::engine::values::target_opponents(g, p, colors).into_iter().map(Target::Player);
    let aimed: Vec<Target> = aimed.collect();
    let rule = AimRule {
        ok: std::sync::Arc::new(|_: &Game, _| false),
        more: aimed.len() > 1,
        each: true,
        any: true,
        numbered: None,
    };
    let what = "each opponent loses 2 life and sacrifices a creature";
    crate::engine::stack::ability_run_at(g, p, Some(src), None, what, Some(6.0), &aimed, rule, |g, ts, _| {
        for &t in ts {
            if let Target::Player(q) = t {
                lose_life(g, q, 2, Some(p), "drain", None)?;
                edict(g, q, false)?;
            }
        }
        g.player_mut(p).mana.add(Kind::Any, 2);
        draw(g, p, 1, false)?;
        check_state(g)
    })?;
    Ok(true)
}

// ======================================================== staples
/// Full: taps for {C}; cracked for a card late (six or more lands)
fn mind_stone(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post != Some(true) || g.perm(src).tapped || g.player(p).lands.len() < 6 {
        return Ok(vec![]);
    }
    // {1}, {T}, sacrifice: the {1} can't come from Mind Stone itself (offered on its own mana, then refused)
    let keep = std::mem::replace(&mut g.keep_untapped, vec![src]);
    let ok = can_pay(g, p, crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 1, 0), "", false);
    g.keep_untapped = keep;
    if !ok {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 1.0,
        label: "crack Mind Stone".into(),
        act: Some(Action::Ability { src, f: mind_stone_go, arg: 0 }),
    }])
}

fn mind_stone_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if g.perm(src).tapped || !on(g, src, p) {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    if !can_pay(g, p, crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 1, 0), "", false) {
        g.perm_mut(src).tapped = false;
        return Ok(false);
    }
    if !pay(g, p, crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 1, 0), "", false)?.ok() {
        g.perm_mut(src).tapped = false;
        return Ok(false);
    }
    die(g, src, "sac")?;
    crate::engine::stack::ability_run_w(g, p, Some(src), None, "draw a card", None, None, 0.0, |g, _| {
        draw(g, p, 1, false)
    })?;
    Ok(true)
}

/// common.exile_gy: q's graveyard is exiled
pub fn exile_gy(g: &mut Game, q: PlayerId, by: Option<&str>) {
    if g.player(q).gy.is_empty() {
        return;
    }
    let pl = g.player_mut(q);
    let gy = std::mem::take(&mut pl.gy);
    pl.exile.extend(gy);
    crate::glog!(
        g,
        "    {}'s graveyard is exiled{}",
        player_name(g, q),
        by.map_or(String::new(), |b| format!(" by {b}"))
    );
}

/// Rest in Peace (Approximate): "When this enchantment enters, exile all graveyards" is its enters trigger (`rip`);
/// "if a card would be put into a graveyard, exile it instead" is a replacement, approximated by keeping the graveyards
/// empty (cards are exiled as soon as state-based checks run; dies triggers still happen; undying/persist stop). The
/// cards already in a graveyard as it entered are left to the trigger (`rip_as_enters` remembers them): when an
/// opponent's Elesh Norn blanks the trigger they stay.
fn rip_as_enters(g: &mut Game, _p: PlayerId, m: PermId) -> Res {
    let cards: Vec<Val> = g.players.iter().flat_map(|q| q.gy.iter().map(|&c| Val::Card(c))).collect();
    g.perm_mut(m).data.set(DataKey::Spared, Val::List(cards));
    Ok(())
}

fn rip(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m == src && trigger_window(g, owner(g, src), Some(src), "exile all graveyards", None)? {
        for i in 0..g.players.len() {
            let q = PlayerId(i as u8);
            if g.player(q).alive {
                exile_gy(g, q, Some("Rest in Peace"));
            }
        }
    }
    Ok(())
}

fn rip_sweep(g: &mut Game, src: Src) -> Res {
    let spared: Vec<CardId> = match g.perm(src).data.get(DataKey::Spared) {
        Some(Val::List(v)) => v.iter().filter_map(|x| if let Val::Card(c) = x { Some(*c) } else { None }).collect(),
        _ => vec![],
    };
    let mut still = vec![];
    for q in g.players.iter_mut() {
        if q.alive && !q.gy.is_empty() {
            let (keep, gone): (Vec<CardId>, Vec<CardId>) =
                std::mem::take(&mut q.gy).into_iter().partition(|c| spared.contains(c));
            still.extend(keep.iter().map(|&c| Val::Card(c)));
            q.gy = keep;
            q.exile.extend(gone);
        }
    }
    if !spared.is_empty() {
        g.perm_mut(src).data.set(DataKey::Spared, Val::List(still)); // a card that left and came back is not spared
    }
    Ok(())
}

fn rip_nogy(_g: &Game, _src: Src, _p: PlayerId) -> i32 {
    1
}

/// Full: battle cry; two Soldiers tapped and attacking
fn hero(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    if atk.contains(&src) && trigger_window(g, p, Some(src), "create two attacking Soldiers", None)? {
        let spec = Tokens {
            color: Some(Colors::from_letters("W")),
            types: vec!["soldier"],
            attacking: true,
            sick: false,
            ..Tokens::new(2, 1)
        };
        return make_tokens(g, p, spec);
    }
    Ok(vec![])
}

/// Full: a deathtouch Snake each upkeep when you have none
fn ophiomancer(g: &mut Game, src: Src, _p: PlayerId) -> Res {
    let o = owner(g, src);
    let none = |g: &Game| !g.player(o).perms.iter().any(|&m| has_type(g, m, "snake"));
    if none(g) && trigger_window(g, o, Some(src), "create a deathtouch Snake", None)? && none(g) {
        let spec =
            Tokens { dt: true, color: Some(Colors::from_letters("B")), types: vec!["snake"], ..Tokens::new(1, 1) };
        make_tokens(g, o, spec)?;
    }
    Ok(())
}

// ---- The Soul Stone
/// Full: indestructible; taps for {B}. {6}{B}, {T}, exile a creature you control: harness it. Harnessed: at the
/// beginning of your upkeep, return the best creature card from your graveyard to the battlefield.
fn soul_stone_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m == src {
        g.perm_mut(src).data.set(DataKey::Indestr, Val::Bool(true));
    }
    Ok(())
}

/// the creature exiled to harness it: a token or the cheapest body, never the commander
fn soul_stone_fodder(g: &Game, p: PlayerId) -> Option<PermId> {
    let pl = g.player(p);
    let cs: Vec<PermId> = pl
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            g.is_creature(m) && !x.phased && !x.cd.is_some_and(|c| pl.is_commander(c))
        })
        .collect();
    min_by(&cs, |m| if g.perm(m).token { pval(g, m) - 10.0 } else { pval(g, m) })
}

/// harness it with spare mana (at an opponent's end step or after combat) once a body can be spared and the graveyard
/// holds a creature worth returning every turn
fn soul_stone(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post == Some(false)
        || g.perm(src).tapped
        || g.perm(src).data.truthy(DataKey::Harnessed)
        || crate::human::is_human(g, p)
    {
        return Ok(vec![]);
    }
    g.perm_mut(src).tapped = true; // it taps as part of the cost: its own {B} can't help pay
    let ok = can_pay(g, p, 6, "B", false);
    g.perm_mut(src).tapped = false;
    if !ok {
        return Ok(vec![]);
    }
    let Some(f) = soul_stone_fodder(g, p) else { return Ok(vec![]) };
    let best = g
        .player(p)
        .gy
        .iter()
        .filter(|&&c| g.db.get(c).creature)
        .map(|&c| crate::ai::seph_bval(g, p, c))
        .fold(0.0, f64::max);
    let cost = if g.perm(f).token { 0.0 } else { pval(g, f) };
    if best < 4.0 && cost > 2.0 {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 3.0 + (best - cost).clamp(0.0, 6.0) / 2.0,
        label: "harness The Soul Stone".into(),
        act: Some(Action::Ability { src, f: soul_stone_go, arg: 0 }),
    }])
}

fn soul_stone_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if g.perm(src).tapped || !on(g, src, p) || g.perm(src).data.truthy(DataKey::Harnessed) {
        return Ok(false);
    }
    let Some(f) = soul_stone_fodder(g, p) else { return Ok(false) };
    g.perm_mut(src).tapped = true;
    if !can_pay(g, p, 6, "B", false) {
        g.perm_mut(src).tapped = false;
        return Ok(false);
    }
    if !pay(g, p, 6, "B", false)?.ok() {
        g.perm_mut(src).tapped = false;
        return Ok(false);
    }
    crate::glog!(g, "  {} exiles {} and harnesses The Soul Stone", g.player(p).name, g.perm(f).name);
    exile_perm(g, f)?;
    g.perm_mut(src).data.set(DataKey::Harnessed, Val::Bool(true)); // a special action: harnessing can't be responded to
    check_state(g)?;
    Ok(true)
}

fn soul_stone_upkeep(g: &mut Game, src: Src, p: PlayerId) -> Res {
    let o = owner(g, src);
    if p != o || !g.perm(src).data.truthy(DataKey::Harnessed) {
        return Ok(());
    }
    let creatures =
        |g: &Game| -> Vec<CardId> { g.player(o).gy.iter().copied().filter(|&x| g.db.get(x).creature).collect() };
    let cands = |g: &Game| creatures(g).into_iter().map(|c| Tgt::Card(c, o)).collect::<Vec<_>>();
    let legal = |g: &Game, t: Tgt| cands(g).contains(&t);
    let slot = Slot::one("The Soul Stone: return a creature card", &cands, &legal);
    let ai =
        |g: &Game| max_by(&creatures(g), |x| crate::ai::seph_bval(g, o, x)).map(|c| TrigChoice::of(Tgt::Card(c, o)));
    let what = "return a creature card from your graveyard";
    let Some(ch) = target_window(g, o, Some(src), what, Some(5.0), &Spec::single(&slot), &ai)? else {
        return Ok(());
    };
    if let Some(b) = ch.card(0)
        && let Some(i) = g.player(o).gy.iter().position(|&x| x == b)
    {
        g.player_mut(o).gy.remove(i);
        let was = g.player(o).removed_bombs.contains(&b);
        crate::glog!(g, "  The Soul Stone returns {}", g.db.get(b).name);
        enter(g, o, b, Enter::default())?;
        crate::ai::note_bomb(g, o, b, was);
    }
    check_state(g)
}

// ---- The Mind Stone
/// Indestructible; taps for {W}. {5}{W}, {T}: harness it. Harnessed: at the beginning of your end step, exile up to one
/// other nonland permanent you control, then return it (t2's end-step flicker: the creature with the best enters
/// effect, else a tapped mana rock, which comes back untapped). Indestructible comes from soul_stone_etb
fn the_mind_stone(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post == Some(false)
        || g.perm(src).tapped
        || g.perm(src).data.truthy(DataKey::Harnessed)
        || crate::human::is_human(g, p)
    {
        return Ok(vec![]);
    }
    g.perm_mut(src).tapped = true; // it taps as part of the cost: its own {W} can't help pay
    let ok = can_pay(g, p, crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 5, 1), "W", false);
    g.perm_mut(src).tapped = false;
    if !ok {
        return Ok(vec![]);
    }
    // worth it once a creature with an enters effect worth repeating every turn is on the battlefield
    let best = g
        .player(p)
        .perms
        .iter()
        .filter(|&&m| g.is_creature(m))
        .map(|&m| super::t2::flicker_worth(g, p, m))
        .fold(0.0, f64::max);
    if best < 2.0 {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 3.0 + best.min(8.0) / 2.0,
        label: "harness The Mind Stone".into(),
        act: Some(Action::Ability { src, f: the_mind_stone_go, arg: 0 }),
    }])
}

fn the_mind_stone_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if g.perm(src).tapped || !on(g, src, p) || g.perm(src).data.truthy(DataKey::Harnessed) {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    if !can_pay(g, p, crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 5, 1), "W", false) {
        g.perm_mut(src).tapped = false;
        return Ok(false);
    }
    if !pay(g, p, crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 5, 1), "W", false)?.ok() {
        g.perm_mut(src).tapped = false;
        return Ok(false);
    }
    crate::glog!(g, "  {} harnesses The Mind Stone", g.player(p).name);
    g.perm_mut(src).data.set(DataKey::Harnessed, Val::Bool(true)); // a special action: harnessing can't be responded to
    Ok(true)
}

fn the_mind_stone_end(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if !g.perm(src).data.truthy(DataKey::Harnessed) {
        return Ok(());
    }
    super::t2::end_step_flicker(g, src, p, true, true)
}
// ---- Pernicious Deed
/// what Pernicious Deed with X destroys (src: the Deed itself, spared while choosing X)
fn deed_hit(g: &Game, m: PermId, x: u32) -> bool {
    let p = g.perm(m);
    let t = crate::engine::values::ptypes(g, m);
    let kind = p.cd.is_none() || g.is_creature(m) || t.has(Types::ARTIFACT) || t.has(Types::ENCHANTMENT);
    kind && crate::engine::values::mv_of(g, m) <= x
}

/// Full: {X}, sacrifice: destroys every artifact, creature and enchantment with mana value X or less; used when
/// opponents lose clearly more
fn deed(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if p != owner(g, src) || post.is_none() {
        return Ok(vec![]);
    }
    let avail = total_mana(g, p, false);
    let mut best: Option<(f64, u32)> = None;
    for x in 0..=avail {
        let hit = |m: PermId| !g.perm(m).phased && m != src && deed_hit(g, m, x);
        let lands = crate::engine::removal::typed_lands(g);
        let of = |q: PlayerId| {
            let theirs = lands.iter().filter(move |x| x.0 == q).map(|x| x.1);
            g.player(q).perms.iter().copied().chain(theirs).filter(|&m| hit(m)).map(|m| pval(g, m)).psum()
        };
        let theirs: f64 = g.opps(p).map(of).psum();
        let mine = of(p);
        let net = theirs - 1.3 * mine;
        if best.is_none_or(|b| net > b.0) {
            best = Some((net, x));
        }
    }
    let Some((net, x)) = best.filter(|b| b.0 >= 8.0) else { return Ok(vec![]) };
    Ok(vec![Opt {
        utility: net / 3.0,
        label: format!("Pernicious Deed (X={x})"),
        act: Some(Action::Ability { src, f: deed_go, arg: x as i64 }),
    }])
}

fn deed_go(g: &mut Game, src: PermId, p: PlayerId, x: i64) -> Res<bool> {
    let x = x as u32;
    if !on(g, src, p) || !can_pay(g, p, x, "", false) {
        return Ok(false);
    }
    if !pay(g, p, x, "", false)?.ok() {
        return Ok(false);
    }
    crate::glog!(g, "  {} sacrifices Pernicious Deed (X={x})", player_name(g, p));
    die(g, src, "sac")?;
    let label = format!("destroy everything with mana value {x} or less");
    if !ability_window(g, p, Some(src), &label, Some(8.0), None)? {
        return Ok(true);
    }
    let alive: Vec<PlayerId> = g.players.iter().filter(|q| q.alive).map(|q| q.id).collect();
    for q in alive {
        let lands = crate::engine::removal::typed_lands(g);
        for (_, l) in lands.into_iter().filter(|y| y.0 == q) {
            if deed_hit(g, l, x) {
                crate::impls::fixes::destroy_land(g, q, l)?;
            }
        }
        for m in g.player(q).perms.clone() {
            if g.perm(m).phased {
                continue;
            }
            if deed_hit(g, m, x) && on(g, m, q) {
                die(g, m, "destroy")?;
                if !g.perm(m).on_bf {
                    crate::glog!(g, "    {} ({}) is destroyed (Pernicious Deed)", g.perm(m).name, g.player(q).name);
                }
            }
        }
    }
    check_state(g)?;
    Ok(true)
}

// ======================================================== uncounterable spells
/// Destiny Spinner (Approximate): your creature and enchantment spells can't be countered (the land animation is
/// rules2's)
fn spinner(g: &Game, src: Src, caster: PlayerId, c: CardId) -> bool {
    let d = g.db.get(c);
    caster == owner(g, src) && (d.creature || d.types.has(Types::ENCHANTMENT))
}

/// Allosaurus Shepherd: your green spells can't be countered (rules.py registers the same rule again)
fn shepherd(g: &Game, src: Src, caster: PlayerId, c: CardId) -> bool {
    caster == owner(g, src) && g.db.get(c).colors.has('G')
}

// ======================================================== planeswalkers (the walker framework)
/// value(g, p, src): the ability's utility now, None if it can't be used
pub type WalkerVal = fn(&Game, PlayerId, PermId) -> Option<f64>;
/// effect(g, p, src)
pub type WalkerEff = fn(&mut Game, PlayerId, PermId) -> Res;

/// One loyalty ability (Python's `(loyalty change, label, value, effect)`).
#[derive(Debug, Clone, Copy)]
pub struct WalkerAb {
    pub delta: i32,
    pub label: &'static str,
    pub val: WalkerVal,
    pub eff: WalkerEff,
}

/// common.walker: a planeswalker whose abilities the AI uses one per turn at sorcery speed, the most valuable it
/// can afford. (rules.ult appends an ultimate to a walker's list: register the whole list here.)
pub fn walker(r: &mut Registry, db: &CardDb, name: &str, abilities: &'static [WalkerAb]) -> Result<(), String> {
    let c = r.card(db, name)?;
    c.walker = Some(abilities);
    c.options = Some(walker_options);
    Ok(())
}

pub(crate) fn round_stamp(g: &Game, _p: PlayerId) -> TurnStamp {
    g.turn_stamp()
}

/// common._uses: loyalty abilities src used this round
pub(crate) fn uses(g: &Game, p: PlayerId, src: PermId) -> i64 {
    let x = g.perm(src);
    if x.loyalty_used != Some(round_stamp(g, p)) {
        return 0;
    }
    x.data.get(DataKey::LoyaltyN).map_or(1, Val::int)
}

/// common._allowed: Oath of Teferi lets each planeswalker use two abilities a turn
pub(crate) fn allowed(g: &Game, p: PlayerId) -> i64 {
    let oath = g.player(p).perms.iter().any(|&m| card_name(g, m) == "Oath of Teferi" && !g.perm(m).phased);
    if oath { 2 } else { 1 }
}

/// Carth the Lion: each loyalty ability costs an extra [+1] (CI.total(g, 'loyalty_extra', p) if g.hooks else 0)
fn loyalty_extra(g: &Game, p: PlayerId) -> i32 {
    if g.hooks.is_empty() { 0 } else { crate::engine::hooks::total_count(g, Event::LoyaltyExtra, p) }
}

fn walker_abilities(g: &Game, src: PermId) -> &'static [WalkerAb] {
    g.perm(src).cd.and_then(|c| g.registry.get(c)).and_then(|i| i.walker).unwrap_or(&[])
}

/// common.walker's options hook
pub fn walker_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_none() || owner(g, src) != p {
        return Ok(vec![]);
    }
    if g.perm(src).loyalty.is_none() {
        let l = def(g, src).and_then(|d| d.start_loyalty).unwrap_or(3);
        g.perm_mut(src).loyalty = Some(l);
    }
    if uses(g, p, src) >= allowed(g, p) {
        return Ok(vec![]);
    }
    let extra = loyalty_extra(g, p);
    let name = card_name(g, src).to_string();
    let mut out = vec![];
    for (i, ab) in walker_abilities(g, src).iter().enumerate() {
        let delta = ab.delta + extra;
        if g.perm(src).loyalty.unwrap() + delta < 0 {
            continue;
        }
        let u = match (ab.val)(g, p, src) {
            Some(u) => u,
            None if crate::human::is_human(g, p)
                && (walker_targets(&name, i).is_some()
                    || walker_cards(&name, i).is_some()
                    || (name.as_str(), i) == ("Grist, the Hunger Tide", 1)) =>
            {
                0.0
            }
            None => continue,
        };
        out.push(Opt {
            utility: u + 0.15 * delta as f64,
            label: format!("{name} {delta:+}"),
            act: Some(Action::Ability { src, f: walker_go, arg: i as i64 }),
        });
    }
    Ok(out)
}

fn walker_go(g: &mut Game, src: PermId, p: PlayerId, i: i64) -> Res<bool> {
    let ab = walker_abilities(g, src)[i as usize];
    // (a person's walkers ask their targets in `human::walkers`; the AI's picks are never theirs)
    g.walker_split.clear();
    let mut aim = if crate::human::is_human(g, p) {
        person_walker_aim(g, p, src, i as usize)?
    } else {
        walker_aim(g, p, src, i as usize)
    };
    if walker_targets(card_name(g, src), i as usize).is_some() {
        if let Some(ts) = aim.as_mut() {
            let keep: Vec<bool> = ts
                .iter()
                .map(|t| match *t {
                    Tgt::Perm(m) => walker_target(g, card_name(g, src), i as usize, p, m) && may_hit(g, p, src, m),
                    Tgt::Player(q) => crate::engine::values::may_target_player(g, p, q, colors_of(g, src)),
                    _ => false,
                })
                .collect();
            // (numbers given with the targets stay with them)
            let mut k = keep.iter();
            g.walker_split.retain(|_| *k.next().unwrap_or(&true));
            let mut k = keep.iter();
            ts.retain(|_| *k.next().unwrap_or(&true));
        }
    }
    let perm = aim.iter().flatten().find_map(|&t| if let Tgt::Perm(m) = t { Some(m) } else { None });
    // (a +1 that must have a target can't be activated without one)
    if (card_name(g, src), i) == ("Sorin, Imperious Bloodlord", 0) && perm.is_none() {
        return Ok(false);
    }
    if let Some((count, false)) = walker_targets(card_name(g, src), i as usize)
        && aim.as_ref().is_none_or(|a| a.len() < count)
    {
        return Ok(false);
    }
    // (a target card that must be there: without one the ability can't be activated)
    if walker_cards(card_name(g, src), i as usize).is_some_and(|x| !x.1) && aim.as_ref().is_none_or(|a| a.is_empty()) {
        return Ok(false);
    }
    if g.walker_split.is_empty()
        && let Some(a) = &aim
    {
        g.walker_split = walker_split(g, p, src, i as usize, a)?;
    }
    g.walker_aim = aim;
    let r = walker_pay_run(g, src, p, i as usize, perm, &mut |g, now| {
        // a target changed on the stack is the one the ability acts on (CR 115.7)
        if let (Some(was), Some(now), Some(aim)) = (perm, now, g.walker_aim.as_mut()) {
            for t in aim.iter_mut().filter(|t| **t == Tgt::Perm(was)) {
                *t = Tgt::Perm(now);
            }
        }
        (ab.eff)(g, p, src)
    });
    g.walker_aim = None;
    g.walker_split.clear();
    r
}

/// The numbers that go on the stack item with the targets, one for each in order (`AimRule`): what Ajani's -3 gives
/// each, as its controller distributes it (CR 601.2d: at least one each), and which of Calix's two targets each is.
/// Empty for every other ability
fn walker_split(g: &Game, p: PlayerId, src: PermId, i: usize, aim: &[Tgt]) -> Res<Vec<i32>> {
    let name = card_name(g, src);
    let n = aim.len() as i32;
    Ok(match (name, i) {
        ("Calix, Destiny's Hand", 1) => (0..n).collect(),
        (THEORIST, 1) => {
            aim.iter().map(|t| if let Tgt::Perm(m) = *t { i32::from(g.perm(m).owner.0) } else { -1 }).collect()
        }
        ("Teferi, Who Slows the Sunset", 0) => super::t6_legends2::teferi_slots(g, p, src),
        ("Ajani, Sleeper Agent", 1) if n > 0 => {
            let mut left = 3;
            let mut out = vec![];
            for (k, t) in aim.iter().enumerate() {
                let after = n - 1 - k as i32; // those still to come need one each
                let most = left - after;
                let give = if after == 0 {
                    left
                } else if most <= 1 {
                    1
                } else if crate::human::is_human(g, p) {
                    let Tgt::Perm(m) = *t else { return Ok(vec![]) };
                    let what = crate::human::legal::describe_target(g, p, crate::human::Target::Perm(m));
                    let labels: Vec<String> = (1..=most).map(|c| c.to_string()).collect();
                    let prompt = format!("{name}: how many of the {left} +1/+1 counters on {what}?");
                    1 + crate::human::choices::choose_one(g, p, "choose", &prompt, &labels)? as i32
                } else {
                    most // the strongest, named first, gets the most
                };
                out.push(give);
                left -= give;
            }
            out
        }
        _ => vec![],
    })
}

/// Teferi, Who Slows the Sunset's three: "up to one target artifact, up to one target creature, and up to one target
/// land", by number
pub(crate) fn teferi_slot_ok(g: &Game, k: i32, m: PermId) -> bool {
    match k {
        0 => crate::engine::stack::rule::artifact(g, m),
        1 => g.is_creature(m),
        _ => !crate::engine::stack::rule::nonland(g, m),
    }
}

/// what a numbered target of loyalty ability `i` of p's walker `name` may be changed to (`AimRule::numbered`)
fn walker_numbered(name: &str, i: usize, p: PlayerId) -> Option<std::sync::Arc<crate::state::AimNumbered>> {
    match (name, i) {
        ("Calix, Destiny's Hand", 1) => {
            Some(std::sync::Arc::new(move |g: &Game, k: i32, m| super::t0_anikthea::calix_slot_ok(g, p, k as usize, m)))
        }
        ("Teferi, Who Slows the Sunset", 0) => Some(std::sync::Arc::new(teferi_slot_ok)),
        // "that player controls": the same opponent's
        (THEORIST, 1) => Some(std::sync::Arc::new(|g: &Game, k: i32, m| i32::from(g.perm(m).owner.0) == k)),
        _ => None,
    }
}

/// the number a resolving ability's target `m` carries (`walker_split`)
pub(crate) fn aim_number(g: &Game, m: PermId) -> Option<i32> {
    g.aim_split.iter().find(|x| x.0 == crate::human::Target::Perm(m)).map(|x| x.1)
}

/// The targets the AI's loyalty ability `i` of `src` takes as it is activated (CR 602.2b, 601.2c): the table sees them
/// as it answers, and the ability acts on those still legal as it resolves, never on others. None: the ability targets
/// nothing here (a walker whose `options` swap in an action of their own commits their targets there)
fn walker_aim(g: &Game, p: PlayerId, src: PermId, i: usize) -> Option<Vec<Tgt>> {
    let one = |m: Option<PermId>| m.into_iter().map(Tgt::Perm).collect();
    Some(match (card_name(g, src), i) {
        ("Ajani, Sleeper Agent", 1) => super::card_models3::ajani_targets(g, p).into_iter().map(Tgt::Perm).collect(),
        (name, i) if walker_cards(name, i).is_some() => {
            walker_card_picks(g, p, name, i).into_iter().map(|c| Tgt::Card(c, p)).collect()
        }
        ("Calix, Destiny's Hand", 1) => {
            super::t0_anikthea::calix_minus3_targets(g, p, src).into_iter().map(Tgt::Perm).collect()
        }
        (THEORIST, 1) => theorist_targets(g, p, src).into_iter().map(Tgt::Perm).collect(),
        ("The Wandering Emperor", 0) => one(super::t3::emperor_plus_target(g, p, src)),
        ("Wrenn and Six", 1) => super::legends::w6_pick(g, p).into_iter().collect(),
        ("Dakkon, Shadow Slayer", 1) | ("Jace, the Mind Sculptor", 2) => one(best_opp_creature(g, p, |_| true)),
        ("Oko, Thief of Crowns", 1) => one(super::rules::oko_elk_target(g, p, src)),
        ("Freyalise, Llanowar's Fury", 1) => {
            one(best_opp_nonland(g, p, |m| crate::engine::stack::rule::artifact_or_enchantment(g, m)))
        }
        ("Garruk Wildspeaker", 0) => {
            let mut others: Vec<_> = g.opps(p).flat_map(|q| g.player(q).lands.iter().copied()).collect();
            others.sort_by_key(|&m| g.perm(m).tapped); // an already untapped opposing land gives away no mana
            g.player(p)
                .lands
                .iter()
                .copied()
                .chain(others)
                .filter(|&m| may_hit(g, p, src, m))
                .take(2)
                .map(Tgt::Perm)
                .collect()
        }
        ("Kaito, Bane of Nightmares", 2) => one(super::t45_yuriko::stun_target(g, p)),
        ("Kaya, Geist Hunter", 0) => one(max_by(
            &g.player(p).perms.iter().copied().filter(|&m| g.perm(m).token && g.is_creature(m)).collect::<Vec<_>>(),
            |m| epow(g, m) as f64,
        )),
        ("Nissa of Shadowed Boughs", 0) => one(super::t12_windgrace::nissa_land(g, p)),
        ("Tamiyo, Field Researcher", 1) => super::t3::tamiyo_targets(g, p, src).into_iter().map(Tgt::Perm).collect(),
        ("Teferi, Hero of Dominaria", 1) => one(best_opp_nonland(g, p, |_| true)),
        ("The Aetherspark", 0) => one(super::legends::spark_target(g, p)),
        ("Tyvar Kell", 0) => one(super::t12_lathril::tyvar_target(g, p)),
        ("Vraska, Golgari Queen", 1) => one(super::t3::vraska_target(g, p)),
        ("Ugin, the Ineffable", 1) => one(super::karn_cards::ugin_target(g, p)),
        ("Ugin, the Spirit Dragon", 0) => super::t3::best_any_pick(g, p, 3, Some(src)).into_iter().collect(),
        ("Karn Liberated", 0) => super::t3::karn_plus_pick(g, p).map(Tgt::Player).into_iter().collect(),
        ("Karn Liberated", 1) => one(best_opp_nonland(g, p, |_| true)),
        ("Liliana of the Veil", 1) => super::t3::edict_pick(g, p).map(Tgt::Player).into_iter().collect(),
        ("Teferi, Time Raveler", 1) => one(super::t3::ttr_target(g, p)),
        ("Sorin, Imperious Bloodlord", 0) => one(super::t45_edgar::sorin_plus_pick(g, p)),
        ("Tezzeret the Seeker", 0) => super::t5::tezz_untap(g, p).into_iter().map(Tgt::Perm).collect(),
        ("Tezzeret, Cruel Captain", 0) => one(super::t6_godo::tez_untap_target(g, p, src).map(|x| x.0)),
        ("Teferi, Who Slows the Sunset", 0) => super::t6_legends2::teferi_targets(g, p, src),
        ("Tyvar, Jubilant Brawler", 0) => one(super::t6_legends1b::tyvar_untap_pick(g, p)),
        _ => return None,
    })
}

/// The loyalty abilities of card code that target cards in their controller's graveyard: how many, and whether
/// choosing none is legal
fn walker_cards(name: &str, i: usize) -> Option<(usize, bool)> {
    Some(match (name, i) {
        ("Wrenn and Six", 0) => (1, true),
        ("Lord Windgrace", 1) => (2, true),
        ("Liliana, Death's Majesty", 1) => (1, false),
        (super::sorin::SORIN, 1..) => (1, false), // -X: ability i returns mana value i - 1
        _ => return None,
    })
}

/// may loyalty ability `i` of p's walker `name` target card `c` of p's graveyard?
fn walker_card_ok(g: &Game, name: &str, i: usize, c: CardId) -> bool {
    let d = g.db.get(c);
    match name {
        "Wrenn and Six" | "Lord Windgrace" => d.land,
        super::sorin::SORIN => d.creature && d.cmc as usize + 1 == i,
        _ => d.creature,
    }
}

/// the AI's cards for that ability
fn walker_card_picks(g: &Game, p: PlayerId, name: &str, i: usize) -> Vec<CardId> {
    let cs: Vec<CardId> = g.player(p).gy.iter().copied().filter(|&c| walker_card_ok(g, name, i, c)).collect();
    match name {
        "Wrenn and Six" => super::t12_windgrace::pick_lands(g, p, &cs, 1, false),
        "Lord Windgrace" => super::t2::wg_picks(g, cs),
        super::sorin::SORIN => super::sorin::best_card(g, p, i as i32 - 1).into_iter().collect(),
        _ => super::partials::first_max(&cs, |c| {
            let d = g.db.get(c);
            (d.bomb, d.pow, d.cmc)
        })
        .into_iter()
        .collect(),
    }
}

/// the graveyard cards a resolving loyalty ability acts on: those it took as it was activated that are still there
/// (CR 608.2b), else (it was never aimed: a copy, a test) `pick`'s
pub(crate) fn aimed_cards(g: &mut Game, p: PlayerId, pick: impl FnOnce(&Game) -> Vec<CardId>) -> Vec<CardId> {
    let Some(aim) = g.walker_aim.take() else { return pick(g) };
    let cards = aim.into_iter().filter_map(|t| if let Tgt::Card(c, q) = t { Some((c, q)) } else { None });
    cards.filter(|x| g.player(x.1).gy.contains(&x.0) && x.1 == p).map(|x| x.0).collect()
}

/// The newly covered loyalty abilities: target count and whether choosing none is legal.
fn walker_targets(name: &str, i: usize) -> Option<(usize, bool)> {
    Some(match (name, i) {
        ("Dakkon, Shadow Slayer", 1)
        | ("Freyalise, Llanowar's Fury", 1)
        | ("Jace, the Mind Sculptor", 2)
        | ("Kaito, Bane of Nightmares", 2)
        | ("Nissa of Shadowed Boughs", 0)
        | ("Oko, Thief of Crowns", 1)
        | ("Teferi, Hero of Dominaria", 1)
        | ("Vraska, Golgari Queen", 1) => (1, false),
        ("Kaya, Geist Hunter", 0) | ("The Aetherspark", 0) | ("Tyvar Kell", 0) | ("The Wandering Emperor", 0) => {
            (1, true)
        }
        ("Wrenn and Six", 1) => (1, false),
        ("Garruk Wildspeaker", 0) | ("Calix, Destiny's Hand", 1) => (2, false),
        ("Tamiyo, Field Researcher", 1) => (2, true),
        ("Ajani, Sleeper Agent", 1) | ("Teferi, Who Slows the Sunset", 0) | (THEORIST, 1) => (3, true),
        _ => return None,
    })
}

/// The targets a person names as they activate a loyalty ability here (CR 602.2b). None: the ability asks in its own
/// effect, or targets nothing
fn person_walker_aim(g: &mut Game, p: PlayerId, src: PermId, i: usize) -> Res<Option<Vec<Tgt>>> {
    let name = card_name(g, src);
    if let Some((count, optional)) = walker_cards(name, i) {
        let mut cands: Vec<CardId> =
            g.player(p).gy.iter().copied().filter(|&c| walker_card_ok(g, name, i, c)).collect();
        let mut picked = vec![];
        for k in 0..count {
            if cands.is_empty() {
                break;
            }
            let labels: Vec<String> = cands.iter().map(|&c| crate::human::choices::card_label(g, c)).collect();
            let prompt = format!("{name}: choose target card {} of {count} in your graveyard", k + 1);
            let none = if optional { "no more targets" } else { "cancel" };
            let Some(n) = crate::human::choices::choose(g, p, "target", &prompt, &labels, Some(none), None)? else {
                break;
            };
            let Some(&c) = cands.get(n) else { break };
            picked.push(Tgt::Card(c, p));
            cands.remove(n);
        }
        return Ok(Some(picked));
    }
    if (name, i) == ("Teferi, Who Slows the Sunset", 0) {
        let all: Vec<PermId> = g
            .players
            .iter()
            .filter(|q| q.alive)
            .flat_map(|q| q.perms.iter().chain(q.lands.iter().filter(|l| !q.perms.contains(l))).copied())
            .filter(|&m| may_hit(g, p, src, m))
            .collect();
        let mut out = vec![];
        for (k, what) in ["artifact", "creature", "land"].into_iter().enumerate() {
            let cands: Vec<PermId> = all.iter().copied().filter(|&m| teferi_slot_ok(g, k as i32, m)).collect();
            let prompt = format!("Teferi, Who Slows the Sunset +1: up to one target {what} (untap yours, tap others)");
            if let Some(m) = pick_target(g, p, &prompt, &cands, Some("no target"))? {
                out.push(Tgt::Perm(m));
                g.walker_split.push(k as i32);
            }
        }
        return Ok(Some(out));
    }
    if (name, i) == ("Wrenn and Six", 1) {
        let tg = crate::human::choices::damage_targets(g, p, colors_of(g, src));
        let labels = tg.iter().map(|&t| crate::human::legal::describe_target(g, p, t)).collect::<Vec<_>>();
        let k = crate::human::choices::choose_one(g, p, "target", "Wrenn and Six: 1 damage to which target?", &labels)?;
        return Ok(Some(tg.get(k).copied().map(Tgt::from).into_iter().collect()));
    }
    if let Some((count, optional)) = walker_targets(name, i) {
        let mut cands: Vec<PermId> = g
            .players
            .iter()
            .filter(|q| q.alive)
            .flat_map(|q| q.perms.iter().chain(q.lands.iter().filter(|m| !q.perms.contains(m))).copied())
            .filter(|&m| may_hit(g, p, src, m) && walker_target(g, name, i, p, m))
            .collect();
        let mut picked = vec![];
        for k in 0..count {
            let prompt = format!("{name}: choose target {} of {count}", k + 1);
            // (Calix's two targets each have their own words)
            let now: Vec<PermId> = match (name, i) {
                ("Calix, Destiny's Hand", 1) => {
                    cands.iter().copied().filter(|&m| super::t0_anikthea::calix_slot_ok(g, p, k, m)).collect()
                }
                _ => cands.clone(),
            };
            let Some(m) = pick_target(g, p, &prompt, &now, Some(if optional { "no more targets" } else { "cancel" }))?
            else {
                break;
            };
            picked.push(Tgt::Perm(m));
            cands.retain(|&x| x != m);
            if name == THEORIST {
                cands.retain(|&x| g.perm(x).owner != g.perm(m).owner); // one for each opponent
            }
        }
        return Ok(Some(picked));
    }
    if (card_name(g, src), i) == ("Tyvar, Jubilant Brawler", 0) {
        let tg: Vec<PermId> = (0..g.players.len() as u8)
            .flat_map(|q| g.player(PlayerId(q)).perms.iter().copied())
            .filter(|&m| g.is_creature(m) && !g.perm(m).phased && (g.perm(m).owner == p || !untargetable(g, m)))
            .collect();
        let mut labels: Vec<String> =
            tg.iter().map(|&m| crate::human::legal::describe_target(g, p, crate::human::Target::Perm(m))).collect();
        labels.push("none (no target)".to_string());
        let prompt = "Tyvar, Jubilant Brawler +1: untap which creature?";
        let k = crate::human::choices::choose_one(g, p, "target", prompt, &labels)?;
        return Ok(Some(tg.get(k).map(|&m| Tgt::Perm(m)).into_iter().collect()));
    }
    if (card_name(g, src), i) == ("Sorin, Imperious Bloodlord", 0) {
        let mine: Vec<PermId> =
            g.player(p).perms.iter().copied().filter(|&m| g.is_creature(m) && may_hit(g, p, src, m)).collect();
        let picked = pick_target(g, p, "Sorin, Imperious Bloodlord +1: which creature you control?", &mine, None)?;
        return Ok(Some(picked.into_iter().map(Tgt::Perm).collect()));
    }
    if (card_name(g, src), i) != ("Ugin, the Spirit Dragon", 0) {
        return Ok(None);
    }
    let tg = crate::human::choices::damage_targets(g, p, colors_of(g, src));
    let labels: Vec<String> = tg.iter().map(|&t| crate::human::legal::describe_target(g, p, t)).collect();
    let prompt = "Ugin, the Spirit Dragon +2: 3 damage to which target?";
    let k = crate::human::choices::choose_one(g, p, "target", prompt, &labels)?;
    Ok(tg.get(k).map(|&t| {
        vec![match t {
            crate::human::Target::Perm(m) => Tgt::Perm(m),
            crate::human::Target::Player(q) => Tgt::Player(q),
        }]
    }))
}

/// may p's ability of `src` target permanent m
fn may_hit(g: &Game, p: PlayerId, src: PermId, m: PermId) -> bool {
    crate::engine::values::may_target(g, p, colors_of(g, src), m)
}

/// the person's target among `cands` (`none`: the word for choosing none of them)
fn pick_target(g: &Game, p: PlayerId, prompt: &str, cands: &[PermId], none: Option<&str>) -> Res<Option<PermId>> {
    if cands.is_empty() {
        return Ok(None);
    }
    let describe = |m: PermId| crate::human::legal::describe_target(g, p, crate::human::Target::Perm(m));
    let mut labels: Vec<String> = cands.iter().map(|&m| describe(m)).collect();
    labels.extend(none.map(str::to_string));
    Ok(cands.get(crate::human::choices::choose_one(g, p, "target", prompt, &labels)?).copied())
}

/// the permanents a resolving loyalty ability acts on: the ones it took as it was activated that are still legal for p
/// (CR 608.2b), else (it was never aimed: a copy, a test) `pick`'s
pub(crate) fn aimed_perms(g: &mut Game, p: PlayerId, pick: impl FnOnce(&Game) -> Vec<PermId>) -> Vec<PermId> {
    let Some(aim) = g.walker_aim.take() else { return pick(g) };
    let legal = |m: PermId| {
        let x = g.perm(m);
        x.on_bf && !x.phased && (x.owner == p || !untargetable(g, m))
    };
    aim.into_iter().filter_map(|t| if let Tgt::Perm(m) = t { Some(m) } else { None }).filter(|&m| legal(m)).collect()
}

/// `aimed_perms` for an ability that targets a player
pub(crate) fn aimed_player(g: &mut Game, pick: impl FnOnce(&Game) -> Option<PlayerId>) -> Option<PlayerId> {
    let Some(aim) = g.walker_aim.take() else { return pick(g) };
    aim.into_iter().find_map(|t| if let Tgt::Player(q) = t { Some(q) } else { None }).filter(|&q| g.player(q).alive)
}

/// may the target of loyalty ability `i` of p's walker `name` be permanent `n`? (its card's words)
fn walker_target(g: &Game, name: &str, i: usize, p: PlayerId, n: PermId) -> bool {
    use crate::engine::stack::rule;
    let colored = || crate::engine::values::colors_of(g, n) != crate::cards::Colors::NONE;
    match (name, i) {
        ("Ajani, Sleeper Agent", 1) => g.is_creature(n),
        ("Calix, Destiny's Hand", 1) => (0..2).any(|k| super::t0_anikthea::calix_slot_ok(g, p, k, n)),
        ("The Wandering Emperor", 0) => g.is_creature(n),
        ("Wrenn and Six", 1) => rule::creature_or_walker(g, n),
        ("Dakkon, Shadow Slayer", 1) | ("Jace, the Mind Sculptor", 2) | ("Kaito, Bane of Nightmares", 2) => {
            g.is_creature(n)
        }
        ("Freyalise, Llanowar's Fury", 1) => rule::artifact_or_enchantment(g, n),
        ("Garruk Wildspeaker", 0) => !rule::nonland(g, n),
        ("Kaya, Geist Hunter", 0) => g.is_creature(n) && g.perm(n).token,
        ("Nissa of Shadowed Boughs", 0) => !rule::nonland(g, n) && g.perm(n).owner == p,
        ("Oko, Thief of Crowns", 1) => rule::artifact_or_creature(g, n),
        ("Tamiyo, Field Researcher", 1) | ("Teferi, Hero of Dominaria", 1) => rule::nonland(g, n),
        ("The Aetherspark", 0) => g.is_creature(n) && g.perm(n).owner == p,
        ("Tyvar Kell", 0) => crate::engine::values::has_type(g, n, "elf"),
        ("Vraska, Golgari Queen", 1) => rule::nonland(g, n) && crate::engine::values::mv_of(g, n) <= 3,
        ("Ugin, the Ineffable", 1) => colored(),
        ("Ugin, the Spirit Dragon", 0) => rule::creature_or_walker(g, n),
        ("Karn Liberated", 1) => true,
        ("Teferi, Time Raveler", 1) => rule::artifact_or_creature(g, n) || rule::artifact_or_enchantment(g, n),
        ("Sorin, Imperious Bloodlord", 0) => g.is_creature(n) && g.perm(n).owner == p,
        ("Tezzeret the Seeker", 0) => rule::artifact(g, n),
        ("Tezzeret, Cruel Captain", 0) => rule::artifact_or_creature(g, n),
        (THEORIST, 1) => rule::artifact_or_creature(g, n) && g.perm(n).owner != p,
        ("Teferi, Who Slows the Sunset", 0) => rule::artifact_or_creature(g, n) || !rule::nonland(g, n),
        (crate::impls::arzakon::ARZAKON, 0) => rule::creature_or_walker(g, n),
        _ => g.is_creature(n),
    }
}

/// The body of `walker_go`: pay loyalty ability `i` of `src` (p's walker), run it through the ability window with
/// `target` (None for an ability that aims at nothing, or chooses as it resolves), then `eff` as it resolves. False if the
/// ability cannot be used now. A walker whose ability must commit its target on activation (`options` swaps `walker_go`
/// for its own `Action::Ability` function) calls this with the target it chose.
pub(crate) fn walker_pay_run(
    g: &mut Game,
    src: PermId,
    p: PlayerId,
    i: usize,
    target: Option<PermId>,
    eff: &mut dyn FnMut(&mut Game, Option<PermId>) -> Res,
) -> Res<bool> {
    let ab = walker_abilities(g, src)[i];
    let delta = ab.delta + loyalty_extra(g, p);
    if !on(g, src, p) || uses(g, p, src) >= allowed(g, p) || g.perm(src).loyalty.unwrap_or(0) + delta < 0 {
        return Ok(false);
    }
    let n = uses(g, p, src) + 1;
    let stamp = round_stamp(g, p);
    let x = g.perm_mut(src);
    x.loyalty_used = Some(stamp);
    x.data.set(DataKey::LoyaltyN, Val::Int(n));
    let delta =
        if delta > 0 { repl::counters(g, p, On::Perm(src), Ctr::Loyalty, delta, Path::VORINCLEX) } else { delta };
    let x = g.perm_mut(src);
    x.loyalty = Some(x.loyalty.unwrap_or(0) + delta); // Doubling Season leaves loyalty costs alone
    crate::glog!(g, "  {} uses {} ({:+}): {}", player_name(g, p), card_name(g, src), delta, ab.label);
    let dead = g.perm(src).loyalty.unwrap_or(0) <= 0; // state-based: at 0 loyalty it goes before its ability resolves
    if dead {
        leave(g, src)?;
        to_zone_card(g, src, Zone::Gy);
    }
    let imp = if delta <= -5 { Some(8.0) } else { None };
    // the person's Rings of Brighthearth may copy it (a copy runs the effect again, choosing anew)
    let at = target.map(std::cell::Cell::new);
    let name = card_name(g, src).to_string();
    let more = g.walker_aim.as_ref().is_some_and(|a| a.len() > 1);
    let aim = at.as_ref().and_then(|c| crate::engine::stack::aim_cell(c, move |g, n| walker_target(g, &name, i, p, n)));
    // (a walker's several targets are each acted on alone: `aimed_perms`)
    let aim = if more { aim.map(crate::engine::stack::AimCell::each_of_more) } else { aim };
    let cards: Vec<(CardId, PlayerId)> = g
        .walker_aim
        .iter()
        .flatten()
        .filter_map(|t| if let Tgt::Card(c, q) = *t { Some((c, q)) } else { None })
        .collect();
    if !cards.is_empty() {
        crate::engine::stack::ability_run_cards(g, p, Some(src), None, &format!("{delta:+}"), &cards, |g, now, _| {
            g.walker_aim = Some(now.iter().map(|&(c, q)| Tgt::Card(c, q)).collect());
            eff(g, None)
        })?;
    } else if let Some(targets) = g.walker_aim.clone().filter(|_| walker_targets(card_name(g, src), i).is_some()) {
        let name = card_name(g, src).to_string();
        let rule = crate::state::AimRule {
            ok: std::sync::Arc::new(move |g, m| walker_target(g, &name, i, p, m)),
            more: targets.len() > 1,
            each: true,
            any: card_name(g, src) == "Wrenn and Six" || targets.iter().any(|t| matches!(t, Tgt::Player(_))),
            numbered: walker_numbered(card_name(g, src), i, p),
        };
        let split = std::mem::take(&mut g.walker_split);
        crate::engine::stack::ability_run_aimed(
            g,
            p,
            Some(src),
            None,
            &format!("{delta:+}"),
            imp,
            &targets
                .iter()
                .map(|t| match *t {
                    Tgt::Perm(m) => crate::human::Target::Perm(m),
                    Tgt::Player(q) => crate::human::Target::Player(q),
                    _ => unreachable!(),
                })
                .collect::<Vec<_>>(),
            rule,
            false,
            split,
            |g, ts, _| {
                g.walker_aim = Some(
                    ts.iter()
                        .map(|t| match *t {
                            crate::human::Target::Perm(m) => Tgt::Perm(m),
                            crate::human::Target::Player(q) => Tgt::Player(q),
                        })
                        .collect(),
                );
                eff(g, ts.iter().find_map(|t| if let crate::human::Target::Perm(m) = t { Some(*m) } else { None }))
            },
        )?;
    } else {
        crate::engine::stack::ability_run(g, p, Some(src), None, &format!("{delta:+}"), imp, aim, |g| {
            eff(g, at.as_ref().map(std::cell::Cell::get))
        })?;
    }
    if on(g, src, p) && g.perm(src).loyalty.unwrap_or(0) <= 0 {
        leave(g, src)?;
        to_zone_card(g, src, Zone::Gy);
    }
    Ok(true)
}

/// common.ult_pressure: how close a planeswalker is to its ultimate (loyalty / the cost of its most expensive minus
/// ability, when that's 5 or more)
pub fn ult_pressure(g: &Game, m: PermId) -> f64 {
    let abil = walker_abilities(g, m);
    let loyalty = g.perm(m).loyalty.unwrap_or(0);
    if abil.is_empty() || loyalty == 0 {
        return 0.0;
    }
    let ult = -abil.iter().map(|a| a.delta).min().unwrap_or(0);
    if ult >= 5 { loyalty as f64 / ult as f64 } else { 0.0 }
}

// ======================================================== Food, adventures: the outside decks' card plays
/// common.sac_food: p sacrifices n Food
pub fn sac_food(g: &mut Game, p: PlayerId, n: u32) -> Res<bool> {
    if g.player(p).foods < n {
        return Ok(false);
    }
    g.player_mut(p).foods -= n;
    for _ in 0..n {
        if !g.hooks.is_empty() {
            fire_trigger(g, Event::Sacrifice, Call::Sacrifice { p, what: Sacrificed::Token("Food") })?;
        }
    }
    Ok(true)
}

/// common.food_options: {2}, {T}, sacrifice a Food: gain 3 life (only when life matters)
pub fn food_options(g: &mut Game, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    // Forensic Gadgeteer: an artifact's activation costs {1} less, never under {1}
    let cost = crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 2, 0);
    if g.player(p).foods < 1 || !can_pay(g, p, cost, "", false) || g.player(p).life > 15 || post == Some(false) {
        return Ok(vec![]);
    }
    Ok(vec![Opt { utility: 2.0, label: "eat a Food".into(), act: Some(Action::Plan { f: eat_food, arg: 0 }) }])
}

fn eat_food(g: &mut Game, p: PlayerId, _arg: i64) -> Res<bool> {
    let cost = crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 2, 0);
    if g.player(p).foods < 1 || !can_pay(g, p, cost, "", false) {
        return Ok(false);
    }
    if !pay(g, p, cost, "", false)?.ok() {
        return Ok(false);
    }
    sac_food(g, p, 1)?;
    gain(g, p, 3)?;
    Ok(true)
}

/// common.adventure_options: Petty Theft at a real threat (`impls::faces`); Brazen Borrower is the card's normal cast
/// later, from the adventure
pub fn adventure_options(g: &mut Game, p: PlayerId, _post: Option<bool>) -> Res<Vec<Opt>> {
    let mut o = vec![];
    for c in g.player(p).hand.clone() {
        if &*g.db.get(c).name != "Brazen Borrower // Petty Theft" || g.player(p).adv_done.contains(&c) {
            continue;
        }
        let theft = super::faces::face(g, "Petty Theft");
        let (generic, pips) = cost_of(g, p, theft).parts();
        if !can_pay_price(g, p, theft, generic, &pips, false) || !castable(g, p, theft, "hand") {
            continue;
        }
        let tg = legal_targets(g, p, "bounce", "nl", false, Some(theft));
        let Some(t) = max_by(&tg, |m| pval(g, m)) else { continue };
        if pval(g, t) < 4.0 {
            continue;
        }
        o.push(Opt {
            utility: pval(g, t) - 3.5,
            label: format!("{} adventure -> {}", g.db.get(c).name, name_of(g, t)),
            act: Some(Action::Plan { f: adventure_go, arg: (c.0 as i64) | ((t.0 as i64) << 16) }),
        });
    }
    Ok(o)
}

fn adventure_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let (c, t) = (CardId((arg & 0xffff) as u16), PermId((arg >> 16) as u32));
    let theft = super::faces::face(g, "Petty Theft");
    let (generic, pips) = cost_of(g, p, theft).parts();
    if !g.player(p).hand.contains(&c) || !g.perm(t).on_bf || !pay_price(g, p, theft, generic, &pips, false)? {
        return Ok(false);
    }
    let ctx = Ctx { mode: Some("adventure"), target: Some(t), ..Ctx::default() };
    crate::engine::cast::cast_card(g, p, c, "hand", ctx)
}

/// pool_ai.special_options' card plays, in the Python's order: common.adventure_options, t2.evoke_options,
/// common.aristocrat_options, common.food_options, partials.miracle_options and partials.incubator_options
pub fn pool_card_options(g: &mut Game, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let mut o = adventure_options(g, p, post)?;
    o.extend(super::t2::evoke_options(g, p, post)?);
    o.extend(aristocrat_options(g, p, post)?);
    o.extend(food_options(g, p, post)?);
    o.extend(super::partials::miracle_options(g, p, post)?);
    o.extend(super::partials::incubator_options(g, p, post)?);
    Ok(o)
}

// ======================================================== creature tutors (t1.tutor_named follows their chains)
/// common.TUTOR_PRED: what the creature tutors can find (Recruiter -> Spellseeker -> Reversal), for their enter
/// triggers (`tutor_etb`)
pub fn tutor_pred(name: &str) -> Option<fn(&CardDef) -> bool> {
    match name {
        "Spellseeker" => Some(|c| (c.instant || c.sorcery) && c.cmc <= 2),
        "Recruiter of the Guard" => Some(|c| c.creature && c.tgh <= 2),
        "Goblin Matron" => Some(|c| c.has_subtype("goblin")),
        // t5.py's (_tutor_etb('Trophy Mage', ...), _tutor_etb('Tribute Mage', ...)): t5 registers `tutor_etb` for them
        "Trophy Mage" => Some(|c| c.types.has(Types::ARTIFACT) && c.cmc == 3),
        "Tribute Mage" => Some(|c| c.types.has(Types::ARTIFACT) && c.cmc == 2),
        _ => None,
    }
}

// ======================================================== threat values for key engines (CI.PVAL)
const PVAL: &[(&str, f64)] = &[
    ("Aurelia, the Warleader", 7.0),
    ("Isshin, Two Heavens as One", 6.0),
    ("Winota, Joiner of Forces", 8.0),
    ("Kaalia of the Vast", 7.0),
    ("Krenko, Mob Boss", 7.0),
    ("Yuriko, the Tiger's Shadow", 6.0),
    ("Marwyn, the Nurturer", 5.0),
    ("Lathril, Blade of the Elves", 5.0),
    ("Korvold, Fae-Cursed King", 7.0),
    ("Teysa Karlov", 6.0),
    ("Meren of Clan Nel Toth", 6.0),
    ("Kinnan, Bonder Prodigy", 5.0), // JD 2026-10-24: was 8; at 8 every opponent's removal went to him first (1.75 a game)
    ("Sisay, Weatherlight Captain", 8.0), // the tutor engine of every Sisay line: real tables kill her first
    ("Urza, Lord High Artificer", 8.0),
    ("Yawgmoth, Thran Physician", 8.0),
    ("Zur the Enchanter", 7.0),
    ("Chulane, Teller of Tales", 7.0),
    ("Grand Arbiter Augustin IV", 7.0),
    ("Light-Paws, Emperor's Voice", 5.0),
    ("Sythis, Harvest's Hand", 5.0),
    ("Brago, King Eternal", 6.0),
    ("Tatyova, Benthic Druid", 5.0),
    ("Atraxa, Praetors' Voice", 7.0),
    ("Tergrid, God of Fright // Tergrid's Lantern", 10.0), // JD 2026-10-24: was 7; removal goes to it first, as real tables do
    ("Prosper, Tome-Bound", 6.0),
    ("Craterhoof Behemoth", 8.0),
    ("Helm of the Host", 6.0),
    ("Aluren", 7.0),
    ("Necropotence", 6.0),
    ("Doubling Season", 6.0),
    ("Grave Pact", 6.0),
    ("Dictate of Erebos", 6.0),
    ("Impact Tremors", 5.0),
    ("Purphoros, God of the Forge", 5.0),
    ("Sanguine Bond", 6.0),
    ("Exquisite Blood", 6.0),
    ("Isochron Scepter", 5.0),
    ("Kiki-Jiki, Mirror Breaker", 7.0),
    ("Zealous Conscripts", 5.0),
    ("Felidar Guardian", 5.0),
    ("Phyrexian Altar", 5.0),
    ("Thornbite Staff", 4.0),
    ("Walking Ballista", 4.0),
    ("Consecrated Sphinx", 7.0),
    ("Hullbreaker Horror", 7.0),
    ("Seedborn Muse", 5.0),
    ("Combat Celebrant", 5.0),
    ("Hellrider", 5.0),
    ("Brutal Hordechief", 5.0),
    ("Hero of Bladehold", 6.0),
    ("Terror of the Peaks", 7.0),
    ("Scourge of Valkas", 5.0),
    ("Drakuseth, Maw of Flames", 7.0),
    ("Avenger of Zendikar", 6.0),
    ("Scute Swarm", 5.0),
    ("Omnath, Locus of Rage", 6.0),
    ("Titania, Protector of Argoth", 5.0),
    ("Rule of Law", 6.0),
    ("Deafening Silence", 5.0),
    ("Drannith Magistrate", 6.0),
    ("Grand Abolisher", 5.0),
    ("Trinisphere", 6.0),
    ("Solitary Confinement", 6.0),
    ("Notion Thief", 5.0),
    ("Mayhem Devil", 5.0),
    ("Rhystic Study", 5.0),
    ("Smothering Tithe", 5.0),
    ("Esper Sentinel", 3.0),
    ("Mystic Remora", 4.0),
    ("Sylvan Library", 4.0),
    ("Phyrexian Arena", 4.0),
    ("Bolas's Citadel", 6.0),
    ("The One Ring", 6.0),
    ("Gaea's Cradle", 0.0),
    ("Beastmaster Ascension", 5.0),
    ("Elesh Norn, Grand Cenobite", 8.0),
];

// ======================================================== phase 6: the rest of common.py
// ---- small helpers
/// engine.casts_this_turn(g, p, pred): the spells p cast this turn that match pred
pub fn casts_matching(g: &Game, p: PlayerId, pred: impl Fn(&CardDef) -> bool) -> i32 {
    match &g.player(p).turn_casts {
        Some((st, cs)) if *st == g.turn_stamp() => cs.iter().filter(|&&c| pred(g.db.get(c))).count() as i32,
        _ => 0,
    }
}

/// common.noncre: a noncreature, nonland card
fn noncre(d: &CardDef) -> bool {
    !d.creature && !d.land
}

/// cardimpl._eot: +dp/+dt until end of turn
pub fn eot(g: &mut Game, m: PermId, dp: i32, dt: i32) {
    let x = &mut g.perm_mut(m).eot_pt;
    // --- urdragon: saturating: Thrakkus the Butcher doubling each Dragon once per Thrakkus (Miirym's token copies)
    // overflowed i32 in three t5 games
    *x = (x.0.saturating_add(dp), x.1.saturating_add(dt));
}

/// m is a card with type t (`m.cd is not None and t in m.cd.types`)
fn card_is(g: &Game, m: PermId, t: Types) -> bool {
    crate::engine::values::ptypes(g, m).has(t)
}

/// `(c.bomb or c.pow)`
fn bomb_or_pow(d: &CardDef) -> i32 {
    if d.bomb != 0 { d.bomb } else { d.pow }
}

/// remove the first c from a list of cards (Python's `list.remove`)
fn remove_first(v: &mut Vec<CardId>, c: CardId) -> bool {
    match v.iter().position(|&x| x == c) {
        Some(i) => {
            v.remove(i);
            true
        }
        None => false,
    }
}

fn opt_ability(utility: f64, label: String, src: PermId, f: crate::hooks::AbilityFn, arg: i64) -> Opt {
    Opt { utility, label, act: Some(Action::Ability { src, f, arg }) }
}

// ======================================================== staples: spells
/// Fact or Fiction (Approximate): the opponent's split is modeled as: you keep the best two of five. (rules.py's
/// split replaces it.)
fn fof(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    let mut top = vec![];
    for _ in 0..g.player(p).library.len().min(5) {
        top.push(g.player_mut(p).library.pop().unwrap());
    }
    let w: Vec<f64> = top.iter().map(|&x| -card_worth(g, p, x, false)).collect();
    let mut idx: Vec<usize> = (0..top.len()).collect();
    idx.sort_by(|&a, &b| w[a].partial_cmp(&w[b]).unwrap_or(std::cmp::Ordering::Equal)); // stable, as Python's sort
    let top: Vec<CardId> = idx.into_iter().map(|i| top[i]).collect();
    let pl = g.player_mut(p);
    for &x in top.iter().take(2) {
        pl.hand.push(x);
        pl.seen.insert(x);
    }
    pl.gy.extend(top.iter().skip(2));
    Ok("gy")
}

fn prio_45(_g: &Game, _p: PlayerId, _c: CardId) -> i32 {
    45
}

/// Council's Judgment (Approximate): exiles the best opposing nonland permanent (it doesn't target: hexproof
/// ignored); the vote is not modeled. (rules.py's vote replaces it.)
fn judgment(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    let cands: Vec<PermId> =
        g.opps(p).flat_map(|q| g.player(q).perms.iter().copied()).filter(|&m| !g.perm(m).phased).collect();
    if let Some(m) = max_by(&cands, |m| pval(g, m)) {
        let o = owner(g, m);
        crate::glog!(g, "    {} ({}) is exiled by vote", name_of(g, m), player_name(g, o));
        let name = name_of(g, m);
        *g.player_mut(o).lost_names.entry(name).or_insert(0) += 1;
        exile_perm(g, m)?;
        check_state(g)?;
    }
    Ok("gy")
}

/// Sign in Blood (Full): the AI targets itself (draws two, loses 2); a person names the target player (`ctx.face`),
/// who is not drawn for or hurt when no longer a legal target
fn sign_in_blood(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Sym> {
    let q = if crate::human::is_human(g, p) { ctx.face.unwrap_or(p) } else { p };
    if super::sheoldred::player_target_ok(g, p, c, q) {
        draw(g, q, 2, false)?;
        if g.player(q).alive {
            lose_life(g, q, 2, Some(p), "other", None)?;
        }
    }
    Ok("gy")
}

// ---- Otawara, Soaring City: channel {3}{U} (less per legendary creature), discard: bounce
/// Full: land; channelled from hand to bounce a real threat
fn otawara(g: &mut Game, c: CardId, p: PlayerId, _post: Option<bool>) -> Res<Vec<Opt>> {
    // (as `otawara_go` asks: a card really in hand, not an exiled one held there)
    if !crate::engine::values::hand_proper(g, p).contains(&c) {
        return Ok(vec![]);
    }
    let legends =
        g.player(p).perms.iter().filter(|&&m| g.is_creature(m) && def(g, m).is_some_and(|d| d.tag(Tag::Leg))).count()
            as i64;
    let n = (3 - legends).max(0) as u32;
    if !can_pay(g, p, n, "U", false) {
        return Ok(vec![]);
    }
    let cands: Vec<PermId> = g
        .opps(p)
        .flat_map(|q| g.player(q).perms.iter().copied())
        .filter(|&m| {
            !untargetable(g, m)
                && !g.perm(m).phased
                && (g.is_creature(m) || {
                    let t = crate::engine::values::ptypes(g, m);
                    t.has(Types::ARTIFACT) || t.has(Types::ENCHANTMENT) || t.has(Types::PLANESWALKER)
                })
        })
        .collect();
    let Some(t) = max_by(&cands, |m| pval(g, m)) else { return Ok(vec![]) };
    if pval(g, t) < 4.0 {
        return Ok(vec![]);
    }
    let arg = (c.0 as i64) | ((n as i64) << 16) | ((t.0 as i64) << 24);
    Ok(vec![Opt::uses(
        pval(g, t) - 4.0,
        format!("Channel Otawara -> {}", name_of(g, t)),
        crate::hooks::CardUse::Ability,
        otawara_go,
        arg,
    )])
}

fn otawara_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let (c, n, t) = (CardId((arg & 0xffff) as u16), ((arg >> 16) & 0xff) as u32, PermId((arg >> 24) as u32));
    if !crate::engine::values::hand_proper(g, p).contains(&c) || !g.perm(t).on_bf || !can_pay(g, p, n, "U", false) {
        return Ok(false);
    }
    if !pay(g, p, n, "U", false)?.ok() {
        return Ok(false);
    }
    crate::engine::zones::channel_discard(g, p, c)?; // a discard: one event, before the ability
    crate::glog!(g, "  {} channels Otawara", player_name(g, p));
    // an ability on the stack: it can be countered
    let what = "return target permanent to its owner's hand";
    let mut t = t;
    if crate::engine::stack::ability_window_card(
        g,
        p,
        c,
        what,
        None,
        crate::engine::stack::aim(&mut t, |g, n| {
            let k = crate::engine::values::ptypes(g, n);
            k.has(Types::union(
                Types::union(Types::ARTIFACT, Types::CREATURE),
                Types::union(Types::ENCHANTMENT, Types::PLANESWALKER),
            ))
        }),
    )? && g.perm(t).on_bf
    {
        apply_removal(g, Some(p), t, "bounce", None)?;
    }
    Ok(true)
}

// ---- Reflector Mage: bounce and the owner can't recast it until your next turn
fn reflector_cands(g: &Game, o: PlayerId) -> Vec<PermId> {
    g.opps(o)
        .flat_map(|q| g.player(q).perms.iter().copied())
        .filter(|&x| g.is_creature(x) && !untargetable(g, x))
        .collect()
}

/// Full
fn reflector(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = owner(g, src);
    if reflector_cands(g, o).is_empty() {
        return Ok(());
    }
    if !trigger_window(g, o, Some(src), "bounce a creature", Some(5.0))? {
        return Ok(());
    }
    let cands = reflector_cands(g, o);
    let Some(t) = max_by(&cands, |x| pval(g, x)) else { return Ok(()) };
    let (towner, name) = (owner(g, t), name_of(g, t));
    let cd = g.perm(src).cd;
    apply_removal(g, Some(o), t, "bounce", cd)?;
    if !on(g, t, towner) {
        let turns = g.player(o).turns + 1;
        g.player_mut(towner).locked_name = Some((name, turns, o));
    }
    Ok(())
}

fn reflector_lock(g: &Game, _src: Src, caster: PlayerId, c: CardId, _zone: Sym) -> bool {
    if let Some((name, turns, by)) = g.player(caster).locked_name
        && name == &*g.db.get(c).name
        && g.player(by).turns < turns
    {
        return false;
    }
    true
}

/// Spark Double: "You may have Spark Double enter as a copy of a creature or planeswalker you control, except it enters
/// with an additional +1/+1 counter on it if it's a creature, it enters with an additional loyalty counter on it if
/// it's a planeswalker, and it isn't legendary." A replacement effect, applied as it is created (`zones::enter`'s
/// `enter_copy` step; the extra counter is added there, by `spark_bonus`): no 0/0 that state-based actions could kill
/// first (a person's Spark Double died that way before its old enters hook ran), and not legendary (a copy of a legend
/// met the legend rule at once, and Twinflame's copies of it were legendary too). The AI copies its best creature or
/// planeswalker, a person picks (or declines: it then enters as itself, a 0/0). The exception is the urdragon seat's
/// Garth line: with Doubling Season and Twinflame in hand or out (or a tutor for the missing one), it copies Garth
/// (`t45_urdragon_combos::spark_garth_target`).
fn spark_copy(g: &mut Game, p: PlayerId, _c: CardId) -> Option<crate::state::CopyOf> {
    let cands: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&x| {
            let y = g.perm(x);
            y.on_bf
                && !y.phased
                && y.cd.is_some()
                && (g.is_creature(x) || card_is(g, x, Types::PLANESWALKER))
                && !y.token
        })
        .collect();
    let best = if crate::human::is_human(g, p) {
        if cands.is_empty() {
            return None;
        }
        crate::human::cards::pick_perm(
            g,
            p,
            "choose",
            "Spark Double: enter as a copy of which creature or planeswalker you control?",
            &cands,
            Some("don't copy (it enters as a 0/0)"),
        )
        .ok()
        .flatten()
    } else if let Some(garth) =
        crate::impls::t45_urdragon_combos::spark_garth_target(g, p).filter(|m| cands.contains(m))
    {
        Some(garth) // The Ur-Dragon's Garth line is near: Twinflame needs Spark Double's non-legendary Garth
    } else {
        max_by(&cands, |x| pval(g, x))
    };
    let best = best?;
    crate::glog!(g, "    Spark Double enters as a copy of {}", g.perm(best).name);
    let exc = crate::state::CopyExc { not_legendary: true, ..crate::state::CopyExc::default() };
    Some(crate::state::CopyOf { cd: g.perm(best).cd.unwrap(), exc: crate::engine::zones::copy_exc(g, best, exc) })
}

/// the extra counter Spark Double's copy enters with (`zones::enter`): 1 when `phys` (the card that entered) is Spark
/// Double, else 0
pub fn spark_bonus(g: &Game, phys: Option<CardId>) -> i32 {
    i32::from(phys.is_some_and(|c| &*g.db.get(c).name == "Spark Double"))
}

/// Frost Titan (Approximate): taps the best opposing creature on entry and attack (the no-untap is not enforced);
/// the targeting tax is ward {2}. (rules.py's Frost Titan replaces both hooks.)
fn frost(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m == src && trigger_window(g, owner(g, src), Some(src), "tap a creature", None)? {
        frost_tap(g, src)?;
    }
    Ok(())
}

fn frost_atk(g: &mut Game, src: Src, _p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    if atk.contains(&src) && trigger_window(g, owner(g, src), Some(src), "tap a creature", None)? {
        frost_tap(g, src)?;
    }
    Ok(vec![])
}

fn frost_tap(g: &mut Game, src: PermId) -> Res {
    let me = owner(g, src);
    let chosen = frost_person(g, src, me)?;
    let cands: Vec<PermId> = g
        .opps(owner(g, src))
        .flat_map(|q| g.player(q).perms.iter().copied())
        .filter(|&x| g.is_creature(x) && !g.perm(x).phased && !untargetable(g, x))
        .collect();
    let pick = if crate::human::is_human(g, me) { chosen } else { max_by(&cands, |x| pval(g, x)) };
    if let Some(t) = pick
        && crate::engine::ward::pay_ward(g, me, t)?
    {
        g.perm_mut(t).tapped = true;
        if g.perm(t).cd.is_some() {
            let turns = g.player(owner(g, t)).turns as i64 + 1;
            g.perm_mut(t).data.set(DataKey::Frozen, Val::Int(turns));
        }
    }
    Ok(())
}

/// a person's Frost Titan: "tap target permanent" (any of them, mandatory)
pub(crate) fn frost_person(g: &mut Game, src: PermId, o: PlayerId) -> Res<Option<PermId>> {
    if !crate::human::is_human(g, o) {
        return Ok(None);
    }
    let cols = crate::engine::values::colors_of(g, src);
    let cands = crate::human::cards::any_target(g, o, cols, &|_| true);
    let prompt = "Frost Titan: tap which permanent? (it doesn't untap next time)";
    crate::human::cards::pick_perm(g, o, "target", prompt, &cands, None)
}

/// Dream Trawler (Approximate): draws on attack, +1/+0 per draw; the discard-for-hexproof is used by the protection
/// AI
fn trawler(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    if atk.contains(&src) && trigger_window(g, p, Some(src), "draw a card", None)? {
        draw(g, p, 1, false)?;
    }
    Ok(vec![])
}

fn trawler_draw(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p == owner(g, src) && trigger_window(g, p, Some(src), "gets +1/+0", Some(1.0))? && on(g, src, p) {
        eot(g, src, 1, 0);
    }
    Ok(())
}

// ---- rebound (Ephemerate)
/// t2.blink_value: how much re-entering is worth for p's permanent m. A copy of t2.py's (t2.rs is ported
/// separately): MERGE: call t2's.
fn blink_value(g: &Game, _p: PlayerId, m: PermId) -> f64 {
    if crate::impls::garland::is_my_garland(g, m) {
        return crate::impls::garland::recrown_value(g, _p);
    }
    if g.perm(m).cd.is_some_and(|c| &*g.db.get(c).name == crate::impls::cloud::CLOUD) {
        return crate::impls::cloud::reenter_value(g, _p, m); // Cloud, Midgar Mercenary: his search again
    }
    let x = g.perm(m);
    let Some(cd) = x.cd else { return 0.0 };
    if x.token || x.is_cmd {
        return 0.0;
    }
    let mut v = crate::dsl::etb_value(g, cd) as f64;
    if g.registry.get(cd).is_some_and(|i| i.etb.is_some()) {
        v += 3.0;
    }
    if matches!(
        &*g.db.get(cd).name,
        "Oblivion Ring" | "Banishing Light" | "Detention Sphere" | "Cast Out" | "Journey to Nowhere"
    ) {
        v = 0.0;
    }
    v
}

/// mine.ETB_VALUE
const ETB_VALUE: [(Tag, f64); 9] = [
    (Tag::Atraxa, 8.0),
    (Tag::Archon, 6.0),
    (Tag::Rsd, 4.0),
    (Tag::Titan, 3.0),
    (Tag::Witness, 2.5),
    (Tag::Wall, 2.0),
    (Tag::Wurm, 4.0),
    (Tag::Bowmasters, 2.5),
    (Tag::Skate, 3.0),
];

/// mine.etb_value: what re-entering the battlefield is worth for permanent m. A copy of mine.py's (the Sephiroth
/// port has it): MERGE: call mine's, which also values Summon: Bahamut's restart (`bahamut_restart`, 0 here).
fn mine_etb_value(g: &Game, _p: PlayerId, m: PermId) -> f64 {
    let x = g.perm(m);
    let Some(cd) = x.cd else { return 0.0 };
    let d = g.db.get(cd);
    let mut v = ETB_VALUE.iter().filter(|e| d.tag(e.0)).map(|e| e.1).psum();
    if d.perm
        && let Some(n) = d.tags.int(Tag::Draw)
    {
        v += 1.5 * n as f64;
    }
    if g.registry.get(cd).is_some_and(|i| i.etb.is_some()) {
        v = v.max(2.0);
    }
    if d.tag(Tag::Bahamut) {
        v = 0.0; // MERGE: mine.bahamut_restart(g, p, m)
    }
    if let (Some(s), Some(l)) = (d.start_loyalty, x.loyalty) {
        v = v.max(0.6 * (s - l) as f64);
    }
    v -= 0.5 * x.plus.max(0) as f64;
    if !g.auras.is_empty() && g.is_creature(m) {
        v -= 2.0 * auras_on(g, m).len() as f64;
    }
    v
}

/// mine.blink_worth: what blinking p's creature m is worth
fn blink_worth(g: &Game, p: PlayerId, m: PermId) -> f64 {
    if g.perm(m).orig != p {
        return 0.0; // it would return to its owner
    }
    if let Some(v) = crate::impls::karn_gilded::reenter_now(g, p, m) {
        return v; // Karn, Gilded Guardian: above the 2.0 enters floor, or the guard would leak past it
    }
    if def(g, m).is_some_and(|d| d.tag(Tag::Bahamut)) {
        return mine_etb_value(g, p, m);
    }
    blink_value(g, p, m).max(mine_etb_value(g, p, m))
}

/// t2.blink: exile m and return it under its owner's control (ETBs again, untapped, summoning sick). A copy of
/// t2.py's without its blink_depth guard (a rebound blinks once): MERGE: call t2's.
fn blink(g: &mut Game, _p: PlayerId, m: PermId) -> Res<Option<PermId>> {
    let x = g.perm(m);
    if x.token || x.cd.is_none() || !on(g, m, x.owner) {
        return Ok(None);
    }
    let (cd, orig, cmd) = (x.cd.unwrap(), x.orig, x.is_cmd);
    leave(g, m)?;
    let n = enter(g, orig, cd, Enter { orig: Some(orig), ..Enter::default() })?;
    g.perm_mut(n).is_cmd = cmd;
    exiled_from_bf(g, m, Some(n))?;
    crate::glog!(g, "    {} is blinked", g.db.get(cd).name);
    Ok(Some(n))
}

/// Ephemerate resolving through the engine (a taker, a copy, a free cast): exile target creature you control and return
/// it; cast from p's own hand, it is exiled to rebound. The AI's and a person's casts from hand have their own code
fn ephemerate_resolve(g: &mut Game, p: PlayerId, _c: CardId, ctx: &Ctx) -> Res<Sym> {
    if let Some(t) = ctx.target
        && g.player(p).perms.contains(&t)
        && g.is_creature(t)
    {
        blink(g, p, t)?;
    }
    Ok("gy")
}

/// Heroic Intervention: permanents you control gain hexproof and indestructible until end of turn
fn intervention(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    crate::impls::t45_winota::shield_all(g, p);
    Ok("gy")
}

/// common._ephemerate_rebound: cast it again from exile for free (a real cast) on the best enter-effect creature,
/// then to the graveyard; with no creature to target it isn't cast and stays in exile
fn ephemerate_rebound(g: &mut Game, p: PlayerId, c: CardId) -> Res {
    if human_of(g, p).is_some() {
        return cards::ephemerate_rebound(g, p, c);
    }
    let cands: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| g.is_creature(m) && !g.perm(m).token && !g.perm(m).phased)
        .collect();
    let Some(t) = max_by(&cands, |m| blink_worth(g, p, m)) else { return Ok(()) };
    // a cost increase is still paid (CR 601.2f, 118.9d); unpaid, or a spell that may not be cast, it stays in exile
    if !crate::engine::cast::castable(g, p, c, "exile")
        || crate::engine::cast::ai_wastes_free_cast(g, p, c)
        || !crate::engine::cast::pay_free_resolving(g, p, c, "exile")?.ok()
    {
        return Ok(());
    }
    let pl = g.player_mut(p);
    pl.exile.take(c);
    pl.spells_this_turn += 1;
    pl.stat("spells_cast", 1);
    pl.cast_names.insert(c);
    crate::glog!(g, "  {} casts Ephemerate from exile (rebound) on {}", player_name(g, p), name_of(g, t));
    let aimed = Ctx { target: Some(t), ..Ctx::default() };
    let Some((who, now)) = cast_window(g, p, c, "ex", aimed, 3.0, vec![])? else { return Ok(()) };
    g.player_mut(p).gy.push(c);
    if let Some(t) = crate::engine::stack::still_aimed(g, who, p, c, &now)
        && on(g, t, who)
        && (who != p || blink_worth(g, who, t) > 0.0)
    {
        blink(g, who, t)?;
    }
    Ok(())
}

// ======================================================== graveyard hate
/// common.gy_worth: how much it's worth to owner to exile q's graveyard (reanimation targets, flashback, escape,
/// recursion)
pub fn gy_worth(g: &Game, owner_: PlayerId, q: PlayerId) -> f64 {
    if q == owner_ {
        return -1.0;
    }
    let mut v = 0.0;
    for &c in &g.player(q).gy {
        let d = g.db.get(c);
        if d.creature {
            v += (bomb_or_pow(d) - 3).max(0) as f64 * 1.2;
        }
        if d.tag(Tag::Fb)
            || matches!(&*d.name, "Uro, Titan of Nature's Wrath" | "Life from the Loam" | "Bloodghast" | "Gravecrawler")
        {
            v += 2.0;
        }
    }
    if g.player(q).perms.iter().any(|&m| {
        matches!(card_name(g, m), "Meren of Clan Nel Toth" | "Sheoldred, Whispering One" | "Syr Konrad, the Grim")
    }) {
        v += 3.0;
    }
    if g.player(q).hand.iter().any(|&c| g.db.get(c).tag(Tag::Rean))
        || g.player(q).gy.iter().any(|&c| g.db.get(c).tag(Tag::Rean))
    {
        v += 3.0;
    }
    v
}

/// may p's "target player" ability of a colourless permanent (Bojuka Bog, Tormod's Crypt) target q?
fn may_aim(g: &Game, p: PlayerId, q: PlayerId) -> bool {
    crate::engine::values::may_target_player(g, p, q, Colors::NONE)
}

/// the opponent whose graveyard is worth the most to exile (`max(g.opps(p), key=gy_worth, default=None)`); with
/// `targeted`, among those p may target
fn worst_gy(g: &Game, p: PlayerId, targeted: bool) -> Option<PlayerId> {
    let mut os = opps(g, p);
    os.retain(|&q| !targeted || may_aim(g, p, q));
    max_by(&os, |q| gy_worth(g, p, q))
}

/// Bojuka Bog (Full): enters tapped; exiles the most dangerous graveyard
fn bog(g: &mut Game, p: PlayerId, l: PermId) -> Res {
    if crate::human::is_human(g, p) {
        // "exile target player's graveyard": the person picks whose (or none)
        let ps: Vec<PlayerId> =
            g.players.iter().filter(|q| !q.gy.is_empty() && may_aim(g, p, q.id)).map(|q| q.id).collect();
        let labels: Vec<String> =
            ps.iter().map(|&q| format!("{} ({} cards)", g.player(q).name, g.player(q).gy.len())).collect();
        if let Some(k) = crate::human::choices::choose(
            g,
            p,
            "target",
            "Bojuka Bog: exile which graveyard?",
            &labels,
            Some("none"),
            None,
        )? {
            exile_gy(g, ps[k], Some("Bojuka Bog"));
        }
        return Ok(());
    }
    // One instance picks over every opponent. When the entering happens more than once, each instance picks again
    // among the graveyards that still have cards, so an emptied graveyard's recursion engine cannot win the next pick.
    let pick = if crate::engine::hooks::enters_trigger_times(g, p, Some(l), Some(l)) > 1 {
        let candidates: Vec<_> =
            opps(g, p).into_iter().filter(|&q| !g.player(q).gy.is_empty() && may_aim(g, p, q)).collect();
        max_by(&candidates, |q| gy_worth(g, p, q))
    } else {
        worst_gy(g, p, true)
    };
    if let Some(q) = pick
        && gy_worth(g, p, q) > 0.0
    {
        exile_gy(g, q, Some("Bojuka Bog"));
    }
    Ok(())
}

/// Dauthi Voidwalker (Approximate): opponents' cards going to the graveyard are exiled with void counters
fn dauthi_sweep(g: &mut Game, src: Src) -> Res {
    let o = owner(g, src);
    for q in opps(g, o) {
        if !g.player(q).gy.is_empty() {
            let gy = std::mem::take(&mut g.player_mut(q).gy);
            let mut void = match g.perm(src).data.get(DataKey::Void) {
                Some(Val::List(v)) => v.clone(),
                _ => vec![],
            };
            void.extend(gy.iter().map(|&c| Val::List(vec![Val::Card(c), Val::Player(q)])));
            g.perm_mut(src).data.set(DataKey::Void, Val::List(void));
            g.player_mut(q).exile.extend(gy);
        }
    }
    Ok(())
}

pub(crate) fn dauthi_void(g: &Game, src: PermId) -> Vec<(CardId, PlayerId)> {
    let Some(Val::List(v)) = g.perm(src).data.get(DataKey::Void) else { return vec![] };
    v.iter()
        .filter_map(|e| match e {
            Val::List(x) => match (&x[0], &x[1]) {
                (Val::Card(c), Val::Player(q)) => Some((*c, *q)),
                _ => None,
            },
            _ => None,
        })
        .filter(|&(c, q)| g.player(q).exile.contains(&c) && !g.db.get(c).land)
        .collect()
}

/// sacrifice it: play the best exiled card free
fn dauthi_play(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_none() || g.perm(src).tapped || g.perm(src).sick {
        return Ok(vec![]);
    }
    // (as `dauthi_go` asks: a card that may be cast from there now, its cost increases payable)
    let mut void = dauthi_void(g, src);
    void.retain(|&(c, _)| {
        !crate::engine::cast::ai_wastes_free_cast(g, p, c)
            && crate::engine::cast::castable(g, p, c, "exile")
            && crate::engine::altcost::tax_payable(g, p, c)
    });
    let Some((c, q)) =
        super::partials::first_max(&void, |(c, _)| card_worth(g, p, c, false) + g.db.get(c).cmc as f64 * 5.0)
    else {
        return Ok(vec![]);
    };
    let cmc = g.db.get(c).cmc;
    if cmc < 4 {
        return Ok(vec![]);
    }
    let label = format!("Dauthi Voidwalker plays {}", g.db.get(c).name);
    Ok(vec![opt_ability(2.0 + cmc as f64 * 0.6, label, src, dauthi_go, (c.0 as i64) | ((q.0 as i64) << 16))])
}

pub(crate) fn dauthi_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let (c, q) = (CardId((arg & 0xffff) as u16), PlayerId((arg >> 16) as u8));
    if !on(g, src, p) || !g.player(q).exile.contains(&c) {
        return Ok(false);
    }
    if crate::engine::cast::ai_wastes_free_cast(g, p, c) || !crate::engine::cast::castable(g, p, c, "exile") {
        return Ok(false);
    }
    die(g, src, "sac")?;
    let cd = g.perm(src).cd.unwrap();
    let label = format!("play {}", g.db.get(c).name);
    if !ability_window_card(g, p, cd, &label, Some(5.0), None)? || !g.player(q).exile.contains(&c) {
        return Ok(true);
    }
    let ctx = if g.db.get(c).perm {
        None
    } else {
        let Some(ctx) = crate::impls::vivi_cards::effect_ctx(g, p, c, Some(q))? else { return Ok(true) };
        Some(ctx)
    };
    let said = |h: &mut Game| {
        crate::glog!(h, "  Dauthi Voidwalker: {} plays {} free", player_name(h, p), h.db.get(c).name);
    };
    match ctx {
        None => {
            if !crate::engine::cast::pay_free(g, p, c, "exile")?.ok() {
                return Ok(true); // a cost increase is unpaid: it stays in exile
            }
            said(g);
            g.player_mut(q).exile.take(c);
            enter(g, p, c, Enter { was_cast: true, orig: Some(q), ..Enter::default() })?;
        }
        Some(ctx) => {
            // still q's (`ctx.owner`): back to q's graveyard; not cast, it stays exiled
            let _ = crate::engine::cast::cast_held(g, p, c, "hand", "exile", ctx, |h| {
                // (a cost increase is still paid, CR 601.2f, 118.9d)
                if !crate::engine::cast::pay_free(h, p, c, "exile")?.ok() {
                    return Ok(false);
                }
                said(h);
                h.player_mut(q).exile.take(c);
                h.player_mut(p).hand.push(c);
                Ok(true)
            })?;
        }
    }
    Ok(true)
}

/// Tormod's Crypt (Full), Soul-Guide Lantern (Approximate): exiles a graveyard in response to reanimation, or
/// proactively when it holds real threats. Both cost {0} and are sacrificed (common._gy_hate_card).
fn gy_hate(g: &mut Game, src: Src, _reanimator: PlayerId, gy_owner: PlayerId) -> Res<bool> {
    let o = owner(g, src);
    if g.perm(src).tapped || !can_pay(g, o, 0, "", false) {
        return Ok(false);
    }
    // Tormod's Crypt targets the player; Soul-Guide Lantern's sacrifice targets nothing ("each opponent's graveyard")
    if card_name(g, src) == "Tormod's Crypt" && !may_aim(g, o, gy_owner) {
        return Ok(false);
    }
    if !pay(g, o, 0, "", false)?.ok() {
        return Ok(false);
    }
    die(g, src, "sac")?;
    let name = card_name(g, src).to_string();
    exile_gy(g, gy_owner, Some(&name));
    Ok(true)
}

fn gy_hate_options(g: &mut Game, src: Src, p: PlayerId, _post: Option<bool>) -> Res<Vec<Opt>> {
    if g.perm(src).tapped || !can_pay(g, p, 0, "", false) {
        return Ok(vec![]);
    }
    let Some(q) = worst_gy(g, p, card_name(g, src) == "Tormod's Crypt") else { return Ok(vec![]) };
    let w = gy_worth(g, p, q);
    if w < 8.0 {
        return Ok(vec![]);
    }
    let label = format!("{} on {}", card_name(g, src), player_name(g, q));
    Ok(vec![opt_ability(1.0 + w / 4.0, label, src, gy_hate_go, q.0 as i64)])
}

fn gy_hate_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let q = PlayerId(arg as u8);
    if !on(g, src, p) || !can_pay(g, p, 0, "", false) {
        return Ok(false);
    }
    if !pay(g, p, 0, "", false)?.ok() {
        return Ok(false);
    }
    die(g, src, "sac")?;
    let cd = g.perm(src).cd.unwrap();
    let name = g.db.get(cd).name.to_string();
    if ability_window_card(g, p, cd, &format!("exile {}'s graveyard", player_name(g, q)), None, None)? {
        exile_gy(g, q, Some(&name));
    }
    Ok(true)
}

/// cardimpl.gy_response: an opponent answers a reanimation spell by exiling the graveyard (Tormod's Crypt,
/// Soul-Guide Lantern)
pub fn gy_response(g: &mut Game, reanimator: PlayerId, value: f64, src_player: PlayerId) -> Res<bool> {
    if value < 5.0 {
        return Ok(false);
    }
    for (src, imp) in hooked(g, Event::GyHate) {
        if human_of(g, owner(g, src)).is_some() {
            continue; // practice mode: the person activates their own
        }
        if owner(g, src) != reanimator && (imp.gy_hate.unwrap())(g, src, reanimator, src_player)? {
            return Ok(true);
        }
    }
    Ok(false)
}

// ======================================================== pillowfort: attack taxes and caps
/// common._tax: mana per creature attacking src's controller (attack_tax)
fn pillowfort_tax(g: &Game, src: Src, attacker: PlayerId, d: PlayerId) -> Option<i32> {
    let o = owner(g, src);
    if d != o || attacker == o {
        return Some(0);
    }
    Some(match card_name(g, src) {
        "Ghostly Prison" | "Propaganda" | "Windborn Muse" | "Elephant Grass" => 2,
        "Archon of Absolution" => 1,
        "Baird, Steward of Argive" => 1,
        // Approximate: {W/P} per attacker read as {1} (rules2.py's Norn's Annex replaces it)
        "Norn's Annex" => 1,
        "Sphere of Safety" => g.player(o).perms.iter().filter(|&&m| card_is(g, m, Types::ENCHANTMENT)).count() as i32,
        // Approximate: attack tax while untapped; the blocking tax while it attacks is ignored
        "Archangel of Tithes" => !g.perm(src).tapped as i32,
        _ => 0,
    })
}

fn crawlspace(g: &Game, src: Src, _attacker: PlayerId, d: PlayerId) -> Option<i32> {
    if d == owner(g, src) { Some(2) } else { None }
}

/// Silent Arbiter (Approximate): one attacker per combat; the one-blocker limit is not modeled
fn arbiter(_g: &Game, _src: Src, _attacker: PlayerId, _d: PlayerId) -> Option<i32> {
    Some(1)
}

/// Elephant Grass (Approximate): its cumulative upkeep is paid while it matters (three turns)
fn grass(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p != owner(g, src) {
        return Ok(());
    }
    if !trigger_window(g, p, Some(src), "cumulative upkeep {1}", None)? {
        return Ok(());
    }
    let age = g.perm(src).data.get(DataKey::Age).map_or(0, Val::int) + 1;
    g.perm_mut(src).data.set(DataKey::Age, Val::Int(age));
    // (a person decides for themself, at any age)
    let paid = if crate::human::is_human(g, p) {
        crate::human::choices::pay_tax(g, p, age as u32, &format!("Elephant Grass (cumulative upkeep, age {age})"))?
    } else {
        age <= 3 && can_pay(g, p, age as u32, "", false) && pay(g, p, age as u32, "", false)?.ok()
    };
    if !paid && g.perm(src).on_bf {
        die(g, src, "sac")?;
    }
    Ok(())
}

// ======================================================== shroud / hexproof grants
/// common.IC_auras
fn ic_auras(g: &Game, m: PermId) -> bool {
    !g.auras.is_empty() && !auras_on(g, m).is_empty()
}

/// Greater Auramancy: your other enchantments and enchanted creatures have shroud
fn auramancy(g: &Game, src: Src, m: PermId, k: Sym) -> bool {
    k == "shroud" && owner(g, m) == owner(g, src) && m != src && (card_is(g, m, Types::ENCHANTMENT) || ic_auras(g, m))
}

/// Sterling Grove: your other enchantments have shroud
fn grove_kw(g: &Game, src: Src, m: PermId, k: Sym) -> bool {
    k == "shroud" && owner(g, m) == owner(g, src) && m != src && card_is(g, m, Types::ENCHANTMENT)
}

/// Privileged Position: your other permanents have hexproof
fn privileged(g: &Game, src: Src, m: PermId, k: Sym) -> bool {
    k == "hexproof" && owner(g, m) == owner(g, src) && m != src
}

/// Sterling Grove (Full): sacrificed late to put an enchantment on top
fn grove(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    // (a person may use it at any time {1} is payable, at instant speed: only the AI waits for its second main phase)
    if (post != Some(true) && !crate::human::is_human(g, p)) || !can_pay(g, p, 1, "", false) {
        return Ok(vec![]);
    }
    if !g.player(p).library.iter().any(|&c| g.db.get(c).types.has(Types::ENCHANTMENT)) {
        return Ok(vec![]);
    }
    let u = if g.player(p).hand.len() > 2 { 0.5 } else { 2.0 };
    Ok(vec![opt_ability(u, "Sterling Grove tutor".into(), src, grove_go, 0)])
}

fn grove_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !on(g, src, p) || !can_pay(g, p, 1, "", false) {
        return Ok(false);
    }
    if !pay(g, p, 1, "", false)?.ok() {
        return Ok(false);
    }
    die(g, src, "sac")?;
    let cd = g.perm(src).cd.unwrap();
    if !ability_window_card(g, p, cd, "an enchantment on top", None, None)? {
        return Ok(true);
    }
    let ench = |g: &Game, c: CardId| g.db.get(c).types.has(Types::ENCHANTMENT);
    let prompt = "Sterling Grove: search for which enchantment?";
    let got = crate::engine::zones::search_cards(g, p, 1, prompt, &ench, &mut |g, cs| {
        max_by(cs, |c| card_worth(g, p, c, false)).into_iter().collect()
    })?;
    for c in got {
        g.player_mut(p).library.push(c);
    }
    Ok(true)
}

// ======================================================== fog (Spore Frog)
/// Spore Frog (Full): sacrificed to fog a big attack
fn spore_frog(
    g: &mut Game,
    src: Src,
    _p: PlayerId,
    atk: &[PermId],
    d: PlayerId,
    assign: &mut Vec<(PermId, PermId)>,
) -> Res {
    if d != owner(g, src) || g.fog == Some(g.turn_stamp()) || crate::human::is_human(g, d) {
        return Ok(()); // (a person sacrifices theirs: `human::defense`)
    }
    let incoming: i32 = atk.iter().filter(|&&a| !assign.iter().any(|x| x.0 == a)).map(|&a| epow(g, a)).ssum();
    if incoming as f64 >= (6.0f64).max(g.player(d).life as f64 * 0.35) {
        die(g, src, "sac")?;
        g.fog = Some(g.turn_stamp());
        crate::glog!(g, "    Spore Frog prevents all combat damage this turn");
    }
    Ok(())
}

// ======================================================== planeswalkers
/// common.always(x) for the walkers' abilities
fn always_2_5(_g: &Game, _p: PlayerId, _src: PermId) -> Option<f64> {
    Some(2.5)
}

fn always_3(_g: &Game, _p: PlayerId, _src: PermId) -> Option<f64> {
    Some(3.0)
}

fn always_9(_g: &Game, _p: PlayerId, _src: PermId) -> Option<f64> {
    Some(9.0)
}

fn always_10(_g: &Game, _p: PlayerId, _src: PermId) -> Option<f64> {
    Some(10.0)
}

// ---- Elspeth, Sun's Champion (Approximate: tokens, the power-4 sweep when it pays, the emblem as a lasting anthem)
fn elspeth_plus(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    let spec = Tokens { color: Some(Colors::from_letters("W")), types: vec!["soldier"], ..Tokens::new(3, 1) };
    make_tokens(g, p, spec)?;
    Ok(())
}

fn elspeth_sweep_val(g: &Game, p: PlayerId, _src: PermId) -> Option<f64> {
    let big = |m: PermId| g.is_creature(m) && epow(g, m) >= 4;
    let o = g.opps(p).flat_map(|q| g.player(q).perms.iter().copied()).filter(|&m| big(m)).map(|m| pval(g, m)).psum();
    let m = g.player(p).perms.iter().copied().filter(|&m| big(m)).map(|m| pval(g, m)).psum();
    if o - m >= 6.0 { Some(o - m - 3.0) } else { None }
}

fn elspeth_sweep(g: &mut Game, _p: PlayerId, _src: PermId) -> Res {
    for q in 0..g.players.len() {
        for m in g.players[q].perms.clone() {
            if g.is_creature(m) && epow(g, m) >= 4 {
                die(g, m, "destroy")?;
            }
        }
    }
    Ok(())
}

/// galadriel.elspeth_emblem (CI.elspeth_emblem): creatures p controls get +2/+2 and have flying. A copy of
/// galadriel.py's three lines: MERGE: call galadriel's if it is ported.
fn elspeth_emblem(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    g.player_mut(p).elspeth_emblem = true;
    g.dsl_on = true; // flying is read through the keyword checks
    crate::glog!(g, "    {} gets an emblem: creatures they control get +2/+2 and have flying", player_name(g, p));
    Ok(())
}

static ELSPETH: [WalkerAb; 3] = [
    WalkerAb { delta: 1, label: "three Soldiers", val: always_3, eff: elspeth_plus },
    WalkerAb { delta: -3, label: "destroy power 4+", val: elspeth_sweep_val, eff: elspeth_sweep },
    WalkerAb { delta: -7, label: "emblem", val: always_9, eff: elspeth_emblem },
];

// ---- The Theorist, Jace Beleren (Full: the draw-step trigger is `theorist_draws`, called by the draw step)
const THEORIST: &str = "The Theorist, Jace Beleren";

/// At the beginning of each opponent's draw step, the Theorist's controller draws a card (each Theorist triggers once).
/// Called by the draw step (engine/turn.rs) for the active player p, after p's own draw and the state-based actions that
/// follow it; not at all when p's draw step is skipped (Necropotence, Solitary Confinement), though a replaced draw (a
/// dredge, Uba Mask) is still a draw step. The trigger goes through the trigger window, and its draw is an ordinary one
/// for the controller (Sheoldred, Notion Thief, Narset ...). A Theorist that has lost its abilities does not trigger.
pub fn theorist_draws(g: &mut Game, p: PlayerId) -> Res {
    let ts: Vec<(PlayerId, PermId)> = g
        .players
        .iter()
        .filter(|q| q.alive && q.id != p)
        .flat_map(|q| q.perms.iter().map(move |&m| (q.id, m)))
        .filter(|&(_, m)| theorist_active(g, m) && !g.theorist_drawn.contains(&m))
        .collect();
    let mut drew = false;
    for (q, m) in ts {
        if g.over || !g.player(p).alive {
            break;
        }
        if g.player(q).alive && g.player(q).perms.contains(&m) && theorist_active(g, m) {
            if !trigger_window(g, q, Some(m), "draw a card", Some(2.0))? {
                g.theorist_drawn.push(m);
                continue; // the trigger was countered
            }
            crate::glog!(g, "    {}: {} draws a card", THEORIST, player_name(g, q));
            draw(g, q, 1, false)?;
            g.theorist_drawn.push(m); // (after the draw: a question asked while it is made counts it)
            drew = true;
        }
    }
    if drew {
        check_state(g)?; // a controller with an empty library loses now, as after any draw
    }
    Ok(())
}

/// a Theorist on the battlefield, phased in, with its abilities
fn theorist_active(g: &Game, m: PermId) -> bool {
    let x = g.perm(m);
    x.on_bf && !x.phased && !x.neutered && &*x.name == THEORIST
}

fn theorist_plus(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    let spec = Tokens { color: Some(Colors::from_letters("U")), types: vec!["illusion"], ..Tokens::new(1, 1) };
    make_tokens(g, p, spec)?;
    Ok(())
}

/// the artifacts and creatures of opponent q (lands included: an artifact land lives in `lands`, not `perms`) that
/// p's Theorist (`src`, a blue source) may target: not phased out, no shroud, no hexproof, no protection from blue, no
/// hexproof from blue
pub fn theorist_cands(g: &Game, p: PlayerId, src: PermId, q: PlayerId) -> Vec<PermId> {
    let cols = crate::engine::values::colors_of(g, src);
    let pl = g.player(q);
    pl.perms
        .iter()
        .chain(pl.lands.iter().filter(|l| !pl.perms.contains(l)))
        .copied()
        .filter(|&m| theorist_legal(g, p, cols, m))
        .collect()
}

/// may a blue-ish source (colours `cols`) of p's target the artifact or creature m now
pub fn theorist_legal(g: &Game, p: PlayerId, cols: Colors, m: PermId) -> bool {
    (g.is_creature(m) || crate::engine::values::is_artifact_perm(g, m))
        && super::vondam_elspeth::may_target(g, p, m)
        && !protected_from(g, m, cols)
        && !super::tymna_cards::hexproof_from(g, m, cols)
}

/// -2: for each opponent, the artifact or creature that player controls worth the most (up to one, if it is worth a
/// bounce at all)
fn theorist_targets(g: &Game, p: PlayerId, src: PermId) -> Vec<PermId> {
    let opps: Vec<PlayerId> = g.opps(p).collect();
    let mut ranked: Vec<(PermId, usize)> = opps
        .iter()
        .enumerate()
        .flat_map(|(i, &q)| theorist_cands(g, p, src, q).into_iter().map(move |m| (m, i)))
        .filter(|&(m, _)| pval(g, m) >= 2.0)
        .collect();
    ranked.sort_by(|a, b| pval(g, b.0).total_cmp(&pval(g, a.0)));
    // one ability: only targets whose wards are paid together (CR 702.21a)
    crate::engine::ward::ward_picks(g, p, &ranked, &vec![1; opps.len()])
}

fn theorist_bounce_val(g: &Game, p: PlayerId, src: PermId) -> Option<f64> {
    let big: Vec<f64> = theorist_targets(g, p, src).into_iter().map(|m| pval(g, m)).filter(|&v| v >= 4.0).collect();
    (!big.is_empty()).then(|| big.iter().map(|v| v - 2.0).psum())
}

/// -2: "For each opponent, return up to one target artifact or creature that player controls." The targets are chosen
/// as it is activated (`walker_aim`, one for each opponent, numbered by that player), and only those still legal are
/// returned
fn theorist_bounce(g: &mut Game, p: PlayerId, src: PermId) -> Res {
    let cols = crate::engine::values::colors_of(g, src);
    let ts: Vec<PermId> = aimed_perms(g, p, |g| theorist_targets(g, p, src))
        .into_iter()
        .filter(|&t| {
            let same = aim_number(g, t).is_none_or(|k| k == i32::from(g.perm(t).owner.0));
            same && theorist_legal(g, p, cols, t)
        })
        .collect();
    crate::engine::damage::targeted(g, p, &ts, |g| {
        for &t in &ts {
            if g.perm(t).on_bf {
                apply_removal(g, Some(p), t, "bounce", None)?;
            }
        }
        Ok(())
    })
}

/// the creatures p controls on the battlefield, phased in, creature lands (animated lands live in `lands`) included
pub fn theorist_creatures(g: &Game, p: PlayerId) -> Vec<PermId> {
    let pl = g.player(p);
    pl.perms
        .iter()
        .chain(pl.lands.iter().filter(|l| !pl.perms.contains(l)))
        .copied()
        .filter(|&m| g.perm(m).on_bf && !g.perm(m).phased && g.is_creature(m))
        .collect()
}

/// -6: draw three, then X +1/+1 counters on each creature you control, X = the cards in your hand
fn theorist_ult_val(g: &Game, p: PlayerId, _src: PermId) -> Option<f64> {
    let n = theorist_creatures(g, p).len();
    (n >= 2).then(|| 4.0 + n.min(6) as f64)
}

fn theorist_ult(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    draw(g, p, 3, false)?;
    let x = crate::engine::values::hand_count(g, p) as i32;
    crate::glog!(g, "    {}: {} puts {} +1/+1 counters on each creature", THEORIST, player_name(g, p), x);
    for m in theorist_creatures(g, p) {
        if g.perm(m).on_bf {
            repl::put_counters(g, p, m, x);
        }
    }
    Ok(())
}

static THEORIST_AB: [WalkerAb; 3] = [
    WalkerAb { delta: 1, label: "an Illusion", val: always_3, eff: theorist_plus },
    WalkerAb {
        delta: -2,
        label: "bounce an artifact or creature each",
        val: theorist_bounce_val,
        eff: theorist_bounce,
    },
    WalkerAb { delta: -6, label: "draw three, counters", val: theorist_ult_val, eff: theorist_ult },
];

// ---- Teferi, Hero of Dominaria (Approximate: +1 draws and untaps two lands; -3 tucks a threat)
pub fn teferi_plus(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    draw(g, p, 1, false)?;
    for l in g.player(p).lands.iter().copied().take(2).collect::<Vec<_>>() {
        g.perm_mut(l).tapped = false;
    }
    Ok(())
}

pub fn teferi_minus_val(g: &Game, p: PlayerId, _src: PermId) -> Option<f64> {
    best_opp_nonland(g, p, |_| true).map(|t| pval(g, t)).filter(|&v| v >= 5.0).map(|v| v - 2.5)
}

pub fn teferi_minus(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    for t in aimed_perms(g, p, |g| best_opp_nonland(g, p, |_| true).into_iter().collect()) {
        apply_removal(g, Some(p), t, "tuck", None)?;
    }
    Ok(())
}

/// rules.ult('Teferi, Hero of Dominaria', -8, 'emblem'): rules.give_emblem(p, 'teferi') (whenever you draw, exile an
/// opposing permanent: rules.emblem_draw). rules.py appends it to common's list.
pub fn teferi_ult(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    let e = &mut g.player_mut(p).emblems;
    if !e.contains(&"teferi") {
        e.push("teferi");
    }
    Ok(())
}

static TEFERI: [WalkerAb; 3] = [
    WalkerAb { delta: 1, label: "draw, untap two lands", val: always_3, eff: teferi_plus },
    WalkerAb { delta: -3, label: "tuck a threat", val: teferi_minus_val, eff: teferi_minus },
    WalkerAb { delta: -8, label: "emblem", val: always_10, eff: teferi_ult },
];

// ---- Liliana, Death's Majesty (Full)
fn lili_plus(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    let spec = Tokens { color: Some(Colors::from_letters("B")), types: vec!["zombie"], ..Tokens::new(1, 2) };
    make_tokens(g, p, spec)?;
    mill(g, p, 2)
}

fn lili_minus_val(g: &Game, p: PlayerId, _src: PermId) -> Option<f64> {
    let gy = &g.player(p).gy;
    if !gy.iter().any(|&c| g.db.get(c).creature && bomb_or_pow(g.db.get(c)) >= 4) {
        return None;
    }
    gy.iter().filter(|&&c| g.db.get(c).creature).map(|&c| bomb_or_pow(g.db.get(c))).max().map(|v| v as f64 - 1.0)
}

fn lili_minus(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    let picks = aimed_cards(g, p, |g| walker_card_picks(g, p, "Liliana, Death's Majesty", 1));
    if let Some(&c) = picks.first() {
        remove_first(&mut g.player_mut(p).gy, c);
        let n = enter(g, p, c, Enter::default())?;
        g.perm_mut(n).ttypes = vec!["zombie"];
    }
    Ok(())
}

fn lili_ult_val(g: &Game, p: PlayerId, _src: PermId) -> Option<f64> {
    let n = g.opps(p).flat_map(|q| g.player(q).perms.iter()).filter(|&&m| g.is_creature(m)).count();
    if n >= 4 { Some(8.0) } else { None }
}

fn lili_ult(g: &mut Game, _p: PlayerId, _src: PermId) -> Res {
    for q in 0..g.players.len() {
        for m in g.players[q].perms.clone() {
            if g.is_creature(m) && !has_type(g, m, "zombie") {
                die(g, m, "destroy")?;
            }
        }
    }
    Ok(())
}

static LILIANA: [WalkerAb; 3] = [
    WalkerAb { delta: 1, label: "Zombie, mill two", val: always_2_5, eff: lili_plus },
    WalkerAb { delta: -3, label: "reanimate", val: lili_minus_val, eff: lili_minus },
    WalkerAb { delta: -7, label: "destroy non-Zombies", val: lili_ult_val, eff: lili_ult },
];

// ---- Narset, Parter of Veils (Full: static: each opponent can't draw more than one card each turn (engine.draw,
// tag narset); -2: the best noncreature, nonland card of the top four)
fn narset_val(g: &Game, p: PlayerId, _src: PermId) -> Option<f64> {
    crate::ai::guards::may_draw_keeping(g, p, 1, 4).then_some(2.5)
}

/// common.narset_dig: -2: look at the top four; a noncreature, nonland card into your hand (the AI's best); the rest
/// on the bottom in a random order
pub fn narset_dig(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    let mut top = vec![];
    for _ in 0..g.player(p).library.len().min(4) {
        top.push(g.player_mut(p).library.pop().unwrap());
    }
    let ok: Vec<usize> = (0..top.len()).filter(|&i| noncre(g.db.get(top[i]))).collect();
    let pick = if human_of(g, p).is_some() && !ok.is_empty() {
        let names: Vec<String> = top.iter().map(|&c| g.db.get(c).name.to_string()).collect();
        let labels: Vec<String> = ok.iter().map(|&i| g.db.get(top[i]).name.to_string()).collect();
        choices::choose(
            g,
            p,
            "choose",
            &format!("Narset: take a noncreature, nonland card? (top four: {})", names.join(", ")),
            &labels,
            Some("take nothing"),
            None,
        )?
        .map(|k| ok[k])
    } else if human_of(g, p).is_some() {
        None
    } else {
        max_by(&ok, |i| card_worth(g, p, top[i], false))
    };
    let mut rest: Vec<CardId> = (0..top.len()).filter(|&i| Some(i) != pick).map(|i| top[i]).collect();
    g.rng.shuffle(&mut rest);
    for c in rest {
        g.player_mut(p).library.insert(0, c);
    }
    if let Some(i) = pick {
        let pl = g.player_mut(p);
        pl.hand.push(top[i]);
        pl.seen.insert(top[i]);
    }
    crate::glog!(g, "    Narset: {} takes {}", player_name(g, p), if pick.is_some() { "a card" } else { "nothing" });
    Ok(())
}

static NARSET: [WalkerAb; 1] =
    [WalkerAb { delta: -2, label: "dig for a noncreature, nonland card", val: narset_val, eff: narset_dig }];

// ======================================================== proliferate
/// the Vivid lands (lands.py: they enter with two charge counters, `DataKey::Charge`, 2 when unset)
pub(crate) const VIVID: [&str; 5] = ["Vivid Creek", "Vivid Grove", "Vivid Marsh", "Vivid Meadow", "Vivid Crag"];

/// common.proliferate: each permanent / player with counters gets one more of each kind it has (you choose: your
/// +1/+1, loyalty and other counters, opponents' -1/-1 and poison); an Orc Army is a permanent like any other.
///
/// Bug fix (phase 6): Python also adds to `m.data['counters']`, which nothing writes, so the counters the engine
/// keeps elsewhere were never proliferated. Here proliferate also adds: a poison counter to each opponent who has
/// any (not under Melira), a charge counter to your Vivid lands with one left, a +1/+1 counter to your creature lands'
/// kept counters (Raging Ravine), your Incubator token's counters and The Ozolith's counters.
pub fn proliferate(g: &mut Game, p: PlayerId, times: u32) -> Res {
    let extra = if g.hooks.is_empty() {
        0
    } else {
        hooked(g, Event::ProliferateExtra).iter().map(|(src, imp)| (imp.proliferate_extra.unwrap())(g, *src, p)).sum()
    };
    let times = times as i32 * (1 + extra); // Tekuthal
    for _ in 0..times.max(0) {
        if crate::human::is_human(g, p) {
            // a person chooses what to proliferate (rule 701.27): `human::proliferate`
            crate::human::proliferate::once(g, p)?;
            if g.over || !g.player(p).alive {
                return Ok(());
            }
            if g.dsl_on {
                crate::dsl::fire(g, "proliferate", crate::dsl::Fired { player: Some(p), ..Default::default() })?;
            }
            crate::impls::card_models2::voidwing_return(g, p)?;
            continue;
        }
        let mut sagas = vec![];
        for m in g.player(p).perms.clone() {
            let x = g.perm(m);
            if x.phased {
                continue;
            }
            if x.plus > 0 {
                repl::put_counters(g, p, m, 1); // the counters step: Doubling Season, Hardened Scales, Vorinclex
            }
            // --- card-models-3: charge counters on a nonland permanent (Astral Cornucopia, Otherworld Atlas)
            let charge = g.perm(m).data.int(DataKey::Charge);
            if charge > 0 {
                let k = repl::counters(g, p, On::Perm(m), Ctr::Other, 1, Path::ALL) as i64;
                g.perm_mut(m).data.set(DataKey::Charge, Val::Int(charge + k));
            }
            if card_is(g, m, Types::PLANESWALKER)
                && let Some(l) = g.perm(m).loyalty
            {
                g.perm_mut(m).loyalty = Some(l + repl::counters(g, p, On::Perm(m), Ctr::Loyalty, 1, Path::ALL));
            }
            if g.perm(m).data.get(DataKey::Lore).is_some()
                && let Some(saga) = g.perm(m).cd.and_then(|c| g.registry.get(c)).and_then(|i| i.saga)
                && (saga.0)(g, p, m)
            {
                sagas.push((m, saga.1));
            }
        }
        // the fix: the other counters the engine keeps for permanents (lands, the Incubator, The Ozolith)
        for l in g.player(p).lands.clone() {
            // a +1/+1 counter on a land (a creature land is in `perms` too and has had its own above)
            if g.perm(l).plus > 0 && !g.perm(l).phased && !g.player(p).perms.contains(&l) {
                repl::put_counters(g, p, l, 1);
            }
            let d = &g.perm(l).data;
            let charge = d.get(DataKey::Charge).map(Val::int);
            let kept = d.int(DataKey::Counters);
            let k = repl::counters(g, p, On::Perm(l), Ctr::Other, 1, Path::ALL) as i64; // Solemnity, Doubling Season
            if VIVID.contains(&&*g.db.get(g.perm(l).card()).name) && charge.unwrap_or(2) > 0 {
                g.perm_mut(l).data.set(DataKey::Charge, Val::Int(charge.unwrap_or(2) + k));
            }
            if kept > 0 {
                g.perm_mut(l).data.set(DataKey::Counters, Val::Int(kept + k));
            }
        }
        let k = repl::counters(g, p, On::Kept(p), Ctr::Other, 1, Path::ALL); // the Incubator, The Ozolith
        let pl = g.player_mut(p);
        if pl.incubator > 0 {
            pl.incubator += k;
        }
        if pl.ozolith_counters > 0 {
            pl.ozolith_counters += k;
        }
        for (m, add_lore) in sagas {
            // a lore counter: that chapter triggers (Summon: Bahamut)
            if on(g, m, p) {
                add_lore(g, p, m)?;
            }
            if g.over || !g.player(p).alive {
                return Ok(());
            }
        }
        let mut poisoned = false;
        let mut shrunk = vec![];
        for q in opps(g, p) {
            for m in g.player(q).perms.clone() {
                if g.is_creature(m) && g.perm(m).plus < 0 {
                    // the counters step: Solemnity, Melira, the controller's doublers, Vorinclex
                    if repl::put_counters(g, p, m, -1) == 0 {
                        continue;
                    }
                    shrunk.push(m);
                }
            }
            // the fix: opponents' poison counters
            if g.player(q).poison > 0 {
                poisoned |= repl::give_poison(g, p, q, 1, Path::POISON) > 0; // Melira, Vorinclex
            }
        }
        crate::engine::life::die_without_toughness(g, &shrunk)?; // all the counters first, then the deaths together
        if poisoned {
            check_state(g)?;
        }
        // compiled "whenever you proliferate" triggers (Ezuri draws, Voidwing Hybrid returns)
        if g.dsl_on {
            crate::dsl::fire(g, "proliferate", crate::dsl::Fired { player: Some(p), ..Default::default() })?;
        }
        crate::impls::card_models2::voidwing_return(g, p)?; // --- card-models-2: from the graveyard
    }
    // what the counters triggered (Wildwood Scourge) goes on the stack at the end of the proliferate, at top level
    if g.resolving == 0 && !g.trig_queue.is_empty() && !g.over {
        crate::engine::stack::flush_triggers(g)?;
    }
    Ok(())
}

// ======================================================== mana: Cradle, Nykthos, Coffers, Circle of Dreams, Marwyn
fn creature_count(g: &Game, p: PlayerId) -> u32 {
    g.player(p).perms.iter().filter(|&&m| g.is_creature(m) && !g.perm(m).phased).count() as u32
}

/// Gaea's Cradle (Full): G for each creature you control
fn cradle(g: &Game, p: PlayerId, _l: PermId) -> u32 {
    creature_count(g, p)
}

/// Circle of Dreams Druid (Full): G for each creature you control
fn circle(g: &Game, p: PlayerId, _m: PermId) -> u32 {
    creature_count(g, p)
}

fn is_swamp(g: &Game, l: PermId) -> bool {
    crate::engine::chars::land_types(g, l).has('B') // Blood Moon, Urborg: layer 4
}

/// Marwyn, the Nurturer: G equal to its power
fn marwyn(g: &Game, _p: PlayerId, m: PermId) -> u32 {
    epow(g, m).max(1) as u32
}

/// Crypt Ghast (Partial: extort is partials'): Swamps tap for an extra B
fn ghast(g: &Game, src: Src, p: PlayerId, l: PermId) -> (i32, Option<char>) {
    ((p == owner(g, src) && is_swamp(g, l)) as i32, Some('B')) // "add an additional {B}"
}

/// Collector Ouphe (Approximate): artifact mana (rocks, Treasures) is off for everyone; other artifact abilities
/// still work
fn ouphe(_g: &Game, _src: Src, _p: PlayerId) -> i32 {
    1
}

// ======================================================== stax: cost increases, spell limits, locks
/// common._tax_spell's table: (name, amount, which spells, opponents only, only during its controller's turn)
const TAX_SPELL: [(&str, i32, fn(&CardDef) -> bool, bool, bool); 8] = [
    // Full: first strike; noncreature spells cost {1} more (yours too)
    ("Thalia, Guardian of Thraben", 1, noncre, false, false),
    ("Sphere of Resistance", 1, |_| true, false, false),
    ("Thorn of Amethyst", 1, noncre, false, false),
    ("Glowrider", 1, noncre, false, false),
    ("Vryn Wingmare", 1, noncre, false, false),
    // Approximate: spells cost {1} more on your turn (abilities and afterlife not modeled)
    ("Tithe Taker", 1, |_| true, true, true),
    // Approximate: opponents' artifacts and enchantments cost {2} more; the sacrifice ability is not used
    ("Aura of Silence", 2, |c| c.types.has(Types::ARTIFACT) || c.types.has(Types::ENCHANTMENT), true, false),
    // Approximate: opponents' artifact, instant and sorcery spells cost {1} more; loyalty abilities unused
    ("Dovin, Hand of Control", 1, |c| c.types.has(Types::ARTIFACT) || c.instant || c.sorcery, true, false),
];

/// common._tax_spell's cost hook (for every card in TAX_SPELL; rules.py registers Dovin's again)
pub fn tax_spell(g: &Game, src: Src, caster: PlayerId, c: CardId) -> i32 {
    let Some(&(_, amount, pred, opponents, own_turn)) = TAX_SPELL.iter().find(|x| x.0 == card_name(g, src)) else {
        return 0;
    };
    let o = owner(g, src);
    if opponents && caster == o {
        return 0;
    }
    if own_turn && g.active != Some(o) {
        return 0;
    }
    if pred(g.db.get(c)) { amount } else { 0 }
}

/// Trinisphere (Full): while it is untapped, every spell costs at least three
fn trinisphere(g: &Game, src: Src, _caster: PlayerId, c: CardId) -> i32 {
    if !g.db.get(c).land && !g.perm(src).tapped { 3 } else { 0 }
}

/// Grand Arbiter Augustin IV (Full): your white and blue spells cost {1} less each; opponents' spells cost {1} more
fn gaa(g: &Game, src: Src, caster: PlayerId, c: CardId) -> i32 {
    if caster == owner(g, src) {
        let cols = g.db.get(c).colors;
        return -(cols.has('W') as i32 + cols.has('U') as i32);
    }
    1
}

/// common._limit's table: each player can't cast more than n spells matching pred each turn
const LIMITS: [(&str, i32, fn(&CardDef) -> bool); 5] = [
    ("Eidolon of Rhetoric", 1, |_| true), // --- Tiers 4/5 (heliod-zur)
    ("Rule of Law", 1, |_| true),
    ("Deafening Silence", 1, noncre),
    ("Ethersworn Canonist", 1, |c| !c.types.has(Types::ARTIFACT)),
    // Approximate: one spell per turn; opponents' nonbasic lands entering tapped is ignored
    ("Archon of Emeria", 1, |_| true),
];

/// common._limit's can_cast hook
fn limit(g: &Game, src: Src, caster: PlayerId, c: CardId, _zone: Sym) -> bool {
    let Some(&(_, n, pred)) = LIMITS.iter().find(|x| x.0 == card_name(g, src)) else { return true };
    if !pred(g.db.get(c)) {
        return true;
    }
    casts_matching(g, caster, pred) < n
}

/// Drannith Magistrate (Full): opponents can't cast from anywhere but their hand
fn drannith(g: &Game, src: Src, caster: PlayerId, _c: CardId, zone: Sym) -> bool {
    caster == owner(g, src) || zone == "hand"
}

/// Grand Abolisher: opponents can't cast spells on your turn (their abilities are locked by rules::ability_locked)
fn abolisher(g: &Game, src: Src, caster: PlayerId, _c: CardId, _zone: Sym) -> bool {
    caster == owner(g, src) || g.active != Some(owner(g, src))
}

/// Lavinia, Azorius Renegade: opponents can't cast noncreature spells above their land count. (A spell cast for no
/// mana is countered, `lavinia_counter`; the AI also never casts a free spell it can't pay for, `lavinia_free_off`.)
fn lavinia(g: &Game, src: Src, caster: PlayerId, c: CardId, _zone: Sym) -> bool {
    let d = g.db.get(c);
    caster == owner(g, src) || d.creature || crate::engine::cast::spell_mv(g, c) as usize <= crate::impls::lands::count(g, caster)
}

/// the AI casts no spell with a free cost whose mana cost it can't pay past an opponent's Lavinia (it would be
/// countered; a person may try). Asked before the payment only (`cast::cast_allowed`): afterwards the mana that paid is gone
pub fn lavinia_free_off(g: &Game, p: PlayerId, c: CardId) -> bool {
    let d = g.db.get(c);
    !crate::human::is_human(g, p)
        && d.tag(Tag::Free)
        && !d.creature
        && !g.hooks.is_empty()
        && crate::engine::hooks::hooked(g, Event::CanCast)
            .iter()
            .any(|(src, _)| owner(g, *src) != p && name_of(g, *src) == "Lavinia, Azorius Renegade")
        && !can_pay(g, p, d.generic, &d.pips, false)
}

/// "Whenever an opponent casts a spell, if no mana was spent to cast it, counter that spell."
fn lavinia_counter(g: &Game, src: Src, caster: PlayerId, c: CardId, ctx: &Ctx) -> bool {
    let x = g.perm(src);
    x.on_bf && !x.phased && !x.neutered && caster != x.owner && !g.db.get(c).land && ctx.mana_spent == 0
}

/// `turn::land_put_in` (the one way an effect puts a land in: its own enters-tapped rule, enters abilities, landfall),
/// then a fetch land's crack as `turn::land_arrives` does it (a person activates theirs themselves)
pub fn put_land(g: &mut Game, p: PlayerId, c: CardId) -> Res<PermId> {
    let l = crate::engine::turn::land_put_in(g, p, c, Default::default())?;
    if !crate::human::is_human(g, p)
        && !crate::engine::mana::moon_land(g, l)
        && g.db.get(c).tags.has(Tag::F)
        && g.player(p).lands.last() == Some(&l)
        && !crate::impls::titania::hold_fetch(g, p)
    {
        crate::engine::turn::crack_fetch(g, p, l)?;
    }
    Ok(l)
}

/// Thalia, Heretic Cathar: creatures your opponents control enter tapped (the `enters_tapped` replacement; their nonbasic
/// lands are handled in engine/turn.rs)
fn thalia_hc(g: &Game, src: Src, p: PlayerId, m: Option<PermId>) -> bool {
    p != owner(g, src) && m.is_some_and(|m| m != src && g.is_creature(m))
}

// ======================================================== staples: Walking Ballista, tutors, Solitude, Magus
/// pings X/1 creatures or lethal players (infinite-mana kills are in the combo framework)
fn ballista_ping(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let plus = g.perm(src).plus;
    if plus <= 0 || post.is_none() {
        return Ok(vec![]);
    }
    let os = opps(g, p);
    let aimed = |q: PlayerId| crate::engine::values::may_target_player(g, p, q, crate::cards::Colors::NONE);
    let lethal = os.iter().copied().find(|&q| crate::engine::life::damage_kills(g, Some(p), None, q, plus) && aimed(q));

    let tg = os.iter().flat_map(|&q| g.player(q).perms.iter().copied()).find(|&m| {
        let v = pval(g, m);
        g.is_creature(m) && etgh(g, m) <= 1 && !untargetable(g, m) && v >= 2.5
    });
    if lethal.is_none() && tg.is_none() {
        return Ok(vec![]);
    }
    // the targets as the option was made: (lethal player + 1) in the low byte, the creature + 1 above it
    let arg = lethal.map_or(0, |q| q.0 as i64 + 1) | (tg.map_or(0, |m| m.0 as i64 + 1) << 8);
    let u = if lethal.is_some() { 8.0 } else { 2.0 };
    Ok(vec![opt_ability(u, "Walking Ballista ping".into(), src, ballista_go, arg)])
}

fn ballista_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let lethal = match arg & 0xff {
        0 => None,
        q => Some(PlayerId((q - 1) as u8)),
    };
    let tg = match arg >> 8 {
        0 => None,
        m => Some(PermId((m - 1) as u32)),
    };
    // the ping's one target, a player or a creature, still to be targeted as it is activated
    let colorless = crate::cards::Colors::NONE;
    let lethal = lethal.filter(|&q| crate::engine::values::may_target_player(g, p, q, colorless));
    let tg = tg.filter(|&m| crate::engine::values::may_target(g, p, colorless, m));
    let Some(t) = lethal.map(Target::Player).or(tg.map(Target::Perm)) else { return Ok(false) };
    if g.perm(src).plus <= 0 {
        return Ok(false);
    }
    let ll = crate::engine::life::has_lifelink(g, src); // last known information, if it dies with its last counter
    g.perm_mut(src).plus -= 1;
    if etgh(g, src) <= 0 {
        die(g, src, "sba")?; // 0/0: it dies before anyone has priority; the ping still resolves
    }
    let imp = if lethal.is_some() { 8.0 } else { 3.0 };
    let any = crate::engine::stack::any_target();
    crate::engine::stack::ability_run_at(g, p, Some(src), None, "1 damage", Some(imp), &[t], any, |g, ts, _| {
        for &t in ts {
            let dealt = match t {
                Target::Player(q) => crate::engine::life::lose_life_dealt(g, q, 1, Some(p), "triggers", None)?,
                Target::Perm(m) => crate::engine::life::removal_damage(g, p, Some(src), m, 1, None)?,
            };
            crate::engine::life::lifelink(g, src, ll, dealt)?;
        }
        Ok(())
    })?;
    // state-based actions before anyone activates anything more: a player with no life or ten poison has lost
    crate::engine::life::check_state(g)?;
    Ok(true)
}

/// common._ballista_prio: cast for value with four or more mana; a deck with the Scepter / Power Artifact combo keeps
/// it as the kill
fn ballista_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    let mana = total_mana_spell(g, p, _c, false);
    if mana < 4 {
        return 0;
    }
    let pl = g.player(p);
    let combo = ["Isochron Scepter", "Power Artifact", "Rings of Brighthearth"];
    let has = pl.library.iter().chain(&pl.hand).any(|&c| combo.contains(&&*g.db.get(c).name))
        || pl.perms.iter().any(|&m| combo.contains(&card_name(g, m)));
    if has && mana < 8 {
        return 0;
    }
    45
}

/// common._tutor_etb: a creature tutor's enter trigger (Spellseeker, Recruiter of the Guard, Goblin Matron; t5.py
/// registers Trophy Mage and Tribute Mage with it): t1.tutor_named with the card's TUTOR_PRED
pub fn tutor_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let Some(pred) = tutor_pred(card_name(g, src)) else { return Ok(()) };
    if m == src && trigger_window(g, owner(g, src), Some(src), "search for a card", None)? {
        let by = card_name(g, src).to_string();
        super::t1::tutor_named(g, owner(g, src), &|g, c| pred(g.db.get(c)), 1, "hand", &by)?;
    }
    Ok(())
}

/// Solitude: exiles another creature on entry, and its controller gains life equal to its power (rules2.py's evoke is
/// its hand option). A person picks "up to one other target creature" (any controller, their own included); the AI takes
/// the best opposing creature worth 2 or more.
fn solitude(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = owner(g, src);
    // a creature whose ward o cannot pay is no target
    let ai_pick = |g: &Game| {
        let t = best_opp_creature(g, o, |m| crate::engine::ward::ward_affordable(g, o, m, 0, ""));
        t.filter(|&t| pval(g, t) >= 2.0)
    };
    if !crate::human::is_human(g, o) && ai_pick(g).is_none() {
        return Ok(());
    }
    let cands = |g: &Game| -> Vec<Tgt> {
        let others = super::yoshimaru_p7::targets_from(g, o, src, |g, x| x != src && g.is_creature(x));
        others.into_iter().map(Tgt::Perm).collect()
    };
    let legal = |g: &Game, t: Tgt| cands(g).contains(&t);
    let slot = Slot::up_to(1, "Solitude: exile up to one other creature?", &cands, &legal);
    let ai = |g: &Game| Some(ai_pick(g).map_or_else(TrigChoice::none, |t| TrigChoice::of(Tgt::Perm(t))));
    let spec = Spec::single(&slot);
    let Some(ch) = target_window(g, o, Some(src), "exile a creature", Some(6.0), &spec, &ai)? else { return Ok(()) };
    if let Some(t) = ch.perm(0) {
        solitude_exile(g, src, o, t)?;
    }
    Ok(())
}

/// Solitude (`src`, o's) exiles t; if it is gone, its controller gains life equal to its power (as it was)
fn solitude_exile(g: &mut Game, src: PermId, o: PlayerId, t: PermId) -> Res {
    if !g.perm(t).on_bf {
        return Ok(());
    }
    let (who, power) = (g.perm(t).owner, epow(g, t));
    let cd = g.perm(src).cd;
    super::yoshimaru_p7::exile_target(g, o, t, cd)?;
    if !g.perm(t).on_bf {
        gain(g, who, power)?; // Oracle: "That creature's controller gains life equal to its power."
    }
    Ok(())
}

/// Magus of the Moon (Full): nonbasic lands tap for R (engine mana check)
fn magus(_g: &Game, _src: Src) -> bool {
    true
}

/// Mycosynth Lattice: "All permanents are artifacts in addition to their other types" (`chars::card_types`). The lock it
/// makes with Karn is `t5::karn_lattice`
fn lattice(_g: &Game, _src: Src) -> bool {
    true
}

/// when the AI casts Lattice: what JD plays it for. With Karn, the Great Creator out it locks; with Vandalblast in hand
/// the overload then takes every permanent the opponents have, lands too; with single artifact removal in hand any
/// permanent becomes a target of it. Else it waits (its "mana of any colour" is not modelled)
fn lattice_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    let pl = g.player(p);
    if pl.perms.iter().any(|&m| card_name(g, m) == "Karn, the Great Creator") {
        return 75;
    }
    let has = |f: &dyn Fn(&crate::cards::CardDef) -> bool| pl.hand.iter().any(|&c| f(g.db.get(c)));
    if has(&|d| d.tags.str(Tag::Wipe) == Some("vandal")) {
        return 55;
    }
    if pl.hand.iter().any(|&c| removes_artifacts(g, c)) {
        return 35;
    }
    0
}

/// can c's removal take an artifact and not just any permanent, so that an artificial one (Mycosynth Lattice) gains it
/// a target: by its tags, a mode of its card code (Abrade, Casualties of War, Decimate) or a target of its compiled text
/// (Exorcise, Make Your Move)
fn removes_artifacts(g: &Game, c: CardId) -> bool {
    let d = g.db.get(c);
    let tagged = d.tags.has(Tag::Alsoart)
        || d.tags.has(Tag::Rem)
            && matches!(d.tags.str(Tag::Tgt), Some("a" | "ae" | "ac" | "cae" | "cap" | "fa" | "fae"));
    let names = |f: &crate::dsl::model::Filter| f.kind.as_deref() == Some("artifact");
    let takes = |s: &crate::dsl::Slot| {
        let filter = s.perms.as_ref().and_then(|x| x.filter.as_ref());
        filter.is_some_and(|f| names(f) || f.any_of.iter().flatten().any(names))
    };
    tagged
        || crate::impls::slotted::takes_artifacts(g, c)
        || crate::dsl::spell_slots(g, c, None).iter().any(takes)
        || (0..6).any(|mode| crate::dsl::spell_slots(g, c, Some(&[mode])).iter().any(takes))
}

/// cardimpl.blood_moon: a Blood Moon effect is on (`bool(list(hooked(g, 'blood_moon')))`)
pub fn blood_moon(g: &Game) -> bool {
    crate::engine::hooks::hooked_iter(g, Event::BloodMoon).next().is_some()
}

/// common.blood_moon_active
pub fn blood_moon_active(g: &Game) -> bool {
    g.players
        .iter()
        .filter(|q| q.alive)
        .any(|q| q.perms.iter().any(|&m| card_name(g, m) == "Magus of the Moon" && !g.perm(m).phased))
}

/// Ajani's Chosen (Approximate): a 2/2 Cat per enchantment entering; the Aura move is not used
fn ajani_chosen(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let o = owner(g, src);
    if owner(g, m) == o
        && card_is(g, m, Types::ENCHANTMENT)
        && trigger_window(g, o, Some(src), "create a 2/2 Cat", None)?
    {
        let spec = Tokens { color: Some(Colors::from_letters("W")), types: vec!["cat"], ..Tokens::new(1, 2) };
        make_tokens(g, o, spec)?;
    }
    Ok(())
}

// ======================================================== Urza's Saga (land)
/// LAND_ETB: lore counter I
fn saga_etb(g: &mut Game, p: PlayerId, l: PermId) -> Res {
    g.player_mut(p).sagas.push((l, 1));
    Ok(())
}

/// Urza's Saga III: "an artifact card with mana cost {0} or {1}". The cost itself, not the mana value: {W} is not {1}
fn saga_finds(g: &Game, c: CardId) -> bool {
    let d = g.db.get(c);
    d.types.has(Types::ARTIFACT)
        && !d.land
        && d.cmc <= 1
        && d.pips.is_empty()
        && d.phyrexian.is_empty()
        && d.hybrid.is_empty()
        && !d.tag(Tag::X)
}

/// common._saga_construct: {2}, {T}: a 0/0 Construct that gets +1/+1 for each artifact you control. The {2} comes
/// from other sources (the Saga taps as part of the cost). Made when it would be at least a 3/3, or when the mana
/// would go unused anyway (nothing castable in hand needs it)
fn saga_construct(g: &mut Game, p: PlayerId, l: PermId) -> Res {
    if g.perm(l).tapped || !g.player(p).lands.contains(&l) {
        return Ok(());
    }
    g.perm_mut(l).tapped = true; // the Saga taps as part of the cost: it can't pay its own {2}
    if !can_pay(g, p, 2, "", false) {
        g.perm_mut(l).tapped = false;
        return Ok(());
    }
    let arts = construct_arts(g, p);
    let avail = total_mana(g, p, false) as i64;
    let need = g
        .player(p)
        .hand
        .iter()
        .map(|&c| g.db.get(c))
        .filter(|d| !d.land)
        .map(|d| d.generic as i64 + d.pips.chars().count() as i64)
        .filter(|&n| n <= avail)
        .max()
        .unwrap_or(0);
    if arts + 1 < 3 && avail - 2 < need {
        g.perm_mut(l).tapped = false;
        return Ok(());
    }
    if !pay(g, p, 2, "", false)?.ok() {
        g.perm_mut(l).tapped = false;
        return Ok(());
    }
    make_construct(g, p, arts)
}

/// the artifacts p controls now (a Construct made now counts itself too: +1)
pub fn construct_arts(g: &Game, p: PlayerId) -> i64 {
    i64::from(crate::engine::values::artifact_count(g, p))
}

/// the Construct token of Urza's Saga's chapter II ability, the cost already paid (by `saga_construct`, or by the
/// person's ability in `human/karn.rs`); `arts` is `construct_arts` before it
pub fn make_construct(g: &mut Game, p: PlayerId, arts: i64) -> Res {
    g.selfpt = true; // before the token exists: a 0/0 is checked at once
    let mut data = crate::state::PermData::default();
    data.set(DataKey::Construct, Val::Bool(true));
    data.set(DataKey::Artifact, Val::Bool(true));
    let spec = Tokens { tgh: Some(0), color: Some(Colors::NONE), types: vec!["construct"], data, ..Tokens::new(1, 0) };
    make_tokens(g, p, spec)?;
    crate::glog!(g, "    Urza's Saga: {} makes a Construct ({}/{})", player_name(g, p), arts + 1, arts + 1);
    Ok(())
}

/// common.saga_step: each precombat main phase a lore counter: chapter II grants the Construct ability (used that
/// turn), chapter III's search trigger can be answered with one more Construct before the Saga is sacrificed
pub fn saga_step(g: &mut Game, p: PlayerId) -> Res {
    for (l, _) in g.player(p).sagas.clone() {
        saga_lore_one(g, p, l)?;
    }
    Ok(())
}

/// one more lore counter on p's Urza's Saga `l` (the main phase's, or a person's proliferate): chapter II, chapter III
pub fn saga_lore_one(g: &mut Game, p: PlayerId, l: PermId) -> Res {
    {
        let Some(i) = g.player(p).sagas.iter().position(|x| x.0 == l) else { return Ok(()) };
        if !g.player(p).lands.contains(&l) {
            g.player_mut(p).sagas.remove(i);
            return Ok(());
        }
        let lore = g.player(p).sagas[i].1 + 1;
        g.player_mut(p).sagas[i].1 = lore;
        // a person makes the Construct themselves (the Saga's ability in `human/karn.rs`) and picks chapter III's card
        let person = crate::human::is_human(g, p);
        if lore == 2 && !person {
            saga_construct(g, p, l)?;
        }
        if lore >= 3 && person {
            // chapter III goes on the stack: the person may answer it with the Saga's own Construct ability ({2},
            // {T}: `human/karn.rs`) before it resolves; the Saga is sacrificed either way (714.4), even if it's countered
            let resolves = crate::engine::stack::trigger_window(
                g,
                p,
                Some(l),
                "chapter III: search for an artifact card with mana cost {0} or {1}",
                None,
            )? && g.player(p).lands.contains(&l);
            let got = if !resolves {
                vec![]
            } else {
                crate::human::choices::search(
                    g,
                    p,
                    &|g: &Game, c: CardId| saga_finds(g, c),
                    1,
                    "Urza's Saga: search for an artifact card with mana cost {0} or {1}",
                    true,
                )?
            };
            if let Some(&c) = got.first() {
                enter(g, p, c, Enter::default())?;
                crate::glog!(
                    g,
                    "    Urza's Saga: {} puts {} onto the battlefield",
                    player_name(g, p),
                    g.db.get(c).name
                );
            }
            if g.player(p).lands.contains(&l) {
                // (it may have left in response: bounced, destroyed)
                crate::engine::turn::remove_land(g, p, l, Some(crate::engine::zones::Zone::Gy));
            }
            if let Some(i) = g.player(p).sagas.iter().position(|x| x.0 == l) {
                g.player_mut(p).sagas.remove(i);
            }
        } else if lore >= 3 {
            saga_construct(g, p, l)?; // in response to chapter III
            let art = |g: &Game, c: CardId| saga_finds(g, c);
            let got = crate::engine::zones::search_cards(g, p, 1, "Urza's Saga", &art, &mut |g, cs| {
                if cs.is_empty() {
                    return vec![];
                }
                // the deck's wish list first (a Breach piece, a combo part)
                let want = crate::ai::tutor_pick(g, p, "art");
                let pick = cs.iter().copied().find(|&x| Some(x) == want);
                vec![pick.unwrap_or_else(|| max_by(cs, |c| crate::ai::tutor_value(g, p, c)).unwrap())]
            })?;
            if let Some(&c) = got.first() {
                enter(g, p, c, Enter::default())?;
                crate::glog!(
                    g,
                    "    Urza's Saga: {} puts {} onto the battlefield",
                    player_name(g, p),
                    g.db.get(c).name
                );
            }
            crate::engine::turn::remove_land(g, p, l, Some(crate::engine::zones::Zone::Gy));
            if let Some(i) = g.player(p).sagas.iter().position(|x| x.0 == l) {
                g.player_mut(p).sagas.remove(i);
            }
        }
    }
    Ok(())
}

// ======================================================== Powerstone tokens, Static Net
/// common.make_powerstone: n Powerstone tokens: artifacts with "{T}: Add {C}. This mana can't be spent to cast a
/// nonartifact spell" (engine.mana_units offers it only when an artifact is being paid for)
pub fn make_powerstone(g: &mut Game, p: PlayerId, n: u32, tapped: bool) -> Res {
    let ps = g.db.id("Powerstone").expect("Powerstone: an engine-made card (cards.rs)");
    for _ in 0..n * repl::token_mult(g, p) {
        let m = enter(g, p, ps, Enter::default())?;
        let x = g.perm_mut(m);
        x.token = true;
        x.tapped = tapped;
    }
    crate::glog!(g, "    {} creates {} Powerstone token(s)", player_name(g, p), n);
    Ok(())
}

/// Static Net (Full): when it enters, you gain 2 life and create a tapped Powerstone (its exile is the ability
/// language's)
fn static_net(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let o = owner(g, src);
    if m != src || !trigger_window(g, o, Some(src), "gain 2 life; a Powerstone", None)? {
        return Ok(());
    }
    gain(g, o, 2)?;
    crate::glog!(g, "    {} gains 2 life (Static Net)", player_name(g, o));
    make_powerstone(g, o, 1, true)
}

// ======================================================== the rest of the registration
fn register_phase6(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    // staples: spells
    let c = r.card(db, "Fact or Fiction")?;
    c.resolve = Some(fof);
    c.prio = Some(prio_45);
    r.card(db, "Council's Judgment")?.resolve = Some(judgment);
    let c = r.card(db, "Sign in Blood")?;
    c.resolve = Some(sign_in_blood);
    c.prio = Some(prio_45);
    r.card(db, "Otawara, Soaring City")?.hand_options = Some(otawara);
    let c = r.card(db, "Reflector Mage")?;
    c.etb = Some(reflector);
    c.can_cast = Some(reflector_lock);
    r.card(db, "Spark Double")?.enter_copy = Some(spark_copy);
    let c = r.card(db, "Frost Titan")?;
    c.etb = Some(frost);
    c.attack = Some(frost_atk);
    let c = r.card(db, "Dream Trawler")?;
    c.attack = Some(trawler);
    c.draw = Some(trawler_draw);
    let c = r.card(db, "Ephemerate")?;
    c.rebound = Some(ephemerate_rebound);
    c.resolve = Some(ephemerate_resolve);
    r.card(db, "Heroic Intervention")?.resolve = Some(intervention);
    // graveyard hate
    let c = r.card(db, "Bojuka Bog")?;
    c.land_etb = Some(bog);
    *c = c.enter_trigger(Event::LandEtb); // "When this land enters, exile target player's graveyard"
    let c = r.card(db, "Dauthi Voidwalker")?;
    c.sba = Some(dauthi_sweep);
    c.options = Some(dauthi_play);
    for name in ["Tormod's Crypt", "Soul-Guide Lantern"] {
        let c = r.card(db, name)?;
        c.gy_hate = Some(gy_hate);
        c.options = Some(gy_hate_options);
    }
    // pillowfort
    for name in [
        "Ghostly Prison",
        "Propaganda",
        "Windborn Muse",
        "Archon of Absolution",
        "Baird, Steward of Argive",
        "Sphere of Safety",
        // "Norn's Annex": rules2.py replaces common's tax with its own (0: the {W/P} is rules2.annex_life's), so
        // common's isn't registered (MERGE: rules2's `_annex_tax` registers Norn's Annex's attack_tax)
        "Archangel of Tithes",
        "Elephant Grass",
    ] {
        r.card(db, name)?.attack_tax = Some(pillowfort_tax);
    }
    r.card(db, "Crawlspace")?.attack_cap = Some(crawlspace);
    r.card(db, "Silent Arbiter")?.attack_cap = Some(arbiter);
    r.card(db, "Elephant Grass")?.upkeep = Some(grass);
    // shroud / hexproof grants
    r.card(db, "Greater Auramancy")?.grant_kw = Some(auramancy);
    let c = r.card(db, "Sterling Grove")?;
    c.grant_kw = Some(grove_kw);
    c.options = Some(grove);
    r.card(db, "Privileged Position")?.grant_kw = Some(privileged);
    r.card(db, "Spore Frog")?.blocks = Some(spore_frog);
    // planeswalkers
    walker(r, db, "Elspeth, Sun's Champion", &ELSPETH)?;
    walker(r, db, THEORIST, &THEORIST_AB)?;
    walker(r, db, "Teferi, Hero of Dominaria", &TEFERI)?;
    walker(r, db, "Liliana, Death's Majesty", &LILIANA)?;
    walker(r, db, "Narset, Parter of Veils", &NARSET)?;
    // mana
    r.card(db, "Gaea's Cradle")?.dyn_mana_land = Some(cradle);
    r.card(db, "Circle of Dreams Druid")?.dyn_mana_perm = Some(circle);
    r.card(db, "Marwyn, the Nurturer")?.dyn_mana_perm = Some(marwyn);
    r.card(db, "Crypt Ghast")?.land_mana = Some(ghast);
    r.card(db, "Collector Ouphe")?.no_artifact_mana = Some(ouphe);
    // stax
    for (name, ..) in TAX_SPELL {
        r.card(db, name)?.cost = Some(tax_spell);
    }
    r.card(db, "Trinisphere")?.min_cost = Some(trinisphere);
    r.card(db, "Grand Arbiter Augustin IV")?.cost = Some(gaa);
    for (name, ..) in LIMITS {
        r.card(db, name)?.can_cast = Some(limit);
    }
    r.card(db, "Drannith Magistrate")?.can_cast = Some(drannith);
    r.card(db, "Grand Abolisher")?.can_cast = Some(abolisher);
    let c = r.card(db, "Lavinia, Azorius Renegade")?;
    c.can_cast = Some(lavinia);
    c.cast_counter = Some(lavinia_counter);
    let c = r.card(db, "Thalia, Heretic Cathar")?;
    c.enters_tapped = Some(thalia_hc);
    // staples
    let c = r.card(db, "Walking Ballista")?;
    c.options = Some(ballista_ping);
    c.prio = Some(ballista_prio);
    for name in ["Spellseeker", "Recruiter of the Guard", "Goblin Matron"] {
        r.card(db, name)?.etb = Some(tutor_etb);
    }
    r.card(db, "Solitude")?.etb = Some(solitude);
    r.card(db, "Magus of the Moon")?.blood_moon = Some(magus);
    let c = r.card(db, "Mycosynth Lattice")?;
    c.all_artifacts = Some(lattice);
    c.prio = Some(lattice_prio);
    r.card(db, "Ajani's Chosen")?.etb = Some(ajani_chosen);
    r.card(db, "Urza's Saga")?.land_etb = Some(saga_etb);
    r.card(db, "Static Net")?.etb = Some(static_net);
    Ok(())
}

// ======================================================== registration
fn crypt_upkeep(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p != owner(g, src) || !g.perm(src).on_bf || g.perm(src).phased {
        return Ok(());
    }
    if !trigger_window(g, p, Some(src), "flip a coin: 3 damage to you if you lose", Some(1.0))? {
        return Ok(());
    }
    if g.rng.random() < 0.5 {
        crate::glog!(g, "    Mana Crypt: loses the flip");
        lose_life(g, p, 3, Some(p), intern("other"), Some(true))?;
        check_state(g)?;
    } else {
        crate::glog!(g, "    Mana Crypt: wins the flip");
    }
    Ok(())
}

pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    r.card(db, "Mana Crypt")?.upkeep = Some(crypt_upkeep);
    // Auras
    for (name, spec) in AURAS {
        aura(r, db, name, spec)?;
    }
    r.card(db, "Celestial Mantle")?.combat_damage = Some(mantle);
    r.card(db, "Spirit Link")?.combat_damage = Some(spirit_link);
    r.card(db, "Snake Umbra")?.combat_damage = Some(snake_umbra);
    // the Oblivion Ring family: the exile is a trigger, the return an effect ending
    for (name, f) in [
        ("Oblivion Ring", oring_any as crate::hooks::EtbFn),
        ("Banishing Light", oring_any),
        ("Cast Out", oring_any),
        ("Journey to Nowhere", journey),
        ("Detention Sphere", oring_any),
        ("Grasp of Fate", grasp),
    ] {
        let c = r.card(db, name)?;
        c.etb = Some(f);
        c.leaves = Some(oring_leaves);
        *c = c.at_once(Event::Leaves);
    }
    // the return is a leave-caused trigger on these three ("When this enchantment leaves the battlefield"); the others
    // exile "until this leaves the battlefield", a duration that ends
    for name in ["Oblivion Ring", "Journey to Nowhere", "Detention Sphere"] {
        let c = r.card(db, name)?;
        *c = c.enter_trigger(Event::Leaves);
    }
    r.card(db, "Esper Sentinel")?.cast = Some(sentinel);
    // cost reducers
    r.card(db, "Danitha Capashen, Paragon")?.cost = Some(danitha);
    r.card(db, "Hero of Iroas")?.cost = Some(hero_of_iroas);
    // death triggers
    r.card(db, "Cruel Celebrant")?.dies = Some(celebrant);
    r.card(db, "Grim Haruspex")?.dies = Some(haruspex);
    r.card(db, "Midnight Reaper")?.dies = Some(reaper);
    r.card(db, "Sifter of Skulls")?.dies = Some(sifter);
    // "this creature or another nontoken creature you control dies": a dying permanent no longer hears the `dies` event
    // (`leave` took it out of the hooks), so its own death is the `self_dies` slot
    let c = r.card(db, "Pawn of Ulamog")?;
    c.dies = Some(pawn);
    c.self_dies = Some(pawn);
    r.card(db, "Requiem Angel")?.dies = Some(requiem);
    r.card(db, "Dark Prophecy")?.dies = Some(prophecy);
    r.card(db, "Vindictive Vampire")?.dies = Some(vindictive);
    r.card(db, "Syr Konrad, the Grim")?.dies = Some(konrad);
    r.card(db, "Morbid Opportunist")?.dies = Some(morbid);
    r.card(db, "Carrier Thrall")?.self_dies = Some(thrall);
    r.card(db, "Mirkwood Bats")?.sacrifice = Some(bats_sac);
    let c = r.card(db, "Revel in Riches")?;
    c.dies = Some(revel);
    c.upkeep = Some(revel_win);
    r.card(db, "Priest of Forgotten Gods")?.options = Some(priest);
    // staples
    r.card(db, "Mind Stone")?.options = Some(mind_stone);
    let c = r.card(db, "The Soul Stone")?;
    c.etb = Some(soul_stone_etb);
    *c = c.at_once(crate::hooks::Event::Etb); // indestructible, a static
    c.options = Some(soul_stone);
    c.upkeep = Some(soul_stone_upkeep);
    let c = r.card(db, "The Mind Stone")?;
    c.etb = Some(soul_stone_etb);
    *c = c.at_once(crate::hooks::Event::Etb); // indestructible, a static
    c.options = Some(the_mind_stone);
    c.end_step = Some(the_mind_stone_end);
    super::partials::at_once(c, Event::EndStep, true); // end_step_flicker opens its own trigger window
    let c = r.card(db, "Rest in Peace")?;
    c.etb = Some(rip);
    c.as_enters = Some(rip_as_enters);
    c.sba = Some(rip_sweep);
    c.no_graveyard = Some(rip_nogy);
    r.card(db, "Hero of Bladehold")?.attack = Some(hero);
    r.card(db, "Ophiomancer")?.upkeep = Some(ophiomancer);
    r.card(db, "Pernicious Deed")?.options = Some(deed);
    r.card(db, "Destiny Spinner")?.uncounterable = Some(spinner);
    r.card(db, "Allosaurus Shepherd")?.uncounterable = Some(shepherd);
    for &(name, v) in PVAL {
        r.card(db, name)?.pval = Some(v);
    }
    register_phase6(r, db)
}

/// `Registry::saga` for a Saga whose lore counters only a person's proliferate adds (the AI never wants one: its
/// proliferate is unchanged): it is a counter a person may choose (`human::proliferate`)
pub(crate) fn saga_by_choice(_: &Game, _: PlayerId, _: PermId) -> bool {
    false
}
