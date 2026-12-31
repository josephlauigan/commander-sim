//! Board reading: what a permanent is (power, toughness, types, keywords, protection) and what it's worth.
//! engine.py's "helpers" and "values / threat" sections, in the same order.

use crate::cardcode;
use crate::cards::Colors;
use crate::dsl;
use crate::engine::chars;
use crate::ids::{PermId, PlayerId};
use crate::pysum::PySum;
use crate::satsum::SatSum;
use crate::state::{DataKey, Game, Val};
use crate::sym::Sym;
use crate::tag::Tag;

// ------------------------------------------------------------------ the cards really in a hand
/// The cards really in p's hand. The engine holds some exiled cards in the hand so that the usual cast logic reaches
/// them: "you may play it this turn" cards (`impulse`: Ragavan's, Urabrask's, Khans'), Prosper's and the like
/// (`impulse_long`), cards taken from another player (`stolen`, Ragavan's; `agent_ids`, Opposition Agent's), and cards
/// on an adventure (`adv_done`). They are in exile as far as the rules go: effects that count "cards in your hand", the maximum hand size, a wheel's draw
/// count and the like read this, not `hand`. (Code that moves or discards cards still works on `hand`.)
///
/// The marks are by card id, one entry per exiled object, so a card id held both really and in exile hides only as many
/// copies as are exiled (`exiled_copies`): the last copies met in hand order.
pub fn hand_proper(g: &Game, p: PlayerId) -> Vec<crate::ids::CardId> {
    let pl = g.player(p);
    if pl.adv_done.is_empty()
        && pl.impulse.is_empty()
        && pl.impulse_long.is_empty()
        && pl.stolen.is_empty()
        && pl.agent_ids.is_empty()
    {
        return pl.hand.clone();
    }
    // copies of each id still to hide, worked out the first time the id is met
    let mut left: Vec<(crate::ids::CardId, usize)> = vec![];
    let mut out: Vec<crate::ids::CardId> = Vec::with_capacity(pl.hand.len());
    for &c in pl.hand.iter().rev() {
        let k = match left.iter().position(|x| x.0 == c) {
            Some(k) => k,
            None => {
                left.push((c, exiled_copies(g, p, c)));
                left.len() - 1
            }
        };
        if left[k].1 > 0 {
            left[k].1 -= 1; // an exiled copy: not in the hand as far as the rules go
        } else {
            out.push(c);
        }
    }
    out.reverse();
    out
}

/// how many copies of card id c p holds exiled (in `hand`, marked): one per exiled object. One object can carry several
/// marks (Ragavan's card is in `impulse` and `stolen`; Y'shtola's in `agent_ids` and `stolen`), so the marks are not
/// added up; `stolen` is keyed by id and can only say one.
pub fn exiled_copies(g: &Game, p: PlayerId, c: crate::ids::CardId) -> usize {
    let pl = g.player(p);
    let played = pl.impulse.iter().filter(|&&x| x == c).count() + pl.impulse_long.iter().filter(|x| x.0 == c).count();
    let agent = pl.agent_ids.iter().filter(|&&x| x == c).count();
    let adventure = pl.adv_done.iter().filter(|&&x| x == c).count();
    played.max(agent).max(adventure).max(pl.stolen.contains_key(&c) as usize)
}

/// how many cards p really has in hand (`hand_proper`)
pub fn hand_count(g: &Game, p: PlayerId) -> usize {
    let pl = g.player(p);
    if pl.adv_done.is_empty()
        && pl.impulse.is_empty()
        && pl.impulse_long.is_empty()
        && pl.stolen.is_empty()
        && pl.agent_ids.is_empty()
    {
        return pl.hand.len();
    }
    hand_proper(g, p).len()
}

// ------------------------------------------------------------------ tags on the battlefield
/// p controls a permanent with tag t (not phased out, abilities on): Python's `has`
pub fn has(g: &Game, p: PlayerId, t: Tag) -> bool {
    g.player(p).perms.iter().any(|&m| {
        let x = g.perm(m);
        !x.phased && !x.neutered && x.cd.is_some_and(|c| g.db.get(c).tag(t))
    })
}

/// p's ability sources with tag t (not phased out, abilities on): Python's `find`
pub fn find(g: &Game, p: PlayerId, t: Tag) -> Vec<PermId> {
    g.player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            !x.phased && !x.neutered && x.cd.is_some_and(|c| g.db.get(c).tag(t))
        })
        .collect()
}

