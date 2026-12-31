//! Removal and wipes (engine.py's "removal" section): legal targets, removing a permanent (with protection, ward and
//! taxes), enters-the-battlefield removal and Auras that lock their target, board wipes.

use crate::ai;
use crate::cardcode;
use crate::cards::{Colors, Types};
use crate::dsl::model::{Ability, Effect, Filter, Num, Sel, To};
use crate::engine::life::{check_state, gain, lose_life};
use crate::engine::mana::can_pay;
use crate::engine::repl;
use crate::engine::values::*;
use crate::engine::zones::*;
use crate::flow::Res;
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{Ctx, DataKey, Game, Val};
use crate::sym::{Sym, intern};
use crate::tag::Tag;

fn dmg_amount(kind: &str, prefix: &str) -> Option<i32> {
    kind.strip_prefix(prefix).and_then(|x| x.parse().ok())
}

/// the removal p's spell c does if it is cast now: its `rem` tag, with the damage its compiled spell counts ("damage
/// equal to the number of creatures you control", Massive Raid) in place of the tag's stand-in number
pub fn rem_now(g: &Game, p: PlayerId, c: CardId) -> Option<Sym> {
    let d = g.db.get(c);
    let tag = d.tags.str(Tag::Rem)?;
    let counted = d.abilities.iter().find_map(|a| match a {
        Ability::Spell { effects } => effects.iter().find(|e| {
            e.kind == "damage"
                && matches!(&e.n, Some(Num::Name(s)) if s == "creatures_you_control" || s.starts_with("type_"))
        }),
        _ => None,
    });
    match counted {
        Some(e) if tag.starts_with("dmg") => {
            Some(intern(&format!("dmg{}", crate::dsl::num(g, p, e.n.as_ref(), &Default::default(), None))))
        }
        _ => Some(intern(tag)),
    }
}

/// the filters of the targets card d's compiled spell names (`family`: in its effects of that kind only), its modes'
/// together; None: it names none, or one without a filter
fn target_filters<'a>(d: &'a crate::cards::CardDef, family: Option<&str>) -> Option<Vec<&'a Filter>> {
    fn walk<'a>(es: &'a [Effect], family: Option<&str>, out: &mut Vec<Option<&'a Filter>>) {
        for e in es {
            let to = match &e.to {
                Some(To::Sel(s)) => Some(&**s),
                _ => None,
            };
            if let Some(s) = e.what.as_ref().or(to)
                && s.sel.as_deref() == Some("target")
                && family.is_none_or(|k| k == e.kind)
            {
                out.push(s.filter.as_ref());
            }
            e.modes.iter().for_each(|m| walk(m, family, out));
            walk(&e.if_you_do, family, out);
        }
    }
    let mut out = vec![];
    for a in d.abilities.iter() {
        if let Ability::Spell { effects } = a {
            walk(effects, family, &mut out);
        }
    }
    let filters: Option<Vec<&Filter>> = out.into_iter().collect();
    filters.filter(|f| !f.is_empty())
}

/// is m something card c's own text lets p target (mana value, type, power and the like, beyond the `tgt` tag's
/// permanent types)? `kind`: the removal asked, None any of the card's targeted effects
pub fn in_target_filter(g: &Game, p: PlayerId, c: CardId, m: PermId, kind: Option<&str>) -> bool {
    // asked of a card with no mode chosen yet: one with a mode that takes no such target (a player, a counter, any
    // creature) is not held to its removal mode's limit (`dsl::choose_target` holds the mode to it)
    if kind.is_none() && !every_mode_removes(g.db.get(c)) {
        return true;
    }
    if !text_ok(g, p, c, m) {
        return false;
    }
    let family = match kind {
        None => None,
        Some(k @ ("destroy" | "exile" | "bounce")) => Some(k),
        Some(k) if k.starts_with("dmg") => Some("damage"),
        Some(_) => return true,
    };
    target_filters(g.db.get(c), family)
        .is_none_or(|filters| filters.into_iter().any(|f| crate::dsl::matches(g, p, m, Some(f), None)))
}

/// the modes of card c's modal spell and how many are chosen (None: it has no modal spell)
pub fn spell_modes(d: &crate::cards::CardDef) -> Option<(&[Vec<Effect>], usize)> {
    d.abilities.iter().find_map(|a| match a {
        Ability::Spell { effects } => {
            effects.iter().find(|e| e.kind == "modal").map(|e| (&e.modes[..], e.choose.unwrap_or(1) as usize))
        }
        _ => None,
    })
}

/// the modes chosen as card c is cast: those of a compiled modal spell that the ability language resolves. A card with
/// a resolve of its own asks for its modes there, and its compiled list may not name them all
pub fn cast_modes(g: &Game, c: CardId) -> Option<(&[Vec<Effect>], usize)> {
    if g.registry.get(c).is_some_and(|i| i.resolve.is_some()) {
        return None;
    }
    spell_modes(g.db.get(c))
}

/// the permanent selection effect e targets ("destroy target ...", "deals N damage to target ...")
fn targeted(e: &Effect) -> Option<&Sel> {
    let to = match &e.to {
        Some(To::Sel(s)) => Some(&**s),
        _ => None,
    };
    e.what.as_ref().or(to).filter(|s| s.sel.as_deref() == Some("target"))
}

/// does effect e, of one mode of card c, target permanent m
fn effect_takes(g: &Game, p: PlayerId, c: CardId, e: &Effect, m: PermId) -> bool {
    targeted(e).is_some_and(|s| {
        crate::dsl::matches(g, p, m, s.filter.as_ref(), None)
            && (!matches!(e.kind.as_str(), "destroy" | "exile") || text_ok(g, p, c, m))
    })
}

/// does the mode target anything: Some(true) m is such a target, Some(false) it targets something else, None it
/// targets no permanent
pub fn mode_reach(g: &Game, p: PlayerId, c: CardId, mode: &[Effect], m: PermId) -> Option<bool> {
    mode.iter().any(|e| targeted(e).is_some()).then(|| mode.iter().any(|e| effect_takes(g, p, c, e, m)))
}

/// does a mode of card c take m off the battlefield (a destroy or an exile mode whose words m fits)
pub fn mode_takes(g: &Game, p: PlayerId, c: CardId, m: PermId) -> bool {
    let off = |e: &Effect| match (e.kind.as_str(), &e.n) {
        ("destroy" | "exile", _) => true,
        // damage that kills it
        ("damage", Some(Num::Int(n))) => match g.perm(m).loyalty.filter(|_| !g.is_creature(m)) {
            Some(loyalty) => loyalty as i64 <= *n as i64,
            None => g.is_creature(m) && etgh(g, m) as i64 <= *n as i64 && !repl::no_damage(g, m),
        },
        _ => false,
    };
    spell_modes(g.db.get(c))
        .is_some_and(|(modes, _)| modes.iter().flatten().any(|e| off(e) && effect_takes(g, p, c, e, m)))
}

/// attacking or blocking
pub fn fighting(g: &Game, m: PermId) -> bool {
    g.in_combat.contains(&m) || g.blocking.contains(&m)
}

/// how a removal spell's {X} limits its target
#[derive(Clone, Copy, PartialEq, Eq)]
enum XLimit {
    /// mana value X
    Exactly,
    /// mana value X or less
    AtMost,
    /// converge: mana value at most the number of colours spent ({X} and a coloured pip)
    Colours,
}

