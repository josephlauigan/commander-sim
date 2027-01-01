//! Independent review of 7ae893f81..bad9265b4 (the fourth repair of the mana set). The oracle below lists the printed mana
//! abilities (what each costs, makes and may pay for) and plays every order of activations; it reads nothing of the planner.
//! The ignored tests are open defects: each fails with --ignored.
mod play_common;
use play_common::*;
use sim_core::cards::Colors;
use sim_core::engine::mana::{can_pay, can_pay_spell, pay, pay_spell, total_mana};
use sim_core::human::mana::{self as hm, Spending};
use sim_core::state::Step;
use std::collections::{HashMap, HashSet};

fn board() -> Game {
    let mut g = table(&["kefka", "seph", "kefka"]);
    for p in [P0, P1, P2] {
        g.player_mut(p).hand.clear();
        g.player_mut(p).cmd_in_zone = false;
    }
    g.player_mut(P0).ident = Colors::from_letters("WUBRG");
    g.player_mut(P0).turns = 10;
    g.step = Step::Main1;
    g.active = Some(P0);
    g
}
const SYM: &str = "WUBRGC";
type V = [u8; 6];
fn v(s: &str) -> V {
    let mut m = [0; 6];
    for c in s.chars() {
        m[SYM.find(c).unwrap()] += 1;
    }
    m
}
/// one printed mana ability: generic mana and hybrid symbols to activate, damage, the mana it adds, tied to artifact spells
#[derive(Clone, Default, Debug)]
struct A {
    need: u8,
    hyb: Vec<&'static str>,
    hurt: i32,
    out: V,
    art_only: bool,
    not_nonart: bool,
    /// coloured pips to activate; mana for creature spells only; a last resort (sacrificed, exerted); no {T}
    pips: V,
    crea_only: bool,
    last: bool,
    no_tap: bool,
}
fn a(out: &str) -> A {
    A { out: v(out), ..A::default() }
}
fn any(need: u8) -> Vec<A> {
    "WUBRG".chars().map(|c| A { need, ..a(&c.to_string()) }).collect()
}
fn hy(h: &'static str) -> Vec<A> {
    let (x, y) = (&h[..1], &h[1..]);
    let mut o = vec![a("C")];
    for s in [format!("{x}{x}"), h.to_string(), format!("{y}{y}")] {
        o.push(A { hyb: vec![h], ..a(&s) });
    }
    o
}
fn card_text(n: &str) -> (bool, Vec<A>) {
    let land = |x| (true, x);
    let rock = |x| (false, x);
    match n {
        "Plains" => land(vec![a("W")]),
        "Island" => land(vec![a("U")]),
        "Swamp" => land(vec![a("B")]),
        "Mountain" => land(vec![a("R")]),
        "Forest" => land(vec![a("G")]),
        "Wastes" => land(vec![a("C")]),
        "Underground River" => land(vec![a("C"), A { hurt: 1, ..a("U") }, A { hurt: 1, ..a("B") }]),
        "Ancient Tomb" => land(vec![A { hurt: 2, ..a("CC") }]),
        "City of Brass" => land(any(0).into_iter().map(|x| A { hurt: 1, ..x }).collect()),
        "Azorius Chancery" => land(vec![a("WU")]),
        "Mishra's Workshop" => land(vec![A { art_only: true, ..a("CCC") }]),
        "The Mightstone and Weakstone" => rock(vec![A { not_nonart: true, ..a("CC") }]),
        "Sol Ring" => rock(vec![a("CC")]),
        "Azorius Signet" => rock(vec![A { need: 1, ..a("WU") }]),
        "Dimir Signet" => rock(vec![A { need: 1, ..a("UB") }]),
        "Izzet Signet" => rock(vec![A { need: 1, ..a("UR") }]),
        "Boros Signet" => rock(vec![A { need: 1, ..a("RW") }]),
        "Skycloud Expanse" => land(vec![A { need: 1, ..a("WU") }]),
        "Sungrass Prairie" => land(vec![A { need: 1, ..a("GW") }]),
        "Treasure" | "Lotus Petal" => rock(any(0)),
        "Talon Gates of Madara" | "The Mycosynth Gardens" | "Conduit Pylons" | "Crystal Grotto" => {
            let mut o = any(1);
            o.push(a("C"));
            land(o)
        }
        "Prismatic Lens" => {
            let mut o = any(1);
            o.push(a("C"));
            rock(o)
        }
        "Mana Cylix" => rock(any(1)),
        "Chromatic Star" => rock(any(1).into_iter().map(|x| A { last: true, ..x }).collect()),
        "Foraging Wickermaw" => rock(any(1).into_iter().map(|x| A { no_tap: true, ..x }).collect()),
        "Castle Garenbrig" => land(vec![a("G"), A { need: 2, pips: v("GG"), crea_only: true, ..a("GGGGGG") }]),
        "Arena of Glory" => land(vec![a("R"), A { pips: v("R"), last: true, ..a("RR") }]),
        // (X is the greatest power, its own two: two mana in any combination of colours)
        "Selvala, Heart of the Wilds" => {
            let c = ["W", "U", "B", "R", "G"];
            rock((0..5).flat_map(|i| (i..5).map(move |j| A { pips: v("G"), ..a(&[c[i], c[j]].concat()) })).collect())
        }
        // (the Swamps of the board are counted in `abilities`)
        "Cabal Coffers" => land(vec![A { need: 2, ..a("") }]),
        "Cabal Stronghold" => land(vec![a("C"), A { need: 3, ..a("") }]),
        "Rugged Prairie" => land(hy("RW")),
        "Twilight Mire" => land(hy("BG")),
        "Graven Cairns" => land(hy("BR")),
        "Flooded Grove" => land(hy("GU")),
        _ => panic!("{n}"),
    }
}
#[derive(Clone, Copy, Debug, Default)]
struct R {
    kinnan: bool,
    nyx: bool,
    sphere: bool,
    urborg: bool,
}