/// p's permanents with tag t whose abilities work: each one's trigger happens, so two copies trigger twice
pub fn sources(g: &Game, p: PlayerId, t: Tag) -> Vec<PermId> {
    let mut out = find(g, p, t);
    out.retain(|&m| !g.perm(m).neutered);
    out
}

pub fn opp_has(g: &Game, p: PlayerId, t: Tag) -> bool {
    g.opps(p).any(|q| has(g, q, t))
}

/// p's Orc Army, if any
pub fn army_of(g: &Game, p: PlayerId) -> Option<PermId> {
    g.player(p).perms.iter().copied().find(|&m| g.perm(m).army && !g.perm(m).phased)
}

/// an Equipment with tag t is attached to m (among its controller's permanents)
pub fn equipped(g: &Game, m: PermId, t: Tag) -> bool {
    let owner = g.perm(m).owner;
    g.player(owner).perms.iter().any(|&e| {
        let x = g.perm(e);
        x.attached == Some(m) && !x.neutered && x.cd.is_some_and(|c| g.db.get(c).tag(t))
    })
}

/// an opponent has Elesh Norn, Grand Cenobite (your creatures get -2/-2)
pub fn norn_vs(g: &Game, p: PlayerId) -> bool {
    opp_has(g, p, Tag::Normgc)
}

pub fn card_tag(g: &Game, m: PermId, t: Tag) -> bool {
    g.perm(m).cd.is_some_and(|c| g.db.get(c).tag(t))
}

/// m is an artifact: an artifact card (also as a copy gives it the type, or a Spacecraft with enough charge), or a token
/// made as an artifact (a Construct, a Thopter, Wurmcoil Engine's Wurms, Liquimetal Torque's land)
pub fn is_artifact_perm(g: &Game, m: PermId) -> bool {
    chars::card_types(g, m).has(crate::cards::Types::ARTIFACT)
}

/// p's artifact permanents on the battlefield, each once (an animated land sits in both lists)
pub fn artifact_perms(g: &Game, p: PlayerId) -> impl Iterator<Item = PermId> + '_ {
    let pl = g.player(p);
    let lands = pl.lands.iter().filter(|m| !pl.perms.contains(m));
    pl.perms
        .iter()
        .chain(lands)
        .copied()
        .filter(move |&m| g.perm(m).on_bf && !g.perm(m).phased && is_artifact_perm(g, m))
}

/// how many artifacts p controls, the one count every reader uses (Karn, Mox Opal, affinity, metalcraft): the artifact
/// permanents (cards, tokens, artifact lands, Liquimetal Torque's marks) and the tokens the engine keeps as numbers on
/// the player (Treasure, Food, Clue, Blood, and the one Incubator)
pub fn artifact_count(g: &Game, p: PlayerId) -> u32 {
    (artifact_perms(g, p).count() as u32).saturating_add(artifact_tokens(g, p))
}

/// the artifact tokens p has that the engine keeps as numbers: Treasure, Food, Clue, Blood, and the one Incubator
pub fn artifact_tokens(g: &Game, p: PlayerId) -> u32 {
    let pl = g.player(p);
    let tokens = [pl.treasures, pl.foods, pl.clues, pl.bloods, u32::from(pl.incubator > 0)];
    tokens.iter().fold(0, |n, &t| n.saturating_add(t))
}

pub fn card_name(g: &Game, m: PermId) -> Option<&str> {
    g.perm(m).cd.map(|c| &*g.db.get(c).name)
}

// ------------------------------------------------------------------ power and toughness
/// anthems and equipment that change a creature's size (layer 7c, `chars::static_bonus`)
pub fn static_bonus(g: &Game, m: PermId) -> i32 {
    chars::static_bonus(g, m)
}

/// m's power now (Python's `epow`): `chars::power`
#[inline]
pub fn epow(g: &Game, m: PermId) -> i32 {
    chars::power(g, m)
}

/// m's toughness now (Python's `etgh`): `chars::toughness`
#[inline]
pub fn etgh(g: &Game, m: PermId) -> i32 {
    chars::toughness(g, m)
}

pub fn board_power(g: &Game, p: PlayerId) -> i32 {
    g.player(p).perms.iter().filter(|&&m| g.is_creature(m) && !g.perm(m).phased).map(|&m| epow(g, m)).ssum()
}

// ------------------------------------------------------------------ types
pub use crate::engine::chars::{ALL_TYPES, NONCREATURE_TYPES, maskwood};