fn x_limit(name: &str) -> Option<XLimit> {
    match name {
        "Disembowel" => Some(XLimit::Exactly),
        "March of Otherworldly Light" | "Kozilek's Command" => Some(XLimit::AtMost),
        "Prismatic Ending" => Some(XLimit::Colours),
        _ => None,
    }
}

/// a removal spell of one mode whose {X} names what it can hit: cast only as aimed removal, which pays the X its target
/// asks (a generic cast would choose a target with X = 0)
pub fn x_aimed(g: &Game, c: CardId) -> bool {
    let d = g.db.get(c);
    x_limit(&d.name).is_some() && spell_modes(d).is_none()
}

fn mana_value(g: &Game, m: PermId) -> u32 {
    g.perm(m).cd.map_or(0, |c| g.db.get(c).cmc) // (a token's is 0)
}

/// may card c, cast with X = `x` (the colours spent, for converge), target m? true for a card with no such limit
pub fn x_allows(g: &Game, c: CardId, x: i32, m: PermId) -> bool {
    let (mv, x) = (mana_value(g, m) as i32, x.max(0));
    match x_limit(&g.db.get(c).name) {
        None => true,
        Some(XLimit::Exactly) => mv == x,
        Some(XLimit::AtMost | XLimit::Colours) => mv <= x,
    }
}

/// the {X} p pays to aim c at m, as generic mana and pips beyond its printed cost (None: c has no such {X}). For
/// converge the pips are other colours, one for each point of mana value past the first
pub fn x_extra(g: &Game, p: PlayerId, c: CardId, m: PermId) -> Option<(u32, String)> {
    let limit = x_limit(&g.db.get(c).name)?;
    let mv = mana_value(g, m);
    if limit != XLimit::Colours {
        return Some((mv, String::new()));
    }
    let more = mv.saturating_sub(1) as usize; // the printed {W} is the first colour
    let printed = &g.db.get(c).pips;
    let others: Vec<char> = "UBRGW".chars().filter(|x| !printed.contains(*x)).collect();
    let sets = (0u32..1 << others.len()).filter(|s| s.count_ones() as usize == more);
    let mut pips =
        sets.map(|s| others.iter().enumerate().filter(|(i, _)| s & (1 << i) != 0).map(|(_, &x)| x).collect::<String>());
    let Some(first) = pips.next() else { return Some((mv, "WUBRG".into())) }; // more colours than there are
    let found = std::iter::once(first.clone()).chain(pips).find(|x| x_payable(g, p, c, 0, x));
    Some((0, found.unwrap_or(first)))
}

fn x_payable(g: &Game, p: PlayerId, c: CardId, more: u32, syms: &str) -> bool {
    let (gn, pips) = crate::engine::cast::price_with(g, p, c, more, syms);
    crate::engine::mana::can_pay_price(g, p, c, gn, &pips, false)
}

/// what aiming c at m adds to its mana cost (for `cast::price_with`): the {X} that target's mana value asks, or
/// Bloodchief's Thirst's kicker ({2}{B}, for a mana value of 3 or more). None: the price does not depend on this target
pub fn target_add(g: &Game, p: PlayerId, c: CardId, m: PermId) -> Option<(u32, String)> {
    x_extra(g, p, c, m)
        .or_else(|| (&*g.db.get(c).name == "Bloodchief's Thirst" && mana_value(g, m) > 2).then(|| (2, "B".to_string())))
}

/// every mode of card c destroys or exiles a target (Destroy Evil), or it has no modes
fn every_mode_removes(d: &crate::cards::CardDef) -> bool {
    let removes = |e: &Effect| {
        matches!(e.kind.as_str(), "destroy" | "exile")
            && e.what.as_ref().is_some_and(|s| s.sel.as_deref() == Some("target"))
    };
    d.abilities.iter().all(|a| match a {
        Ability::Spell { effects } => effects
            .iter()
            .all(|e| e.kind != "modal" || e.modes.len() >= 2 && e.modes.iter().all(|m| m.iter().any(removes))),
        _ => true,
    })
}

/// the limits of a target that neither the `tgt` tag nor the compiled filter says, read from the card's text
/// (`tests/fix_vivi4.rs` lists the removal in the pool whose text limits its target and how each is held to it)
pub(crate) fn text_ok(g: &Game, p: PlayerId, c: CardId, m: PermId) -> bool {
    let d = g.db.get(c);
    let is_c = g.is_creature(m);
    let ty = || crate::engine::values::ptypes(g, m);
    let cre = |ok: &dyn Fn() -> bool| is_c && ok();
    match &*d.name {
        "Cut Down" => cre(&|| epow(g, m) + etgh(g, m) <= 5),
        "Destroy Evil" => ty().has(Types::ENCHANTMENT) || cre(&|| etgh(g, m) >= 4),
        "Exorcise" | "Make Your Move" => {
            ty().has(Types::ARTIFACT) || ty().has(Types::ENCHANTMENT) || cre(&|| epow(g, m) >= 4)
        }
        "Valorous Stance" | "Surgical Precision" => cre(&|| etgh(g, m) >= 4),
        "Repel Calamity" => cre(&|| epow(g, m) >= 4 || etgh(g, m) >= 4),
        "Warping Wail" => cre(&|| epow(g, m) <= 1 || etgh(g, m) <= 1),
        "Heartless Act" => cre(&|| !crate::impls::card_models3::has_counters(g, m)),
        "Clear a Path" => cre(&|| crate::dsl::has_kw(g, m, "defender")),
        "Divine Verdict" | "Puncturing Light" => fighting(g, m),
        "Smite" => g.block_pairs.iter().any(|x| x.0 == m),
        "Premature Burial" => entered_since_last_turn(g, p, m) && !colors_of(g, m).has('B'),
        "Skyclave Apparition" => !g.perm(m).token,
        "Power Word Kill" => !["angel", "demon", "devil"].iter().any(|t| crate::engine::values::has_type(g, m, t)),
        "Rending Vines" => {
            let hand = g.player(p).hand.iter().filter(|&&x| x != c).count();
            g.perm(m).cd.is_none_or(|x| g.db.get(x).cmc as usize <= hand)
        }
        _ => true,
    }
}

/// the opposing permanents p may target with removal of this kind (`tgt`: which permanent types). Python's
/// `legal_targets`.
/// q's lands that a removal of target kind `tgt` reaches beside q's permanents: any land for "target permanent", the
/// lands that are artifacts (an artifact land, every land under Mycosynth Lattice) for a kind that takes an artifact,
/// and, for a "blue permanent" (Red Elemental Blast), any land: it may have been made blue
pub fn reached_lands<'a>(g: &'a Game, q: PlayerId, tgt: &'a str, alsoart: bool) -> impl Iterator<Item = PermId> + 'a {
    let pl = g.player(q);
    let art = alsoart || matches!(tgt, "a" | "ae" | "ac" | "cae" | "cap" | "fa" | "fae");
    let lands = pl.lands.iter().copied().filter(|l| !pl.perms.contains(l));
    lands.filter(move |&l| matches!(tgt, "p" | "blue") || (art && is_artifact_perm(g, l)))
}

pub fn legal_targets(g: &Game, p: PlayerId, kind: &str, tgt: &str, mv4: bool, spell: Option<CardId>) -> Vec<PermId> {
    targets_of(g, p, kind, tgt, mv4, spell, None)
}

