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
/// (`impulse_long`), and cards taken from another player (`stolen`, Ragavan's; `agent_ids`, Opposition Agent's). They are
/// in exile as far as the rules go: effects that count "cards in your hand", the maximum hand size, a wheel's draw
/// count and the like read this, not `hand`. (Code that moves or discards cards still works on `hand`.)
///
/// The marks are by card id, one entry per exiled object, so a card id held both really and in exile hides only as many
/// copies as are exiled (`exiled_copies`): the last copies met in hand order.
pub fn hand_proper(g: &Game, p: PlayerId) -> Vec<crate::ids::CardId> {
    let pl = g.player(p);
    if pl.impulse.is_empty() && pl.impulse_long.is_empty() && pl.stolen.is_empty() && pl.agent_ids.is_empty() {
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
    played.max(agent).max(pl.stolen.contains_key(&c) as usize)
}

/// how many cards p really has in hand (`hand_proper`)
pub fn hand_count(g: &Game, p: PlayerId) -> usize {
    let pl = g.player(p);
    if pl.impulse.is_empty() && pl.impulse_long.is_empty() && pl.stolen.is_empty() && pl.agent_ids.is_empty() {
        return pl.hand.len();
    }
    hand_proper(g, p).len()
}

// ------------------------------------------------------------------ tags on the battlefield
/// p controls a permanent with tag t (not phased out, abilities on): Python's `has`
pub fn has(g: &Game, p: PlayerId, t: Tag) -> bool {
    g.player(p).perms.iter().any(|&m| {
        let x = g.perm(m);
        !x.phased && x.ability_cd().is_some_and(|c| g.db.get(c).tag(t))
    })
}

/// Mikaeus, the Unhallowed gives p's creature m undying ("other non-Human creatures you control"): an Elk or a Coward
/// is no Human whatever its card says, and a creature that lost all abilities after he arrived lost this one with the
/// rest (layer 6, in timestamp order)
pub fn mikaeus_gives_undying(g: &Game, p: PlayerId, m: PermId) -> bool {
    let x = g.perm(m);
    let Some(d) = x.cd.map(|c| g.db.get(c)) else { return false };
    let remade = crate::engine::remade::now(x).and_then(|n| n.subtype);
    let human = remade.map_or_else(|| d.tag(Tag::Human), |s| s == "human");
    // (a creature now, whatever its card says: a crewed Vehicle, an animated artifact)
    g.is_creature(m)
        && !human
        && !d.tag(Tag::Mikaeus)
        && find(g, p, Tag::Mikaeus).iter().any(|&k| !crate::engine::remade::shadowed(g, m, k))
}

/// p's permanents with tag t (not phased out): Python's `find`
pub fn find(g: &Game, p: PlayerId, t: Tag) -> Vec<PermId> {
    g.player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            !x.phased && x.ability_cd().is_some_and(|c| g.db.get(c).tag(t))
        })
        .collect()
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
        x.attached == Some(m) && x.ability_cd().is_some_and(|c| g.db.get(c).tag(t))
    })
}

/// `equipped`, for what the Equipment grants as an ability: one attached before m lost all abilities grants it no
/// longer (CR 613.7). Its power and toughness bonus is not an ability and stays (`equipped`)
pub fn equipped_grants(g: &Game, m: PermId, t: Tag) -> bool {
    let owner = g.perm(m).owner;
    g.player(owner).perms.iter().any(|&e| {
        let x = g.perm(e);
        x.attached == Some(m)
            && x.ability_cd().is_some_and(|c| g.db.get(c).tag(t))
            && !crate::engine::remade::shadowed(g, m, e)
    })
}

/// an opponent has Elesh Norn, Grand Cenobite (your creatures get -2/-2)
pub fn norn_vs(g: &Game, p: PlayerId) -> bool {
    opp_has(g, p, Tag::Normgc)
}

/// m's card has tag t. A tag that says what the permanent is (legendary, a creature type) holds without its abilities:
/// legendary is a supertype and stays; a creature type stays unless the effect gave it another (`chars::remade`) or it is
/// face down. Every other tag is an ability
pub fn card_tag(g: &Game, m: PermId, t: Tag) -> bool {
    let x = g.perm(m);
    let cd = match t {
        Tag::Leg => x.cd,
        Tag::Human | Tag::Warrior | Tag::Shaman | Tag::Wizard if x.neutered => {
            // (Kasmina's Transmutation and Tishana's Tidebinder take abilities and leave the creature types)
            x.copy_cd().filter(|_| !crate::engine::remade::now(x).is_some_and(|n| n.subtype.is_some()))
        }
        _ => x.ability_cd(),
    };
    cd.is_some_and(|c| g.db.get(c).tag(t))
}

/// m is an artifact: an artifact card (also as a copy gives it the type, or a Spacecraft with enough charge), or a token
/// made as an artifact (a Construct, a Thopter, Wurmcoil Engine's Wurms, Liquimetal Torque's land)
pub fn is_artifact_perm(g: &Game, m: PermId) -> bool {
    // a face-down permanent is a 2/2 creature and nothing else (CR 708.2), whatever its card is
    !g.perm(m).data.truthy(DataKey::Facedown)
        && (chars::card_types(g, m).has(crate::cards::Types::ARTIFACT)
            || crate::impls::t5::is_artifact(g, m)
            || named_type(g.perm(m), "artifact"))
}