fn abilities(cards: &[(&str, bool)], i: usize, r: R) -> Vec<A> {
    let (n, aura) = cards[i];
    let (land, mut abs) = card_text(n);
    let swamps = match n {
        // (Urborg is another player's: their own lands are Swamps by it, Urborg itself is not theirs)
        "Cabal Coffers" => cards.iter().filter(|c| c.0 == "Swamp" || r.urborg && card_text(c.0).0).count(),
        // (basic Swamps only)
        "Cabal Stronghold" => cards.iter().filter(|c| c.0 == "Swamp").count(),
        _ => 0,
    };
    for b in &mut abs {
        if matches!(n, "Cabal Coffers" | "Cabal Stronghold") && b.need > 0 {
            b.out[2] = swamps as u8;
        }
    }
    abs.retain(|b| b.out != [0; 6]);
    if land && r.urborg {
        abs.push(A { hurt: i32::from(n == "City of Brass"), ..a("B") });
    }
    let mut res = vec![];
    for b in abs {
        let own: u8 = b.out.iter().sum();
        let mut outs: Vec<V> = vec![];
        let f = if r.nyx && !b.no_tap { 3 } else { 1 };
        if land && r.sphere {
            if own >= 2 {
                outs.push(v("C").map(|x| x * f));
            }
            if own * f >= 2 {
                outs.push(v("C"));
            } else {
                outs.push(b.out);
            }
        } else {
            outs.push(b.out.map(|x| x * f));
        }
        for o in outs {
            let mut ts = vec![o];
            if !land && r.kinnan && !b.no_tap {
                ts = (0..6)
                    .filter(|&k| o[k] > 0)
                    .map(|k| {
                        let mut m = o;
                        m[k] += 1;
                        m
                    })
                    .collect();
            }
            for mut t in ts {
                if aura {
                    t[4] += 1;
                }
                res.push(A { out: t, ..b.clone() });
            }
        }
    }
    res
}
/// a state's mask: a bit a card used, and `LAST` bits up one a card used up (sacrificed, exerted)
const LAST: u16 = 8;
type S = (u16, V, V, i32);
/// spell: None (an ability), Some(true) an artifact spell, Some(false) another spell
fn reach(cards: &[(&str, bool)], r: R, life: i32, spell: Option<bool>, die: bool) -> HashMap<V, (bool, u32, u32)> {
    explore(cards, r, life, spell, die, 0, [0; 6]).0
}
/// every state (which cards are activated, the mana floating, the life left) with each pool's best rank, the cards of
/// `gone` not to be activated
fn explore(
    cards: &[(&str, bool)],
    r: R,
    life: i32,
    spell: Option<bool>,
    die: bool,
    gone: u16,
    float: V,
) -> (HashMap<V, (bool, u32, u32)>, HashSet<S>) {
    let abs: Vec<Vec<A>> = (0..cards.len()).map(|i| abilities(cards, i, r)).collect();
    let mut seen: HashSet<S> = HashSet::new();
    let mut todo: Vec<S> = vec![(0, float, [0; 6], life)];
    let mut best: HashMap<V, (bool, u32, u32)> = HashMap::new();
    while let Some(st) = todo.pop() {
        if !seen.insert(st) {
            continue;
        }
        let (mask, free, tied, now) = st;
        let lasts = (mask >> LAST).count_ones();
        let lost = (life - now) as u32;
        let rank = if now <= 5 { (true, lost, lasts) } else { (false, lasts, lost) };
        let sum: V = std::array::from_fn(|k| free[k] + tied[k]);
        best.entry(sum).and_modify(|x| *x = (*x).min(rank)).or_insert(rank);
        for i in 0..cards.len() {
            if (mask | gone) >> i & 1 == 1 {
                continue;
            }
            for b in &abs[i] {
                if b.art_only && spell != Some(true)
                    || b.not_nonart && spell == Some(false)
                    || b.crea_only && spell != Some(false)
                {
                    continue;
                }
                if now <= b.hurt && !die {
                    continue;
                }
                let mut pools = vec![free];
                for _ in 0..b.need {
                    pools = pools
                        .iter()
                        .flat_map(|m| {
                            (0..6)
                                .filter(|&k| m[k] > 0)
                                .map(|k| {
                                    let mut m = *m;
                                    m[k] -= 1;
                                    m
                                })
                                .collect::<Vec<_>>()
                        })
                        .collect();
                }
                let coloured = (0..6).flat_map(|k| (0..b.pips[k]).map(move |_| SYM.get(k..=k).unwrap()));
                for h in b.hyb.iter().copied().chain(coloured) {
                    let h = v(h);
                    pools = pools
                        .iter()
                        .flat_map(|m| {
                            (0..6)
                                .filter(|&k| m[k] > 0 && h[k] > 0)
                                .map(|k| {
                                    let mut m = *m;
                                    m[k] -= 1;
                                    m
                                })
                                .collect::<Vec<_>>()
                        })
                        .collect();
                }
                for m in pools {
                    let (mut m, mut t) = (m, tied);
                    if b.art_only || b.crea_only {
                        for k in 0..6 {
                            t[k] += b.out[k];
                        }
                    } else {
                        for k in 0..6 {
                            m[k] += b.out[k];
                        }
                    }
                    let gone_for_good = b.last || matches!(cards[i].0, "Treasure" | "Lotus Petal");
                    let used = 1 << i | u16::from(gone_for_good) << (LAST + i as u16);
                    todo.push((mask | used, m, t, now - b.hurt));
                }
            }
        }
    }
    (best, seen)
}
fn rank_of(_cards: &[(&str, bool)], life: i32, mask: u16, now: i32) -> (bool, u32, u32) {
    let lasts = (mask >> LAST).count_ones();
    let lost = (life - now) as u32;
    if now <= 5 { (true, lost, lasts) } else { (false, lasts, lost) }
}
// ------------------------------------------------------------------ what a payment leaves
/// every part of `m` with `n` mana
fn parts(m: V, n: u32) -> Vec<V> {
    let mut out = vec![[0u8; 6]];
    for k in 0..6 {
        out = out
            .iter()
            .flat_map(|&x| {
                (0..=m[k]).map(move |c| {
                    let mut y = x;
                    y[k] = c;
                    y
                })
            })
            .collect();
    }
    out.retain(|x| x.iter().map(|&c| u32::from(c)).sum::<u32>() == n);
    out
}
fn covers(a: &V, b: &V) -> bool {
    (0..6).all(|k| a[k] >= b[k])
}
/// the largest pools only
fn maximal(all: impl IntoIterator<Item = V>) -> Vec<V> {
    let mut v: Vec<V> = all.into_iter().collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.iter().map(|&c| u32::from(c)).sum::<u32>()));
    let mut out: Vec<V> = vec![];
    for x in v {
        if !out.iter().any(|y| covers(y, &x)) {
            out.push(x);
        }
    }
    out
}
/// what a payment leaves: what the untapped cards can still make, and the same with the floating mana
#[derive(Debug)]
struct Left {
    gone: u16,
    untapped: Vec<V>,
    now: Vec<V>,
}
/// What a leftover is worth, from the largest pools it can make: how many different costs it can pay, then the mana
/// value of those costs summed (the larger costs: {G}{G}{G} before a lone {W}), then how much of each kind. A coloured mana pays its colour or generic, {C} pays {C} or generic. The payer here has a five-colour
/// identity, no card in hand or command zone and no ability asking {C}: a cost is up to five coloured pips (WUBRG) and any
/// generic part, {C} only paying generic, so {C} decides only between equals
fn measure(pools: &[V]) -> (u64, u64, u64, u64) {
    let total = |m: &V| m.iter().map(|&x| u64::from(x)).sum::<u64>();
    static COSTS: std::sync::OnceLock<Vec<[u8; 5]>> = std::sync::OnceLock::new();
    let every = COSTS.get_or_init(|| {
        let all = (0..6usize.pow(5)).map(|n| std::array::from_fn(|k| (n / 6usize.pow(k as u32) % 6) as u8));
        all.filter(|p: &[u8; 5]| p.iter().sum::<u8>() <= 5).collect()
    });
    let (mut costs, mut value) = (0u64, 0u64);
    for pips in every {
        let asked: u64 = pips.iter().map(|&x| u64::from(x)).sum();
        // the most generic mana a pool that pays those pips has left
        let spare = pools.iter().filter(|m| (0..5).all(|k| m[k] >= pips[k])).map(|m| total(m) - asked).max();
        if let Some(spare) = spare {
            costs += spare + u64::from(asked > 0);
            // (the pips with 0, 1, ... `spare` generic mana)
            value += asked * (spare + 1) + spare * (spare + 1) / 2;
        }
    }
    let kinds = (0..6).map(|k| pools.iter().map(|m| u64::from(m[k])).max().unwrap_or(0)).sum();
    let coloured = (0..5).map(|k| pools.iter().map(|m| u64::from(m[k])).max().unwrap_or(0)).sum();
    (costs, value, coloured, kinds)
}
/// the most coloured mana the untapped cards make together
fn coloured(x: &Left) -> u32 {
    x.untapped.iter().map(|m| m[..5].iter().map(|&n| u32::from(n)).sum()).max().unwrap_or(0)
}
/// the other uses the cards `x` left untapped still have: of these boards' cards only the Gardens has an ability of its
/// own that asks {T} and adds no mana, and only Selvala can attack
fn uses(cards: &[(&str, bool)], x: &Left) -> usize {
    let keeps = |i: &usize| x.gone & 1 << i == 0;
    let other = |n: &str| matches!(n, "The Mycosynth Gardens" | "Selvala, Heart of the Wilds");
    (0..cards.len()).filter(keeps).filter(|&i| other(cards[i].0)).count()
}
/// Is `a` better than `b`: where both leave five or more coloured mana the other uses kept decide first (decision B).
/// Then the untapped cards of `a` are worth more; or as much, `a` tapped nothing `b` kept, and with the floating mana
/// `a` is worth more
fn beats(cards: &[(&str, bool)], a: &Left, b: &Left) -> bool {
    let many = coloured(a) >= 5 && coloured(b) >= 5;
    let key = |x: &Left| (if many { uses(cards, x) } else { 0 }, measure(&x.untapped));
    let (x, y) = (key(a), key(b));
    x > y || x == y && a.gone & !b.gone == 0 && measure(&a.now) > measure(&b.now)
}
type Untapped = HashMap<(u16, i32, V), Vec<V>>;
/// what the cards not in `gone` can still make, at `now` life, with `float` in the pool: that mana is there to spend,
/// or to pay what activates a card still untapped
fn still(
    cards: &[(&str, bool)],
    r: R,
    spell: Option<bool>,
    memo: &mut Untapped,
    gone: u16,
    now: i32,
    float: V,
) -> Vec<V> {
    memo.entry((gone, now, float))
        .or_insert_with(|| maximal(explore(cards, r, now, spell, false, gone, float).0.into_keys()))
        .clone()
}
/// is there a payment of the cost, at the same rank, that leaves strictly more than `left`?
#[allow(clippy::too_many_arguments)]
fn wasteful(
    cards: &[(&str, bool)],
    r: R,
    life: i32,
    spell: Option<bool>,
    states: &HashSet<S>,
    memo: &mut Untapped,
    gen_: u32,
    pips: &str,
    rank: (bool, u32, u32),
    left: &Left,
) -> Option<String> {
    let c = v(pips);
    let n = gen_ + pips.len() as u32;
    let mut seen: HashSet<(u16, i32, V)> = HashSet::new();
    for &(mask, free, tied, now) in states {
        let sum: V = std::array::from_fn(|k| free[k] + tied[k]);
        let total: u32 = sum.iter().map(|&x| u32::from(x)).sum();
        if total < n || !covers(&sum, &c) || rank_of(cards, life, mask, now) != rank {
            continue;
        }
        let rest: V = std::array::from_fn(|k| sum[k] - c[k]);
        for float in parts(rest, total - n) {
            if seen.insert((mask, now, float)) {
                let other = Left {
                    gone: mask,
                    untapped: still(cards, r, spell, memo, mask, now, [0; 6]),
                    now: maximal(still(cards, r, spell, memo, mask, now, float)),
                };
                if beats(cards, &other, left) {
                    return Some(format!("a payment tapping {mask:b} and floating {float:?}"));
                }
            }
        }
    }
    None
}
/// the cards of the board `build` made that are tapped or gone in `h`, and the mana floating there
fn spent(g: &Game, h: &Game, cards: &[(&str, bool)]) -> u16 {
    let mut treasures = g.player(P0).treasures - h.player(P0).treasures;
    let mut used: HashSet<PermId> = HashSet::new();
    let mut mask = 0;
    for (i, &(n, _)) in cards.iter().enumerate() {
        if n == "Treasure" {
            if treasures > 0 {
                treasures -= 1;
                mask |= 1 << i | 1 << (LAST + i as u16);
            }
            continue;
        }
        let all: Vec<PermId> = g.player(P0).lands.iter().chain(&g.player(P0).perms).copied().collect();
        let id = all.into_iter().find(|&m| g.perm(m).name == n && !used.contains(&m)).unwrap();
        used.insert(id);
        let x = h.perm(id);
        if x.tapped || !x.on_bf || x.data.get(sim_core::state::DataKey::ManaUsed).is_some() {
            mask |= 1 << i;
        }
        if !x.on_bf || x.data.int(sim_core::state::DataKey::Frozen) > 0 {
            mask |= 1 << (LAST + i as u16);
        }
    }
    mask
}
/// the AI's floating mana that may pay what `spell` may: an "any" mana may be each colour. Restricted mana ("not for
/// nonartifact spells") counts for an ability and an artifact spell
fn floating(h: &Game, spell: Option<bool>) -> Vec<V> {
    use sim_core::engine::pool::{Kind, Restr};
    let mana = &h.player(P0).mana;
    let may = |k: Kind| {
        mana.iter()
            .filter(|m| m.key.kind == k)
            .filter(|m| {
                m.key.restr == Restr::None
                    || m.key.restr == Restr::NotNonartifact && spell != Some(false)
                    || m.key.restr == Restr::CreatureSpellOrAbility && spell == Some(false)
            })
            .map(|m| m.amt)
            .sum::<u32>()
    };
    let mut out = vec![[0u8; 6]];
    out[0][0] = may(Kind::W) as u8;
    out[0][1] = may(Kind::U) as u8;
    out[0][2] = may(Kind::B) as u8;
    out[0][3] = may(Kind::R) as u8;
    out[0][4] = may(Kind::G) as u8;
    out[0][5] = may(Kind::C) as u8;
    for _ in 0..may(Kind::Any) {
        out = out
            .iter()
            .flat_map(|&x| {
                (0..5).map(move |k| {
                    let mut y = x;
                    y[k] += 1;
                    y
                })
            })
            .collect();
    }
    out
}
fn floating_person(h: &Game, spell: Option<bool>) -> Vec<V> {
    use sim_core::engine::pool::{Kind, Restr};
    let pool = &h.player(P0).pool;
    let mut m = pool.m;
    if spell == Some(false) {
        for (key, n) in &pool.held {
            if key.restr == Restr::CreatureSpellOrAbility {
                let k = [Kind::W, Kind::U, Kind::B, Kind::R, Kind::G, Kind::C].iter().position(|&x| x == key.kind);
                m[k.unwrap_or(6)] += n;
            }
        }
    }
    if spell != Some(false) {
        m[5] += pool.art;
        for (key, n) in &pool.held {
            if key.restr == Restr::NotNonartifact {
                let k = [Kind::W, Kind::U, Kind::B, Kind::R, Kind::G, Kind::C].iter().position(|&x| x == key.kind);
                m[k.unwrap_or(6)] += n;
            }
        }
    }
    let mut out = vec![[0u8; 6]];
    for k in 0..6 {
        out[0][k] = m[k] as u8;
    }
    for _ in 0..m[6] {
        out = out
            .iter()
            .flat_map(|&x| {
                (0..5).map(move |k| {
                    let mut y = x;
                    y[k] += 1;
                    y
                })
            })
            .collect();
    }
    out
}
#[allow(clippy::too_many_arguments)]
fn leftover(
    g: &Game,
    h: &Game,
    cards: &[(&str, bool)],
    r: R,
    spell: Option<bool>,
    memo: &mut Untapped,
    float: Vec<V>,
) -> Left {
    let (gone, now) = (spent(g, h, cards), h.player(P0).life);
    let untapped = still(cards, r, spell, memo, gone, now, [0; 6]);
    let now = maximal(float.into_iter().flat_map(|f| still(cards, r, spell, memo, gone, now, f)));
    Left { gone, untapped, now }
}
fn want(b: &HashMap<V, (bool, u32, u32)>, gen_: u32, pips: &str) -> Option<(bool, u32, u32)> {
    let c = v(pips);
    b.iter()
        .filter(|(m, _)| {
            (0..6).all(|k| m[k] >= c[k]) && m.iter().map(|&x| x as u32).sum::<u32>() >= gen_ + pips.len() as u32
        })
        .map(|x| *x.1)
        .min()
}
fn build(cards: &[(&str, bool)], r: R, life: i32) -> Game {
    let mut g = board();
    if r.kinnan {
        perm(&mut g, P0, "Kinnan, Bonder Prodigy");
    }
    if r.nyx {
        perm(&mut g, P0, "Nyxbloom Ancient");
    }
    if r.sphere {
        perm(&mut g, P1, "Damping Sphere");
    }
    if r.urborg {
        lands(&mut g, P1, "Urborg, Tomb of Yawgmoth", 1, true);
    }
    for &(n, aura) in cards {
        if n == "Treasure" {
            g.player_mut(P0).treasures += 1;
            continue;
        }
        if card_text(n).0 {
            let l = lands(&mut g, P0, n, 1, false)[0];
            if aura {
                let w = perm(&mut g, P0, "Wild Growth");
                g.perm_mut(w).attached = Some(l);
                if !g.auras.contains(&w) {
                    g.auras.push(w);
                }
            }
        } else {
            perm(&mut g, P0, n);
        }
    }
    g.player_mut(P0).life = life;
    g
}
/// the last resorts still there: Treasures, Petals, Stars, Arenas of Glory not exerted
fn lasts(g: &Game) -> u32 {
    let pl = g.player(P0);
    let perms = pl.perms.iter().filter(|&&m| matches!(&g.perm(m).name[..], "Lotus Petal" | "Chromatic Star")).count();
    let arenas = pl
        .lands
        .iter()
        .filter(|&&l| g.perm(l).name == "Arena of Glory" && g.perm(l).data.int(sim_core::state::DataKey::Frozen) == 0)
        .count();
    pl.treasures + (perms + arenas) as u32
}