/// `legal_targets` for a copy of `spell`: its X is the original's (`x`), and nothing more is paid for it
pub fn copy_legal_targets(g: &Game, p: PlayerId, kind: &str, spell: CardId, x: i32) -> Vec<PermId> {
    let t = &g.db.get(spell).tags;
    targets_of(g, p, kind, t.str(Tag::Tgt).unwrap_or("c"), t.has(Tag::Mv4), Some(spell), Some(x))
}

fn targets_of(
    g: &Game,
    p: PlayerId,
    kind: &str,
    tgt: &str,
    mv4: bool,
    spell: Option<CardId>,
    copy_x: Option<i32>,
) -> Vec<PermId> {
    let mut res = vec![];
    let st = spell.map(|s| g.db.get(s));
    // the card's own removal, asked by its tag: the damage is what it would deal now
    let kind = match spell {
        Some(c) if g.db.get(c).tags.str(Tag::Rem) == Some(kind) => rem_now(g, p, c).unwrap_or(kind),
        _ => kind,
    };
    let stag = |t: Tag| st.is_some_and(|s| s.tag(t));
    for q in g.opps(p) {
        let pl = g.player(q);
        for m in pl.perms.iter().copied().chain(reached_lands(g, q, tgt, stag(Tag::Alsoart))) {
            if untargetable(g, m) {
                continue;
            }
            // a spell of card code takes what its own targets take (Dismantling Wave: no creature)
            if spell.is_some_and(|s| !crate::impls::slotted::takes_some(g, p, s, m)) {
                continue;
            }
            let is_c = g.is_creature(m);
            let cd = g.perm(m).cd.map(|c| g.db.get(c));
            let ty = crate::engine::values::ptypes(g, m);
            let ok = match tgt {
                "c" => is_c,
                "cp" => is_c || ty.has(Types::PLANESWALKER),
                "cap" => is_c || ty.has(Types::ARTIFACT) || ty.has(Types::PLANESWALKER),
                "ce" => is_c || ty.has(Types::ENCHANTMENT),
                "cep" => is_c || ty.has(Types::ENCHANTMENT) || ty.has(Types::PLANESWALKER), // --- card-models-3: Get Lost
                "nl" | "p" | "blue" => true,
                "c1" => is_c && (crate::engine::values::epow(g, m) <= 1 || etgh(g, m) <= 1), // Warping Wail
                "a" => ty.has(Types::ARTIFACT),
                "e" => ty.has(Types::ENCHANTMENT), // Tear
                "cna" => is_c && !ty.has(Types::ARTIFACT),
                "cae" => is_c || ty.has(Types::ARTIFACT) || ty.has(Types::ENCHANTMENT),
                "pw" => ty.has(Types::PLANESWALKER),
                "ae" => ty.has(Types::ARTIFACT) || ty.has(Types::ENCHANTMENT),
                "ac" => is_c || ty.has(Types::ARTIFACT),
                "fe" => {
                    // Crushing Canopy: an enchantment or a creature with flying
                    ty.has(Types::ENCHANTMENT) || (is_c && (g.perm(m).fly || crate::dsl::has_kw(g, m, "flying")))
                }
                "fa" => {
                    // Glorious Decay: an artifact, or a creature with flying that 4 damage kills
                    ty.has(Types::ARTIFACT)
                        || (is_c && (g.perm(m).fly || crate::dsl::has_kw(g, m, "flying")) && etgh(g, m) <= 4)
                }
                "fae" => {
                    // Carnivorous Canopy: an artifact, an enchantment or a creature with flying
                    ty.has(Types::ARTIFACT)
                        || ty.has(Types::ENCHANTMENT)
                        || (is_c && (g.perm(m).fly || crate::dsl::has_kw(g, m, "flying")))
                }
                _ => is_c,
            };
            if tgt == "blue" && !colors_of(g, m).has('U') {
                continue;
            }
            if stag(Tag::Nonblack) && colors_of(g, m).has('B') {
                continue;
            }
            if st.is_some_and(|s| &*s.name == "Skyclave Apparition") && g.perm(m).token {
                continue; // "nontoken permanent"
            }
            if stag(Tag::Evil) && !(ty.has(Types::ENCHANTMENT) || (is_c && etgh(g, m) >= 4)) {
                continue;
            }
            if stag(Tag::Verdict) && !fighting(g, m) {
                continue;
            }
            if LOCK_KINDS.contains(&kind) && !g.auras.is_empty() && cardcode::lock_factor(g, m) < 1.0 {
                continue;
            }
            if let Some(s) = st {
                if &*s.name == "Fatal Push" && crate::engine::values::mv_of(g, m) > 2 && !cardcode::revolt(g, p) {
                    continue;
                }
                if &*s.name == "Lay Down Arms"
                    && crate::engine::values::mv_of(g, m) > crate::impls::bulk_white::plains(g, p)
                {
                    continue; // mana value at most the Plains you control
                }
                if &*s.name == "Depressurize" && crate::engine::values::epow(g, m) > 3 {
                    continue; // -3/-0 must leave it at 0 power or less
                }
            }
            // damage to a planeswalker that takes its last loyalty removes it ("any target" names one too)
            let burnt = dmg_amount(kind, "dmg").zip(g.perm(m).loyalty).is_some_and(|(n, l)| !is_c && l <= n);
            let ok = ok || burnt && stag(Tag::Face);
            // another mode of the card takes it whatever its `rem` says: Abrade's artifact, Rip Apart's enchantment
            let other =
                stag(Tag::Alsoart) && ty.has(Types::ARTIFACT) && !is_c || spell.is_some_and(|s| mode_takes(g, p, s, m));
            if !other && (!ok || spell.is_some_and(|s| !in_target_filter(g, p, s, m, Some(kind)))) {
                continue;
            }
            if mv4 && crate::engine::values::mv_of(g, m) > 4 {
                continue;
            }
            if let Some(s) = st {
                let ward = crate::engine::ward::mana_ward(g, m);
                if ward > 0 && !can_pay(g, p, s.generic + ward, &s.pips, false) {
                    continue;
                }
            }
            if crate::engine::chars::abilities_on(g, m)
                && cd.is_some_and(|d| d.tag(Tag::Sauron))
                && ward_legends(g, p).is_empty()
            {
                continue; // ward: sacrifice a legend
            }
            if crate::engine::ward::card_ward_blocks(g, p, m, spell) {
                continue; // a card to discard (Forum Necroscribe) or 2 life (Strife Scholar) p does not have
            }
            if crate::impls::t12_kaalia_sythis::ward_blocks(g, p, m) {
                continue; // --- Tiers 1/2 (kaalia-sythis): Valgavoth's ward (sacrifice three nonland permanents)
            }
            if crate::engine::ward::sac_ward_blocks(g, p, m) {
                continue; // Ward—Sacrifice N permanents (Emrakul, the Exigent Doom): p has fewer than N to give
            }
            if crate::impls::fullauto_fixes::mv_ward_blocks(g, p, m) {
                continue; // Ulamog's Dreadsire's ward: p has nothing with mana value 1 or more to sacrifice
            }
            if let Some(s) = st
                && (protected_from(g, m, s.colors) || crate::impls::tymna_cards::hexproof_from(g, m, s.colors))
            {
                continue;
            }
            if let Some(s) = spell {
                let payable = || target_add(g, p, s, m).is_none_or(|(n, syms)| x_payable(g, p, s, n, &syms));
                let reached = match copy_x {
                    // a copy pays no {X} (it has the original's); a kicked target still asks the kicker's mana of it
                    Some(x) => x_allows(g, s, x, m) && (x_limit(&g.db.get(s).name).is_some() || payable()),
                    None => payable(),
                };
                if !reached {
                    continue; // the {X} or kicker that reaches this target can't be paid, or the {X} isn't the copy's
                }
            }
            if burnt && repl::no_damage(g, m) {
                continue;
            }
            if let Some(n) = dmg_amount(kind, "dmg").filter(|_| !other && !burnt)
                && (!is_c || etgh(g, m) > crate::impls::t3_aurelia::gisela_scale(g, q, n) || repl::no_damage(g, m))
            {
                continue; // (Gisela, Blade of Goldnight changes the damage)
            }
            if let Some(n) = dmg_amount(kind, "shrink")
                && (!is_c || etgh(g, m) > n)
            {
                continue;
            }
            if kind == "zero" && (!is_c || etgh(g, m) - g.perm(m).tgh > 0) {
                continue; // base 0/0: dies unless pumped
            }
            if stag(Tag::Newonly) && !entered_since_last_turn(g, p, m) {
                continue;
            }
            if (kind == "destroy" || kind.starts_with("dmg")) && indestructible(g, m) {
                continue;
            }
            res.push(m);
        }
    }
    if let Some(c) = spell
        && let Some(slot) = crate::dsl::spell_slot(g, c, None)
    {
        res.retain(|&m| crate::dsl::slot_takes(g, p, &slot, m, None, spell)); // the words of the card
    }
    if tgt == "p" {
        // "target permanent": the lands come after every nonland permanent, so the first of equal values is no land
        res.sort_by_key(|&m| {
            let pl = g.player(g.perm(m).owner);
            pl.lands.contains(&m) && !pl.perms.contains(&m)
        });
    }
    res
}