/// What is it called? (the legend rule, "with the same name"): the name the effects left it. Losing its abilities changes
/// nothing; a face-down permanent has no name (CR 708.2). What it DOES by name is `card_name` / `Perm::ability_name`
pub fn is_called(g: &Game, m: PermId, name: &str) -> bool {
    let x = g.perm(m);
    x.name == name && !x.data.truthy(DataKey::Facedown)
}

/// the name its abilities go by: None for a permanent without abilities (`Perm::ability_cd`)
pub fn card_name(g: &Game, m: PermId) -> Option<&str> {
    g.perm(m).ability_cd().map(|c| &*g.db.get(c).name)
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
    g.creature_field(p).filter(|&&m| g.is_creature(m) && !g.perm(m).phased).map(|&m| epow(g, m)).ssum()
}

// ------------------------------------------------------------------ types
pub use crate::engine::chars::{ALL_TYPES, NONCREATURE_TYPES, maskwood};

/// m's subtypes (lower case): `chars::subtypes`
pub fn subtypes(g: &Game, m: PermId) -> Vec<Sym> {
    chars::subtypes(g, m)
}

/// the mana value of the permanent m: its card's, and 0 for a face-down permanent or one with no card (CR 708.2,
/// 202.3). Every reader of a permanent's mana value asks here.
pub fn mana_value(g: &Game, m: PermId) -> u32 {
    let x = g.perm(m);
    if x.data.truthy(DataKey::Facedown) {
        return 0;
    }
    x.cd.map_or(0, |c| g.db.get(c).cmc)
}

/// What a permanent is now: the one reading of its card types for every target, filter and choice, whatever it is made
/// of: a card, a token with no card (its maker's words: a Thopter is an artifact), one marked an artifact (Liquimetal),
/// a creature or not as it is at the moment, a land or the creature an animated land stands as. (`chars::card_types`
/// is what a copy would take of it)
pub fn ptypes(g: &Game, m: PermId) -> crate::cards::Types {
    use crate::cards::Types;
    let mut t = chars::card_types(g, m);
    let x = g.perm(m);
    if x.data.truthy(DataKey::Facedown) {
        return t; // a 2/2 creature and nothing else (CR 708.2)
    }
    if crate::impls::t5::is_artifact(g, m) || named_type(x, "artifact") {
        t = t.union(Types::ARTIFACT);
    }
    if named_type(x, "enchantment") {
        t = t.union(Types::ENCHANTMENT);
    }
    let stand_in = matches!(x.data.get(DataKey::Land), Some(Val::Land(_)));
    if (stand_in || x.ttypes.contains(&"land")) && !typeless(x) {
        t = t.union(Types::LAND);
    }
    if g.is_creature(m) { t.union(Types::CREATURE) } else { t.without(Types::CREATURE) }
}

/// an Aura that made it a creature and nothing else took its other types (Kenrith's Transformation, Reprobation)
fn typeless(x: &crate::state::Perm) -> bool {
    crate::engine::remade::now(x).is_some_and(|n| n.only == Some(crate::cards::Types::CREATURE))
}

/// a token with no card whose maker named it this card type
fn named_type(x: &crate::state::Perm, word: &str) -> bool {
    x.cd.is_none() && !typeless(x) && x.ttypes.contains(&word)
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
    // (player, their turn count, the grant's timestamp): until that player's next turn
    if let Some(Val::List(v)) = x.data.get(DataKey::IndestrUntil)
        && let [Val::Player(q), Val::Int(t), rest @ ..] = v.as_slice()
        && g.player(*q).turns as i64 == *t
        && !crate::engine::remade::lost_since(g, m, rest.first().map_or(0, |v| v.int() as u32))
    {
        return true;
    }
    dsl::has_kw(g, m, "indestructible")
}

/// p's legendary creatures and artifacts (Sauron's ward: sacrifice one)
pub fn ward_legends(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.creature_field(p)
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            !x.phased
                && cardcode::is_legendary(g, m)
                && (g.is_creature(m) || ptypes(g, m).has(crate::cards::Types::ARTIFACT))
        })
        .collect()
}

/// Garland, Royal Kidnapper: creatures you control but don't own can't be sacrificed
pub fn no_sac(g: &Game, m: PermId) -> bool {
    let x = g.perm(m);
    (x.orig != x.owner && g.is_creature(m) && has(g, x.owner, Tag::Garland))
        || card_name(g, m) == Some("Alexios, Deimos of Kosmos") // --- Tiers 4/5 (winota): can't be sacrificed
}