fn sweep(names: &[&str], seed: u64, n: usize, rules: bool, auras: bool, quiet: bool) -> [usize; 13] {
    let mut rng = sim_core::rng::Rng::from_u64(seed);
    let mut c = [0usize; 13];
    let what = [
        "pairs",
        "refused",
        "accepted",
        "failed",
        "worse",
        "p_refused",
        "p_accepted",
        "p_failed",
        "p_worse",
        "total",
        "p_lethal",
        "left",
        "p_left",
    ];
    let mut shown = [0; 13];
    let start = (
        std::time::Instant::now(),
        sim_core::engine::mana_search::LIMIT_HITS.load(std::sync::atomic::Ordering::Relaxed),
    );
    for i in 0..n {
        let k = 2 + rng.below(4) as usize;
        let cards: Vec<(&str, bool)> = (0..k)
            .map(|_| {
                let n = names[rng.below(names.len() as u64) as usize];
                (n, card_text(n).0 && rng.below(6) == 0 && auras)
            })
            .collect();
        let r = if rules {
            R { kinnan: i % 7 == 1, nyx: i % 7 == 2, sphere: i % 7 == 3, urborg: i % 5 == 1 && i % 7 != 2 }
        } else {
            R::default()
        };
        let life = [2, 6, 7, 40][rng.below(4) as usize];
        // (left out by name: `a_leftover_three_activations_would_have_to_rotate_for` is its test)
        if cards == LEFT_OUT && r.nyx && life == 2 {
            continue;
        }
        let g = build(&cards, r, life);
        let free = reach(&cards, r, life, None, false);
        let most = free.keys().map(|m| m.iter().map(|&x| x as u32).sum::<u32>()).max().unwrap();
        let mut hit = |j: usize, s: String| {
            c[j] += 1;
            if shown[j] < 3 && j > 0 && j != 10 && !quiet {
                shown[j] += 1;
                eprintln!("{}: {cards:?} {r:?} life={life} {s}", what[j]);
            }
        };
        let t = total_mana(&g, P0, false);
        if t != most {
            hit(9, format!("got {t} want {most}"));
        }
        for spell in [None, Some("Sol Ring"), Some("Grizzly Bears")] {
            let b = reach(&cards, r, life, spell.map(|s| s == "Sol Ring"), false);
            let bd = reach(&cards, r, life, spell.map(|s| s == "Sol Ring"), true);
            let kind = spell.map(|s| s == "Sol Ring");
            let states = explore(&cards, r, life, kind, false, 0, [0; 6]).1;
            let mut memo = Untapped::new();
            let cd = spell.map(|s| g.db.id(s).unwrap_or_else(|| card(&g, "Birds of Paradise")));
            for pips in ["", "W", "U", "B", "R", "G", "C", "WU", "UB", "WUB", "WWUU", "UUBB", "GW", "RR", "CC"] {
                for gen_ in [0u32, 1, 2, 4] {
                    if gen_ + pips.len() as u32 == 0 {
                        continue;
                    }
                    hit(0, String::new());
                    let w = want(&b, gen_, pips);
                    let got = match cd {
                        None => can_pay(&g, P0, gen_, pips, false),
                        Some(x) => sim_core::testkit::parts::can_pay_spell(&g, P0, x, gen_, pips, false),
                    };
                    let at = format!("{spell:?} {gen_}+{pips} want {w:?}");
                    if w.is_some() && !got {
                        hit(1, at.clone());
                    }
                    if w.is_none() && got {
                        hit(2, at.clone());
                    }
                    if got {
                        let mut h = g.clone();
                        let ok = match cd {
                            None => pay(&mut h, P0, gen_, pips, false).map(|x| x.ok()),
                            Some(x) => sim_core::testkit::parts::pay_spell(&mut h, P0, x, gen_, pips, false),
                        }
                        .unwrap();
                        if !ok || h.player(P0).life <= 0 {
                            hit(3, at.clone());
                        }
                        let (l, s) = ((life - h.player(P0).life) as u32, lasts(&g) - lasts(&h));
                        let rk = if h.player(P0).life <= 5 { (true, l, s) } else { (false, s, l) };
                        if w.is_some_and(|w| rk > w) {
                            hit(4, format!("{at} got {rk:?}"));
                        }
                        if ok && w == Some(rk) {
                            let left = leftover(&g, &h, &cards, r, kind, &mut memo, floating(&h, kind));
                            if let Some(o) = wasteful(&cards, r, life, kind, &states, &mut memo, gen_, pips, rk, &left)
                            {
                                hit(11, format!("{at} leaves {left:?}, {o}"));
                            }
                        }
                    }
                    let mut h = g.clone();
                    seat(&mut h, P0, vec![pick(0)]);
                    h.player_mut(P0).pool.spending = cd.map(Spending::Card);
                    let off = hm::can_tap_to_pay(&h, P0, gen_, pips);
                    if w.is_some() && !off {
                        hit(5, at.clone());
                    }
                    let wd = want(&bd, gen_, pips);
                    if wd.is_some() && w.is_none() && off {
                        hit(10, at.clone());
                        continue;
                    }
                    if w.is_none() && off {
                        hit(6, at.clone());
                    }
                    if off {
                        let ok = hm::tap_to_pay(&mut h, P0, gen_, pips).unwrap();
                        let paid = ok
                            && match cd {
                                None => hm::pay_from_pool(&mut h, P0, gen_, pips),
                                Some(x) => sim_core::testkit::parts::pay_card_from_pool(&mut h, P0, x, gen_, pips),
                            }
                            .is_none();
                        if !paid || h.player(P0).life <= 0 {
                            hit(7, format!("{at} tapped={ok} pool {}", pool_text(&h, P0)));
                        }
                        let (l, s) = ((life - h.player(P0).life) as u32, lasts(&g) - lasts(&h));
                        let rk = if h.player(P0).life <= 5 { (true, l, s) } else { (false, s, l) };
                        if w.is_some_and(|w| rk > w) {
                            hit(8, format!("{at} got {rk:?}"));
                        }
                        if paid && w == Some(rk) {
                            let left = leftover(&g, &h, &cards, r, kind, &mut memo, floating_person(&h, kind));
                            if let Some(o) = wasteful(&cards, r, life, kind, &states, &mut memo, gen_, pips, rk, &left)
                            {
                                hit(12, format!("{at} leaves {left:?}, {o}"));
                            }
                        }
                    }
                }
            }
        }
    }
    eprintln!(
        "SWEEP seed {seed:x}: {:?} in {:?} limit hits {}",
        what.iter().zip(c).collect::<Vec<_>>(),
        start.0.elapsed(),
        sim_core::engine::mana_search::LIMIT_HITS.load(std::sync::atomic::Ordering::Relaxed) - start.1
    );
    c
}
// ------------------------------------------------------------------ helpers for one position
fn wrong(c: [usize; 13]) -> [usize; 11] {
    [c[1], c[2], c[3], c[4], c[5], c[6], c[7], c[8], c[9], c[11], c[12]]
}
fn on(cards: &[(&str, bool)]) -> Game {
    build(cards, R::default(), 40)
}
fn plain<'a>(names: &[&'a str]) -> Vec<(&'a str, bool)> {
    names.iter().map(|&n| (n, false)).collect()
}
fn has(g: &Game, name: &str) -> bool {
    has_perm(g, P0, name)
}
/// can P0 pay, by the AI's planner and by a person's automatic payment (who says yes to everything)
fn both(g: &Game, generic: u32, pips: &str) -> (bool, bool) {
    let mut h = g.clone();
    seat(&mut h, P0, vec![pick(0), pick(0)]);
    (can_pay(g, P0, generic, pips, false), hm::can_tap_to_pay(&h, P0, generic, pips))
}
fn aura(g: &mut Game, name: &str, on: PermId) -> PermId {
    let w = perm(g, P0, name);
    g.perm_mut(w).attached = Some(on);
    if !g.auras.contains(&w) {
        g.auras.push(w);
    }
    w
}
fn untapped(g: &Game) -> usize {
    g.player(P0).lands.iter().filter(|&&l| !g.perm(l).tapped).count()
}