/// Abrade, Suplex, Glorious Decay: the mode of the spell is read from what it is aimed at (damage at a creature,
/// destroy at an artifact), so a new target may not change that (CR 115.7)
pub fn keeps_mode(g: &Game, c: CardId, old: PermId, new: PermId) -> bool {
    let t = &g.db.get(c).tags;
    !(t.has(Tag::Alsoart) || t.str(Tag::Tgt) == Some("fa")) || g.is_creature(old) == g.is_creature(new)
}

/// the lands of the lands lists that are artifacts or enchantments too (artifact lands, Urza's Saga; under Mycosynth
/// Lattice every land), each with its controller: a mass effect that names those types reaches them
pub fn typed_lands(g: &Game) -> Vec<(PlayerId, PermId)> {
    let mut out = vec![];
    for q in g.players.iter().filter(|q| q.alive) {
        let lands = q.lands.iter().copied().filter(|m| !q.perms.contains(m));
        let lands = lands.filter(|&m| g.perm(m).on_bf && !g.perm(m).phased);
        let typed = |m| {
            let t = crate::engine::values::ptypes(g, m);
            t.has(Types::ARTIFACT) || t.has(Types::ENCHANTMENT)
        };
        out.extend(lands.filter(|&m| typed(m)).map(|m| (q.id, m)));
    }
    out
}

/// CR 704.5g, 704.5h, 704.5i: `n` more damage from the current source (`Game::damage_src`) destroys `m`: a creature
/// then has lethal damage marked on it, or any at all from a deathtouch source; a planeswalker has no loyalty left.
/// (Damage aimed at anything else is a card's "destroy target artifact" mode, Abrade: it destroys.)
pub fn damage_destroys(g: &Game, m: PermId, n: i32) -> bool {
    let creature = g.is_creature(m);
    let loyalty = g.perm(m).loyalty.filter(|_| crate::engine::values::ptypes(g, m).has(Types::PLANESWALKER));
    let deadly = || n > 0 && g.damage_src.is_some_and(|s| crate::engine::life::has_deathtouch(g, s));
    match (creature, loyalty) {
        (false, None) => true,
        _ => {
            (creature && (n >= crate::engine::life::toughness_left(g, m) || deadly()))
                || loyalty.is_some_and(|l| n >= l)
        }
    }
}

/// actor removes m (kind: 'destroy', 'exile', 'bounce', 'tuck', 'top', 'dmgN', 'shrinkN', 'zero', a lock ...) with
/// spell, if any. Python's `apply_removal`.
pub fn apply_removal(g: &mut Game, actor: Option<PlayerId>, m: PermId, kind: &str, spell: Option<CardId>) -> Res {
    let owner = g.perm(m).owner;
    let mut kind: Sym = intern(kind);
    let damage = dmg_amount(kind, "dmg")
        .map(|n| crate::engine::damage::chosen_amount(g, actor, g.damage_src, owner, n))
        .transpose()?;
    if let Some(d) = damage {
        kind = intern(&format!("dmg{d}")); // what is dealt, after everything that changes the amount
    }
    // hexproof doesn't stop its controller's own spell (CR 702.11b); shroud and protection still do (an edict or a wipe
    // targets nothing)
    let blocked = if actor == Some(owner) && !matches!(kind, "edict" | "wipe") {
        let colors = spell.map(|c| g.db.get(c).colors).unwrap_or_default();
        g.perm(m).phased || crate::engine::values::untargetable_by_its_controller(g, m, colors)
    } else {
        untargetable(g, m)
    };
    if !g.perm(m).on_bf || blocked {
        return Ok(());
    }
    if let Some(a) = actor.filter(|&a| a != owner) {
        crate::impls::bites::becomes_target(g, m, a)?; // Tenured Concocter: "becomes the target of ... an opponent controls"
        crate::impls::green_cards::becomes_target(g, m, a)?; // Cactarantula
    }
    if !matches!(&*kind, "edict" | "wipe") && crate::impls::t6_copies::image_targeted(g, m)? && !g.perm(m).on_bf {
        return Ok(()); // --- card-models-2: a Phantasmal Image that became the target is sacrificed
    }
    if let Some(d) = damage
        && (d <= 0 || crate::engine::life::damage_is_prevented(g, g.damage_src, m))
    {
        // nothing is dealt, so there is nothing to protect against; ward triggers on the targeting all the same
        if actor.map_or(Ok(true), |a| crate::engine::damage::ward(g, a, m))? && d > 0 {
            crate::glog!(g, "    the damage to {} is prevented", g.perm(m).name);
        }
        return Ok(());
    }
    if let Some(d) = damage
        && crate::engine::damage::is_walker(g, m)
        && d < g.perm(m).loyalty.unwrap_or(0)
    {
        // damage a planeswalker survives takes that much loyalty
        if actor.map_or(Ok(true), |a| crate::engine::damage::ward(g, a, m))? {
            g.damage_dealt = d;
            crate::engine::damage::lose_loyalty(g, m, d);
            crate::glog!(g, "    {} ({}) is dealt {d} damage", g.perm(m).name, g.player(owner).name);
        }
        return check_state(g);
    }
    if (kind == "destroy" || kind.starts_with("dmg")) && indestructible(g, m) && !crate::engine::damage::is_walker(g, m)
    {
        // damage is dealt to it all the same and stays marked (CR 702.12b); an opponent's source pays ward first
        let src = g.damage_src;
        if let Some(n) = damage
            && g.is_creature(m)
            && actor.map_or(Ok(true), |a| crate::engine::damage::ward(g, a, m))?
        {
            survive_damage(g, src, m, n, spell)?;
        }
        crate::glog!(g, "    {} ({}) is indestructible", g.perm(m).name, g.player(owner).name);
        if spell.is_some_and(|s| &*g.db.get(s).name == "Assassin's Trophy") {
            optional_land_ramp(g, owner, 1, false)?; // the search does not ask whether it was destroyed
        }
        return Ok(());
    }
    if dmg_amount(kind, "dmg").is_none_or(|n| damage_destroys(g, m, n))
        && ai::protect_response(g, owner, m, kind, actor, spell)?
    {
        crate::glog!(g, "    {} protects {}", g.player(owner).name, g.perm(m).name);
        crate::holdstats::protected(g, owner, m);
        return Ok(());
    }
    apply_removal_rest(g, actor, m, kind, spell)
}