/// m's subtypes (lower case): `chars::subtypes`
pub fn subtypes(g: &Game, m: PermId) -> Vec<Sym> {
    chars::subtypes(g, m)
}

/// the mana value of a permanent: 0 for a token with no card, and for a face-down permanent, which has no mana cost
/// (CR 708.2a; a copy of a face-down permanent copies that too)
pub fn mv_of(g: &Game, m: PermId) -> u32 {
    let x = g.perm(m);
    if x.data.truthy(DataKey::Facedown) {
        return 0;
    }
    x.cd.map_or(0, |c| g.db.get(c).cmc)
}

/// m's card types, including those a copy has in addition: `chars::card_types`
pub fn ptypes(g: &Game, m: PermId) -> crate::cards::Types {
    chars::card_types(g, m)
}

/// m has subtype t (Mirror Entity and Maskwood Nexus make creatures every type): `chars::has_subtype`
pub fn has_type(g: &Game, m: PermId, t: &str) -> bool {
    chars::has_subtype(g, m, t)
}

// ------------------------------------------------------------------ protection and targeting
/// Shadowspear's activation this turn, against a permanent of a player other than the active one
fn spear_on(g: &Game, m: PermId) -> bool {
    g.spear == Some(g.turn_stamp()) && g.active != Some(g.perm(m).owner)
}

pub fn indestructible(g: &Game, m: PermId) -> bool {
    if spear_on(g, m) {
        return false; // Shadowspear
    }
    let x = g.perm(m);
    if x.data.truthy(DataKey::Indestr) {
        return true;
    }
    // (player, their turn count): until that player's next turn
    if let Some(Val::List(v)) = x.data.get(DataKey::IndestrUntil)
        && let [Val::Player(q), Val::Int(t)] = v.as_slice()
        && g.player(*q).turns as i64 == *t
    {
        return true;
    }
    dsl::has_kw(g, m, "indestructible")
}

/// p's legendary creatures and artifacts (Sauron's ward: sacrifice one)
pub fn ward_legends(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            !x.phased
                && x.cd.is_some_and(|c| g.db.get(c).tag(Tag::Leg))
                && (g.is_creature(m) || ptypes(g, m).has(crate::cards::Types::ARTIFACT))
        })
        .collect()
}

/// Garland, Royal Kidnapper: creatures you control but don't own can't be sacrificed
pub fn no_sac(g: &Game, m: PermId) -> bool {
    let x = g.perm(m);
    (x.orig != x.owner && g.is_creature(m) && has(g, x.owner, Tag::Garland))
        || !x.neutered && card_name(g, m) == Some("Alexios, Deimos of Kosmos") // --- Tiers 4/5 (winota): can't be sacrificed
}

pub fn untargetable(g: &Game, m: PermId) -> bool {
    let x = g.perm(m);
    if x.phased {
        return true;
    }
    if (dsl::has_kw(g, m, "hexproof") && !spear_on(g, m)) || dsl::has_kw(g, m, "shroud") {
        return true;
    }
    if equipped(g, m, Tag::Helm) && cardcode::is_legendary(g, m) {
        return true; // Champion's Helm
    }
    if equipped(g, m, Tag::Cloak) {
        return true;
    }
    g.player(x.owner).perms.iter().any(|&e| {
        let y = g.perm(e);
        y.attached == Some(m)
            && y.cd.is_some_and(|c| {
                let t = &g.db.get(c).tags;
                t.str(Tag::Prot) == Some("boots") || t.has(Tag::Spider)
            })
    })
}

/// m can't be the target of a spell or ability of its own controller that comes from a source of these colours: shroud
/// (the keyword, Lightning Greaves, Whispersilk Cloak) and protection from one of them. Hexproof does not stop it.
pub fn untargetable_by_its_controller(g: &Game, m: PermId, source: Colors) -> bool {
    crate::impls::zur::untargetable_by_you(g, m) || equipped(g, m, Tag::Cloak) || protected_from(g, m, source)
}

/// may `caster`'s spell or ability, from a source of these colours, target permanent m (CR 702.11, 702.16, 702.18)?
/// Their own: shroud and protection stop it, hexproof doesn't; anyone else's: hexproof does too
pub fn may_target(g: &Game, caster: PlayerId, source: Colors, m: PermId) -> bool {
    let x = g.perm(m);
    if !x.on_bf || x.phased {
        return false;
    }
    if x.owner == caster {
        !untargetable_by_its_controller(g, m, source)
    } else {
        !untargetable(g, m) && !protected_from(g, m, source) && !crate::impls::tymna_cards::hexproof_from(g, m, source)
    }
}