// ------------------------------------------------------------------ every other source whose ability costs mana
/// one board of `other_activation_sources_pay_as_their_text_says`, with Nyxbloom Ancient, at 2 life
const LEFT_OUT: [(&str, bool); 4] =
    [("Forest", false), ("Rugged Prairie", true), ("Chromatic Star", false), ("Treasure", false)];

#[test]
#[ignore = "a three-way rotation the planner does not try; the payment made is legal, only its leftover is worse"]
fn a_leftover_three_activations_would_have_to_rotate_for() {
    let (r, life) = (R { nyx: true, ..R::default() }, 2);
    let g = build(&LEFT_OUT, r, life);
    let states = explore(&LEFT_OUT, r, life, None, false, 0, [0; 6]).1;
    let mut memo = Untapped::new();
    for gen_ in [2, 4] {
        let mut h = g.clone();
        assert!(pay(&mut h, P0, gen_, "WWUU", false).unwrap().ok());
        let rank = (true, (life - h.player(P0).life) as u32, lasts(&g) - lasts(&h));
        let left = leftover(&g, &h, &LEFT_OUT, r, None, &mut memo, floating(&h, None));
        let better = wasteful(&LEFT_OUT, r, life, None, &states, &mut memo, gen_, "WWUU", rank, &left);
        assert_eq!(better, None, "{{{gen_}}}{{W}}{{W}}{{U}}{{U}} leaves {left:?}");
    }
}

