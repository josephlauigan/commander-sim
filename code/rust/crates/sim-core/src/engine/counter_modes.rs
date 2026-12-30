//! Modal counterspells: choices, total price and targets are fixed together before casting.
use crate::cards::Colors;
use crate::engine::{cast, mana, removal, stack, values, zones};
use crate::flow::Res;
use crate::human::{Target, choices, legal};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{Ctx, Game, StackKind};
use crate::sym::Sym;

#[derive(Clone, Copy, PartialEq)]
enum Part {
    Counter,
    Shrink,
    Tap,
    Bounce,
    TapAll,
    Draw,
    Spirit,
    Exile,
    Scion,
}
#[derive(Clone, Copy)]
struct Mode {
    key: Sym,
    label: &'static str,
    parts: &'static [Part],
    generic: u32,
    pips: &'static str,
}

fn modes(g: &Game, c: CardId) -> Vec<Mode> {
    use Part::*;
    let make = |key, label, parts, generic, pips| Mode { key, label, parts, generic, pips };
    match &*g.db.get(c).name {
        "Icy Reception" => vec![
            make("icy_counter", "Counter a creature or legendary spell", &[Counter], 1, "U"),
            make("icy_shrink", "Target creature gets -5/-0", &[Shrink], 1, "U"),
        ],
        "Amazing Acrobatics" => vec![
            make("acro_counter", "Counter a spell", &[Counter], 1, "UU"),
            make("acro_tap", "Tap one or two creatures", &[Tap], 1, "UU"),
            make("acro_both", "Counter a spell; tap one or two creatures", &[Counter, Tap], 1, "UU"),
        ],
        "Cryptic Command" => vec![
            make("cryptic_cb", "Counter a spell; return a permanent", &[Counter, Bounce], 1, "UUU"),
            make("cryptic_ct", "Counter a spell; tap all opposing creatures", &[Counter, TapAll], 1, "UUU"),
            make("cryptic_cd", "Counter a spell; draw a card", &[Counter, Draw], 1, "UUU"),
            make("cryptic_bt", "Return a permanent; tap all opposing creatures", &[Bounce, TapAll], 1, "UUU"),
            make("cryptic_bd", "Return a permanent; draw a card", &[Bounce, Draw], 1, "UUU"),
            make("cryptic_td", "Tap all creatures; draw a card", &[TapAll, Draw], 1, "UUU"),
        ],
        "Phantom Interference" => vec![
            make("phantom_counter", "Counter a spell unless its controller pays 2", &[Counter], 1, "U"),
            make("phantom_spirit", "Create a Spirit", &[Spirit], 3, "U"),
            make("phantom_both", "Create a Spirit; counter a spell", &[Spirit, Counter], 4, "U"),
        ],
        "Warping Wail" => vec![
            make("wail_counter", "Counter a sorcery spell", &[Counter], 1, "C"),
            make("wail_exile", "Exile a creature with power or toughness 1 or less", &[Exile], 1, "C"),
            make("wail_scion", "Create an Eldrazi Scion", &[Scion], 1, "C"),
        ],
        _ => vec![],
    }
}

pub fn handles(g: &Game, c: CardId) -> bool {
    matches!(
        &*g.db.get(c).name,
        "Icy Reception" | "Amazing Acrobatics" | "Cryptic Command" | "Phantom Interference" | "Warping Wail"
    )
}

fn spells(g: &Game, c: CardId) -> Vec<u32> {
    g.stack
        .iter()
        .rev()
        .filter(|it| {
            it.kind == StackKind::Spell
                && !it.countered
                && it.card.is_some_and(|s| {
                    let d = g.db.get(s);
                    let ty = stack::spell_characteristics(g, it).0;
                    match &*g.db.get(c).name {
                        "Icy Reception" => {
                            ty.has(crate::cards::Types::CREATURE) || (ty == d.types && d.tag(crate::tag::Tag::Leg))
                        }
                        "Warping Wail" => ty.has(crate::cards::Types::SORCERY),
                        _ => true,
                    }
                })
        })
        .map(|it| it.id)
        .collect()
}