/// q can't be the target of opponents' spells and abilities (Shalai, Voice of Plenty; shroud stops them too)
pub fn player_hexproof(g: &Game, q: PlayerId) -> bool {
    crate::engine::hooks::any_player_hexproof(g, q) || crate::engine::hooks::any_player_shroud(g, q)
}

/// Veil of Summer has resolved for p this turn: p's spells can't be countered, and p has hexproof from blue and black
pub fn veil_shield(g: &Game, p: PlayerId) -> bool {
    g.player(p).veil_turn == Some(g.turn_stamp())
}

/// q can't be the target of an opponent's spell or ability of these colours: `player_hexproof`, or Veil of Summer's
/// hexproof from blue and from black this turn
pub fn player_hexproof_from(g: &Game, q: PlayerId, source: Colors) -> bool {
    player_hexproof(g, q) || ((source.has('U') || source.has('B')) && veil_shield(g, q))
}

/// may p's spell or ability of these colours target player q (CR 702.11c, 702.16b, 702.18a)? Shroud (Solitary
/// Confinement) and protection from everything (Teferi's Protection, The One Ring) stop q's own too; hexproof (Shalai,
/// Leyline of Sanctity; from blue and black with Veil of Summer) stops opponents. A life total that can't change is no
/// protection. Every "target player" and "target opponent" asks this, a person's and the AI's.
pub fn may_target_player(g: &Game, p: PlayerId, q: PlayerId, source: Colors) -> bool {
    let x = g.player(q);
    x.alive
        && !x.ring_prot
        && !crate::engine::hooks::any_player_shroud(g, q)
        && (p == q || !player_hexproof_from(g, q, source))
}

/// the players p's spell or ability of these colours may target, in seat order (p among them)
pub fn target_players(g: &Game, p: PlayerId, source: Colors) -> Vec<PlayerId> {
    g.players.iter().map(|q| q.id).filter(|&q| may_target_player(g, p, q, source)).collect()
}

/// the opponents among them
pub fn target_opponents(g: &Game, p: PlayerId, source: Colors) -> Vec<PlayerId> {
    g.opps(p).filter(|&q| may_target_player(g, p, q, source)).collect()
}

/// a permanent's colours: `chars::colors`
#[inline]
pub fn colors_of(g: &Game, m: PermId) -> Colors {
    chars::colors(g, m)
}

/// colours m has protection from: Sword of Feast and Famine (B, G), printed protection, equipment and Auras
pub fn prot_colors(g: &Game, m: PermId) -> Colors {
    let mut s = Colors::NONE;
    if equipped(g, m, Tag::Sword) {
        s = s.union(Colors::from_letters("BG"));
    }
    s = s.union(dsl::protection(g, m));
    if g.perm(m).eot_kw.contains(&"pro_colors") {
        s = s.union(Colors::from_letters("WUBRG")); // Akroma's Will, mode two
    }
    for (kw, ch) in [("pro_W", "W"), ("pro_U", "U"), ("pro_B", "B"), ("pro_R", "R"), ("pro_G", "G")] {
        if g.perm(m).eot_kw.contains(&kw) {
            s = s.union(Colors::from_letters(ch)); // Apostle's Blessing
        }
    }
    if let Some(c) = g.perm(m).cd {
        s = s.union(g.db.get(c).protfrom);
    }
    if !g.auras.is_empty() {
        s = s.union(cardcode::attached_prot(g, m));
    }
    s
}

pub fn protected_from(g: &Game, m: PermId, source: Colors) -> bool {
    // protection from colorless (a person's Giver of Runes): a source with no colour (an artifact, a land, a colorless
    // spell). Only that ability sets the flag, so it changes nothing else.
    if source == Colors::NONE && g.perm(m).eot_kw.contains(&"pro_colorless") {
        return true;
    }
    prot_colors(g, m).intersects(source)
}

/// Disruptor Flute: is a Flute on the battlefield naming this card?
pub fn stopped(g: &Game, name: &str) -> bool {
    g.flutes.iter().any(|&(f, c)| {
        let x = g.perm(f);
        &*g.db.get(c).name == name && x.on_bf && !x.phased
    })
}

/// Conqueror's Flail: while attached, opponents can't cast spells during its controller's turn
pub fn silenced(g: &Game, q: PlayerId) -> bool {
    let Some(a) = g.active else { return false };
    if a == q || !g.player(a).alive {
        return false;
    }
    g.player(a).perms.iter().any(|&e| {
        let x = g.perm(e);
        card_tag(g, e, Tag::Flail) && x.attached.is_some_and(|t| g.perm(t).on_bf && g.perm(t).owner == a)
    })
}