/// `n` damage from `src` that doesn't kill creature m, or is dealt to an indestructible one
fn survive_damage(g: &mut Game, src: Option<PermId>, m: PermId, n: i32, spell: Option<CardId>) -> Res {
    g.damage_dealt = n;
    crate::engine::life::put_damage(g, src, m, n);
    if g.is_creature(m) && crate::engine::values::ptypes(g, m).has(Types::PLANESWALKER) && g.perm(m).loyalty.is_some() {
        crate::engine::damage::lose_loyalty(g, m, n); // a creature that is a planeswalker too loses both (CR 120.3c)
    }
    if spell.is_some_and(|s| g.db.get(s).tags.has(Tag::Exiledie)) {
        let st = g.turn_stamp();
        g.perm_mut(m).data.set(DataKey::ExileIfDies, Val::Stamp(st));
    }
    crate::engine::life::damaged_creature(g, m, n)?;
    crate::engine::life::die_without_toughness(g, &[m])
}

/// --- phase4-search-b: actor's removal of m once its owner has not protected it: ward, then the removal itself (the
/// second half of `apply_removal`, also a protection playout's "let it resolve")
pub fn apply_removal_rest(g: &mut Game, actor: Option<PlayerId>, m: PermId, kind: Sym, spell: Option<CardId>) -> Res {
    let owner = g.perm(m).owner;
    let src = g.damage_src.take(); // (nothing this removal sets off deals its damage)
    if !g.perm(m).on_bf {
        return Ok(());
    }
    // ward: any spell or ability an opponent controls that targets m (`ward::pay_ward`)
    if let Some(a) = actor.filter(|&a| a != owner)
        && !crate::engine::damage::ward(g, a, m)?
    {
        return Ok(());
    }
    if g.perm(m).cd.is_some() && spell.is_some() && actor != Some(owner) && !cardcode::removal_taxes(g, actor, m, kind)?
    {
        return Ok(());
    }
    if let Some(n) = dmg_amount(kind, "dmg")
        && (n <= 0 || crate::engine::life::damage_is_prevented(g, src, m))
    {
        if n > 0 {
            crate::glog!(g, "    the damage to {} is prevented", g.perm(m).name);
        }
        return Ok(());
    }
    // a creature already to die of this event's damage takes the rest and is not removed again
    if let Some(n) = dmg_amount(kind, "dmg")
        && crate::engine::damage::dying(g, m)
    {
        return survive_damage(g, src, m, n, spell);
    }
    // damage short of lethal stays marked, and only damage (a card that exiles "instead" still waits for the death)
    if let Some(n) = dmg_amount(kind, "dmg")
        && g.is_creature(m)
        && !src.is_some_and(|s| crate::engine::life::has_deathtouch(g, s))
        && n < crate::engine::life::toughness_left(g, m)
    {
        crate::glog!(g, "    {} ({}) is dealt {} damage and survives", g.perm(m).name, g.player(owner).name, n);
        return survive_damage(g, src, m, n, spell);
    }
    let mut cause = "destroy";
    if let Some(n) = dmg_amount(kind, "dmg") {
        g.damage_dealt = n;
        // from a source with wither or infect it is counters, which stay if it isn't destroyed
        if g.is_creature(m)
            && src
                .is_some_and(|s| crate::engine::combat::kw(g, s, "wither") || crate::engine::combat::kw(g, s, "infect"))
        {
            let by = src.map_or(owner, |s| g.perm(s).owner); // the counters are the source's controller's to put
            repl::put_counters(g, by, m, -n);
            if etgh(g, m) <= 0 {
                cause = "sba";
            } else if !src.is_some_and(|s| crate::engine::life::has_deathtouch(g, s))
                && crate::engine::life::toughness_left(g, m) > 0
            {
                // no counters could be put on it (Melira): it took the damage and is not destroyed
                return crate::engine::life::damaged_creature(g, m, n);
            }
        }
        if crate::engine::damage::is_walker(g, m) {
            crate::engine::damage::lose_loyalty(g, m, n);
            cause = "sba";
        }
    }
    if let (Some(n), Some(a)) = (dmg_amount(kind, "dmg"), actor)
        && !g.is_creature(m)
        && g.perm(m).loyalty.is_some()
    {
        // damage to a planeswalker takes loyalty (CR 120.3c), it does not destroy it
        let (cd, before) = (g.perm(m).cd, g.perm(m).loyalty);
        crate::human::choices::apply_damage(g, a, crate::human::Target::Perm(m), n, "damage", "burn")?;
        if !g.perm(m).on_bf || g.perm(m).loyalty != before {
            g.last_removed = Some((cd, owner, kind, Some(a))); // it hit: `life::removal_damage` (lifelink) reads it
        }
        return Ok(());
    }
    crate::glog!(g, "    {} ({}) is removed: {}", g.perm(m).name, g.player(owner).name, kind);
    if let Some(n) = dmg_amount(kind, "dmg") {
        crate::engine::life::damaged_creature(g, m, n)?;
    }
    g.last_removed = Some((g.perm(m).cd, owner, kind, actor));
    if let Some(a) = actor {
        crate::t6stats::removal_hit(g, a, spell, owner);
        crate::holdstats::removal_hit(g, a, m, spell);
    }
    if kind == "exile"
        && let Some(src) = g.rem_src
        && card_name(g, src) == Some("Skyclave Apparition")
    {
        // its owner gets an Illusion when the Apparition leaves
        let cd = g.perm(m).cd;
        cardcode::apparition_note(g, src, cd, owner);
    }
    let name = g.perm(m).name;
    *g.player_mut(owner).lost_names.entry(name).or_insert(0) += 1;
    if pval(g, m) >= 5.0 {
        g.player_mut(owner).stat("threats_lost", 1);
    }
    let (power, mv, tgh) = (epow(g, m), crate::engine::values::mv_of(g, m), g.perm(m).tgh);
    let st = spell.map(|s| g.db.get(s).tags.clone()).unwrap_or_default();
    if kind.starts_with("dmg") {
        // damage: the death waits for the rest of the event's
        crate::engine::damage::kill(g, m, intern(cause), actor, st.has(Tag::Noregen), st.has(Tag::Exiledie))?;
    } else if st.has(Tag::Exiledie) && (kind == "destroy" || kind.starts_with("shrink")) {
        exile_perm(g, m)?; // Scorching Dragonfire: exiled instead of dying
    } else if let Some(n) = dmg_amount(kind, "shrink") {
        if etgh(g, m) <= n {
            die(g, m, "sba")?; // -X/-X: toughness 0, no regeneration
        }
    } else if kind == "zero" {
        if etgh(g, m) - g.perm(m).tgh <= 0 {
            die(g, m, "sba")?; // Multiply by Zero: base 0/0 (counters still count)
        }
    } else if kind == "destroy" && g.player(owner).lands.contains(&m) {
        crate::impls::fixes::destroy_land(g, owner, m)?;
    } else if kind == "destroy" {
        g.noregen = st.has(Tag::Noregen);
        let prev = std::mem::replace(&mut g.destroyer, actor); // Karmic Justice: who destroyed it
        let r = die(g, m, intern(cause));
        g.noregen = false;
        g.destroyer = prev;
        r?;
    } else if kind == "exile" {
        exile_perm(g, m)?;
    } else if kind == "top" {
        leave(g, m)?; // Plan for All Outcomes: on top of the library
        to_zone_card(g, m, Zone::Top);
    } else if kind == "bounce" {
        bounce(g, m)?;
    } else if kind == "tuck" {
        tuck(g, m)?;
    } else if kind == "topbot" {
        crate::impls::bulk_blue::top_or_bottom(g, m)?; // Sudden Setback, Vanish from Sight: its owner chooses
    } else if matches!(kind, "elk" | "mutate" | "forest" | "moon" | "coward") {
        cardcode::transform_away(g, m, kind)?;
    } else if LOCK_KINDS.contains(&kind) {
        cardcode::apply_lock(g, actor, m, kind)?; // Arrest, Encrust ...
    }
    if let Some(s) = spell {
        let t = g.db.get(s).tags.clone();
        let sname = g.db.get(s).name.to_string();
        if t.has(Tag::Rgain) {
            gain(g, owner, power)?; // Swords to Plowshares
        }
        if t.has(Tag::Rland) {
            optional_land_ramp(g, owner, 1, sname != "Assassin's Trophy")?; // Path to Exile: tapped; the Trophy's is not
        }
        if let Some(n) = t.int(Tag::Rtok) {
            let color = if sname.contains("Reality") { "" } else { "G" };
            make_tokens(g, owner, Tokens { color: Some(Colors::from_letters(color)), ..Tokens::new(1, n) })?;
        }
        if let Some(a) = actor {
            if t.has(Tag::Losemv) {
                lose_life(g, a, mv as i32, Some(a), "other", None)?; // Feed the Swarm
            }
            if t.has(Tag::Gaintgh) {
                gain(g, a, tgh)?; // Noxious Gearhulk
            }
        }
        if t.has(Tag::Enddraw) && !g.in_combat.contains(&m) {
            draw(g, owner, 1, false)?; // Prophesied End
        }
    }
    check_state(g)
}