pub fn untargetable(g: &Game, m: PermId) -> bool {
    let x = g.perm(m);
    if x.phased {
        return true;
    }
    if (dsl::has_kw(g, m, "hexproof") && !spear_on(g, m)) || dsl::has_kw(g, m, "shroud") {
        return true;
    }
    if equipped_grants(g, m, Tag::Helm) && cardcode::is_legendary(g, m) {
        return true; // Champion's Helm
    }
    if equipped_grants(g, m, Tag::Cloak) {
        return true;
    }
    g.player(x.owner).perms.iter().any(|&e| {
        let y = g.perm(e);
        y.attached == Some(m)
            && !crate::engine::remade::shadowed(g, m, e)
            && y.ability_cd().is_some_and(|c| {
                let t = &g.db.get(c).tags;
                t.str(Tag::Prot) == Some("boots") || t.has(Tag::Spider)
            })
    })
}

/// m can't be the target of a spell or ability of its own controller that comes from a source of these colours: shroud
/// (the keyword, Lightning Greaves, Whispersilk Cloak) and protection from one of them. Hexproof does not stop it.
pub fn untargetable_by_its_controller(g: &Game, m: PermId, source: Colors) -> bool {
    crate::impls::zur::untargetable_by_you(g, m) || equipped_grants(g, m, Tag::Cloak) || protected_from(g, m, source)
}

/// q can't be the target of opponents' spells and abilities (Shalai, Voice of Plenty)
pub fn player_hexproof(g: &Game, q: PlayerId) -> bool {
    crate::engine::hooks::any_player_hexproof(g, q)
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

/// a permanent's colours: `chars::colors`
#[inline]
pub fn colors_of(g: &Game, m: PermId) -> Colors {
    chars::colors(g, m)
}

/// colours m has protection from: Sword of Feast and Famine (B, G), printed protection, equipment and Auras
pub fn prot_colors(g: &Game, m: PermId) -> Colors {
    let mut s = Colors::NONE;
    if equipped_grants(g, m, Tag::Sword) {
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
    if let Some(c) = g.perm(m).cd.filter(|_| !g.perm(m).neutered) {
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
    g.player(p).lands.iter().any(|&l| g.db.get(g.perm(l).card()).tag(Tag::Chasm))
}

/// damage to p from an opponent would be prevented (attack and burn AIs look elsewhere)
pub fn shielded(g: &Game, p: PlayerId) -> bool {
    g.player(p).ring_prot || chasm(g, p) || crate::impls::cloud::judgment_up(g, p)
}

// ------------------------------------------------------------------ what things are worth
/// how much m matters (Python's `pval`): its bomb rating or size, raised for engines and combo pieces
pub fn pval(g: &Game, m: PermId) -> f64 {
    pval_sized(g, m, false)
}

/// the power a copy of creature m would not get: its counters and until-end-of-turn pumps (CR 707.2)
pub fn uncopied_power(g: &Game, m: PermId) -> i32 {
    let x = g.perm(m);
    // the base power an effect that took its abilities set is not copied either (an Elk's 3): the card's is
    let set = match x.copy_cd() {
        Some(c) if x.neutered => x.pow - x.exc.pt.map_or(g.db.get(c).pow, |p| p.0),
        _ => 0,
    };
    (x.plus + x.eot_pt.0).max(0) + set
}

/// `pval` of what a copy of m would be: its size without counters and pumps (CR 707.2)
pub fn pval_copied(g: &Game, m: PermId) -> f64 {
    pval_sized(g, m, true)
}

fn pval_sized(g: &Game, m: PermId, copied: bool) -> f64 {
    let x = g.perm(m);
    let p = x.owner;
    if x.army {
        let mut v = 2.0 + if copied { 0.0 } else { x.plus as f64 * 0.5 };
        if equipped(g, m, Tag::Sword) && has(g, p, Tag::Assault) {
            v += 5.0;
        }
        return v;
    }
    let power = (epow(g, m) - if copied { uncopied_power(g, m) } else { 0 }) as f64;
    // a copy has the card's abilities (CR 707.2), the permanent itself only those it still has
    let Some(c) = (if copied { x.copy_cd() } else { x.ability_cd() }) else { return 0.3 + power * 0.25 };
    let cd = g.db.get(c);
    let t = &cd.tags;
    let mut v = crate::ai::values::pval_bomb(g, c); // --- phase4-values: the tag, or a derived-arm reader's threat
    if cd.creature && v == 0.0 {
        v = 1.0 + power * 0.5;
    }
    // --- c3: an infect or toxic creature is a poison clock (ten counters kill as forty life do): worth more as
    // its victims' counters mount, so removal and blocks find it
    if cd.creature {
        let ph = if copied && x.neutered {
            let infect = if cd.has_kw("infect") { (power as i32).max(0) } else { 0 };
            let n = infect + crate::dsl::printed_toxic(cd);
            n * if cd.has_kw("double strike") { 2 } else { 1 }
        } else {
            crate::engine::combat::poison_hit(g, m)
        };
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
    if cd.types.has(crate::cards::Types::PLANESWALKER) {
        let loy = x.loyalty.unwrap_or(0) as f64;
        v = v.max(3.0 + 0.4 * loy + if x.is_cmd { 2.0 } else { 0.0 } + 5.0 * cardcode::ult_pressure(g, m).min(1.2));
    }
    v = v.max(cardcode::threat_value(g, m, c));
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