/// has `key` not fired in this combat damage step?
pub fn unfired_this_step(g: &Game, p: PlayerId, key: Sym) -> bool {
    !g.step_fired.contains(&(p, key))
}

/// once for each combat damage step: "whenever one or more creatures deal combat damage" triggers once for all the
/// damage a step deals at once (CR 510.2), and again for the next step's
pub fn once_per_step(g: &mut Game, p: PlayerId, key: Sym) -> bool {
    if !unfired_this_step(g, p, key) {
        return false;
    }
    if !g.trig_probe {
        g.step_fired.push((p, key));
    }
    true
}

/// true the first time p asks for `key` this turn (Python's `once_per_turn`). A trigger probe (`resolve_batch` asking
/// which hooks really trigger, `g.trig_probe`) only reads the flag: setting it there used up the turn's one trigger
/// before the real call (Tataru Taru made no Treasure whenever anyone, its owner too, held Ertai Resurrected)
pub fn once_per_turn(g: &mut Game, p: PlayerId, key: Sym) -> bool {
    let stamp = g.turn_stamp();
    let probe = g.trig_probe;
    let pl = g.player_mut(p);
    if pl.flag_turn.get(key) == Some(&stamp) {
        return false;
    }
    if !probe {
        pl.flag_turn.insert(key, stamp);
    }
    true
}

/// has the permanent `m` used its once-each-turn ability (`slot`) this turn?
pub fn used_for(g: &Game, m: PermId, slot: DataKey) -> bool {
    g.perm(m).data.get(slot) == Some(&Val::Stamp(g.turn_stamp()))
}

/// "This ability triggers only once each turn" belongs to the permanent that has the ability: true the first time this
/// turn for `m` (and the use is recorded). A second copy, or `m` as a new object, has its own
pub fn once_for(g: &mut Game, m: PermId, slot: DataKey) -> bool {
    if used_for(g, m, slot) {
        return false;
    }
    if !g.trig_probe {
        let st = g.turn_stamp();
        g.perm_mut(m).data.set(slot, Val::Stamp(st));
    }
    true
}

pub fn commander_out(g: &Game, p: PlayerId) -> bool {
    g.player(p).perms.iter().any(|&m| g.perm(m).is_cmd && !g.perm(m).phased)
}

/// is `m` the second commander (Partner) of its controller `p`?
fn is_second_cmd(g: &Game, p: PlayerId, m: PermId) -> bool {
    g.perm(m).cd.is_some() && g.perm(m).cd == g.player(p).cmd2
}

/// the commander damage defender `d` has taken from the commander permanent `a` that `p` controls (per commander)
pub fn cmd_dmg_by(g: &Game, d: PlayerId, p: PlayerId, a: PermId) -> i32 {
    let pl = g.player(d);
    if is_second_cmd(g, p, a) { pl.cmd2_dmg[p.index()] } else { pl.cmd_dmg[p.index()] }
}

pub fn add_cmd_dmg(g: &mut Game, d: PlayerId, p: PlayerId, a: PermId, dmg: i32) {
    let second = is_second_cmd(g, p, a);
    let pl = g.player_mut(d);
    let slot = if second { &mut pl.cmd2_dmg[p.index()] } else { &mut pl.cmd_dmg[p.index()] };
    *slot = slot.saturating_add(dmg);
}

/// Glacial Chasm
pub fn chasm(g: &Game, p: PlayerId) -> bool {
    g.player(p)
        .lands
        .iter()
        .any(|&l| !g.perm(l).phased && !g.perm(l).neutered && g.db.get(g.perm(l).card()).tag(Tag::Chasm))
}

/// damage to p from an opponent would be prevented (attack and burn AIs look elsewhere)
pub fn shielded(g: &Game, p: PlayerId) -> bool {
    g.player(p).ring_prot || chasm(g, p) || crate::impls::cloud::judgment_up(g, p)
}