/// m entered the battlefield after p's last turn ended (Premature Burial)
pub fn entered_since_last_turn(g: &Game, p: PlayerId, m: PermId) -> bool {
    g.perm(m).born > g.player(p).last_turn_end
}

/// a permanent's enters-the-battlefield removal (or an Aura's lock: attached as it resolves)
pub fn etb_removal(g: &mut Game, p: PlayerId, m: PermId) -> Res {
    let cd = g.perm(m).cd.unwrap();
    let db = g.db.clone();
    let rem = db.get(cd).tags.str(Tag::Rem).unwrap_or("destroy");
    if !LOCK_KINDS.contains(&rem) {
        let prev = g.rem_src.replace(m);
        // (an Aura cast at a target takes that one: `cast::resolve` has checked it)
        let aimed =
            g.cast_target.filter(|&t| crate::engine::zones::rem_is_static(rem) && !g.aura_put && g.perm(t).on_bf);
        let r = match aimed {
            Some(t) => apply_removal(g, Some(p), t, rem, Some(cd)),
            None => etb_removal_pick(g, p, m),
        };
        g.rem_src = prev;
        return r;
    }
    if g.aura_put {
        return Ok(()); // put onto the battlefield (Zur): no target; placed by Zur
    }
    let prev = g.rem_src.replace(m);
    // (their own hexproof permanent may be the target; `apply_removal` asks about shroud and protection)
    let chosen = g.cast_target.filter(|&t| g.perm(t).on_bf && (g.perm(t).owner == p || !untargetable(g, t)));
    let r = match chosen {
        Some(t) => apply_removal(g, Some(p), t, rem, Some(cd)), // the target chosen as it was cast
        None => etb_removal_pick(g, p, m),
    };
    g.rem_src = prev;
    r?;
    if g.perm(m).on_bf && g.perm(m).attached.is_none() {
        leave(g, m)?; // nothing to enchant: the Aura goes to the graveyard
        to_zone_card(g, m, Zone::Gy);
    }
    Ok(())
}

fn etb_removal_pick(g: &mut Game, p: PlayerId, m: PermId) -> Res {
    if crate::human::is_human(g, p) {
        return crate::human::choices::etb_removal(g, p, m);
    }
    let cd = g.perm(m).cd.unwrap();
    let Some(best) = etb_removal_ai(g, p, cd) else { return Ok(()) };
    let db = g.db.clone();
    let rem = db.get(cd).tags.str(Tag::Rem).unwrap_or("destroy");
    apply_removal(g, Some(p), best, rem, Some(cd))
}

/// the AI's target for an enters trigger of removal (card `cd`): the opposing permanent worth most, if it is worth 2 or more.
/// Pure.
pub fn etb_removal_ai(g: &Game, p: PlayerId, cd: CardId) -> Option<PermId> {
    let t = &g.db.get(cd).tags;
    let rem = t.str(Tag::Rem).unwrap_or("destroy");
    let tg = legal_targets(g, p, rem, t.str(Tag::Tgt).unwrap_or("c"), t.has(Tag::Mv4), Some(cd));
    max_by(&tg, |x| pval(g, x)).filter(|&best| pval(g, best) >= 2.0)
}

/// the permanents an enters trigger of removal (permanent `m`, card `cd`) may target: a person's set is the card's legal
/// targets (`human::legal::spell_targets`, but not the permanent itself), the AI's is `legal_targets`. Pure.
/// "return target spell or permanent" (Venser), "return target creature" (Man-o'-War), "1 damage to target creature"
/// (Forge Devil): the creature that entered is a legal target of its own trigger
const MAY_TARGET_ITSELF: [&str; 3] = ["Venser, Shaper Savant", "Man-o'-War", "Forge Devil"];

/// the enters triggers of the card tags that say "you may" or "up to one" target: the others must take a target
const OPTIONAL_TARGET: [&str; 2] = ["Noxious Gearhulk", "Skyclave Apparition"];

pub fn etb_target_optional(g: &Game, cd: CardId) -> bool {
    OPTIONAL_TARGET.contains(&&*g.db.get(cd).name)
}

pub fn etb_removal_cands(g: &Game, p: PlayerId, m: PermId, cd: CardId) -> Vec<PermId> {
    let t = &g.db.get(cd).tags;
    if crate::human::human_of(g, p).is_none() {
        let tg = legal_targets(
            g,
            p,
            t.str(Tag::Rem).unwrap_or("destroy"),
            t.str(Tag::Tgt).unwrap_or("c"),
            t.has(Tag::Mv4),
            Some(cd),
        );
        // a trigger that must take a target takes one of its controller's when there is no other (CR 603.3d)
        if !tg.is_empty() || etb_target_optional(g, cd) {
            return tg;
        }
    }
    printed_targets(g, p, m, cd)
}

/// the permanents the card's words allow, whoever controls them
fn printed_targets(g: &Game, p: PlayerId, m: PermId, cd: CardId) -> Vec<PermId> {
    crate::human::legal::spell_targets(g, p, cd)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|x| match x {
            crate::human::Target::Perm(x) if x != m || MAY_TARGET_ITSELF.contains(&&*g.db.get(cd).name) => Some(x),
            _ => None,
        })
        .collect()
}

