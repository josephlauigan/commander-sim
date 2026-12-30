//! Cast-time halves: the chosen price and targets travel with the spell and its copies (CR 601.2, 707.10).
use crate::cards::{Colors, Types};
use crate::engine::{cast, mana, removal, values, zones};
use crate::flow::Res;
use crate::human::{Target, choices, legal};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{Ctx, Game, StackKind};
use crate::sym::Sym;

/// Copiable spell characteristics of the selected half, before any cost changes (CR 709.3, 702.102).
pub fn characteristics(g: &Game, c: CardId, ctx: &Ctx) -> (Types, Colors, u32) {
    let d = g.db.get(c);
    let mode = ctx.mode.unwrap_or("front");
    if !handles(g, c) || mode == "front" {
        return (d.types, d.colors, d.cmc.saturating_add(d.xcount.saturating_mul(ctx.x.max(0) as u32)));
    }
    let (ty, cols, mv) = match mode {
        "wear" => (Types::INSTANT, "R", 2),
        "tear" => (Types::INSTANT, "W", 1),
        "fuse" => (Types::INSTANT, "RW", 3),
        "expansion" => (Types::INSTANT, "UR", 2),
        "explosion" => (Types::INSTANT, "UR", 4u32.saturating_add(ctx.x.max(0) as u32)),
        "spite" => (Types::INSTANT, "U", 4),
        "malice" => (Types::INSTANT, "B", 4),
        "adventure" => (Types::INSTANT, "U", 2),
        _ => return (d.types, d.colors, d.cmc),
    };
    (ty, Colors::from_letters(cols), mv)
}

pub fn handles(g: &Game, c: CardId) -> bool {
    matches!(
        &*g.db.get(c).name,
        "Wear // Tear" | "Expansion // Explosion" | "Spite // Malice" | "Brazen Borrower // Petty Theft"
    )
}

fn halves(g: &Game, c: CardId, zone: &str) -> Vec<Sym> {
    match &*g.db.get(c).name {
        "Wear // Tear" if zone == "hand" => vec!["wear", "tear", "fuse"],
        "Wear // Tear" => vec!["wear", "tear"],
        "Expansion // Explosion" => vec!["expansion", "explosion"],
        "Spite // Malice" => vec!["spite", "malice"],
        "Brazen Borrower // Petty Theft" => vec!["front", "adventure"],
        _ => vec![],
    }
}

fn printed(mode: &str, x: i32) -> (u32, &'static str) {
    match mode {
        "wear" => (1, "R"),
        "tear" => (0, "W"),
        "fuse" => (1, "RW"),
        "expansion" => (0, "UU"),
        "explosion" => (x.max(0) as u32, "UURR"),
        "spite" => (3, "U"),
        "malice" => (3, "B"),
        "adventure" => (1, "U"),
        _ => (1, "UU"),
    }
}

pub fn cost(g: &Game, p: PlayerId, c: CardId, mode: &str, x: i32) -> (u32, String) {
    let (gn, pips) = printed(mode, x);
    mana::cost_of_alt(g, p, c, gn, pips)
}

fn payable(g: &Game, p: PlayerId, c: CardId, mode: &str, x: i32) -> bool {
    let (gn, pips) = cost(g, p, c, mode, x);
    mana::can_pay_spell(g, p, c, gn, &pips, false)
}

pub fn permanent_targets(g: &Game, p: PlayerId, c: CardId, mode: &str) -> Vec<PermId> {
    g.players
        .iter()
        .filter(|q| q.alive)
        .flat_map(|q| g.field(q.id))
        .filter(|&m| {
            let t = values::ptypes(g, m);
            let fits = match mode {
                "wear" => t.has(Types::ARTIFACT),
                "tear" => t.has(Types::ENCHANTMENT),
                "adventure" => g.perm(m).owner != p && !t.has(Types::LAND),
                "malice" => g.is_creature(m) && !values::colors_of(g, m).has('B'),
                _ => false,
            };
            fits && crate::impls::vondam_elspeth::may_target(g, p, m)
                && !values::protected_from(
                    g,
                    m,
                    characteristics(g, c, &Ctx { mode: Some(crate::sym::intern(mode)), ..Default::default() }).1,
                )
        })
        .collect()
}

fn spells(g: &Game, mode: &str) -> Vec<u32> {
    g.stack
        .iter()
        .rev()
        .filter(|it| {
            it.kind == StackKind::Spell
                && !it.countered
                && it.card.is_some_and(|c| {
                    let (ty, _, mv) = characteristics(g, c, &it.ctx);
                    if mode == "spite" {
                        !ty.has(Types::CREATURE)
                    } else {
                        ty.has(Types::INSTANT.union(Types::SORCERY)) && mv <= 4
                    }
                })
        })
        .map(|it| it.id)
        .collect()
}