fn targets(g: &Game, p: PlayerId, c: CardId, part: Part) -> Vec<PermId> {
    g.players
        .iter()
        .filter(|q| q.alive)
        .flat_map(|q| q.perms.iter().chain(q.lands.iter()).copied())
        .filter(|&m| {
            let x = g.perm(m);
            x.on_bf
                && !x.phased
                && crate::impls::vondam_elspeth::may_target(g, p, m)
                && !values::protected_from(g, m, g.db.get(c).colors)
                && match part {
                    Part::Bounce => true,
                    Part::Exile => g.is_creature(m) && (values::epow(g, m) <= 1 || values::etgh(g, m) <= 1),
                    Part::Shrink | Part::Tap => g.is_creature(m),
                    _ => false,
                }
        })
        .collect()
}

fn has_targets(g: &Game, p: PlayerId, c: CardId, mode: Mode) -> bool {
    mode.parts.iter().all(|&part| match part {
        Part::Counter => !spells(g, c).is_empty(),
        Part::Bounce | Part::Shrink | Part::Tap | Part::Exile => !targets(g, p, c, part).is_empty(),
        _ => true,
    })
}

pub fn available(g: &Game, p: PlayerId, c: CardId) -> bool {
    modes(g, c).iter().any(|&m| {
        let (gn, pips) = mana::cost_of_alt(g, p, c, m.generic, m.pips);
        mana::can_pay_spell(g, p, c, gn, &pips, false) && has_targets(g, p, c, m)
    })
}

fn aim(g: &Game, p: PlayerId, c: CardId, mode: Mode, ctx: &mut Ctx, copying: bool) -> Res<bool> {
    let human = crate::human::is_human(g, p);
    for &part in mode.parts {
        if part == Part::Counter {
            let ss = spells(g, c);
            if copying || ctx.counter.is_none() {
                if human && !ss.is_empty() && (copying || ss.len() > 1) {
                    let labels = ss
                        .iter()
                        .map(|id| g.stack.iter().find(|it| it.id == *id).unwrap().name.clone())
                        .collect::<Vec<_>>();
                    if let Some(k) = choices::choose(
                        g,
                        p,
                        "target",
                        "Choose the spell target",
                        &labels,
                        Some(if copying { "keep the same target" } else { "cancel" }),
                        None,
                    )? {
                        ctx.counter = Some(ss[k]);
                    } else if !copying {
                        return Ok(false);
                    }
                } else if !copying {
                    ctx.counter = ss.first().copied();
                }
            }
            continue;
        }
        if !matches!(part, Part::Bounce | Part::Shrink | Part::Tap | Part::Exile) {
            continue;
        }
        let mut ts = targets(g, p, c, part);
        let count = if part == Part::Tap { if copying { ctx.perms.len() } else { 2 } } else { 1 };
        let mut picked = vec![];
        for i in 0..count {
            if ts.is_empty() {
                break;
            }
            let m = if human {
                let labels = ts.iter().map(|&m| legal::describe_target(g, p, Target::Perm(m))).collect::<Vec<_>>();
                let cancel = if copying {
                    Some("keep the same targets")
                } else if i > 0 {
                    Some("done")
                } else {
                    Some("cancel")
                };
                let k = choices::choose(
                    g,
                    p,
                    "target",
                    &format!("{}: choose target {}", mode.label, i + 1),
                    &labels,
                    cancel,
                    None,
                )?;
                let Some(k) = k else {
                    if copying {
                        return Ok(true);
                    }
                    if i == 0 {
                        return Ok(false);
                    }
                    break;
                };
                ts.remove(k)
            } else {
                let m =
                    zones::max_by(&ts, |m| values::pval(g, m) * if g.perm(m).owner == p { -1.0 } else { 1.0 }).unwrap();
                ts.retain(|&x| x != m);
                m
            };
            picked.push(m);
        }
        if part == Part::Tap {
            ctx.perms = picked;
        } else {
            ctx.target = picked.first().copied();
        }
    }
    Ok(true)
}