/// the target a mandatory enters removal is left with when nothing is worth taking: the best of an opponent's, else
/// the least of its controller's own
pub fn etb_forced_target(g: &Game, p: PlayerId, m: PermId, cd: CardId) -> Option<PermId> {
    if etb_target_optional(g, cd) {
        return None;
    }
    let tg = etb_removal_cands(g, p, m, cd);
    let theirs: Vec<PermId> = tg.iter().copied().filter(|&x| g.perm(x).owner != p).collect();
    max_by(&theirs, |x| pval(g, x)).or_else(|| max_by(&tg, |x| -pval(g, x)))
}

/// an enters trigger's removal of the chosen permanent `x` (the source is permanent `m`)
pub fn etb_removal_apply(g: &mut Game, p: PlayerId, m: PermId, x: PermId) -> Res {
    let cd = g.perm(m).cd.unwrap();
    let db = g.db.clone();
    let rem = db.get(cd).tags.str(Tag::Rem).unwrap_or("destroy");
    let prev = g.rem_src.replace(m);
    let r = apply_removal(g, Some(p), x, rem, Some(cd));
    g.rem_src = prev;
    r
}

/// Permanents that leave the battlefield from here to `batch_end` leave at the same time (`Game::cur_batch`): a board
/// wipe, one step of combat damage, the state-based actions of one check. Returns what `batch_end` is given.
pub(crate) fn batch_begin(g: &mut Game) -> Option<u32> {
    g.batch += 1;
    g.cur_batch.replace(g.batch)
}

pub(crate) fn batch_end(g: &mut Game, prev: Option<u32>) {
    g.cur_batch = prev;
    if prev.is_none() {
        g.batch_left.clear();
    }
}

/// run `f`, whose removals are one event (damage to several creatures at once): their deaths happen together (CR 704.3),
/// and nothing they trigger resolves before the last of them
pub(crate) fn at_once(g: &mut Game, f: impl FnOnce(&mut Game) -> Res) -> Res {
    let batch = batch_begin(g);
    g.resolving += 1;
    // the event: nothing dies or is looked at until all of it is dealt, so every amount is worked out on the same board
    let outer = g.dmg_event.is_none();
    if outer {
        g.dmg_event = Some(Box::default());
    }
    let mut r = f(g);
    let mut look = false;
    if outer && let Some(e) = g.dmg_event.take() {
        look = e.skipped;
        if r.is_ok() {
            r = e.finish(g);
        }
    }
    g.resolving -= 1;
    batch_end(g, batch);
    r?;
    if look {
        check_state(g)?;
    }
    if g.resolving == 0 && !g.trig_queue.is_empty() && !g.over {
        crate::engine::stack::flush_triggers(g)?;
    }
    Ok(())
}

/// a board wipe of this kind resolves (card: the wipe spell, whose tags matter). Python's `apply_wipe`.
/// card: the wipe spell (its tags matter: Toxic Deluge), None for a wipe with no card
pub fn apply_wipe(g: &mut Game, p: PlayerId, kind: Sym, card: Option<CardId>, ctx: &Ctx) -> Res {
    crate::t6stats::wipe(g, p, card);
    let prev_batch = batch_begin(g); // creatures destroyed together die simultaneously
    let prev = g.destroyer.replace(p); // Karmic Justice: who destroyed them
    g.resolving += 1;
    // --- Tiers 4/5 (miirym): Wrathful Red Dragon sees each Dragon dealt the wipe's damage, dying with them or not
    let wrath = if kind == "dmg13" { crate::impls::t45_miirym::wrathful_wipe(g, 13) } else { vec![] };
    // "They can't be regenerated" (Wrath of God: the card's `noregen` tag)
    let prev_noregen = g.noregen;
    g.noregen |= card.is_some_and(|c| g.db.get(c).tag(Tag::Noregen));
    let r = if matches!(kind, "dmg13" | "nib") {
        // damage: all of it is worked out and dealt before anything dies of it
        at_once(g, |g| apply_wipe_inner(g, p, kind, card, ctx))
    } else {
        apply_wipe_inner(g, p, kind, card, ctx)
    };
    g.noregen = prev_noregen;
    batch_end(g, prev_batch);
    g.destroyer = prev;
    let r = r.and_then(|_| crate::impls::t45_miirym::wrathful_after_wipe(g, wrath));
    g.resolving -= 1;
    r?;
    if g.resolving == 0 && !g.trig_queue.is_empty() {
        crate::engine::stack::flush_triggers(g)?;
    }
    Ok(())
}

fn apply_wipe_inner(g: &mut Game, p: PlayerId, kind: Sym, card: Option<CardId>, ctx: &Ctx) -> Res {
    crate::glog!(g, "    board wipe resolves ({})", kind);
    if crate::impls::sweepers::is_kind(kind) {
        return crate::impls::sweepers::resolve(g, p, kind, ctx);
    }
    let mut victims: Vec<PlayerId> = match kind {
        "rift" | "vandal" => g.opps(p).collect(),
        // the player River's Rebuke / Settle the Wreckage targets, still a legal target as it resolves
        "rebuke" | "settle" => ctx
            .victim
            .filter(|&v| {
                let c = Colors::from_letters(if kind == "settle" { "W" } else { "U" });
                crate::engine::values::may_target_player(g, p, v, c)
            })
            .into_iter()
            .collect(),

        _ => g.players.iter().filter(|q| q.alive).map(|q| q.id).collect(),
    };
    let deluge_x = ctx.deluge_x;
    if kind == "minus" && card.is_some_and(|c| g.db.get(c).tag(Tag::Deluge)) {
        let x = match ctx.deluge_x {
            Some(x) => x, // practice mode: the person chose X
            None => {
                let xs: Vec<i32> = g
                    .opps(p)
                    .flat_map(|q| g.player(q).perms.iter().copied())
                    .filter(|&m| g.is_creature(m))
                    .map(|m| etgh(g, m))
                    .collect();
                xs.iter().copied().max().unwrap_or(1).min(10) // Toxic Deluge: pay X life
            }
        };
        lose_life(g, p, x, Some(p), "other", None)?;
    }
    let modes: Vec<Sym> = if matches!(kind, "farewell" | "austere2") {
        let m = if crate::human::is_human(g, p) {
            crate::human::choices::wipe_modes(g, p, kind)?
        } else {
            ai::wipe_modes(g, p, kind)
        };
        crate::glog!(g, "      modes: {:?}", m);
        m
    } else {
        vec![]
    };
    if kind == "vandal" {
        victims = g.opps(p).collect();
    }
    // Nibelheim Aflame's creature is the target chosen as it was cast
    NIB_SRC.with(|c| c.set(if kind == "nib" { ctx.host } else { None }));
    for (i, &q) in victims.iter().enumerate() {
        if g.over {
            NIB_SRC.with(|c| c.set(None));
            return Ok(());
        }
        // --- phase4-search-b: what the wipe response's search needs to play the rest of the wipe in a copy
        WIPE_CTX.with(|w| {
            *w.borrow_mut() =
                Some(WipeCtx { caster: p, kind, modes: modes.clone(), deluge_x, rest: victims[i + 1..].to_vec() })
        });
        let prot = ai::wipe_response(g, q, kind, p)?;
        WIPE_CTX.with(|w| *w.borrow_mut() = None);
        let r = wipe_victim(g, p, kind, q, prot, &modes, deluge_x);
        if r.is_err() {
            NIB_SRC.with(|c| c.set(None));
        }
        r?;
    }
    NIB_SRC.with(|c| c.set(None));
    wipe_finish(g, kind, &modes)
}