fn has_targets(g: &Game, p: PlayerId, c: CardId, mode: &str) -> bool {
    match mode {
        "front" => true,
        "expansion" | "spite" => !spells(g, mode).is_empty(),
        "explosion" => !choices::damage_targets(g, p, g.db.get(c).colors).is_empty(),
        "fuse" => !permanent_targets(g, p, c, "wear").is_empty() && !permanent_targets(g, p, c, "tear").is_empty(),
        _ => !permanent_targets(g, p, c, mode).is_empty(),
    }
}

pub fn available(g: &Game, p: PlayerId, c: CardId, zone: &str) -> Vec<Sym> {
    halves(g, c, zone).into_iter().filter(|m| payable(g, p, c, m, 0) && has_targets(g, p, c, m)).collect()
}

fn pick_perm(g: &Game, p: PlayerId, c: CardId, mode: &str, preferred: Option<PermId>) -> Res<Option<PermId>> {
    let ts = permanent_targets(g, p, c, mode);
    if ts.is_empty() {
        return Ok(None);
    }
    if crate::human::is_human(g, p) {
        let labels = ts.iter().map(|&m| legal::describe_target(g, p, Target::Perm(m))).collect::<Vec<_>>();
        return Ok(choices::choose(
            g,
            p,
            "target",
            &format!("{mode}: choose a target"),
            &labels,
            Some("cancel"),
            None,
        )?
        .map(|i| ts[i]));
    }
    Ok(preferred
        .filter(|m| ts.contains(m))
        .or_else(|| zones::max_by(&ts, |m| values::pval(g, m) * if g.perm(m).owner == p { -1.0 } else { 1.0 })))
}

/// Choose everything before the one payment and the one stack object. No resolver chooses halves or pays costs.
pub fn cast_half(
    g: &mut Game,
    p: PlayerId,
    c: CardId,
    zone: Sym,
    requested: Option<Sym>,
    preferred: Option<PermId>,
) -> Res<bool> {
    if !cast::castable(g, p, c, zone) {
        return Ok(false);
    }
    let modes = available(g, p, c, zone);
    if modes.is_empty() {
        return Ok(false);
    }
    let human = crate::human::is_human(g, p);
    let mode = if let Some(m) = requested {
        if !modes.contains(&m) {
            return Ok(false);
        }
        m
    } else if human && modes.len() > 1 {
        let labels = modes
            .iter()
            .map(|&m| {
                let (gn, pips) = printed(m, 0);
                format!("{m} ({})", crate::human::mana::cost_text(gn, pips))
            })
            .collect::<Vec<_>>();
        let Some(i) = choices::choose(
            g,
            p,
            "choose",
            &format!("{}: choose a half", g.db.get(c).name),
            &labels,
            Some("cancel"),
            None,
        )?
        else {
            return Ok(false);
        };
        modes[i]
    } else {
        // Prefer a fused removal over one half; otherwise a legal removal over the creature half.
        modes
            .iter()
            .copied()
            .max_by_key(|m| match *m {
                "fuse" => 3,
                "wear" | "tear" | "malice" | "adventure" => 2,
                _ => 1,
            })
            .unwrap()
    };
    let mut ctx = Ctx { mode: Some(mode), ..Default::default() };
    if mode == "explosion" {
        let mut hi = mana::total_mana_spell(g, p, c, false).min(i32::MAX as u32) as i32;
        if human {
            hi = g.player(p).pool.total().min(i32::MAX as u32) as i32;
        }
        let xs: Vec<i32> = (0..=hi).filter(|&x| payable(g, p, c, mode, x)).collect();
        ctx.x = if human {
            let labels = xs.iter().map(|x| format!("X = {x}")).collect::<Vec<_>>();
            let Some(i) = choices::choose(g, p, "choose", "Explosion: choose X", &labels, Some("cancel"), None)? else {
                return Ok(false);
            };
            xs[i]
        } else {
            *xs.last().unwrap_or(&0)
        };
        let ts = choices::damage_targets(g, p, g.db.get(c).colors);
        let picked = if human {
            let labels = ts.iter().map(|&t| legal::describe_target(g, p, t)).collect::<Vec<_>>();
            let Some(i) =
                choices::choose(g, p, "target", "Explosion: damage to which target?", &labels, Some("cancel"), None)?
            else {
                return Ok(false);
            };
            ts[i]
        } else {
            *ts.iter().find(|t| matches!(t, Target::Player(q) if *q != p)).unwrap_or(&ts[0])
        };
        match picked {
            Target::Perm(m) => ctx.target = Some(m),
            Target::Player(q) => ctx.face = Some(q),
        }
        let ps: Vec<_> =
            g.players.iter().filter(|q| q.alive && legal::player_targetable(g, q.id)).map(|q| q.id).collect();
        if ps.is_empty() {
            return Ok(false);
        }
        let who = if human {
            let labels = ps.iter().map(|&q| legal::describe_target(g, p, Target::Player(q))).collect::<Vec<_>>();
            let Some(i) =
                choices::choose(g, p, "target", "Explosion: which player draws?", &labels, Some("cancel"), None)?
            else {
                return Ok(false);
            };
            ps[i]
        } else {
            p
        };
        ctx.faces.push(who);
    } else if matches!(mode, "spite" | "expansion") {
        let ts = spells(g, mode);
        let i = if human && ts.len() > 1 {
            let labels =
                ts.iter().map(|id| g.stack.iter().find(|it| it.id == *id).unwrap().name.clone()).collect::<Vec<_>>();
            let Some(i) = choices::choose(g, p, "target", "Choose a spell", &labels, Some("cancel"), None)? else {
                return Ok(false);
            };
            i
        } else {
            0
        };
        ctx.counter = Some(ts[i]);
    } else if mode != "front" {
        ctx.target = pick_perm(g, p, c, if mode == "fuse" { "wear" } else { mode }, preferred)?;
        if ctx.target.is_none() {
            return Ok(false);
        }
        if mode == "fuse" {
            let Some(second) = pick_perm(g, p, c, "tear", None)? else { return Ok(false) };
            ctx.perms.push(second);
        }
    }
    let (gn, pips) = cost(g, p, c, mode, ctx.x);
    if !mana::pay_spell(g, p, c, gn, &pips, false)? {
        return Ok(false);
    }
    cast::cast_card(g, p, c, zone, ctx)?;
    Ok(true)
}