/// the Cabal lands, Garenbrig, Arena of Glory, the Star, Wickermaw and the any-colour ones, beside Signets and filters
#[test]
fn other_activation_sources_pay_as_their_text_says() {
    let sources = [
        "Swamp",
        "Forest",
        "Mountain",
        "Island",
        "Sol Ring",
        "Dimir Signet",
        "Cabal Coffers",
        "Cabal Stronghold",
        "Castle Garenbrig",
        "Arena of Glory",
        "Chromatic Star",
        "Foraging Wickermaw",
        "Mana Cylix",
        "Talon Gates of Madara",
        "Rugged Prairie",
        "Treasure",
    ];
    let c = sweep(&sources, 0x60, 500, true, false, false);
    assert_eq!(wrong(c), [0; 11]);
    let c = sweep(&sources, 0x61, 200, true, true, false);
    assert_eq!(wrong(c), [0; 11]);
}

/// the hybrid filter lands and the other "{1}, {T}: one mana of any colour" sources, together
#[test]
fn hybrid_and_any_colour_filters_pay_as_their_text_says() {
    let sources = [
        "Plains",
        "Swamp",
        "Forest",
        "Ancient Tomb",
        "Azorius Signet",
        "Rugged Prairie",
        "Twilight Mire",
        "Graven Cairns",
        "Flooded Grove",
        "Prismatic Lens",
        "Conduit Pylons",
        "Crystal Grotto",
        "The Mycosynth Gardens",
        "Mana Cylix",
        "Treasure",
    ];
    let c = sweep(&sources, 0x63, 500, true, false, false);
    assert_eq!(wrong(c), [0; 11]);
    assert_eq!(wrong(sweep(&sources, 0x64, 200, true, true, false)), [0; 11]);
}

/// Selvala's {G}, beside the others (her X is her own two power on these boards)
#[test]
fn selvala_pays_as_her_text_says() {
    let sources = [
        "Selvala, Heart of the Wilds",
        "Forest",
        "Island",
        "Sol Ring",
        "Dimir Signet",
        "Cabal Coffers",
        "Swamp",
        "Twilight Mire",
        "Chromatic Star",
    ];
    let c = sweep(&sources, 0x62, 300, false, false, false);
    assert_eq!(wrong(c), [0; 11]);
}

// ------------------------------------------------------------------ what holds
const BASE: &[&str] = &[
    "Plains",
    "Island",
    "Swamp",
    "Underground River",
    "Ancient Tomb",
    "City of Brass",
    "Azorius Chancery",
    "Sol Ring",
    "Azorius Signet",
    "Dimir Signet",
    "Izzet Signet",
    "Boros Signet",
    "Skycloud Expanse",
    "Sungrass Prairie",
    "Treasure",
];

/// Signets, filter lands, Treasures, pain, low life, Kinnan, Damping Sphere, Urborg: the AI and a person, no spell, an
/// artifact spell and a creature spell
#[test]
fn signets_and_filter_lands_pay_as_the_printed_abilities_do() {
    let c = sweep(BASE, 0x50, 700, true, false, false);
    assert_eq!(wrong(c), [0; 11]);
    // Auras on lands that are not filter lands
    let no: Vec<&str> = BASE.iter().copied().filter(|n| !n.starts_with("Sk") && !n.starts_with("Sun")).collect();
    assert_eq!(wrong(sweep(&no, 0x5b, 300, true, true, false)), [0; 11]);
}

/// Boards with no "{1}, {T}" source: nothing is wrong either, and no payment of the same life and last resorts leaves more
#[test]
fn plain_sources_leave_the_most_they_can() {
    let plain: Vec<&str> = BASE
        .iter()
        .copied()
        .filter(|n| !n.ends_with("Signet") && !n.starts_with("Sk") && !n.starts_with("Sun"))
        .collect();
    assert_eq!(wrong(sweep(&plain, 0x5d, 500, true, false, false)), [0; 11]);
}

/// Mana that can't be spent on nonartifact spells pays a Signet's {1} (an ability), and only what it may
#[test]
fn restricted_rock_mana_with_one_signet() {
    let c = sweep(
        &["Island", "Swamp", "Dimir Signet", "The Mightstone and Weakstone", "Ancient Tomb"],
        0x5c,
        200,
        false,
        false,
        true,
    );
    assert_eq!(wrong(c), [0; 11]);
}