/// --- phase4-search-b: a wipe of p's in progress (`apply_wipe_inner`), while one victim decides its response: the
/// wipe's modes and X, and the victims still to come
#[derive(Clone)]
pub struct WipeCtx {
    pub caster: PlayerId,
    pub kind: Sym,
    pub modes: Vec<Sym>,
    pub deluge_x: Option<i32>,
    pub rest: Vec<PlayerId>,
}

thread_local! {
    /// Nibelheim Aflame's creature when a person chose it as they cast it (None: the caster's biggest creature)
    static NIB_SRC: std::cell::Cell<Option<PermId>> = const { std::cell::Cell::new(None) };
}

thread_local! {
    pub static WIPE_CTX: std::cell::RefCell<Option<WipeCtx>> = const { std::cell::RefCell::new(None) };
}

/// q's permanents a wipe of `kind` looks at: one that names artifacts or enchantments reaches the lands on the lands
/// list too (an artifact land; under Mycosynth Lattice every land)
pub fn in_reach(g: &Game, q: PlayerId, kind: &str) -> Vec<PermId> {
    let pl = g.player(q);
    let mut out = pl.perms.clone();
    if matches!(kind, "vandal" | "farewell" | "austere2") {
        out.extend(pl.lands.iter().copied().filter(|m| !pl.perms.contains(m)));
    }
    out
}

/// p's wipe of `kind` hits q's permanents, q having answered `prot` ('all', 'indes' or none)
pub fn wipe_victim(
    g: &mut Game,
    p: PlayerId,
    kind: Sym,
    q: PlayerId,
    prot: Option<Sym>,
    modes: &[Sym],
    deluge_x: Option<i32>,
) -> Res {
    let destroyish = ["destroy", "dmg13", "austere", "nib", "austere2", "vandal"];
    if prot == Some("all") {
        return Ok(());
    }
    let (mut biggest, mut x_dmg) = (None, 0);
    if kind == "nib" {
        let cr: Vec<PermId> = g.player(p).perms.iter().copied().filter(|&m| g.is_creature(m)).collect();
        biggest = NIB_SRC.with(|c| c.get()).filter(|m| cr.contains(m)).or_else(|| max_by(&cr, |m| epow(g, m) as f64));
        x_dmg = biggest.map_or(0, |b| epow(g, b));
    }
    let mon_q = crate::impls::marchesa::monument_live(g, q); // q's creatures are indestructible: -X/-X still kills them
    // the wipe destroys its victims together (CR 701.8 destroy, 702.12b indestructible: it is checked as they all go), but
    // the engine one at a time: with q's Monument among them, it goes last, or its statics would be off for the creatures after it
    let mut order = in_reach(g, q, kind);
    if mon_q {
        order.sort_by_key(|&m| &*g.perm(m).name == crate::impls::marchesa::MONUMENT); // stable: false first
    }
    for m in order {
        if !g.perm(m).on_bf {
            continue;
        }
        if g.perm(m).phased || (prot == Some("indes") && destroyish.contains(&kind)) {
            continue;
        }
        let ty = crate::engine::values::ptypes(g, m);
        let cre = g.is_creature(m);
        let cmc = g.perm(m).cd.map(|_| crate::engine::values::mv_of(g, m));
        let wiped = g.perm(m).name.to_string();
        if !g.player(q).perms.contains(&m) {
            // a land of the lands list: destroyed, or exiled by Farewell
            let has = |mode: &str, t: Types| modes.contains(&mode) && ty.has(t);
            let hit = if kind == "vandal" {
                ty.has(Types::ARTIFACT)
            } else {
                has("art", Types::ARTIFACT) || has("ench", Types::ENCHANTMENT)
            };
            if hit {
                if kind == "farewell" {
                    crate::engine::turn::remove_land(g, q, m, Some(Zone::Exile));
                } else {
                    crate::impls::fixes::destroy_land(g, q, m)?;
                }
            }
            continue;
        }
        match kind {
            "vandal" => {
                if ty.has(Types::ARTIFACT) {
                    die(g, m, "destroy")?;
                }
            }
            "farewell" | "austere2" => {
                let has_mode = |k: &str| modes.contains(&k);
                let hit = (has_mode("art") && ty.has(Types::ARTIFACT))
                    || (has_mode("ench") && ty.has(Types::ENCHANTMENT))
                    || (has_mode("cre") && cre)
                    || (has_mode("le3") && cre && cmc.is_none_or(|c| c <= 3))
                    || (has_mode("ge4") && cre && cmc.is_some_and(|c| c >= 4));
                if hit {
                    if kind == "farewell" { exile_perm(g, m)? } else { die(g, m, "destroy")? }
                }
            }
            "rift" | "rebuke" => {
                if g.perm(m).token {
                    leave(g, m)?
                } else {
                    bounce(g, m)?
                }
            }
            _ if !cre => {}
            "evac" => {
                // Evacuation: all creatures to owners' hands
                if g.perm(m).token { leave(g, m)? } else { bounce(g, m)? }
            }
            "minus" if deluge_x.is_some() => {
                if etgh(g, m) <= deluge_x.unwrap() {
                    // -X/-X: only toughness X or less. That is no destruction (CR 704.5f): neither indestructible nor
                    // regeneration stops it
                    die(g, m, "sba")?;
                }
            }
            "destroy" => die(g, m, "destroy")?,
            "minus" => die(g, m, "sba")?,
            "exile" => exile_perm(g, m)?,
            "settle" if g.in_combat.contains(&m) => exile_perm(g, m)?, // the attacking creatures only
            "dmg13" => {
                if crate::engine::life::strike(g, p, None, m, 13)? {
                    crate::engine::damage::kill(g, m, intern("destroy"), Some(p), g.noregen, false)?;
                }
            }
            "austere" => {
                if cmc.is_some_and(|c| c >= 4) {
                    die(g, m, "destroy")?;
                }
            }
            "nib" if Some(m) != biggest && crate::engine::life::strike(g, p, biggest, m, x_dmg)? => {
                crate::engine::damage::kill(g, m, intern("destroy"), Some(p), g.noregen, false)?;
            }
            _ => {}
        }
        let line = |g: &Game| format!("      {} ({}) is removed by the wipe ({})", wiped, g.player(q).name, kind);
        if !g.perm(m).on_bf && !g.perm(m).phased {
            crate::glog!(g, "{}", line(g));
        } else if crate::engine::damage::dying(g, m) && g.log.is_some() {
            let text = line(g); // (a death by damage waits for the end of the event)
            crate::engine::damage::note_death(g, m, || text);
        }
    }
    Ok(())
}

/// the end of a wipe: Farewell's graveyards, then state-based actions
pub fn wipe_finish(g: &mut Game, kind: Sym, modes: &[Sym]) -> Res {
    if kind == "farewell" && modes.contains(&"gy") {
        // Farewell: exile all graveyards
        for q in &mut g.players {
            let gy = std::mem::take(&mut q.gy);
            q.exile.extend(gy);
        }
        crate::glog!(g, "    Farewell exiles all graveyards");
    }
    check_state(g)
}