/// Returns whether this is a half handled here. The ordinary creature face uses normal permanent resolution.
pub fn resolve(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<bool> {
    if !handles(g, c) {
        return Ok(false);
    }
    let mode = ctx.mode.unwrap_or(match &*g.db.get(c).name {
        "Wear // Tear" => "wear",
        "Spite // Malice" => {
            if ctx.counter.is_some() {
                "spite"
            } else {
                "malice"
            }
        }
        "Expansion // Explosion" => "expansion",
        _ => "front",
    });
    match mode {
        "front" => return Ok(false),
        "wear" | "tear" | "malice" | "adventure" | "fuse" => {
            let first = if mode == "fuse" { "wear" } else { mode };
            for (mode, target) in
                [(first, ctx.target), ("tear", (mode == "fuse").then(|| ctx.perms.first().copied()).flatten())]
            {
                if let Some(t) = target.filter(|t| permanent_targets(g, p, c, mode).contains(t)) {
                    removal::apply_removal(
                        g,
                        Some(p),
                        t,
                        if mode == "adventure" { "bounce" } else { "destroy" },
                        Some(c),
                    )?;
                }
            }
            if mode == "adventure" {
                g.player_mut(p).adv_done.push(c);
            }
        }
        "spite" => {
            if let Some(t) = ctx.counter {
                crate::engine::stack::resolve_counter(g, p, c, t)?;
            }
        }
        "expansion" => {
            if let Some(t) = ctx.counter.and_then(|id| g.stack.iter().find(|it| it.id == id)).cloned()
                && spells(g, "expansion").contains(&t.id)
                && let Some(c) = t.card
            {
                cast::copy_spell(g, p, c, Some(&t.ctx), false)?;
            }
        }
        "explosion" => {
            let legal = choices::damage_targets(g, p, g.db.get(c).colors);
            let damage = ctx.target.map(Target::Perm).or(ctx.face.map(Target::Player)).filter(|t| legal.contains(t));
            let draw = ctx.faces.first().copied().filter(|&q| g.player(q).alive && legal::player_targetable(g, q));
            if damage.is_none() && draw.is_none() {
                return Ok(true);
            }
            if let Some(t) = damage {
                match t {
                    Target::Perm(m) => {
                        removal::apply_removal(g, Some(p), m, crate::sym::intern(&format!("dmg{}", ctx.x)), Some(c))?;
                    }
                    Target::Player(q) => crate::engine::life::lose_life(g, q, ctx.x, Some(p), "spells", Some(true))?,
                }
            }
            if let Some(q) = draw {
                zones::draw(g, q, ctx.x.max(0) as u32, false)?;
            }
        }
        _ => return Ok(false),
    }
    Ok(true)
}