/// A person is asked once before anything is sacrificed, and a no changes nothing
#[test]
fn a_person_is_asked_once_and_a_no_changes_nothing() {
    for (cards, generic, pips) in [
        (vec!["Island", "Treasure"], 2, ""),
        (vec!["Dimir Signet", "Treasure"], 0, "UB"),
        (vec!["Island", "Treasure", "Treasure"], 3, ""),
        (vec!["Island", "Lotus Petal"], 0, "UB"),
        (vec!["Dimir Signet", "Island", "Treasure"], 0, "UBR"),
    ] {
        let g = on(&plain(&cards));
        let mut h = g.clone();
        let s = seat(&mut h, P0, vec![pick(1)]);
        assert!(!hm::tap_to_pay(&mut h, P0, generic, pips).unwrap(), "{cards:?}");
        assert_eq!(s.asked().len(), 1, "{cards:?}");
        assert_eq!((lasts(&h), untapped(&h), pool_total(&h, P0)), (lasts(&g), untapped(&g), 0), "{cards:?}");
        let mut h = g.clone();
        let s = seat(&mut h, P0, vec![pick(0)]);
        assert!(hm::tap_to_pay(&mut h, P0, generic, pips).unwrap(), "{cards:?}");
        assert_eq!(s.asked().len(), 1, "{cards:?}");
    }
}

/// A tax a Treasure alone can pay: a yes to the tax and a no to the sacrifice pays nothing; yes twice pays
#[test]
fn a_tax_paid_with_a_treasure_asks_for_both() {
    for (second, paid) in [(1, false), (0, true)] {
        let mut g = on(&plain(&["Treasure"]));
        seat(&mut g, P0, vec![pick(0), pick(second)]);
        assert_eq!(hm::pay_tax(&mut g, P0, 1, "Rhystic Study").unwrap().ok(), paid);
        assert_eq!(g.player(P0).treasures, u32::from(!paid));
    }
}

/// Only the opponents' hidden cards, or the order of the libraries, differ: every option scores alike
#[test]
fn plans_score_alike_whatever_is_hidden() {
    let score = |spell: &str, seed: u64, hidden: [&str; 2], turn: usize| {
        let mut g = board();
        g.rng = sim_core::rng::Rng::from_u64(seed);
        perm(&mut g, P0, "Cryptolith Rite");
        token(&mut g, P0, 10);
        for l in ["Mountain", "Swamp", "Island", "Forest", "Plains"] {
            lands(&mut g, P0, l, 3, false);
        }
        lands(&mut g, P1, "Island", 6, false);
        lands(&mut g, P2, "Swamp", 6, false);
        hand(&mut g, P0, &[spell]);
        hand(&mut g, P1, &[hidden[0]]);
        hand(&mut g, P2, &[hidden[1]]);
        // (the hand cards came from outside the libraries: the same cards are unseen in every variant)
        for (p, c) in [(P1, hidden[1]), (P2, hidden[0])] {
            let c = card(&g, c);
            g.player_mut(p).library.push(c);
        }
        g.player_mut(P1).life = 8;
        for p in [P0, P1, P2] {
            let l = &mut g.player_mut(p).library;
            let n = l.len();
            l.rotate_left(turn % n);
        }
        let o = sim_core::ai::brain::main_options(&mut g, P0, false).unwrap();
        o.iter().map(|o| (o.label.clone(), o.utility.to_bits())).collect::<Vec<_>>()
    };
    for spell in ["Disintegrate", "Arcane Omens", "Comet Storm", "Entomb"] {
        for seed in 0..12 {
            let a = score(spell, seed, ["Counterspell", "Island"], 0);
            assert_eq!(
                a,
                score(spell, seed, ["Island", "Counterspell"], 0),
                "{spell}: which hidden card is in which hand"
            );
            for turn in [1, 30] {
                assert_eq!(
                    a,
                    score(spell, seed, ["Counterspell", "Island"], turn),
                    "{spell}: the order of the libraries"
                );
            }
        }
    }
}

/// Teferi's Protection: lands, an Aura on one and an animated one phase out and come back at the caster's untap step
#[test]
fn lands_phase_out_with_what_is_on_them_and_return() {
    let mut g = board();
    let l = lands(&mut g, P0, "Forest", 3, false);
    aura(&mut g, "Wild Growth", l[0]);
    sim_core::impls::lands::animate(&mut g, P0, l[2], 2, 2, &[], false);
    pool_unused(&mut g);
    sim_core::engine::zones::teferis_protection(&mut g, P0);
    assert_eq!((total_mana(&g, P0, false), sim_core::impls::lands::count(&g, P0)), (0, 0));
    sim_core::engine::turn::phase_in_for(&mut g, P1);
    assert_eq!(sim_core::impls::lands::count(&g, P0), 0, "another player's untap step brings nothing back");
    sim_core::impls::lands::revert_animated(&mut g).unwrap();
    sim_core::engine::turn::phase_in_for(&mut g, P0);
    assert_eq!(sim_core::impls::lands::count(&g, P0), 3);
    assert!(l.iter().all(|&x| g.player(P0).lands.contains(&x) && !g.perm(x).phased));
}

#[test]
fn mana_breach_takes_no_phased_out_land() {
    let mut g = board();
    perm(&mut g, P1, "Mana Breach");
    let l = lands(&mut g, P0, "Island", 1, true)[0];
    sim_core::engine::zones::teferis_protection(&mut g, P0);
    let here = lands(&mut g, P0, "Island", 1, false)[0];
    let c = card(&g, "Counterspell");
    let cast = sim_core::hooks::Call::Cast { caster: P0, c };
    sim_core::engine::hooks::fire_trigger(&mut g, sim_core::hooks::Event::Cast, cast).unwrap();
    assert!(g.player(P0).lands.contains(&l), "a phased-out land is treated as though it doesn't exist (CR 702.26b)");
    assert!(!g.player(P0).lands.contains(&here), "the land that is there goes back");
}

fn pool_unused(g: &mut Game) {
    g.player_mut(P0).mana.add(sim_core::engine::pool::Kind::G, 2);
}

// ------------------------------------------------------------------ open: Signets and filter lands
#[test]
fn a_person_taps_a_filter_land_under_damping_sphere() {
    let mut g = board();
    lands(&mut g, P0, "Skycloud Expanse", 1, false);
    perm(&mut g, P1, "Damping Sphere");
    seat(&mut g, P0, vec![]);
    pool(&mut g, P0, &[('G', 1)]);
    let id = hm::sources(&g, P0)[0].id as i64;
    assert_eq!(hm::tap(&mut g, P0, id, None).unwrap(), None);
    assert_eq!(pool_text(&g, P0), "{C}");
}