pub fn cast_modes(
    g: &mut Game,
    p: PlayerId,
    c: CardId,
    zone: Sym,
    requested: Option<Sym>,
    counter: Option<u32>,
) -> Res<bool> {
    if !cast::castable(g, p, c, zone) {
        return Ok(false);
    }
    let choices_now = modes(g, c)
        .into_iter()
        .filter(|&m| {
            let (gn, pips) = mana::cost_of_alt(g, p, c, m.generic, m.pips);
            requested.is_none_or(|k| k == m.key)
                && counter.is_none_or(|id| m.parts.contains(&Part::Counter) && spells(g, c).contains(&id))
                && mana::can_pay_spell(g, p, c, gn, &pips, false)
                && has_targets(g, p, c, m)
        })
        .collect::<Vec<_>>();
    if choices_now.is_empty() {
        return Ok(false);
    }
    let mode = if crate::human::is_human(g, p) && choices_now.len() > 1 {
        let labels = choices_now
            .iter()
            .map(|m| format!("{} ({})", m.label, crate::human::mana::cost_text(m.generic, m.pips)))
            .collect::<Vec<_>>();
        let Some(k) = choices::choose(
            g,
            p,
            "choose",
            &format!("{}: choose modes", g.db.get(c).name),
            &labels,
            Some("cancel"),
            None,
        )?
        else {
            return Ok(false);
        };
        choices_now[k]
    } else {
        *choices_now.iter().max_by_key(|m| (m.parts.contains(&Part::Draw), m.parts.len())).unwrap()
    };
    let mut ctx = Ctx { mode: Some(mode.key), counter, ..Default::default() };
    if !aim(g, p, c, mode, &mut ctx, false)? {
        return Ok(false);
    }
    let (gn, pips) = mana::cost_of_alt(g, p, c, mode.generic, mode.pips);
    if !mana::pay_spell(g, p, c, gn, &pips, false)? {
        return Ok(false);
    }
    cast::cast_card(g, p, c, zone, ctx)?;
    Ok(true)
}

pub fn copy_targets(g: &Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Ctx> {
    let mut copy = ctx.clone();
    if let Some(mode) = modes(g, c).into_iter().find(|m| Some(m.key) == ctx.mode) {
        aim(g, p, c, mode, &mut copy, true)?;
    }
    Ok(copy)
}

pub fn resolve(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<bool> {
    let Some(mode) = modes(g, c).into_iter().find(|m| Some(m.key) == ctx.mode) else { return Ok(false) };
    // If every target is illegal, the entire spell fails to resolve, including its untargeted modes.
    let targeted =
        mode.parts.iter().any(|a| matches!(a, Part::Counter | Part::Tap | Part::Bounce | Part::Shrink | Part::Exile));
    let any_legal = mode.parts.iter().any(|&part| match part {
        Part::Counter => ctx.counter.is_some_and(|id| spells(g, c).contains(&id)),
        Part::Tap => ctx.perms.iter().any(|m| targets(g, p, c, part).contains(m)),
        Part::Bounce | Part::Shrink | Part::Exile => ctx.target.is_some_and(|m| targets(g, p, c, part).contains(&m)),
        _ => false,
    });
    if targeted && !any_legal {
        return Ok(true);
    }
    for &part in mode.parts {
        match part {
            Part::Counter => {
                if let Some(id) = ctx.counter {
                    stack::resolve_counter(g, p, c, id)?;
                }
            }
            Part::Draw => zones::draw(g, p, 1, false)?,
            Part::TapAll => {
                let ms = g
                    .opps(p)
                    .flat_map(|q| g.creature_field(q).copied())
                    .filter(|&m| g.is_creature(m) && !g.perm(m).phased)
                    .collect::<Vec<_>>();
                for m in ms {
                    g.perm_mut(m).tapped = true;
                }
            }
            Part::Spirit => crate::impls::bulk_blue::spirit_token(g, p)?,
            Part::Scion => {
                zones::make_tokens(
                    g,
                    p,
                    zones::Tokens {
                        tgh: Some(1),
                        color: Some(Colors::NONE),
                        types: vec!["eldrazi", "scion"],
                        ..zones::Tokens::new(1, 1)
                    },
                )?;
            }
            Part::Tap => {
                for &m in &ctx.perms {
                    if targets(g, p, c, part).contains(&m) && crate::engine::ward::pay_ward(g, p, m)? {
                        g.perm_mut(m).tapped = true;
                    }
                }
            }
            Part::Shrink | Part::Bounce | Part::Exile => {
                if let Some(m) = ctx.target.filter(|m| targets(g, p, c, part).contains(m)) {
                    if part == Part::Shrink {
                        if crate::engine::ward::pay_ward(g, p, m)? {
                            g.perm_mut(m).eot_pt.0 -= 5;
                        }
                    } else {
                        removal::apply_removal(
                            g,
                            Some(p),
                            m,
                            if part == Part::Bounce { "bounce" } else { "exile" },
                            Some(c),
                        )?;
                    }
                }
            }
        }
    }
    Ok(true)
}