// ------------------------------------------------------------------ what things are worth
/// how much m matters (Python's `pval`): its bomb rating or size, raised for engines and combo pieces
pub fn pval(g: &Game, m: PermId) -> f64 {
    let x = g.perm(m);
    let p = x.owner;
    if x.army {
        let mut v = 2.0 + x.plus as f64 * 0.5;
        if equipped(g, m, Tag::Sword) && has(g, p, Tag::Assault) {
            v += 5.0;
        }
        return v;
    }
    let Some(c) = x.cd else { return 0.3 + epow(g, m) as f64 * 0.25 };
    let cd = g.db.get(c);
    let t = &cd.tags;
    let mut v = crate::ai::values::pval_bomb(g, c); // --- phase4-values: the tag, or a derived-arm reader's threat
    if cd.creature && v == 0.0 {
        v = 1.0 + epow(g, m) as f64 * 0.5;
    }
    // --- c3: an infect or toxic creature is a poison clock (ten counters kill as forty life do): worth more as
    // its victims' counters mount, so removal and blocks find it
    if cd.creature {
        let ph = crate::engine::combat::poison_hit(g, m);
        if ph > 0 {
            let worst = g.opps(p).map(|q| g.player(q).poison).max().unwrap_or(0) as f64;
            v += 0.6 * ph.min(6) as f64 * (1.0 + 0.25 * worst);
        }
    }
    // a combo half is worth more with its other half out
    let with = |other: Tag, base: f64| if has(g, p, other) { base + 5.0 } else { base };
    if t.has(Tag::Vkitten) {
        v = with(Tag::Vfire, 5.0);
    }
    if t.has(Tag::Vfire) {
        v = with(Tag::Vkitten, 4.0);
    }
    if t.has(Tag::Aether) {
        v = 5.0;
    }
    if t.has(Tag::Ping) {
        v = v.max(4.0);
    }
    if t.has(Tag::Veyran) {
        v = 5.0;
    }
    if t.has(Tag::Dragoncaller) {
        v = 5.0;
    }
    if t.has(Tag::Sauron) {
        v = 7.0;
    }
    if t.has(Tag::Witchking) {
        v = 5.0;
    }
    if t.has(Tag::Rhystic) || t.has(Tag::Tithe) {
        v = 4.0;
    }
    if t.has(Tag::Assault) {
        v = with(Tag::Sword, 3.0);
    }
    if t.has(Tag::Sword) {
        v = with(Tag::Assault, 3.0);
    }
    if t.has(Tag::Cloak) {
        v = 3.0;
    }
    if t.has(Tag::Crusade) {
        v = 6.0;
    }
    if t.has(Tag::Warleader) {
        v = 4.0;
    }
    if t.has(Tag::Mirror) {
        v = 5.0;
    }
    if t.has(Tag::Tokup) || t.has(Tag::Tokatk) {
        v = v.max(3.0);
    }
    if t.has(Tag::Normgc) && g.opps(p).any(|q| g.player(q).key == "najeela") {
        v += 2.0;
    }
    if t.has(Tag::Mikaeus) {
        v = 5.0;
    }
    if t.has(Tag::Eng) {
        v = v.max(2.0);
    }
    if t.has(Tag::Onering) {
        v = v.max(5.0);
    }
    if t.has(Tag::Sphinx) {
        v = v.max(6.0);
    }
    if t.has(Tag::Narset) {
        v = v.max(4.0);
    }
    if t.has(Tag::Panoptic) {
        v = v.max(2.0 + 2.0 * g.imprint.iter().filter(|(pm, _)| *pm == m).count() as f64);
    }
    if x.is_cmd {
        v += 1.0;
    }
    if !g.auras.is_empty() && cd.creature {
        v += 1.5 * cardcode::own_auras_on(g, m) as f64; // removing it takes the Auras too
    }
    if ptypes(g, m).has(crate::cards::Types::PLANESWALKER) {
        let loy = x.loyalty.unwrap_or(0) as f64;
        v = v.max(3.0 + 0.4 * loy + if x.is_cmd { 2.0 } else { 0.0 } + 5.0 * cardcode::ult_pressure(g, m).min(1.2));
    }
    v = v.max(cardcode::threat_value(g, m));
    if x.is_cmd {
        v += 1.0; // commanders matter more at a real table
    }
    if !g.auras.is_empty() {
        v *= cardcode::lock_factor(g, m); // Arrest, Kasmina's Transmutation ...
    }
    v
}

/// how threatening q's board is to `me` (Python's `threat`)
pub fn threat(g: &Game, _me: PlayerId, q: PlayerId) -> f64 {
    let pl = g.player(q);
    let s: f64 = pl.perms.iter().filter(|&&m| !g.perm(m).phased).map(|&m| pval(g, m)).psum();
    s + (pl.life as f64 - pl.start_life as f64) * 0.05
}