#[test]
fn the_second_signets_cost_is_no_spell() {
    // {W}{W}{U}{U} needs both pairs whole: the second {1} must come from Workshop's mana or a convoking creature
    let mut wrong = vec![];
    let g = on(&plain(&["Azorius Signet", "Azorius Signet", "Island", "Mishra's Workshop"]));
    if sim_core::testkit::parts::can_pay_spell(&g, P0, card(&g, "Sol Ring"), 0, "WWUU", false) {
        wrong.push("the AI with Workshop");
    }
    let mut h = g.clone();
    seat(&mut h, P0, vec![]);
    h.player_mut(P0).pool.spending = Some(Spending::Card(card(&g, "Sol Ring")));
    if hm::can_tap_to_pay(&h, P0, 0, "WWUU") {
        wrong.push("a person with Workshop");
    }
    let mut g = on(&plain(&["Azorius Signet", "Azorius Signet", "Island"]));
    token(&mut g, P0, 1);
    if can_pay(&g, P0, 0, "WWUU", true) {
        wrong.push("the AI with convoke");
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn an_aura_on_a_filter_land_does_not_activate_it() {
    let g = on(&[("Sungrass Prairie", true)]);
    assert_eq!((total_mana(&g, P0, false), both(&g, 1, "")), (0, (false, false)), "nothing can pay the {{1}}");
}

#[test]
fn an_aura_on_a_filter_land_pays_when_the_land_is_tapped() {
    // Island pays the {1}; Wild Growth's {G} pays, {W}{U} floats
    let mut wrong = vec![];
    for cards in [
        vec![("Island", false), ("Skycloud Expanse", true)],
        vec![("Island", false), ("Skycloud Expanse", false), ("Skycloud Expanse", true)],
    ] {
        if both(&on(&cards), 0, "G") != (true, true) {
            wrong.push(cards);
        }
    }
    assert!(wrong.is_empty(), "refused {wrong:?}");
}

#[test]
fn a_restricted_lands_other_ability_activates_a_signet() {
    let g = build(&plain(&["Mishra's Workshop", "Dimir Signet"]), R { urborg: true, ..R::default() }, 40);
    assert_eq!(both(&g, 0, "UB"), (true, true), "Workshop is a Swamp too: {{T}}: Add {{B}}");
}

/// Eldrazi Temple's plain {C} activates one
#[test]
fn eldrazi_temples_plain_mana_activates_a_signet() {
    let mut g = on(&plain(&["Dimir Signet"]));
    lands(&mut g, P0, "Eldrazi Temple", 1, false);
    assert_eq!(both(&g, 0, "UB"), (true, true));
}

/// Two Swamps and a Signet make {3} and a third Swamp stays: tapping all three leaves a Signet nothing can activate
#[test]
fn a_payment_does_not_strand_a_signet() {
    let mut lost = vec![];
    for (sources, generic, pips) in [
        (&["Swamp", "Swamp", "Orzhov Signet"][..], 2, ""),
        (&["Swamp", "Swamp", "Swamp", "Orzhov Signet"], 3, ""),
        (&["Swamp", "Swamp", "Plains", "Orzhov Signet"], 1, "BW"),
        (&["Swamp", "Concealed Courtyard", "Mind Stone", "Orzhov Signet"], 1, "BW"),
        (&["Swamp", "Concealed Courtyard", "Mind Stone", "Orzhov Signet"], 2, "B"),
    ] {
        for person in [false, true] {
            let mut g = board();
            for &n in sources {
                if g.db.get(card(&g, n)).land {
                    lands(&mut g, P0, n, 1, false);
                } else {
                    perm(&mut g, P0, n);
                }
            }
            let before = total_mana(&g, P0, false);
            let paid = if person {
                seat(&mut g, P0, vec![]);
                hm::tap_to_pay(&mut g, P0, generic, pips).unwrap()
                    && hm::pay_from_pool(&mut g, P0, generic, pips).is_none()
            } else {
                pay(&mut g, P0, generic, pips, false).unwrap().ok()
            };
            assert!(paid);
            let left = total_mana(&g, P0, false);
            if left + generic + (pips.len() as u32) < before {
                lost.push(format!(
                    "{} {sources:?} {generic}+{pips}: {before} mana, {left} left",
                    if person { "person" } else { "AI" }
                ));
            }
        }
    }
    assert!(lost.is_empty(), "{lost:#?}");
}

#[test]
fn total_mana_of_two_filter_lands_under_nyxbloom_and_urborg() {
    let g = build(&plain(&["Skycloud Expanse", "Skycloud Expanse"]), R { nyx: true, urborg: true, ..R::default() }, 40);
    assert_eq!(total_mana(&g, P0, false), 8, "{{B}}{{B}}{{B}} from one, {{1}} of it for the other's six");
}

#[test]
fn a_filter_land_card_in_hand_is_not_two_free_mana() {
    let g = on(&[]);
    let u = sim_core::engine::mana::land_card_unit(&g, P0, card(&g, "Skycloud Expanse"));
    assert!(sim_core::engine::mana::plan_pay(&g, &[u], 0, "WU").is_none(), "alone it makes nothing: {u:?}");
    let mut g = on(&plain(&["Skycloud Expanse"]));
    assert_eq!(sim_core::engine::mana::next_turn_mana(&g, P0), 0);
    lands(&mut g, P0, "Island", 1, true);
    assert_eq!(sim_core::engine::mana::next_turn_mana(&g, P0), 2);
}

// ------------------------------------------------------------------ open: last resorts
#[test]
fn the_ai_keeps_a_petal_it_does_not_need() {
    let mut lost = vec![];
    for one in ["Lotus Petal", "Black Lotus"] {
        for (land, generic, pips) in [
            ("Underground River", 1, ""),
            ("Underground River", 0, "U"),
            ("City of Brass", 0, "U"),
            ("Ancient Tomb", 2, ""),
            ("Lotus Field", 1, ""),
        ] {
            let mut g = board();
            lands(&mut g, P0, land, 1, false);
            perm(&mut g, P0, one);
            assert!(pay(&mut g, P0, generic, pips, false).unwrap().ok());
            if !has(&g, one) {
                lost.push(format!("{one} for {generic}{pips} beside {land}"));
            }
        }
    }
    assert!(lost.is_empty(), "sacrificed at 40 life: {lost:?}");
}

#[test]
fn a_person_sacrifices_no_more_petals_than_needed() {
    let mut g = on(&plain(&["Lotus Petal", "Lotus Petal", "Underground River"]));
    seat(&mut g, P0, vec![pick(0), pick(0)]);
    assert!(hm::tap_to_pay(&mut g, P0, 1, "W").unwrap());
    assert_eq!(perms_named(&g, P0, "Lotus Petal").len(), 1, "one Petal makes {{W}}, the River pays {{1}} for no life");
}

/// Priest of Yawgmoth beside a Treasure: the Treasure goes, not the big artifact
#[test]
fn the_last_resort_given_up_is_the_least() {
    let mut g = board();
    perm(&mut g, P0, "Priest of Yawgmoth");
    perm(&mut g, P0, "Wurmcoil Engine");
    g.player_mut(P0).treasures = 1;
    assert!(pay(&mut g, P0, 1, "", false).unwrap().ok());
    assert!(has(&g, "Wurmcoil Engine"), "a Treasure pays {{1}}");
}

// ------------------------------------------------------------------ open: a person's payments
#[test]
fn a_madness_cast_does_not_tap_for_mana_it_cannot_spend() {
    let mut g = on(&plain(&["Swamp", "Swamp", "The Mightstone and Weakstone"]));
    let c = hand(&mut g, P0, &["Ichor Slick"])[0];
    token(&mut g, P1, 2);
    seat(&mut g, P0, vec![pick(0), pick(0), pick(0)]);
    assert!(!sim_core::testkit::parts::madness_cast(&mut g, P0, c, 3, "B").unwrap(), "artifact-only mana can't pay it");
    assert_eq!((untapped(&g), pool_total(&g, P0)), (2, 0), "a cast that can't be paid taps nothing");
}

#[test]
fn a_graveyard_cast_is_not_offered_on_artifact_mana() {
    let mut g = on(&plain(&["The Mightstone and Weakstone", "Island", "Island"]));
    let c = card(&g, "Evacuation");
    g.player_mut(P0).gy.push(c);
    let src = perm(&mut g, P0, "Emet-Selch of the Third Seat");
    seat(&mut g, P0, vec![]);
    let (price, why) = sim_core::engine::gycast::with_now(&mut g, P0, c, Some(src), |g| {
        (sim_core::engine::gycast::price(g, P0, c, 0), sim_core::human::legal::check_cast_gy_tapping(g, P0, c))
    });
    assert_eq!(price, (1, "UU".to_string()), "{{3}}{{U}}{{U}} less {{2}}");
    assert!(why.is_some(), "two Islands and mana no nonartifact spell may use don't make {{1}}{{U}}{{U}}");
}

#[test]
fn a_person_may_pay_for_a_soft_counter() {
    use sim_core::state::{Ctx, StackItem, StackKind};
    let paid = |floating: bool| {
        let mut g = on(&plain(&["Island", "Island", "Island"]));
        let c = card(&g, "Divination");
        if floating {
            pool(&mut g, P0, &[('U', 2)]);
        }
        let s = seat(&mut g, P0, vec![pick(0), pick(0)]);
        g.stack.push(StackItem {
            id: 77,
            controller: P0,
            card: Some(c),
            ctx: Ctx::default(),
            zone: "hand",
            imp: 5.0,
            aff: vec![],
            generic: true,
            kind: StackKind::Spell,
            name: "Divination".into(),
            passed: vec![],
            countered: false,
            countered_by: None,
        });
        let pierce = card(&g, "Spell Pierce");
        sim_core::engine::stack::resolve_counter(&mut g, P1, pierce, 77).unwrap();
        (s.asked().len(), g.stack.last().unwrap().countered)
    };
    assert_eq!(paid(true), (1, false), "with {{U}}{{U}} floating the person is asked");
    assert_eq!(paid(false), (1, false), "three untapped Islands: asked too (CR 118.3: mana abilities while paying)");
}

#[test]
fn a_person_chooses_what_pays_a_signets_cost() {
    let mut g = on(&plain(&["Dimir Signet"]));
    let s = seat(&mut g, P0, vec![pick(0)]);
    pool(&mut g, P0, &[('W', 1), ('R', 1)]);
    let id = hm::sources(&g, P0)[0].id as i64;
    assert_eq!(hm::tap(&mut g, P0, id, None).unwrap(), None);
    assert_eq!(
        s.asked().len(),
        1,
        "{{W}} or {{R}} is the person's choice (CR 601.2h, 602.2b); left {}",
        pool_text(&g, P0)
    );
}

#[test]
fn eldrazi_mana_pays_an_eldrazis_ability_automatically() {
    let mut g = board();
    lands(&mut g, P0, "Eldrazi Temple", 1, false);
    let e = perm(&mut g, P0, "Endbringer");
    seat(&mut g, P0, vec![]);
    g.player_mut(P0).pool.spending = Some(Spending::Perm(e));
    let by_hand = {
        let mut h = g.clone();
        seat(&mut h, P0, vec![]);
        h.player_mut(P0).pool.eldrazi = 2;
        hm::pool_can_pay(&h, P0, 0, "CC")
    };
    assert!(by_hand, "tapped by hand the two mana pay");
    assert!(hm::can_tap_to_pay(&g, P0, 0, "CC"), "so the automatic payment can too");
}

#[test]
fn held_mana_of_any_colour_waits_for_the_pip_that_needs_it() {
    use sim_core::engine::pool::{Keep, Key, Kind, Restr};
    let mut g = board();
    seat(&mut g, P0, vec![]);
    g.player_mut(P0).mana.add_key(Key { restr: Restr::CreatureSpell, kind: Kind::Any, keep: Keep::Step }, 1);
    g.player_mut(P0).pool.add('W', 1);
    let bird = card(&g, "Birds of Paradise");
    assert_eq!(sim_core::testkit::parts::card_cost_problem(&g, P0, bird, 0, "UW"), None);
    assert_eq!(sim_core::testkit::parts::card_cost_problem(&g, P0, bird, 0, "WU"), None, "the same cost");
}

// ------------------------------------------------------------------ open: other sources whose mana costs mana
const ANY_FOR_ONE: &[&str] = &[
    "Talon Gates of Madara",
    "The Mycosynth Gardens",
    "Conduit Pylons",
    "Crystal Grotto",
    "Prismatic Lens",
    "Mana Cylix",
];
const HYBRID: &[&str] = &["Rugged Prairie", "Twilight Mire", "Graven Cairns", "Flooded Grove"];

fn costed(names: &[&'static str]) -> Vec<(&'static str, [usize; 11])> {
    names
        .iter()
        .map(|&n| (n, wrong(sweep(&["Island", "Swamp", "Mountain", "Sol Ring", n], 0x54, 60, false, false, true))))
        .filter(|x| x.1 != [0; 11])
        .collect()
}

#[test]
fn any_colour_for_one_mana() {
    let bad = costed(ANY_FOR_ONE);
    assert!(bad.is_empty(), "refused, accepted, failed, worse, then a person's, total: {bad:?}");
}

#[test]
fn hybrid_filter_lands() {
    let bad = costed(HYBRID);
    assert!(bad.is_empty(), "refused, accepted, failed, worse, then a person's, total: {bad:?}");
}

/// The other lands and creatures: (cards beside it, cost, payable by the printed abilities)
#[test]
fn other_mana_abilities_that_cost_mana() {
    let mut bad: Vec<String> = vec![];
    let check = |bad: &mut Vec<String>, what: &str, g: &Game, generic: u32, pips: &str, want: bool| {
        let got = both(g, generic, pips);
        if got != (want, want) {
            bad.push(format!("{what}: {generic}+{pips} should be {want}, got {got:?}"));
        }
    };
    let with = |land: &str, others: &[&str]| {
        let mut g = board();
        lands(&mut g, P0, land, 1, false);
        for &o in others {
            if g.db.get(card(&g, o)).land {
                lands(&mut g, P0, o, 1, false);
            } else {
                perm(&mut g, P0, o);
            }
        }
        g
    };
    check(&mut bad, "Arena of Glory alone", &with("Arena of Glory", &[]), 0, "RR", false);
    let mut g = with("Cabal Coffers", &["Sol Ring"]);
    lands(&mut g, P0, "Swamp", 4, true);
    check(&mut bad, "Cabal Coffers, Sol Ring, four tapped Swamps", &g, 0, "BBBB", true);
    let mut g = with("Cabal Stronghold", &["Sol Ring", "Island"]);
    lands(&mut g, P0, "Swamp", 4, true);
    check(&mut bad, "Cabal Stronghold, three mana, four Swamps", &g, 0, "BBBB", true);
    check(&mut bad, "Cabal Stronghold alone makes {C}", &with("Cabal Stronghold", &[]), 0, "B", false);
    let mut g = with("Nykthos, Shrine to Nyx", &[]);
    perm(&mut g, P0, "Phyrexian Obliterator");
    check(&mut bad, "Nykthos alone, devotion 4", &g, 0, "BB", false);
    let g = with("Nykthos, Shrine to Nyx", &[]);
    check(&mut bad, "Nykthos alone makes only {C}", &g, 0, "B", false);
    let g = with("Castle Garenbrig", &["Forest", "Forest", "Sol Ring"]);
    let big = card(&g, "Avenger of Zendikar");
    let got = sim_core::testkit::parts::can_pay_spell(&g, P0, big, 0, "GGGGGG", false);
    check(&mut bad, "(Garenbrig fixture)", &with("Castle Garenbrig", &[]), 0, "G", true);
    if !got {
        bad.push("Castle Garenbrig, {2}{G}{G}: six {G} for a creature spell".into());
    }
    let mut g = board();
    perm(&mut g, P0, "Selvala, Heart of the Wilds");
    token(&mut g, P0, 5);
    check(&mut bad, "Selvala alone, greatest power 5", &g, 1, "", false);
    lands(&mut g, P0, "Island", 1, false);
    check(&mut bad, "Selvala, an Island, no {G}", &g, 3, "", false);
    let mut g = with("Three Tree City", &["Llanowar Elves", "Elvish Mystic", "Fyndhorn Elves", "Priest of Titania"]);
    let m = g.player(P0).perms.clone();
    m.iter().for_each(|&m| g.perm_mut(m).tapped = true);
    check(&mut bad, "Three Tree City alone, four Elves (nothing for the {2})", &g, 0, "BB", false);
    let mut g = with("Uthros, Titanic Godcore", &["Sol Ring", "Mind Stone", "Arcane Signet", "Skullclamp"]);
    let m = g.player(P0).perms.clone();
    m.iter().for_each(|&m| g.perm_mut(m).tapped = true);
    let l = g.player(P0).lands[0];
    g.perm_mut(l).data.set(sim_core::state::DataKey::Charge, sim_core::state::Val::Int(12));
    check(&mut bad, "Uthros alone, stationed, four artifacts (nothing for the {U})", &g, 0, "UU", false);
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
