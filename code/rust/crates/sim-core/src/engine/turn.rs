//! The turn (Python's `ais.py` "turn structure" section and the turn loop): lands entering tapped or not, playing
//! lands, upkeep, the end step, the five steps of a turn, mulligans, and a whole game.

use crate::ai;
use crate::cardcode;
use crate::cards::{EnterRule, Types};
use crate::engine::combat::{blocked, combat};
use crate::engine::hooks::fire_trigger;
use crate::engine::life::{check_state, lose_life};
use crate::engine::mana::{can_pay, land_colors_added, pay, total_mana};
use crate::engine::pool::Kind;
use crate::engine::repl;
use crate::engine::stack::{step_priority, trigger_window};
use crate::engine::values::*;
use crate::engine::zones::*;
use crate::flow::{Res, Stop};
use crate::hooks::{Call, Event};
use crate::ids::{CardId, PermId, PlayerId};
use crate::satsum::SatSum;
use crate::state::{DataKey, Game, Step, Val};
use crate::sym::Sym;
use crate::tag::Tag;

// ------------------------------------------------------------------ lands
fn cards_named(g: &Game, p: PlayerId, names: &[&str]) -> bool {
    g.opps(p).any(|q| {
        g.player(q).perms.iter().any(|&m| !g.perm(m).phased && card_name(g, m).is_some_and(|n| names.contains(&n)))
    })
}

/// does an opponent's Thalia, Heretic Cathar or Archon of Emeria make p's nonbasic lands enter tapped (a shock land's or
/// a modal land's life payment buys nothing then)
pub(crate) fn opp_taps_nonbasic(g: &Game, p: PlayerId) -> bool {
    cards_named(g, p, &["Thalia, Heretic Cathar", "Archon of Emeria"])
}

/// "As this land enters, you may pay 3 life. If you don't, it enters tapped." for modal card c played as its land face
/// `face` by p: true if it enters tapped. Nothing is asked or paid with Spelunking out or under Blood Moon (it enters
/// untapped), under an opposing Thalia, Heretic Cathar or Archon of Emeria (it enters tapped whatever is paid), or while
/// p's life can't change; otherwise a person is asked (with 3 or more life) and the AI decides (`pays_for_land`). The
/// life is paid here; the caller runs `life::check_state` after the land play.
pub(crate) fn modal_land_pay3_tapped(g: &mut Game, p: PlayerId, c: CardId, face: &str) -> Res<bool> {
    let free = crate::impls::t12_windgrace::lands_enter_untapped(g, p) || crate::engine::mana::moon_card(g, c);
    let forced = !free && opp_taps_nonbasic(g, p);
    let can_pay = !g.player(p).life_locked;
    let paid = !free
        && !forced
        && can_pay
        && if crate::human::is_human(g, p) {
            g.player(p).life >= 3
                && crate::human::choices::yes_no(g, p, &format!("{face}: pay 3 life so it enters untapped?"))?
        } else {
            pays_for_land(g, p, c, 3)
        };
    if paid {
        lose_life(g, p, 3, Some(p), "other", None)?;
        crate::glog!(g, "  {} pays 3 life for an untapped {}", g.player(p).name, face);
    }
    Ok(!paid && !free)
}

/// does land cd enter tapped for p? Python's `land_enters_tapped`
pub fn land_enters_tapped(g: &Game, p: PlayerId, cd: CardId) -> bool {
    let d = g.db.get(cd);
    let t = &d.tags;
    if crate::engine::mana::moon_card(g, cd) {
        return false; // Blood Moon: a Mountain with no "enters tapped" of its own (not a fetch land either)
    }
    if t.has(Tag::F) {
        // the AI cracks it at once, so it counts as tapped; a person keeps it untapped to activate it (`human::fetch`)
        return !(crate::human::is_human(g, p) && crate::human::fetch::person_fetch(&d.name));
    }
    printed_tapped(g, p, cd)
}

/// the card's own condition, and what makes it enter tapped or untapped whatever it is
fn printed_tapped(g: &Game, p: PlayerId, cd: CardId) -> bool {
    let d = g.db.get(cd);
    let t = &d.tags;
    if crate::impls::t12_windgrace::lands_enter_untapped(g, p) {
        return false; // --- Tiers 1/2 (windgrace): Spelunking
    }
    if !matches!(&*d.name, "Plains" | "Island" | "Swamp" | "Mountain" | "Forest" | "Wastes") && opp_taps_nonbasic(g, p)
    {
        return true;
    }
    if let Some(rule) = d.enters_rule {
        return !untapped_by_rule(g, p, cd, rule); // check lands, fast and slow lands, battle lands, snarls ...
    }
    if t.has(Tag::T) {
        return true;
    }
    if t.has(Tag::Ck) {
        return crate::impls::lands::count(g, p) < 2;
    }
    false
}

/// Does land c enter tapped for p as it comes in now? Its own condition applies however it enters (CR 614.1c), and a
/// shock land's controller chooses now whether to pay, and pays here. (For a fetch land the AI's "counts as tapped" is
/// for choosing a land drop only: what is printed decides, as for Myriad Landscape.)
pub fn entering_tapped(g: &mut Game, p: PlayerId, c: CardId) -> Res<bool> {
    entering_tapped_beside(g, p, c, &[])
}

/// `entering_tapped` for a land put in at once with others, `beside` being those already settled (card, tapped). What
/// the land's own rule asks about is the board as it was (CR 614.12); the AI's choice to pay also counts what comes
/// with it, which will be there when the mana is spent
fn entering_tapped_beside(g: &mut Game, p: PlayerId, c: CardId, beside: &[(CardId, bool)]) -> Res<bool> {
    if let Some(n) = shock_cost(g, p, c) {
        if g.player(p).life_locked {
            return Ok(true);
        }
        let pay = if crate::human::is_human(g, p) {
            g.player(p).life >= n && {
                let prompt = format!("{}: pay {n} life so it enters untapped?", g.db.get(c).name);
                crate::human::choices::yes_no(g, p, &prompt)?
            }
        } else if beside.is_empty() {
            pays_for_land(g, p, c, n)
        } else {
            let mut view = crate::ai::search::clone(g);
            for &(other, tapped) in beside {
                view.add_land(p, other, tapped);
            }
            view.bf_ver += 1;
            pays_for_land(&view, p, c, n)
        };
        if pay {
            lose_life(g, p, n, Some(p), "other", None)?;
            crate::glog!(g, "  {} pays {} life for an untapped {}", g.player(p).name, n, g.db.get(c).name);
        }
        return Ok(!pay);
    }
    Ok(!crate::engine::mana::moon_card(g, c) && printed_tapped(g, p, c))
}

/// An effect puts land card c (already out of its zone) onto the battlefield under p's control, `tapped` if the effect
/// says so. Every "put onto the battlefield" comes here or asks `entering_tapped`; the enter effects and landfall are
/// the caller's.
pub fn put_land(g: &mut Game, p: PlayerId, c: CardId, tapped: bool) -> Res<PermId> {
    let tapped = tapped || entering_tapped(g, p, c)?;
    Ok(g.add_land(p, c, tapped))
}

/// how an effect puts a land card onto the battlefield (`land_put_in`)
#[derive(Clone, Copy, Default)]
pub struct PutIn {
    /// the effect says "tapped"
    pub tapped: bool,
    /// the card is this player's: it goes back to their zones
    pub owner: Option<PlayerId>,
}

impl PutIn {
    pub const TAPPED: PutIn = PutIn { tapped: true, owner: None };
}

/// An effect puts land card `c` (already out of its zone) onto the battlefield under p's control: with the land's own
/// enters-tapped rule, its own enters ability and landfall. Every effect that puts a land in comes here, apart from one
/// that plays it
pub fn land_put_in(g: &mut Game, p: PlayerId, c: CardId, how: PutIn) -> Res<PermId> {
    let l = put_land(g, p, c, how.tapped)?;
    arrived(g, p, l, how)?;
    landfall(g, p)?;
    Ok(l)
}

/// `land_put_in` for lands put in at once. Each is tapped or not by the board as it was before any of them (CR 614.12),
/// all are on the battlefield before the first enters ability or landfall, and each is a landfall of its own
pub fn lands_put_in(g: &mut Game, p: PlayerId, cs: &[CardId], how: PutIn) -> Res {
    if let [c] = cs {
        return land_put_in(g, p, *c, how).map(|_| ());
    }
    crate::engine::repl::resolving_with(g, |g| {
        let mut tapped = vec![how.tapped; cs.len()];
        if !how.tapped {
            if crate::human::is_human(g, p) {
                for (i, &c) in cs.iter().enumerate() {
                    tapped[i] = entering_tapped(g, p, c)?;
                }
            } else {
                // Start with all affordable companions, then remove redundant payments. This is bounded by the
                // number of entrants; no subset search. Printed entry conditions always read the original board.
                let costs: Vec<_> = cs.iter().map(|&c| shock_cost(g, p, c)).collect();
                let mut budget = (g.player(p).life - 11).max(0);
                for (i, &c) in cs.iter().enumerate() {
                    tapped[i] = if let Some(n) = costs[i] {
                        let pay = !g.player(p).life_locked && budget >= n;
                        if pay {
                            budget -= n;
                        }
                        !pay
                    } else {
                        entering_tapped(g, p, c)?
                    };
                }
                for i in 0..cs.len() {
                    if let Some(n) = costs[i].filter(|_| !tapped[i]) {
                        let mut view = g.clone();
                        view.log = None;
                        view.humans = Default::default();
                        for j in 0..cs.len() {
                            if i != j {
                                view.add_land(p, cs[j], tapped[j]);
                                if !tapped[j] {
                                    view.player_mut(p).life -= costs[j].unwrap_or(0);
                                }
                            }
                        }
                        view.bf_ver += 1;
                        tapped[i] = !pays_for_land(&view, p, cs[i], n);
                    }
                }
                for (i, cost) in costs.iter().enumerate() {
                    if let Some(n) = cost.filter(|_| !tapped[i]) {
                        lose_life(g, p, n, Some(p), "other", None)?;
                        crate::glog!(
                            g,
                            "  {} pays {} life for an untapped {}",
                            g.player(p).name,
                            n,
                            g.db.get(cs[i]).name
                        );
                    }
                }
            }
        }
        let put: Vec<PermId> = cs.iter().zip(tapped).map(|(&c, t)| g.add_land(p, c, t)).collect();
        for &l in &put {
            arrived(g, p, l, how)?;
        }
        let entered = crate::engine::zones::lands_entered(g, p)?;
        for l in put {
            if g.over {
                break;
            }
            if entered.contains(&l) {
                crate::engine::zones::landfall_of(g, p, Some(l))?;
            } else if let Some(i) = g.lands_kept_out.iter().position(|&q| q == p) {
                g.lands_kept_out.remove(i); // exiled instead of entering: no landfall
            }
        }
        Ok(())
    })
}

/// a land an effect put in, before its landfall: whose card it is, and its own "enters" ability (Bojuka Bog, a bounce
/// land, Mystic Sanctuary, a Saga's first lore counter)
fn arrived(g: &mut Game, p: PlayerId, l: PermId, how: PutIn) -> Res {
    if let Some(o) = how.owner {
        g.owners_exile(l, p, o);
        g.perm_mut(l).orig = o;
    }
    if g.perm(l).on_bf {
        cardcode::land_etb(g, p, l)?;
    }
    Ok(())
}

/// a permanent that turns into a land (a transform, Song of the Dryads) has not entered: no sweep treats it as new
pub fn land_in_place(g: &mut Game, p: PlayerId, c: CardId, tapped: bool) -> PermId {
    let l = g.add_land(p, c, tapped);
    g.perm_mut(l).data.set(DataKey::In, Val::Bool(true));
    l
}

/// the basic land types of a land on the battlefield (Blood Moon, Yavimaya, Urborg): layer 4 of the characteristics pass
fn land_types(g: &Game, l: PermId) -> crate::cards::Colors {
    crate::engine::chars::land_types(g, l)
}

fn untapped_by_rule(g: &Game, p: PlayerId, cd: CardId, rule: EnterRule) -> bool {
    let pl = g.player(p);
    let lt = |l: PermId| g.db.get(g.perm(l).card());
    match rule {
        EnterRule::Control(ts) => crate::impls::lands::controlled(g, p).any(|l| land_types(g, l).intersects(ts)),
        EnterRule::Fewer(n) => crate::impls::lands::count(g, p) as u32 <= n,
        EnterRule::More(n) => crate::impls::lands::count(g, p) as u32 >= n,
        EnterRule::Basics(n) => crate::impls::lands::controlled(g, p).filter(|&l| lt(l).basic).count() as u32 >= n,
        EnterRule::Opponents(n) => g.opps(p).count() as u32 >= n,
        EnterRule::TypesMore(t, n) => {
            crate::impls::lands::controlled(g, p).filter(|&l| land_types(g, l).intersects(t)).count() as u32 >= n
        }
        EnterRule::Reveal(ts) => {
            let cands: Vec<CardId> = pl
                .hand
                .iter()
                .copied()
                .filter(|&c| c != cd && g.db.get(c).land && g.db.get(c).land_types.intersects(ts))
                .collect();
            if cands.is_empty() || !crate::human::is_human(g, p) {
                return !cands.is_empty();
            }
            // practice mode: "you may reveal" -- the person decides (an untapped land is not always what they want)
            let mut labels: Vec<String> = vec![];
            for &c in &cands {
                let l = crate::human::choices::card_label(g, c);
                if !labels.contains(&l) {
                    labels.push(l);
                }
            }
            let prompt = format!("{}: reveal a card from your hand? If you don't, it enters tapped", g.db.get(cd).name);
            let labels: Vec<String> = labels.into_iter().map(|l| format!("reveal {l}")).collect();
            matches!(
                crate::human::choices::choose(g, p, "choose", &prompt, &labels, Some("don't reveal"), None),
                Ok(Some(_))
            )
        }
        EnterRule::Legendary => {
            pl.perms.iter().any(|&m| !g.perm(m).phased && g.is_creature(m) && crate::impls::legends::legendary(g, m))
        }
        EnterRule::Pay(n) => pays_for_land(g, p, cd, n),
        EnterRule::Turn(n) => g.active == Some(p) && pl.turns <= n,
        EnterRule::Planeswalker => {
            pl.perms.iter().any(|&m| !g.perm(m).phased && crate::engine::values::ptypes(g, m).has(Types::PLANESWALKER))
        }
    }
}

/// the AI: pay n life so land cd enters untapped? Yes when life is comfortable and the untapped land lets p cast or
/// activate something this turn (or keep an answer up) that it could not with the land tapped (`engine::shock`)
pub fn pays_for_land(g: &Game, p: PlayerId, cd: CardId, n: i32) -> bool {
    !g.player(p).life_locked && g.player(p).life > n + 10 && crate::engine::shock::untapped_land_casts(g, p, cd)
}

/// the colours p's lands make (for land choice: which new colours a land adds)
fn colors_have(g: &Game, p: PlayerId, except: Option<PermId>) -> crate::cards::Colors {
    g.player(p)
        .lands
        .iter()
        .filter(|&&l| Some(l) != except)
        .fold(crate::cards::Colors::NONE, |a, &l| a.union(land_colors_added(g, p, l)))
}

pub(crate) fn tag_cols(g: &Game, p: PlayerId, cd: CardId) -> crate::cards::Colors {
    match g.db.get(cd).tags.str(Tag::C).unwrap_or("") {
        "A" | "I" => g.player(p).ident,
        "C" | "" => crate::cards::Colors::NONE,
        c => crate::cards::Colors::from_letters(c),
    }
}

/// p plays its best land from hand (or the graveyard with Yawgmoth's Will / Muldrotha). Python's `play_land`.
pub fn play_land(g: &mut Game, p: PlayerId) -> Res {
    // --- ai-planner: a Tier 6 deck's land drop (and a fetch land's land) is the planner's when it changes what the
    // deck's plan reaches; otherwise the usual choice below
    if ai::planner::applies(g, p)
        && let Some((c, t)) = ai::planner::choose_land(g, p)?
    {
        return ai::planner::play_land_for(g, p, c, t);
    }
    let lands = land_candidates(g, p);
    let muld = cardcode::muldrotha_on(g, p);
    if lands.is_empty() {
        return Ok(());
    }
    let have = colors_have(g, p, None);
    // each land's score, plus a small random tie-break drawn in order as Python's max(lands, key=score) does
    let mut scored: Vec<(CardId, f64)> = vec![];
    for &c in &lands {
        let base = land_score(g, p, c, have);
        scored.push((c, base + g.rng.random() * 0.1));
    }
    let c = scored
        .iter()
        .copied()
        .fold(None, |b: Option<(CardId, f64)>, x| if b.is_none_or(|b| x.1 > b.1) { Some(x) } else { b })
        .unwrap()
        .0;
    let pl = g.player_mut(p);
    if let Some(i) = pl.hand.iter().position(|&x| x == c) {
        pl.hand.remove(i);
        played_from_hand(g, p, c); // an exiled copy held in the hand is the one played
    } else {
        let from_yawg = pl.yawg && pl.yawg_gy.contains(&c);
        if muld && !from_yawg {
            cardcode::muld_mark(g, p, "L")?;
        }
        let gy = &mut g.player_mut(p).gy;
        let i = gy.iter().position(|&x| x == c).unwrap();
        gy.remove(i);
    }
    play_land_card(g, p, c, "plays")
}

/// the lands p's usual land drop chooses from: the hand, the graveyard with Yawgmoth's Will or Muldrotha, and Glacial
/// Chasm only once it is needed
fn land_candidates(g: &Game, p: PlayerId) -> Vec<CardId> {
    let pl = g.player(p);
    let mut lands: Vec<CardId> = pl.hand.iter().copied().filter(|&c| g.db.get(c).land).collect();
    if pl.yawg {
        // Yawgmoth's Will: lands from the graveyard too
        lands.extend(pl.gy.iter().copied().filter(|&c| g.db.get(c).land && pl.yawg_gy.contains(&c)));
    }
    if cardcode::muldrotha_on(g, p) {
        let more: Vec<CardId> = pl
            .gy
            .iter()
            .copied()
            .filter(|&c| g.db.get(c).land && !lands.contains(&c) && cardcode::muld_types(g, p, c))
            .collect();
        lands.extend(more); // Muldrotha
    }
    let chasm_card = |c: CardId| g.db.get(c).tag(Tag::Chasm);
    if lands.iter().any(|&c| chasm_card(c)) && !(g.player(p).lands.len() >= 4 && chasm_threatened(g, p) && !chasm(g, p))
    {
        lands.retain(|&c| !chasm_card(c)); // hold Glacial Chasm until it's needed
    }
    // a fetch land whose life can't or must not be paid is not cracked: another land goes first
    let fetch = |c: CardId| true_fetch(&g.db.get(c).name).is_some();
    if !crate::impls::lands::may_pay(g, p, 1) && lands.iter().any(|&c| !fetch(c)) {
        lands.retain(|&c| !fetch(c));
    }
    lands
}

/// one land of the usual land drop, scored: its points and why (practice mode's hint shows them)
#[derive(Debug, Clone)]
pub struct LandWhy {
    pub card: CardId,
    pub score: f64,
    /// each part of the score with what it is for, in the order they are added
    pub parts: Vec<(f64, String)>,
}

/// every land p's usual land drop chooses from, best first (ties keep hand order, the AI breaks them at random)
pub fn land_reasons(g: &Game, p: PlayerId) -> Vec<LandWhy> {
    let have = colors_have(g, p, None);
    let mut out: Vec<LandWhy> = vec![];
    for c in land_candidates(g, p) {
        if out.iter().any(|w| g.db.get(w.card).name == g.db.get(c).name) {
            continue;
        }
        let parts = land_parts(g, p, c, have);
        out.push(LandWhy { card: c, score: sum_parts(&parts), parts });
    }
    out.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    out
}

fn colour_words(cs: impl Iterator<Item = char>) -> String {
    let v: Vec<&str> = cs
        .map(|ch| match ch {
            'W' => "white",
            'U' => "blue",
            'B' => "black",
            'R' => "red",
            _ => "green",
        })
        .collect();
    match v.len() {
        0 => String::new(),
        1 => v[0].to_string(),
        n => format!("{} and {}", v[..n - 1].join(", "), v[n - 1]),
    }
}

/// the points, added in this order (the same order as before, so the sum is the same to the last bit)
fn sum_parts(parts: &[(f64, String)]) -> f64 {
    parts.iter().fold(0.0, |s, x| s + x.0)
}

fn land_score(g: &Game, p: PlayerId, c: CardId, have: crate::cards::Colors) -> f64 {
    sum_parts(&land_parts(g, p, c, have))
}

fn land_parts(g: &Game, p: PlayerId, c: CardId, have: crate::cards::Colors) -> Vec<(f64, String)> {
    let d = g.db.get(c);
    let t = &d.tags;
    let life = g.player(p).life;
    let cols = tag_cols(g, p, c);
    let new: Vec<char> = "WUBRG".chars().filter(|&ch| cols.has(ch) && !have.has(ch)).collect();
    let new_cols = new.len() as f64;
    let mut parts: Vec<(f64, String)> = vec![];
    let colour_why = if !new.is_empty() {
        format!("makes {}, which your lands don't make yet (+2 a colour)", colour_words(new.iter().copied()))
    } else if cols.count() > 0 {
        format!("no new colour: your lands already make {}", colour_words("WUBRG".chars().filter(|&ch| cols.has(ch))))
    } else {
        "makes no coloured mana".to_string()
    };
    parts.push((new_cols * 2.0, colour_why));
    let tapped = land_enters_tapped(g, p, c);
    let pay = match d.enters_rule {
        Some(EnterRule::Pay(n)) => Some(n),
        _ => None,
    };
    let tap_why = match (tapped, pay) {
        (false, Some(n)) => format!("enters untapped for {n} life (+3): the extra mana casts something now"),
        (false, None) => "enters untapped (+3)".to_string(),
        (true, Some(n)) => {
            format!("enters tapped: {n} life isn't worth it now (nothing to cast with the extra mana, or life is low)")
        }
        (true, None) if t.has(Tag::F) => "a fetch land: cracked at once for a land, so it counts as tapped".to_string(),
        (true, None) => "enters tapped".to_string(),
    };
    parts.push((if tapped { 0.0 } else { 3.0 }, tap_why));
    // the titania deck: fetch lands while Titania is out or about to be
    parts.push((crate::impls::titania::land_adjust(g, p, c), "Titania's land rule".to_string()));
    // --- casual speed: a bounceland with no other land to return returns itself (a lost land drop, every turn
    // it's chosen again), and Lotus Field with fewer than two others sacrifices itself: any other land goes first
    if t.has(Tag::Bounceland)
        && !g.player(p).lands.iter().any(|&x| g.perm(x).on_bf && !g.db.get(g.perm(x).card()).tag(Tag::Bounceland))
    {
        parts.push((-20.0, "no other land to return, so it would return itself: a lost land drop".to_string()));
    }
    parts.push((crate::impls::t12_windgrace::land_adjust(g, p, c), "Lord Windgrace's land rule".to_string()));
    if t.has(Tag::Chasm) {
        parts.push((10.0, "Glacial Chasm: the table is about to kill you, and it stops the damage".to_string()));
    }
    let amt = t.int(Tag::Amt).unwrap_or(1).max(1);
    if amt > 1 && !t.has(Tag::Workshop) {
        let pen = if life > 15 {
            0.0
        } else if life > 6 {
            1.5
        } else {
            6.0
        };
        let why = if pen > 0.0 {
            format!("makes {amt} mana (+1.5 for each extra), less its cost at {life} life")
        } else {
            format!("makes {amt} mana (+1.5 for each extra)")
        };
        parts.push((1.5 * (amt - 1) as f64 - pen, why));
    }
    if t.has(Tag::Workshop) {
        let arts =
            g.player(p).hand.iter().filter(|&&x| g.db.get(x).types.has(Types::ARTIFACT) && !g.db.get(x).land).count();
        parts.push((2.0 * arts.min(2) as f64 - 2.0, format!("its mana is for artifacts: {arts} in hand")));
    }
    if &*d.name == "Gaea's Cradle" {
        let n = g.player(p).perms.iter().filter(|&&m| g.is_creature(m) && !g.perm(m).phased).count();
        parts.push((n as f64 - 1.0, format!("one mana for each of your {n} creatures")));
    }
    if t.has(Tag::Tabernacle) {
        let mine = g.player(p).perms.iter().filter(|&&m| g.is_creature(m)).count();
        let theirs =
            g.opps(p).map(|q| g.player(q).perms.iter().filter(|&&m| g.is_creature(m)).count()).max().unwrap_or(0);
        let why = if theirs >= mine + 3 {
            "the Tabernacle taxes an opponent's board far bigger than yours"
        } else {
            "the Tabernacle would tax your own creatures as much as theirs"
        };
        parts.push((if theirs >= mine + 3 { 4.0 } else { -6.0 }, why.to_string()));
    }
    parts
}

/// put land card c (already taken from its zone) onto the battlefield as p's land drop. Python's `play_land_card`.
pub fn play_land_card(g: &mut Game, p: PlayerId, c: CardId, how: &str) -> Res {
    play_land_card_tapped(g, p, c, how, None)
}

/// `play_land_card`, with the tapped state decided by the caller (`Some`: a modal land's own "pay 3 life or tapped" or
/// "enters tapped", already settled; `None`: the land's own rules, as `play_land_card`). The land is tapped as it
/// enters, so what runs as it enters (its enters ability, City of Traitors, landfall, the land-play event) sees it
/// tapped.
pub fn play_land_card_tapped(g: &mut Game, p: PlayerId, c: CardId, how: &str, tapped: Option<bool>) -> Res {
    trim_play_marks(g, p, c); // (a land taken out of the hand by card code: no stale mark left behind)
    let l = match (tapped, shock_cost(g, p, c)) {
        (Some(t), _) => g.add_land(p, c, t),
        (None, Some(n)) => {
            let paid = if crate::human::is_human(g, p) {
                let prompt = format!("{}: pay {n} life so it enters untapped?", g.db.get(c).name);
                // (life can't be paid beyond what there is, CR 119.4)
                crate::engine::mana::can_pay_life(g, p, n) && crate::human::choices::yes_no(g, p, &prompt)?
            } else {
                pays_for_land(g, p, c, n)
            };
            if paid {
                lose_life(g, p, n, Some(p), "other", None)?;
                crate::glog!(g, "  {} pays {} life for an untapped {}", g.player(p).name, n, g.db.get(c).name);
            }
            g.add_land(p, c, !paid)
        }
        // (the land's own rule, as for one put in: a fetch land enters untapped whether or not it is cracked)
        (None, _) => {
            let tapped = entering_tapped(g, p, c)?;
            g.add_land(p, c, tapped)
        }
    };
    // an opponent's land card played from exile (Praetor's Grasp) is still theirs
    if g.player(p).stolen.contains_key(&c)
        && !g.player(p).hand.contains(&c)
        && let Some(o) = g.player_mut(p).stolen.swap_remove(&c)
        && o != p
    {
        crate::engine::zones::played_from_hand(g, p, c);
        g.owners_exile(l, p, o);
    }
    let pl = g.player_mut(p);
    pl.land_turn = pl.turns as i32;
    cardcode::land_etb(g, p, l)?; // CI.LAND_ETB (Bojuka Bog ...)
    // City of Traitors: "when you play another land", whatever that land does as it enters (a land with an enters
    // ability of its own skipped the check; doing it twice is harmless: the first sacrifices the City)
    crate::impls::t6_lands::traitors_check(g, p, l)?;
    g.player_mut(p).lands_played += 1;
    crate::gf_audit::land_played(g, p); // --- ai-audit
    crate::glog!(g, "  {} {} {}", g.player(p).name, how, g.db.get(c).name);
    land_arrives(g, p, l, c)?;
    if !g.hooks.is_empty() {
        fire_trigger(g, Event::LandPlay, Call::Cards { p, cards: vec![c] })?;
    }
    Ok(())
}

/// what a land does as it enters, however it came (played, or a token copy of it): Glacial Chasm's sacrifice, a
/// bounceland's return, landfall, a fetch land cracked at once
pub(crate) fn land_arrives(g: &mut Game, p: PlayerId, l: PermId, c: CardId) -> Res {
    // Blood Moon: a plain Mountain has no enters abilities (Glacial Chasm, bouncelands, fetch lands ...)
    let t = if crate::engine::mana::moon_land(g, l) { Default::default() } else { g.db.get(c).tags.clone() };
    landfall(g, p)?;
    if t.has(Tag::F) && g.player(p).lands.last() == Some(&l) && !crate::impls::titania::hold_fetch(g, p) {
        crack_fetch(g, p, l)?;
    }
    Ok(())
}

/// The land's own enters triggers, shared by plays, effect entries, fetches and copies through `cardcode::land_etb`.
pub(crate) fn land_entry_triggers(g: &mut Game, p: PlayerId, l: PermId) -> Res {
    let c = g.perm(l).card();
    let t = g.db.get(c).tags.clone();
    // Glacial Chasm's and a bounceland's "When this land enters": triggered abilities (an opponent's Elesh Norn stops them)
    let times = crate::engine::hooks::enters_trigger_times(g, p, Some(l), Some(l));
    if t.has(Tag::Chasm) {
        g.player_mut(p).chasm_age = 0; // cumulative upkeep bookkeeping, not part of the trigger
        for _ in 0..times {
            // Glacial Chasm: when it enters, sacrifice a land
            let others: Vec<PermId> = g.player(p).lands.iter().copied().filter(|&x| g.perm(x).card() != c).collect();
            let x = if crate::human::is_human(g, p) {
                choose_entry_land(g, p, "Glacial Chasm: sacrifice a land", true)?
            } else {
                min_by(&others, |x| (!g.perm(x).tapped) as i32 as f64 * 10.0 + land_colors_added(g, p, x).count() as f64)
                    .or_else(|| g.player(p).lands.contains(&l).then_some(l))
            };
            let Some(x) = x else { break };
            let cd = g.perm(x).card();
            remove_land(g, p, x, Some(Zone::Gy));
            crate::glog!(g, "    sacrifices {}", g.db.get(cd).name);
        }
    }
    if t.has(Tag::Bounceland) {
        for _ in 0..times {
            // Izzet Boilerworks returns another land
            let others: Vec<PermId> = g
                .player(p)
                .lands
                .iter()
                .copied()
                .filter(|&x| g.perm(x).card() != c && !g.db.get(g.perm(x).card()).tag(Tag::Bounceland))
                .collect();
            // with no other land to return it returns itself (a first-turn bounceland is a wasted land drop)
            let x = if crate::human::is_human(g, p) {
                choose_entry_land(g, p, "Bounce land: return a land you control to its owner's hand", false)?
            } else {
                min_by(&others, |x| land_colors_added(g, p, x).count() as f64)
                    .or_else(|| g.player(p).lands.contains(&l).then_some(l))
            };
            let Some(x) = x else { break };
            remove_land(g, p, x, Some(Zone::Hand));
        }
    }
    Ok(())
}
fn choose_entry_land(g: &Game, p: PlayerId, prompt: &str, sacrifice: bool) -> Res<Option<PermId>> {
    let lands: Vec<_> = g
        .player(p)
        .lands
        .iter()
        .copied()
        .filter(|&m| g.perm(m).on_bf && !g.perm(m).phased && (!sacrifice || !no_sac(g, m)))
        .collect();
    if lands.is_empty() {
        return Ok(None);
    }
    let labels: Vec<_> = lands.iter().map(|&m| g.db.get(g.perm(m).card()).name.to_string()).collect();
    Ok(Some(lands[crate::human::choices::choose_one(g, p, "choose", prompt, &labels)?]))
}

/// A token that is a copy of land card cd with the exceptions `exc` (Astral Dragon: a 3/3 flying Dragon creature in addition).
/// It is a land in `Player::lands` (taps for mana, counts for landfall, can be sacrificed) and, when `exc` makes it a
/// creature, listed in `perms` too (attacks, blocks, dies): `remove_land` and `zones::leave` keep the two lists in step.
/// A land token is not played: no land drop, no "when you play a land" trigger.
pub fn enter_token_land_copy(g: &mut Game, p: PlayerId, cd: CardId, exc: crate::state::CopyExc) -> Res<Option<PermId>> {
    let have = g.player(p).perms.iter().filter(|&&m| g.perm(m).token).count();
    if have >= crate::engine::zones::TOKEN_CAP {
        return Ok(None);
    }
    let tapped = entering_tapped(g, p, cd)?;
    let l = g.add_land_of(p, cd, tapped, true);
    g.enter_no += 1;
    let born = g.enter_no;
    let x = g.perm_mut(l);
    x.token = true;
    x.born = born;
    x.exc = exc;
    if let Some((pw, th)) = exc.pt {
        (x.pow, x.tgh) = (pw, th);
    }
    x.fly |= exc.fly;
    if let Some(s) = exc.add_subtype.or(exc.only_subtype) {
        x.ttypes.push(s);
    }
    let creature = exc.add_types.has(Types::CREATURE) || g.db.get(cd).creature; // (Dryad Arbor's copy)
    let x = g.perm_mut(l);
    if creature {
        x.sick = !exc.haste; // a creature land is summoning sick: no attack, no {T} ability (its mana) until next turn
        g.player_mut(p).perms.push(l);
    }
    g.bf_ver += 1;
    if g.registry.get(cd).is_some_and(|i| i.live()) {
        g.hooks.push(l);
    }
    if g.dsl_on || g.db.get(cd).has_dsl() {
        g.dsl_on = true;
    }
    crate::glog!(g, "    {} gets a token copy of {}", g.player(p).name, g.db.get(cd).name);
    g.resolving += 1;
    let r = (|| -> Res {
        cardcode::land_etb(g, p, l)?; // (Bojuka Bog ...)
        let st = g.turn_stamp();
        g.entered.retain(|e| e.0 == st);
        g.entered.push((st, l));
        if creature {
            crate::engine::zones::creature_entered(g, p, l)?;
        }
        land_arrives(g, p, l, cd)?;
        if !g.hooks.is_empty() && g.perm(l).on_bf {
            fire_trigger(g, Event::Etb, Call::Etb { p, m: l })?;
        }
        Ok(())
    })();
    g.resolving -= 1;
    r?;
    crate::engine::zones::note_tokens(g, p, 1);
    crate::engine::zones::permanent_tokens_created(g, p, 1)?; // Mirkwood Bats
    if g.resolving == 0 && !g.trig_queue.is_empty() && !g.over {
        crate::engine::stack::flush_triggers(g)?;
    }
    Ok(Some(l))
}

/// Land l leaves p's lands. `to` is the zone its card goes to (graveyard, hand, exile ...); `None` parks the land
/// without a zone (an animated land stands in as a creature). **Every path that takes a land away goes through here**:
/// a token land (a Mirrorworks or Astral Dragon copy) is not a card, so it ceases to exist and its card goes nowhere.
/// True when a card went to a zone (a "land card put into the graveyard" trigger fires only then).
pub fn remove_land(g: &mut Game, p: PlayerId, l: PermId, to: Option<crate::engine::zones::Zone>) -> bool {
    g.player_mut(p).lands.retain(|&x| x != l);
    g.player_mut(p).perms.retain(|&x| x != l); // (an Astral Dragon land is a creature too: listed in both)
    let token = g.perm(l).token;
    g.perm_mut(l).on_bf = false;
    g.perm_mut(l).data.remove(DataKey::PhaseInWith);
    match to {
        Some(z) if !token => {
            crate::engine::zones::to_zone_card(g, l, z);
            use crate::engine::zones::Zone;
            if matches!(z, Zone::Gy | Zone::Exile) {
                earthbent_returns(g, l, z);
            }
            true
        }
        _ => false,
    }
}

/// "when it dies or is exiled, return it to the battlefield tapped": the earthbent land `l`, just gone to its owner's
/// graveyard or exile (`to`), comes back under its last controller (landfall with the next state check). Once: the mark
/// goes with the first call
pub(crate) fn earthbent_returns(g: &mut Game, l: PermId, to: crate::engine::zones::Zone) {
    let p = g.perm(l).owner;
    if g.perm(l).token || !g.player(p).alive || g.perm_mut(l).data.remove(DataKey::Earthbent).is_none() {
        return;
    }
    let (cd, o) = (g.perm(l).real_card(), g.perm(l).orig);
    let pl = g.player_mut(o);
    let (in_gy, in_exile) = (pl.gy.iter().rposition(|&c| c == cd), pl.exile.iter().rposition(|&c| c == cd));
    let exiled = matches!(to, crate::engine::zones::Zone::Exile);
    match (in_gy, in_exile) {
        (Some(i), x) if x.is_none() || !exiled => {
            pl.gy.remove(i);
        }
        (_, Some(i)) => {
            pl.exile.remove(i);
        }
        _ => return, // (it went elsewhere: the command zone)
    }
    g.add_land_entering(p, cd, true);
    crate::glog!(g, "    the earthbent {} returns tapped", g.db.get(cd).name);
}

/// fetch lands' basic land types (Prismatic Vista fetches a basic)
pub fn true_fetch(name: &str) -> Option<&'static str> {
    // --- ai-planner: pub (the planner's land choice)
    Some(match name {
        "Polluted Delta" => "UB",
        "Flooded Strand" => "WU",
        "Bloodstained Mire" => "BR",
        "Wooded Foothills" => "RG",
        "Windswept Heath" => "GW",
        "Marsh Flats" => "WB",
        "Scalding Tarn" => "UR",
        "Verdant Catacombs" => "BG",
        "Arid Mesa" => "RW",
        "Misty Rainforest" => "GU",
        "Prismatic Vista" => "basic",
        _ => return None,
    })
}

/// the life a person may pay for land card c to enter untapped (a shock land), when that rule applies to it now (the
/// same test as `play_land_card`'s)
pub fn shock_cost(g: &Game, p: PlayerId, c: CardId) -> Option<i32> {
    match g.db.get(c).enters_rule {
        Some(EnterRule::Pay(n))
            if !crate::engine::mana::moon_card(g, c)
                && !crate::impls::t12_windgrace::lands_enter_untapped(g, p) // nothing to pay for under Spelunking
                && !(!g.hooks.is_empty() && opp_taps_nonbasic(g, p)) =>
        {
            Some(n)
        }
        _ => None,
    }
}

/// can fetch land card c be found by a fetch land of these kinds (`true_fetch`: two basic land types, "basic", or None:
/// a basic land card)
pub fn fetch_legal(g: &Game, c: CardId, kinds: Option<&str>) -> bool {
    let d = g.db.get(c);
    match kinds {
        Some(k) if k != "basic" => d.land && d.land_types.intersects(crate::cards::Colors::from_letters(k)),
        _ => d.land && ["Forest", "Island", "Plains", "Swamp", "Mountain", "Wastes"].contains(&&*d.name),
    }
}

/// pool games: a fetch land is sacrificed at once for a land (a second landfall, a land in the graveyard)
pub fn crack_fetch(g: &mut Game, p: PlayerId, l: PermId) -> Res {
    if crate::engine::mana::moon_land(g, l) {
        return Ok(()); // Blood Moon: a fetch land has no ability
    }
    let name = g.db.get(g.perm(l).card()).name.to_string();
    if crate::human::is_human(g, p) && crate::human::fetch::person_fetch(&name) {
        return Ok(()); // a person keeps the fetch land and activates it when they choose (`human::fetch`)
    }
    // the other fetch-style lands (Blighted Woodland, Krosan Verge ...) are still cracked at once, by the AI's pick
    crate::human::auto_note(g, p, &format!("{name} is cracked at once and the land it finds is picked for you"));
    let kinds = true_fetch(&name);
    if kinds.is_some() && !crate::impls::lands::may_pay(g, p, 1) {
        return Ok(()); // its 1 life can't be paid, or is the last: it stays on the battlefield
    }
    let cands: Vec<CardId> = searchable(g, p).into_iter().filter(|&c| fetch_legal(g, c, kinds)).collect();
    if cands.is_empty() {
        if crate::impls::titania::is_deck(g.player(p).key) {
            crate::engine::tutors::shuffle_library(g, p); // it searched, and shuffles
            // the sacrifice is a cost: the land goes to the graveyard even with nothing to find (Titania)
            let fetch = g.perm(l).card();
            if remove_land(g, p, l, Some(Zone::Gy)) {
                crate::engine::hooks::fire_trigger_for_land(
                    g,
                    l,
                    Event::LandGy,
                    Call::Cards { p, cards: vec![fetch] },
                )?;
            }
        }
        return Ok(());
    }
    if agent_for(g, p).is_some() {
        let fetch = g.perm(l).card();
        let went = remove_land(g, p, l, Some(Zone::Gy));
        if kinds.is_some() {
            lose_life(g, p, 1, Some(p), "other", None)?;
        }
        crate::engine::zones::agent_search(g, p, &cands, 1, "search for a land card", false)?;
        if went && !g.hooks.is_empty() {
            crate::engine::hooks::fire_trigger_for_land(g, l, Event::LandGy, Call::Cards { p, cards: vec![fetch] })?;
        }
        return Ok(());
    }
    let have = colors_have(g, p, Some(l));
    let mut scored = vec![];
    // --- ai-planner: the line planner chose the land to fetch (`Player::plan_tutor`, legal: one of `cands`)
    let forced = g.player(p).plan_tutor.filter(|t| cands.contains(t));
    for &c in cands.iter().filter(|&&c| forced.is_none_or(|t| t == c)) {
        let cols = tag_cols(g, p, c);
        let new_cols = "WUBRG".chars().filter(|&ch| cols.has(ch) && !have.has(ch)).count() as f64;
        let ncols = g.db.get(c).tags.str(Tag::C).map_or(0, |s| s.chars().count()) as f64;
        scored.push((c, new_cols * 1000.0 + ncols * 10.0 + g.rng.random()));
    }
    let best = |cs: &[(CardId, f64)]| {
        cs.iter()
            .copied()
            .fold(None, |b: Option<(CardId, f64)>, x| if b.is_none_or(|b| x.1 > b.1) { Some(x) } else { b })
    };
    let mut c = best(&scored).unwrap().0;
    // where that one would come in tapped (a shock land not paid for, a tapped dual), one that comes in untapped and
    // lets p cast something this turn goes first
    if kinds.is_some() && land_enters_tapped(g, p, c) {
        let now: Vec<_> = scored
            .iter()
            .copied()
            .filter(|&(x, _)| {
                // (a shock land that comes in untapped has just been asked the same question)
                !land_enters_tapped(g, p, x)
                    && (shock_cost(g, p, x).is_some() || crate::engine::shock::untapped_land_casts(g, p, x))
            })
            .collect();
        c = best(&now).map_or(c, |x| x.0);
    }
    let fetch = g.perm(l).card();
    let went = remove_land(g, p, l, Some(Zone::Gy));
    let found = take_found(g, p, c);
    crate::engine::tutors::shuffle_library(g, p);
    if !found {
        if went && !g.hooks.is_empty() {
            crate::engine::hooks::fire_trigger_for_land(g, l, Event::LandGy, Call::Cards { p, cards: vec![fetch] })?;
        }
        return Ok(());
    }
    // Fabled Passage: untap the new land if you control four or more lands then (the Passage is gone: three others)
    let tapped = kinds.is_none() && !(name == "Fabled Passage" && crate::impls::lands::count(g, p) >= 3);
    if kinds.is_some() {
        lose_life(g, p, 1, Some(p), "other", None)?;
    }
    let found = put_land(g, p, c, tapped)?;
    crate::glog!(g, "    cracks {} for {}", name, g.db.get(c).name);
    if g.perm(found).on_bf {
        cardcode::land_etb(g, p, found)?; // the found land's own "enters" ability
    }
    if went && !g.hooks.is_empty() {
        crate::engine::hooks::fire_trigger_for_land(g, l, Event::LandGy, Call::Cards { p, cards: vec![fetch] })?;
    }
    landfall(g, p)
}

/// Life from the Loam (dredge 3): mill three and return it instead of drawing, when lands are short
pub fn loam_dredge(g: &mut Game, p: PlayerId) -> Res<bool> {
    let pl = g.player(p);
    let Some(c) = pl.gy.iter().copied().find(|&x| g.db.get(x).tag(Tag::Loam)) else { return Ok(false) };
    // (dredging mills three: it needs three cards; the margin of play is kept only where an empty library loses)
    let short = pl.library.len() < 3 || pl.library.len() < 25 && crate::ai::guards::library_reserve(g, p) > 0;
    if short || g.sizing || pl.hand.iter().filter(|&&x| g.db.get(x).land).count() >= 2 {
        return Ok(false);
    }
    mill(g, p, 3)?;
    let pl = g.player_mut(p);
    // the mill can shuffle the graveyard into the library (a milled Ulamog or Kozilek): then the Loam is gone and the draw stands
    let Some(i) = pl.gy.iter().position(|&x| x == c) else { return Ok(false) };
    pl.gy.remove(i);
    pl.hand.push(c);
    crate::glog!(g, "  {} dredges Life from the Loam", g.player(p).name);
    Ok(true)
}

/// cards p draws per land entering (Tatyova, Aesi ...), counting landfall copies
pub fn landfall_draws(g: &Game, p: PlayerId) -> i32 {
    let n = g
        .player(p)
        .perms
        .iter()
        .filter(|&&m| matches!(card_name(g, m), Some("Tatyova, Benthic Druid" | "Aesi, Tyrant of Gyre Strait")))
        .count() as i32;
    if n == 0 { 0 } else { n * (1 + repl::trigger_copies(g, p, "landfall", None)) }
}

/// additional land drops (Exploration, Azusa ...) from hand, the top of the library (Oracle of Mul Daya) or the
/// graveyard (Crucible of Worlds, Ramunap Excavator)
pub fn more_lands(g: &mut Game, p: PlayerId) -> Res {
    let allowed = 1 + cardcode::extra_lands(g, p) + g.player(p).extra_land_now;
    let top_ok = cardcode::lands_from_top(g, p);
    let gy_ok = cardcode::lands_from_gy(g, p);
    // optional land drops stop before they deck you (the margin of play only where an empty library loses)
    let draws = landfall_draws(g, p) as usize;
    let safe = 12 + 4 * draws;
    while g.player(p).lands_played < allowed
        && !g.over
        && g.player(p).library.len() >= draws
        && (g.player(p).library.len() > safe || crate::ai::guards::library_reserve(g, p) == 0)
    {
        let pl = g.player(p);
        if top_ok && pl.library.last().is_some_and(|&c| g.db.get(c).land) {
            let c = g.player_mut(p).library.pop().unwrap();
            play_land_card(g, p, c, "plays from the top")?;
        } else if pl.hand.iter().any(|&c| g.db.get(c).land) {
            let n = pl.lands_played;
            play_land(g, p)?;
            if g.player(p).lands_played == n {
                break;
            }
        } else if gy_ok && pl.gy.iter().any(|&c| g.db.get(c).land) {
            let gl: Vec<CardId> = pl.gy.iter().copied().filter(|&c| g.db.get(c).land).collect();
            let c = max_by(&gl, |c| {
                let t = &g.db.get(c).tags;
                t.has(Tag::F) as i32 as f64 * 100.0 + t.str(Tag::C).map_or(0, |s| s.chars().count()) as f64
            })
            .unwrap();
            let gy = &mut g.player_mut(p).gy;
            let i = gy.iter().position(|&x| x == c).unwrap();
            gy.remove(i);
            play_land_card(g, p, c, "plays from the graveyard")?;
        } else {
            break;
        }
    }
    Ok(())
}

pub fn chasm_threatened(g: &Game, p: PlayerId) -> bool {
    g.opps(p).map(|q| board_power(g, q)).ssum() as f64 >= g.player(p).life as f64 * 0.5 || g.player(p).life <= 15
}

// ------------------------------------------------------------------ upkeep and end step
/// cards whose activated ability Disruptor Flute names stop
pub const ACTIVATED_ENGINES: [&str; 5] = [
    "Erebos, God of the Dead",
    "Vraska, Betrayal's Sting",
    "Ral Zarek, Guest Lecturer",
    "Nicol Bolas, Dragon-God",
    "Rhys the Redeemed",
];

/// p's upkeep. Python's `ais.upkeep`.
pub fn upkeep(g: &mut Game, p: PlayerId) -> Res {
    let hazezon = crate::impls::green_cards::hazezon_due(g, p);
    for q in g.players.iter_mut() {
        q.nc_dmg_last = q.nc_dmg_this; // "dealt noncombat damage last turn" (Command the Stage)
        q.nc_dmg_this = false;
    }
    cardcode::turn_start(g, p)?;
    if g.player(p).ring_prot {
        g.player_mut(p).ring_prot = false; // The One Ring's protection ends as its controller's turn starts
        crate::glog!(g, "  {} no longer has protection from everything", g.player(p).name);
    }
    if !g.player(p).life_lock_eot {
        g.player_mut(p).life_locked = false; // Teferi's Protection ends as this turn begins, unlike a current-turn lock.
    }
    if !g.player(p).suspended.is_empty() {
        cardcode::suspend_upkeep(g, p)?; // suspend (Profane Tutor)
    }
    let tabernacle = g
        .players
        .iter()
        .filter(|q| q.alive)
        .any(|q| crate::impls::lands::controlled(g, q.id).any(|l| g.db.get(g.perm(l).card()).tag(Tag::Tabernacle)));
    if tabernacle {
        // The Tabernacle at Pendrell Vale: each creature is destroyed unless its controller pays {1}
        let mut cr: Vec<_> =
            g.player(p).perms.iter().copied().filter(|&m| g.is_creature(m) && !g.perm(m).phased).collect();
        cr.sort_by(|&a, &b| pval(g, b).total_cmp(&pval(g, a)));
        let human = crate::human::is_human(g, p);
        for m in cr {
            if human {
                // practice mode: the person decides, creature by creature, whether to pay {1}
                let what = format!("The Tabernacle at Pendrell Vale: pay {{1}} to keep {}?", g.perm(m).name);
                if !crate::human::mana::pay_tax_ask(g, p, 1, "The Tabernacle at Pendrell Vale", Some(what))?.ok() {
                    die(g, m, "destroy")?;
                    g.player_mut(p).stat("tabernacle_lost", 1);
                }
            } else if !(pval(g, m) >= 0.5 && can_pay(g, p, 1, "", false) && pay(g, p, 1, "", false)?.checked()) {
                die(g, m, "destroy")?;
                g.player_mut(p).stat("tabernacle_lost", 1);
            }
        }
    }
    if chasm(g, p) {
        // Glacial Chasm: cumulative upkeep, pay 2 life per age counter
        g.player_mut(p).chasm_age += 1;
        let cost = 2 * g.player(p).chasm_age;
        let pay = if crate::human::is_human(g, p) {
            // (a person decides: life is never paid unasked)
            crate::engine::mana::can_pay_life(g, p, cost)
                && crate::human::choices::yes_no(g, p, &format!("Glacial Chasm: pay {cost} life to keep it?"))?
        } else {
            crate::engine::mana::can_pay_life(g, p, cost) && g.player(p).life - cost >= 10 && chasm_threatened(g, p)
        };
        if pay {
            lose_life(g, p, cost, Some(p), "other", None)?;
            crate::glog!(g, "  {} pays {} life for Glacial Chasm", g.player(p).name, cost);
        } else {
            let l =
                crate::impls::lands::controlled(g, p).find(|&l| g.db.get(g.perm(l).card()).tag(Tag::Chasm)).unwrap();
            crate::impls::lands::unanimate(g, p, l);
            remove_land(g, p, l, Some(Zone::Gy));
            g.player_mut(p).chasm_age = 0;
            crate::glog!(g, "  {} lets Glacial Chasm go", g.player(p).name);
        }
    }
    if !find(g, p, Tag::Panoptic).is_empty() {
        cardcode::mirror_upkeep(g, p)?;
    }
    if g.players.iter().any(|q| q.alive && has(g, q.id, Tag::Braids)) {
        cardcode::braids_sacrifice(g, p)?;
    }
    if g.over || !g.player(p).alive {
        return Ok(());
    }
    if g.dsl_on {
        crate::dsl::fire(g, "upkeep", crate::dsl::Fired { player: Some(p), ..Default::default() })?;
    }
    if !g.hooks.is_empty() {
        fire_trigger(g, Event::Upkeep, Call::Player { p })?;
        crate::impls::kr_weaponry::echo_lapse(g, p); // a Thran Weaponry with no abilities or phased out had no echo trigger now
    }
    crate::impls::green_cards::hazezon_upkeep(g, p, &hazezon)?;
    cardcode::gy_upkeep(g)?;
    crate::impls::t6_copies::vanishing_upkeep(g, p)?; // --- card-models-2: vanishing (Flesh Duplicate)
    for m in g.player(p).perms.clone() {
        let x = g.perm(m);
        let Some(c) = x.cd else { continue };
        if x.phased || !x.on_bf || x.owner != p {
            continue;
        }
        if x.neutered {
            continue; // it lost its abilities: nothing at its controller's upkeep
        }
        let d = g.db.get(c);
        let t = d.tags.clone();
        let name = d.name.to_string();
        if ACTIVATED_ENGINES.contains(&&*name) && blocked(g, p, &name) {
            continue; // Disruptor Flute
        }
        if t.has(Tag::Eng) {
            if cardcode::replaced_tag_engine(&name) {
                continue;
            }
            if t.has(Tag::Remora) && g.perm(m).age > 4 {
                leave(g, m)?;
                g.player_mut(p).gy.push(c);
                continue;
            }
            // ("you may draw two additional cards": not when the card cannot be spared)
            if name == "Sylvan Library" && (g.player(p).life <= 20 || !crate::ai::guards::may_draw(g, p, 1)) {
                continue;
            }
            if !trigger_window(g, p, Some(m), "draw a card", None)? {
                continue;
            }
            draw(g, p, 1, false)?;
            let life_cost = match &*name {
                "Phyrexian Arena" => 1,
                "Sylvan Library" => 4,
                "Call of the Ring" => 2,
                _ => 0,
            };
            if life_cost > 0 {
                lose_life(g, p, life_cost, Some(p), "other", None)?;
            }
            if t.has(Tag::Upkprolif) {
                if let Some(a) = army_of(g, p) {
                    repl::put_plus(g, a, 1);
                }
                lose_life(g, p, 1, Some(p), "other", None)?;
            }
        }
        if t.has(Tag::Callring) {
            cardcode::ring_tempt(g, p)?; // Call of the Ring: the Ring tempts you
        }
        if t.has(Tag::Spider) {
            // the saga's chapters III and IV draw, then it's sacrificed
            let age = g.perm(m).age;
            if age == 1 {
                cardcode::spider_chapter2(g, p, m)?; // chapter II: prevent a creature's damage
            }
            if age == 2 || age == 3 {
                draw(g, p, 1, false)?;
            }
            if age >= 3 {
                leave(g, m)?;
                g.player_mut(p).gy.push(c);
                continue;
            }
        }
        if t.has(Tag::Bolas) && g.perm(m).age <= 5 {
            // +1 each turn: draw; each opponent loses a card
            draw(g, p, 1, false)?;
            random_discards(g, p)?;
        }
        if t.has(Tag::Pwdiscard) && g.perm(m).age <= 3 {
            random_discards(g, p)?; // Ral Zarek -1: each opponent discards
        }
        if t.has(Tag::Mycoloth) && g.perm(m).plus > 0 && trigger_window(g, p, Some(m), "Saprolings", None)? {
            let n = g.perm(m).plus as u32;
            make_tokens(
                g,
                p,
                Tokens {
                    types: vec!["saproling"],
                    color: Some(crate::cards::Colors::from_letters("G")),
                    ..Tokens::new(n, 1)
                },
            )?;
        }
        if let Some(n) = t.int(Tag::Tokup)
            && trigger_window(g, p, Some(m), "tokens", None)?
        {
            let color = crate::engine::zones::maker_colors(&t);
            if name == "Kemba, Kha Regent" {
                let n = g
                    .player(p)
                    .perms
                    .iter()
                    .filter(|&&e| g.perm(e).attached == Some(m) && !g.perm(e).phased && has_type(g, e, "equipment"))
                    .count() as u32;
                make_tokens(g, p, Tokens { color, types: vec!["cat"], ..Tokens::new(n, 2) })?;
            } else {
                make_tokens(g, p, Tokens { warrior: t.has(Tag::Warrior), color, ..Tokens::new(n.max(0) as u32, 1) })?;
            }
        }
        if t.has(Tag::SheoW) && trigger_window(g, p, Some(m), "return a creature; each opponent sacrifices", Some(6.0))?
        {
            let cr: Vec<CardId> = g.player(p).gy.iter().copied().filter(|&x| g.db.get(x).creature).collect();
            let pick = if cr.is_empty() {
                None
            } else if crate::human::is_human(g, p) {
                let prompt = "Sheoldred, Whispering One: return a creature card";
                Some(crate::human::choices::pick_cards(g, p, &cr, 1, prompt, "choose")?[0])
            } else {
                max_by(&cr, |x| ai::seph_bval(g, p, x))
            };
            if let Some(b) = pick {
                let gy = &mut g.player_mut(p).gy;
                let i = gy.iter().position(|&x| x == b).unwrap();
                gy.remove(i);
                let was = g.player(p).removed_bombs.contains(&b);
                enter(g, p, b, Enter::default())?;
                ai::note_bomb(g, p, b, was);
            }
            for q in g.opps(p).collect::<Vec<_>>() {
                edict(g, q, false)?;
            }
        }
    }
    check_state(g)
}

fn random_discards(g: &mut Game, p: PlayerId) -> Res {
    for q in g.opps(p).collect::<Vec<_>>() {
        let n = crate::engine::values::hand_count(g, q) as u64;
        if crate::human::is_human(g, q) {
            // the person chooses (Nicol Bolas: "exiles a card from their hand or a permanent they control")
            if g.player(p).perms.iter().any(|&m| g.perm(m).cd.is_some_and(|c| g.db.get(c).tag(Tag::Bolas))) {
                crate::human::defense::exile_own(g, q, "Nicol Bolas")?;
            } else {
                crate::engine::cast::discard_worst(g, q, 1)?;
            }
        } else if n > 0 {
            let i = g.rng.below(n) as usize;
            discard_index(g, q, i)?;
        }
    }
    Ok(())
}

/// Erebos: {1}{B}, pay 2 life: draw a card. Only with spare mana and a comfortable life total.
pub fn erebos_draw(g: &mut Game, p: PlayerId) -> Res<bool> {
    if !has(g, p, Tag::Erebos) || blocked(g, p, "Erebos, God of the Dead") {
        return Ok(false);
    }
    let st = g.turn_stamp();
    let human = crate::human::is_human(g, p);
    if !crate::engine::mana::can_pay_life(g, p, 2)
        || g.player(p).erebos_t == Some(st)
        || !can_pay(g, p, 1, "B", false)
        || !human && (g.player(p).life < 16 || !crate::ai::guards::may_draw(g, p, 1))
    {
        return Ok(false);
    }
    if human && !crate::human::choices::yes_no(g, p, "Erebos: pay {1}{B} and 2 life to draw a card?")? {
        return Ok(false);
    }
    if !pay(g, p, 1, "B", false)?.ok() {
        return Ok(false);
    }
    lose_life(g, p, 2, Some(p), "other", None)?;
    draw(g, p, 1, false)?;
    g.player_mut(p).erebos_t = Some(st);
    g.player_mut(p).stat("erebos_draws", 1);
    Ok(true)
}

/// Yawgmoth's Will: cards that reached your graveyard this turn were exiled instead
pub fn yawg_cleanup(g: &mut Game, p: PlayerId) {
    let pl = g.player_mut(p);
    let mut left = pl.yawg_gy.clone();
    let (mut keep, mut new) = (vec![], vec![]);
    for &c in &pl.gy {
        if let Some(i) = left.iter().position(|&x| x == c) {
            left.remove(i);
            keep.push(c);
        } else {
            new.push(c);
        }
    }
    if !new.is_empty() {
        pl.gy = keep;
        pl.exile.extend(new);
    }
}

/// does p have no maximum hand size now (Thought Vessel, Reliquary Tower, a turn-long effect, the Stella flag)? The
/// cleanup step's discard to seven reads it, and so does the AI's valuing of a draw at the end step (`karn_gilded`)
pub fn no_max_hand(g: &Game, p: PlayerId) -> bool {
    has(g, p, Tag::Nomax)
        || crate::impls::lands::controlled(g, p).any(|l| g.db.get(g.perm(l).card()).tag(Tag::Nomax))
        || g.player(p).nomax_turn == Some(g.player(p).turns)
        || g.player(p).t0s.nomax
        || crate::dsl::statics(g, "no_max_hand").any(|(q, m, ..)| q == p && !g.perm(m).neutered)
}

/// The Fire Crystal's token copies ("sacrifice it at the beginning of the next end step", `DataKey::CopySac`) that this end
/// step sacrifices: the marked permanents of every player, taken as the step begins, so a copy made during the step is
/// not among them and waits for the next end step. The mark is the Crystal's controller, the player told to sacrifice it.
pub fn copy_sacs_due(g: &Game) -> Vec<(PlayerId, PermId)> {
    g.players
        .iter()
        .flat_map(|pl| pl.perms.iter().copied())
        .filter_map(|m| match g.perm(m).data.get(crate::state::DataKey::CopySac) {
            Some(crate::state::Val::Player(q)) => Some((*q, m)),
            _ => None,
        })
        .collect()
}

/// sacrifice the copies `copy_sacs_due` took, as the Sneak Attack block does: the delayed trigger is used up either way,
/// and only the player instructed to sacrifice can do so, so a copy that is phased out or under another player's control
/// stays. The controller gets a window to respond (a Ranger-Captain copy can be sacrificed for value first).
pub fn sacrifice_copies(g: &mut Game, due: Vec<(PlayerId, PermId)>) -> Res {
    for (q, m) in due {
        g.perm_mut(m).data.remove(crate::state::DataKey::CopySac);
        if !g.perm(m).on_bf || g.perm(m).phased || g.perm(m).owner != q {
            continue;
        }
        let creator = if g.perm(m).data.truthy(DataKey::JaxisCopy) || g.perm(m).data.truthy(DataKey::Blitz) {
            "Jaxis"
        } else {
            "The Fire Crystal"
        };
        let name = format!("{creator}: sacrifice {}", g.perm(m).name);
        if trigger_window(g, q, None, &name, Some(1.0))? && g.perm(m).on_bf && !g.perm(m).phased && g.perm(m).owner == q
        {
            die(g, m, "sac")?;
        }
    }
    Ok(())
}

/// p's end step. Python's `ais.end_step`.
/// "you may play it this turn" ends with this turn, whoever was given it (an opponent's impulse on p's turn too): the
/// unplayed cards go back to exile (Jeska's Will: unplayed exiled cards stay in exile). Run at the end step and again after
/// the cleanup discards, since a cleanup trigger (a Bone Miser draw under Uba Mask, Containment Construct) can make a new
/// mark. Idempotent.
fn end_turn_plays(g: &mut Game) {
    for q in (0..g.players.len()).map(|i| PlayerId(i as u8)) {
        g.player_mut(q).free_play.clear(); // a person's Urza / Triple Triad permission ends too (the cards stay in exile)
        for c in std::mem::take(&mut g.player_mut(q).impulse) {
            let pl = g.player_mut(q);
            if let Some(i) = pl.hand.iter().position(|&x| x == c) {
                pl.hand.remove(i);
                // a card taken from another player's library (Ragavan, Grenzo) goes back to its owner's exile
                let owner = pl.stolen.swap_remove(&c).unwrap_or(q);
                pl.end_taken(c);
                g.player_mut(owner).exile.push(c);
            }
        }
    }
}

/// the permanents to be exiled at the beginning of this end step (`DataKey::EndExile`), of every player
fn end_exiles_due(g: &Game) -> Vec<(PlayerId, PermId)> {
    g.players
        .iter()
        .flat_map(|pl| pl.perms.iter().copied())
        .filter_map(|m| match g.perm(m).data.get(crate::state::DataKey::EndExile) {
            Some(crate::state::Val::Player(q)) => Some((*q, m)),
            _ => None,
        })
        .collect()
}

/// the delayed exiles `end_exiles_due` took: used up either way; a permanent that is phased out or gone stays as it is
fn end_exile(g: &mut Game, due: Vec<(PlayerId, PermId)>) -> Res {
    for (q, m) in due {
        g.perm_mut(m).data.remove(crate::state::DataKey::EndExile);
        if !g.perm(m).on_bf || g.perm(m).phased {
            continue;
        }
        let name = format!("exile {} (end step)", g.perm(m).name);
        if trigger_window(g, q, None, &name, Some(1.0))? && g.perm(m).on_bf && !g.perm(m).phased {
            crate::engine::zones::exile_perm(g, m)?;
        }
    }
    Ok(())
}

pub fn end_step(g: &mut Game, p: PlayerId) -> Res {
    // Capture delayed triggers at the beginning: an activation during this step waits for the next end step.
    let sneak_sacs: Vec<_> = g
        .players
        .iter()
        .flat_map(|pl| pl.perms.iter().copied())
        .filter_map(|m| match g.perm(m).data.get(crate::state::DataKey::SneakAttack) {
            Some(crate::state::Val::Player(q)) => Some((*q, m)),
            _ => None,
        })
        .collect();
    // a warped permanent's delayed exile is captured the same way: one cast during this step waits for the next
    let warp_exiles: Vec<_> = g
        .players
        .iter()
        .flat_map(|pl| pl.perms.iter().copied())
        .filter_map(|m| match g.perm(m).data.get(crate::state::DataKey::WarpExile) {
            Some(crate::state::Val::Player(q)) => Some((*q, m)),
            _ => None,
        })
        .collect();
    let copy_sacs = copy_sacs_due(g); // The Fire Crystal's token copies, captured the same way
    let end_exiles = end_exiles_due(g); // Manaform Hellkite's Dragons, captured the same way
    cardcode::necro_deliver(g, p)?;
    cardcode::delayed_end_step(g, p)?; // Marchesa, The Eternal Wanderer, Eerie Interlude, Memory Jar
    if !g.player(p).emblems.is_empty() {
        crate::impls::lili_last_hope::emblem_end_step(g, p)?; // Liliana, the Last Hope's emblem
    }
    if g.doomed_turn == Some(p) {
        // Final Fortune, Last Chance: "at the beginning of that turn's end step, you lose the game"
        g.doomed_turn = None;
        if !crate::impls::t0_giada::cant_lose(g, p) && g.player(p).alive {
            crate::glog!(g, "  {} loses the game (the extra turn ends)", g.player(p).name);
            let pl = g.player_mut(p);
            pl.last_kind = crate::sym::intern("extra turn");
            pl.last_src = None;
            crate::engine::life::eliminate(g, p);
            check_state(g)?;
            return Ok(());
        }
    }
    if g.player(p).yawg {
        yawg_cleanup(g, p);
    }
    if g.dsl_on {
        crate::dsl::fire(g, "end_step", crate::dsl::Fired { player: Some(p), ..Default::default() })?;
    }
    crate::engine::control::return_borrowed(g, p); // Zealous Conscripts: control returns
    if g.monarch == Some(p) {
        draw(g, p, 1, false)?; // the monarch draws
    }
    for &(_, m) in &warp_exiles {
        g.perm_mut(m).data.remove(crate::state::DataKey::WarpExile); // used up either way
    }
    // the delayed exiles go on the stack with the end-step triggers, as one batch the controller orders
    g.trig_queue.extend(
        warp_exiles
            .iter()
            .map(|&(q, m)| crate::hooks::Trigger::new(q, Some(m), crate::hooks::TrigAct::WarpExile { caster: q, m })),
    );
    if !g.hooks.is_empty() {
        fire_trigger(g, Event::EndStep, Call::Player { p })?;
    }
    crate::engine::stack::flush_triggers(g)?; // (the exiles alone, when no end-step hook triggered)
    // (every player's: "the next end step" may be another player's turn, as after a fourth activation of Initiates of
    // the Ebon Hand then)
    let all: Vec<PermId> = g.players.iter().flat_map(|x| x.perms.iter().copied()).collect();
    for m in all {
        if g.perm(m).on_bf && g.perm(m).data.truthy(crate::state::DataKey::EotSac) {
            die(g, m, "sac")?; // Lagomos's Elemental: sacrificed at the beginning of the end step
        }
    }
    sacrifice_copies(g, copy_sacs)?;
    end_exile(g, end_exiles)?;
    for (q, m) in sneak_sacs {
        g.perm_mut(m).data.set(crate::state::DataKey::SneakAttack, crate::state::Val::Bool(true));
        // Only the player instructed to sacrifice can do so. The delayed trigger is used up either way.
        if !g.perm(m).on_bf || g.perm(m).phased || g.perm(m).owner != q {
            continue;
        }
        let name = format!("Sneak Attack: sacrifice {}", g.perm(m).name);
        if trigger_window(g, q, None, &name, Some(1.0))? && g.perm(m).on_bf && !g.perm(m).phased && g.perm(m).owner == q
        {
            die(g, m, "sac")?;
        }
    }
    crate::impls::t45_urdragon::courser_return(g)?; // --- Tiers 4/5 (urdragon): Hellkite Courser's commander goes back
    for m in find(g, p, Tag::Breach) {
        // Underworld Breach: sacrifice it at the beginning of the end step
        if trigger_window(g, p, Some(m), "sacrifice it", None)? && g.perm(m).on_bf {
            die(g, m, "sac")?;
        }
    }
    let turns = g.player(p).turns;
    let il = std::mem::take(&mut g.player_mut(p).impulse_long);
    let mut keep = vec![];
    for (c, t) in il {
        // Prosper / Reckless Impulse: until the end of your next turn
        let pl = g.player_mut(p);
        if pl.hand.contains(&c) && t <= turns {
            let i = pl.hand.iter().position(|&x| x == c).unwrap();
            pl.hand.remove(i);
            pl.any_type_ids.retain(|&x| x != c);
            pl.exile.push(c);
        } else if pl.hand.contains(&c) {
            keep.push((c, t));
        }
    }
    g.player_mut(p).impulse_long = keep;
    crate::impls::t6_blue::betrayal_return(g); // --- card-models-2: Mnemonic Betrayal's cards go back
    end_turn_plays(g);
    crate::impls::t0_zurgo::end_cleanup(g, p); // t0-zurgo: Neriv's cards go back to exile, Grenzo's are gone
    if has(g, p, Tag::Necro) && g.humans.get(p).is_none() {
        cardcode::necro_pay(g, p)?; // the person pays with the ability
    }
    erebos_draw(g, p)?; // leftover mana at your own end step
    for m in g.player(p).perms.clone() {
        if g.perm(m).temp {
            leave(g, m)?;
        }
    }
    let nomax = |g: &Game| no_max_hand(g, p);
    let held = |g: &Game| -> Vec<CardId> {
        crate::engine::values::hand_proper(g, p) // (also leaves out the exiled cards held in the hand: impulse, Prosper)
    };
    let human = crate::human::is_human(g, p);
    // CR 514.3a: one discard (one event) down to seven; a payoff that draws (Bone Miser) can leave the hand over seven again
    while held(g).len() > 7 && !nomax(g) {
        g.tick()?; // each discard can set off triggers (Tergrid): count it
        if human {
            crate::human::choices::discard_to_hand_size(g, p, 7)?; // a person discards to hand size themselves
            continue;
        }
        let over = held(g).len() - 7;
        // --- ai-fix: G: keep the line's pieces, the lands and protection it needs and what it can cast soonest (it
        // threw away the dearest card, Thassa's Oracle included)
        let cs = crate::engine::zones::choose_discards(g, p, over, |g, h| Some(ai::cleanup_discard(g, p, h)));
        for &c in &cs {
            crate::gf_audit::discard(g, p, c); // --- ai-audit: the cleanup discard (not logged otherwise)
        }
        discard_cards(g, p, &cs)?;
    }
    end_turn_plays(g); // a card a cleanup trigger made playable this turn is not playable any more
    for pl in g.players.iter_mut() {
        pl.discard_pending.clear(); // no "that card" trigger of a discard is waiting any more
    }
    crate::impls::rules2::valakut_cleanup(g, p); // Valakut Exploration: the played cards leave its pile
    g.player_mut(p).last_turn_end = g.enter_no; // Premature Burial: what entered since this turn ended
    Ok(())
}

// ------------------------------------------------------------------ the turn
pub const STEPS: [Step; 5] = [Step::Start, Step::Main1, Step::Combat, Step::Main2, Step::End];

pub fn take_turn(g: &mut Game, p: PlayerId) -> Res {
    continue_turn(g, p, Step::Start)
}

/// p's turn, then every extra turn queued meanwhile (`Game::extra_turns`)
pub fn play_turn(g: &mut Game, p: PlayerId) -> Res {
    take_turn(g, p)?;
    run_extra_turns(g)
}

/// play the queued extra turns, the most recently queued first: a normal turn (untap, upkeep, draw...) for the player
/// who took it, which may queue more. One flagged as losing ends with that player losing at its end step
/// (`end_step`). Called after a turn is over; a copied game resumed mid-turn calls it after `continue_turn`.
pub fn run_extra_turns(g: &mut Game) -> Res {
    g.doomed_turn = None;
    while !g.over {
        let Some((q, doomed)) = g.extra_turns.pop() else { break };
        if !g.player(q).alive {
            continue;
        }
        if crate::impls::t3_aurelia::skips_extra_turn(g, q) {
            crate::glog!(g, "  {} skips an extra turn (Trouble in Pairs)", g.player(q).name);
            continue;
        }
        crate::glog!(g, "  {} takes an extra turn", g.player(q).name);
        g.doomed_turn = doomed.then_some(q);
        take_turn(g, q)?;
        g.doomed_turn = None;
        if doomed {
            g.player_mut(q).played_out = false;
        }
    }
    Ok(())
}

/// p takes an extra turn after the current one; `lose` marks it as ending in p's loss (Final Fortune, Last Chance)
pub fn add_extra_turn(g: &mut Game, p: PlayerId, lose: bool) {
    g.extra_turns.push((p, lose));
}

/// play p's turn from `step` on (a copied game resumes mid-turn from here)
pub fn continue_turn(g: &mut Game, p: PlayerId, step: Step) -> Res {
    let i = STEPS.iter().position(|&s| s == step).unwrap();
    for &st in &STEPS[i..] {
        g.step = st;
        if g.humans.any() {
            crate::human::mana::empty_pools(g); // practice mode empties the mana pools between steps
        }
        if !matches!(st, Step::Start | Step::End) && crate::goldfish::is_inert(g, p) {
            continue; // --- scion: an inert goldfish seat skips its main phases and combat
        }
        match st {
            Step::Start => step_start(g, p)?,
            Step::Main1 => step_main1(g, p)?,
            Step::Combat => {
                combat(g, p)?;
                g.release_attack = None; // a plan the combat did not take (no attackers, a skipped combat) ends with it
                g.player_mut(p).pump = 0;
            }
            Step::Main2 => step_main2(g, p)?,
            Step::End => step_end(g, p)?,
        }
        if st != Step::Start {
            end_step_pools(g); // rule 500.4 (the start step empties its pools itself, before main 1's triggers)
        }
        if g.over || !g.player(p).alive {
            return Ok(());
        }
    }
    Ok(())
}

/// A step or phase ends (rule 500.4): every player's mana pool empties, but for the mana kept until the end of the
/// turn (Karn, Legacy Reforged; Birgi ...). The engine's start step is the untap, upkeep and draw steps, emptied
/// before main 1's beginning triggers; the other steps are emptied as `continue_turn` leaves them.
pub fn end_step_pools(g: &mut Game) {
    for q in &mut g.players {
        q.mana.end_step();
    }
}

/// The first part of the untap step (CR 502.1): the permanents p controlled when they phased out phase in. A
/// permanent keyed to a player (`PhaseInWith`: a Silumgar steal that ended, a creature that changed hands while phased
/// out) phases in at that player's untap step wherever it is now; if that player has left the game it phases in at its
/// controller's. A permanent with no key phases in at its controller's. Bumps `bf_ver` when anything phased in.
pub fn phase_in_for(g: &mut Game, p: PlayerId) {
    let phase_in: Vec<_> = g
        .players
        .iter()
        .flat_map(|q| q.perms.iter().chain(&q.lands).copied())
        .filter(|&m| {
            let x = g.perm(m);
            x.on_bf
                && x.phased
                && match x.data.get(DataKey::PhaseInWith) {
                    Some(Val::Player(q)) => *q == p || (!g.player(*q).alive && x.owner == p),
                    _ => x.owner == p,
                }
        })
        .collect();
    for &m in &phase_in {
        let x = g.perm_mut(m);
        x.phased = false;
        x.data.remove(DataKey::PhaseInWith);
        x.data.remove(DataKey::Kyodai); // Kyodai's "for as long as you control him" ended as he phased out (702.26)
    }
    if !phase_in.is_empty() {
        g.bf_ver += 1;
    }
}

/// whether p's draw step is skipped as the starting player's first turn (CR 103.8a): seat 0, the first turn of the
/// first round, under rules where the starting player does not draw (`Rules.first_player_draws`)
fn skips_first_draw(g: &Game, p: PlayerId) -> bool {
    !g.settings.rules.first_player_draws && p.index() == 0 && g.round == 1 && g.player(p).turns == 1
}

/// p's draw step: its turn-based draw and what goes with it, then priority
pub fn draw_step(g: &mut Game, p: PlayerId) -> Res {
    g.theorist_drawn.clear();
    if skips_first_draw(g, p) {
        // CR 103.8a: the player who goes first skips the draw step of their first turn (Mana Vault, Howling Mine, the
        // Theorist and the draw-step priority go with it); a Commander game never gets here
        crate::glog!(g, "  {} skips the draw step of the first turn", g.player(p).name);
    } else {
        for m in find(g, p, Tag::Vaultping) {
            // Mana Vault: at the beginning of your draw step, 1 damage if tapped
            if g.perm(m).tapped && !g.perm(m).neutered {
                lose_life(g, p, 1, Some(p), "other", Some(true))?;
            }
        }
        // Necropotence and Solitary Confinement skip the whole step (no beginning-of-draw-step trigger); a dredge only
        // replaces the draw, so the step still happens
        let skipped = has(g, p, Tag::Necro) || cardcode::skip_draw(g, p);
        if !skipped {
            crate::impls::sheoldred::howling_mines(g, p)?; // Howling Mine: an additional card at the beginning of the draw step
        }
        // the turn's draw is being made: what its triggers may draw (Sylvan Library) is over and above it
        g.turn_ahead = 1;
        if has(g, p, Tag::Necro) {
            // Necropotence: skip your draw step
        } else if loam_dredge(g, p)? || cardcode::dakmor_dredge(g, p)? || cardcode::skip_draw(g, p) {
            // Life from the Loam, Dakmor Salvage dredged; Solitary Confinement
        } else {
            if crate::human::is_human(g, p) {
                if !crate::human::cards::dredge(g, p)? {
                    draw(g, p, 1, true)?;
                }
            } else {
                draw(g, p, 1, true)?;
            }
        }
        check_state(g)?;
        if g.over || !g.player(p).alive {
            return Ok(());
        }
        if !skipped {
            // The Theorist, Jace Beleren: its controller draws on an opponent's draw step; the trigger resolves after the
            // active player's draw and the state-based actions that follow it
            crate::impls::common::theorist_draws(g, p)?;
            if g.over || !g.player(p).alive {
                return Ok(());
            }
        }
        if !g.sizing {
            step_priority(g, "draw", None, &[])?;
        }
        if g.over || !g.player(p).alive {
            return Ok(());
        }
    }
    g.turn_ahead = 1;
    Ok(())
}

/// what of p's draw step is still to come once the turn's draw is being made (the trial of the turns ahead plays it:
/// `ai::guards`): the Theorists that have not drawn yet
pub(crate) fn rest_of_draw_step(g: &mut Game, p: PlayerId) -> Res {
    if skips_first_draw(g, p) || has(g, p, Tag::Necro) || cardcode::skip_draw(g, p) {
        return Ok(());
    }
    crate::impls::common::theorist_draws(g, p)
}

/// the beginning of p's first main phase: the draw step ends, then its triggers (Sagas, paradigm)
pub fn main1_begins(g: &mut Game, p: PlayerId) -> Res {
    end_step_pools(g); // the draw step ends (rule 500.4): the upkeep's and draw step's mana is gone
    g.turn_ahead = 0; // the main phase has begun: what is drawn from here on, its triggers' draws too, is this turn's
    mana_drain_due(g, p);
    if !g.hooks.is_empty() {
        fire_trigger(g, Event::Main1, Call::Player { p })?; // at the beginning of your precombat main phase (Sagas)
    }
    crate::impls::kefka::paradigm(g, p)?; // Decorum Dissertation
    Ok(())
}

/// the start of p's turn: untap, upkeep, draw, the land drop (Python's `_step_start`)
pub fn step_start(g: &mut Game, p: PlayerId) -> Res {
    // End land copies before the stamp changes or any other reversion can run SBAs (a Hall copying Karn).
    crate::impls::t6_green2::woodland_revert(g);
    for q in &mut g.players {
        q.flag_turn.shift_remove("hall_no_legend");
    }
    // a second turn of p's in one round (an extra turn: right after p's own, or after another player's): a new turn
    // stamp, though the round and the player are the same
    let round = g.round;
    let follows_its_own = g.active == Some(p) && g.turn_round == round;
    g.active = Some(p);
    g.turn_ahead = 3;
    g.turn_round = round;
    let pl = g.player_mut(p);
    if pl.begun_round.replace(round) == Some(round) || follows_its_own {
        pl.extra_begun += 1;
    }
    g.turn_enter = g.enter_no; // t0-zurgo: tokens born after this entered this turn
    g.out_of_combat.clear();
    for m in &mut g.perms {
        m.eot_pt = (0, 0);
        m.eot_kw.clear();
        (m.eot_switch, m.eot_base, m.eot_type) = (false, None, None);
        m.data.remove(DataKey::Marked); // damage wears off at cleanup (an extra turn can carry the same turn stamp)
        // Rivaz refreshes each turn, including consecutive extra turns with the same round/active stamp.
        if matches!(m.data.get(DataKey::T45Dragon), Some(Val::Stamp(_))) {
            m.data.remove(DataKey::T45Dragon);
        }
        // Lurrus likewise: a new turn is a new use, even when the stamp (round, active player) is the same
        if matches!(m.data.get(DataKey::GyOnce), Some(Val::Stamp(_))) {
            m.data.remove(DataKey::GyOnce);
        }
    }
    for q in &mut g.players {
        if q.life_lock_eot {
            q.life_lock_eot = false; // --- Tiers 4/5 (winota): Flare of Fortitude's lock ends with the turn
            q.life_locked = false;
        }
    }
    crate::impls::alela::mirror_revert(g)?; // Mirage Mirror: copies end with the previous turn
    crate::impls::t6_scion::copy_revert(g); // --- scion: Scion of the Ur-Dragon's copy ends with the turn (cleanup)
    crate::impls::t0_stella::mirror_revert(g); // --- urdragon: Cursed Mirror is an artifact again
    for q in &mut g.players {
        q.gy_start = q.gy.clone(); // what was there before this turn
        q.fb_grant = None; // flashback granted until end of turn ends with it (CR 514.2), also before a consecutive extra turn
        q.gy_grant = None; // --- gycast: so does Vohar's permission to cast a card from the graveyard this turn
        q.strip_turn = None; // and Bösium Strip's: its stamp is the same in a consecutive extra turn
        q.mana.clear(); // the pools empty between turns (mana kept "until end of turn" too)
        q.pool.art = 0;
        q.pool.spell = 0;
    }
    let pl = g.player_mut(p);
    pl.extra_combats = 0;
    pl.combat_no = 0;
    pl.turns += 1;
    phase_in_for(g, p); // before Winter Orb and the other untap locks look at the table
    let orbs = crate::impls::t45_urza_yawgmoth::untap_lock(g, p); // --- Tiers 4/5 (urza-yawgmoth): Winter / Static Orb
    for l in g.player(p).lands.clone() {
        if g.player(p).perms.contains(&l) {
            continue; // a creature land token: the permanents' loop below
        }
        if !g.perm(l).phased || g.perm(l).data.get(DataKey::PhaseInWith).is_none() {
            let x = g.perm(l);
            let (frozen, stun) = (x.data.int(DataKey::Frozen), x.data.int(DataKey::Stun));
            let x = g.perm_mut(l);
            if frozen > 0 {
                x.data.set(DataKey::Frozen, Val::Int(frozen - 1)); // Frost Titan, Tamiyo
            } else if x.tapped && stun > 0 {
                x.data.set(DataKey::Stun, Val::Int(stun - 1));
            } else {
                x.tapped = false;
            }
        }
    }
    g.player_mut(p).tapped_treasures = 0; // tapped Treasures untap
    let crack = cardcode::crackdown_on(g); // Crackdown: big nonwhite creatures stay tapped
    let alarm = crate::impls::t45_chulane_kinnan::alarm_on(g); // --- Tiers 4/5 (chulane-kinnan): Intruder Alarm
    for m in g.player(p).perms.clone() {
        let x = g.perm(m);
        if x.phased && x.data.get(DataKey::PhaseInWith).is_some() {
            // phased out under another player: it doesn't untap now, but p has controlled it since this turn began
            g.perm_mut(m).sick = false;
            continue;
        }
        if x.data.int(crate::state::DataKey::Frozen) > 0 {
            // Frost Titan, Tamiyo
            let f = x.data.int(crate::state::DataKey::Frozen);
            g.perm_mut(m).data.set(crate::state::DataKey::Frozen, crate::state::Val::Int(f - 1));
            continue;
        }
        if x.tapped && x.data.int(crate::state::DataKey::Stun) > 0 {
            // a stun counter: it stays tapped and loses a counter instead of untapping
            let n = x.data.int(crate::state::DataKey::Stun);
            let y = g.perm_mut(m);
            y.data.set(crate::state::DataKey::Stun, crate::state::Val::Int(n - 1));
            y.sick = false;
            y.phased = false;
            y.age += 1;
            continue;
        }
        if alarm && x.tapped && g.is_creature(m) {
            let y = g.perm_mut(m); // Intruder Alarm: creatures don't untap during their controllers' untap steps
            y.sick = false;
            y.phased = false;
            y.age += 1;
            continue;
        }
        if crack && x.tapped && cardcode::crackdown_holds(g, m) {
            let y = g.perm_mut(m);
            y.sick = false;
            y.phased = false;
            y.age += 1;
            continue;
        }
        let nountap = card_tag(g, m, Tag::Nountap)
            || (!g.auras.is_empty() && cardcode::locked(g, m, "frozen"))
            || crate::impls::kr_weaponry::stays_tapped(g, p, m)?; // Thran Weaponry: "you may choose not to untap"
        let y = g.perm_mut(m);
        if !nountap {
            y.tapped = false; // Grim Monolith, Mana Vault; Encrust
        }
        y.sick = false;
        y.phased = false;
        y.age += 1;
    }
    // --- Tiers 4/5 (urza-yawgmoth): Winter Orb, Static Orb, Back to Basics keep some re-tapped; Unwinding Clock
    crate::impls::t45_urza_yawgmoth::untap_step(g, p, orbs);
    crate::impls::titania::day_night_tick(g, p)?; // day and night: the turn before is judged as this one begins
    let pl = g.player_mut(p);
    pl.spells_this_turn = 0;
    pl.yawg = false;
    pl.pump = 0;
    pl.pumpadd = 0;
    pl.trample = false;
    pl.combo_tried = false;
    pl.haste_all = false;
    crate::gf_audit::turn_start(g, p); // --- ai-audit
    crate::holdstats::turn_start(g, p); // --- t5-hold
    crate::impls::doomsday::tutor_stat(g, p); // --- doomsday-why (trace-only)
    crate::t6stats::flow_turn_start(g, p); // --- ai-flow
    crate::glog!(
        g,
        "--- {} turn {}: life {}, {} cards in hand, {} lands",
        g.player(p).name,
        g.player(p).turns,
        g.player(p).life,
        g.player(p).hand.len(),
        g.player(p).lands.len()
    );
    if g.log.is_some() && std::env::var_os("TRACE_HAND").is_some() {
        // a diagnostic for reading traces: the hand at the start of each turn (set TRACE_HAND=1)
        let names: Vec<String> = g.player(p).hand.iter().map(|&c| g.db.get(c).name.to_string()).collect();
        crate::glog!(g, "    hand: {}", names.join(", "));
    }
    upkeep(g, p)?;
    if g.over || !g.player(p).alive {
        return Ok(());
    }
    if !g.sizing {
        step_priority(g, "upkeep", None, &[])?;
    }
    if g.over || !g.player(p).alive {
        return Ok(());
    }
    g.turn_ahead = 2;
    draw_step(g, p)?;
    if g.over || !g.player(p).alive {
        return Ok(());
    }
    main1_begins(g, p)?;
    if g.sizing || g.over || !g.player(p).alive {
        return Ok(());
    }
    let nl = g.player(p).lands.len();
    let pl = g.player_mut(p);
    pl.lands_played = 0;
    pl.extra_land_now = 0;
    if crate::human::is_human(g, p) || crate::goldfish::is_inert(g, p) {
        return Ok(()); // practice mode: the person plays lands in the main phase (--- scion: an inert seat plays none)
    }
    play_land(g, p)?;
    if !g.hooks.is_empty() {
        more_lands(g, p)?;
    }
    let pl = g.player_mut(p);
    if pl.lands.len() == nl && pl.turns <= 5 {
        pl.stat("land_miss", 1);
    }
    if pl.t6 && pl.turns <= 5 {
        crate::t6stats::mana_snapshot(g, p);
    }
    crate::t6stats::flow_main(g, p); // --- ai-flow
    let pl = g.player_mut(p);
    if matches!(pl.turns, 4 | 6 | 8) {
        let mana = total_mana(g, p, false) as i64;
        let pl = g.player_mut(p);
        let t = pl.turns;
        pl.stats.insert(crate::sym::intern(&format!("mana_T{t}")), mana);
        pl.stats.insert(crate::sym::intern(&format!("had_T{t}")), 1);
        // the swap report's mana and hand lines (read only: no RNG, no effect on play)
        let (lands, hand) = (pl.lands.len() as i64, pl.hand.len() as i64);
        pl.stats.insert(crate::sym::intern(&format!("lands_T{t}")), lands);
        pl.stats.insert(crate::sym::intern(&format!("hand_T{t}")), hand);
    }
    Ok(())
}

fn step_main1(g: &mut Game, p: PlayerId) -> Res {
    if crate::human::is_human(g, p) {
        return crate::human::human::human_main(g, p, false);
    }
    ai::main(g, p, false)?;
    if g.over || !g.player(p).alive {
        return Ok(());
    }
    if !g.hooks.is_empty() {
        more_lands(g, p)?;
    }
    crate::gf_audit::main_end(g, p); // --- ai-audit (after the extra land drops: a land drawn in main 1 is played)
    Ok(())
}

/// Mana Drain's delayed trigger: at the beginning of p's next main phase, this turn's second one included
fn mana_drain_due(g: &mut Game, p: PlayerId) {
    let drain = std::mem::take(&mut g.player_mut(p).drain_mana);
    if crate::human::is_human(g, p) {
        g.player_mut(p).pool.add('C', drain); // a person's mana is in their pool, where they see it
    } else {
        g.player_mut(p).mana.add(Kind::C, drain);
    }
}

fn step_main2(g: &mut Game, p: PlayerId) -> Res {
    if !g.over && g.player(p).alive {
        mana_drain_due(g, p);
    }
    if !g.hooks.is_empty() {
        fire_trigger(g, Event::Main2, Call::Player { p })?; // at the beginning of your postcombat main phase (Tymna)
    }
    if g.over || !g.player(p).alive {
        return Ok(());
    }
    if crate::human::is_human(g, p) {
        return crate::human::human::human_main(g, p, true);
    }
    ai::main(g, p, true)?;
    crate::gf_audit::main_end(g, p); // --- ai-audit
    crate::t6stats::mana_held(g, p);
    crate::holdstats::snapshot(g, p); // --- t5-hold
    Ok(())
}

fn step_end(g: &mut Game, p: PlayerId) -> Res {
    let r = (|| -> Res {
        end_step(g, p)?;
        check_state(g)?;
        if !g.over && g.player(p).alive {
            step_priority(g, "end", None, &[])?;
        }
        Ok(())
    })();
    crate::t6stats::flow_turn_end(g, p); // --- ai-flow
    let pl = g.player_mut(p);
    let t = pl.turns;
    for i in pl.cast_logged..pl.cast_names.len() {
        let c = *pl.cast_names.get_index(i).unwrap();
        pl.cast_turns.push((c, t));
    }
    pl.cast_logged = pl.cast_names.len();
    r
}

// ------------------------------------------------------------------ a game
/// the AI's keep rule for p's current hand: 2 to 5 lands
pub fn keeps_hand(g: &Game, p: PlayerId) -> bool {
    let n = g.player(p).hand.iter().filter(|&&c| g.db.get(c).land).count();
    if let Some(k) = crate::impls::t6_plans::keep(g, p) {
        return k; // a Tier 6 deck's own keep rule
    }
    if let Some(k) = crate::ai::plan_data::keeps_hand(g, p) {
        return k; // --- phase4-plans: the plan file's mulligan rule
    }
    (2..=5).contains(&n)
}

/// the card the AI puts on the bottom first from p's current hand after mulligans: a land if it holds more than
/// four (or has no spells), else its most expensive spell
pub fn bottom_pick(g: &Game, p: PlayerId) -> Option<CardId> {
    if crate::impls::t6_plans::is_t6(g, p) {
        return crate::impls::t6_keep::bottom_pick(g, p); // Tier 6: keep what the hand was kept for
    }
    let hand = g.player(p).hand.clone();
    let lands: Vec<CardId> = hand.iter().copied().filter(|&c| g.db.get(c).land).collect();
    let spells: Vec<CardId> = hand.iter().copied().filter(|&c| !g.db.get(c).land).collect();
    if lands.len() > 4 || spells.is_empty() {
        lands.first().copied()
    } else {
        if crate::ai::values::on(g, p) {
            // --- phase4-values: the spell worth least to this hand
            return min_by(&spells, |c| crate::ai::values::worth(g, p, c, true));
        }
        max_by(&spells, |c| g.db.get(c).cmc as f64)
    }
}

/// Python's `mulligan`: keep 2 to 5 lands; after two mulligans, bottom one or two cards.
pub fn mulligan(g: &mut Game, p: PlayerId, rng: &mut crate::rng::Rng) {
    let draw7 = |g: &mut Game, rng: &mut crate::rng::Rng| {
        let pl = g.player_mut(p);
        let hand = std::mem::take(&mut pl.hand);
        pl.library.extend(hand);
        rng.shuffle(&mut pl.library);
        for _ in 0..7 {
            let c = pl.library.pop().unwrap();
            pl.hand.push(c);
        }
    };
    // Tier 6 keeps get to know which draw this is (0 = the first seven): a later, smaller hand is kept more easily
    let ok = |g: &mut Game, tries: i64| {
        if g.player(p).t6 {
            g.player_mut(p).stats.insert("mull_try", tries);
        }
        keeps_hand(g, p)
    };
    draw7(g, rng);
    if ok(g, 0) {
        return;
    }
    draw7(g, rng);
    if ok(g, 1) {
        g.player_mut(p).stats.insert("mull_n", 1);
        return;
    }
    for bottom in [1, 2] {
        draw7(g, rng);
        if ok(g, bottom + 1) || bottom == 2 {
            for _ in 0..bottom {
                let c = bottom_pick(g, p).unwrap();
                let pl = g.player_mut(p);
                let i = pl.hand.iter().position(|&x| x == c).unwrap();
                pl.hand.remove(i);
                pl.library.insert(0, c);
            }
            g.player_mut(p).stats.insert("mulls", bottom + 1);
            g.player_mut(p).stats.insert("mull_n", bottom + 1);
            return;
        }
    }
}

/// a game seated in this order, shuffled and mulliganed, before turn one. Each seat shuffles from its own stream
/// (`lib:{seed}:{deck}`) and play decisions use `play:{seed}`, so changing one deck's list leaves every other seat's
/// library and hand the same. Python's `setup_pool_game`.
pub fn setup_game(
    db: std::sync::Arc<crate::cards::CardDb>,
    registry: std::sync::Arc<crate::hooks::Registry>,
    settings: std::sync::Arc<crate::settings::Settings>,
    seed: u64,
    seats: &[Seat],
    trace: bool,
) -> Game {
    setup_game_for(db, registry, settings, seed, seats, trace, &[]).0
}

/// `setup_game` for practice mode (Python's `setup_pool_game(.., human=)`): the decks named in `human` are shuffled
/// but not mulliganed; their shuffle generators (Python's `p.mull_rng`) are returned, for `human::choices::mulligan`.
pub fn setup_game_for(
    db: std::sync::Arc<crate::cards::CardDb>,
    registry: std::sync::Arc<crate::hooks::Registry>,
    settings: std::sync::Arc<crate::settings::Settings>,
    seed: u64,
    seats: &[Seat],
    trace: bool,
    human: &[&str],
) -> (Game, Vec<(PlayerId, crate::rng::Rng)>) {
    let mut mull_rngs = vec![];
    let players = seats.iter().enumerate().map(|(i, s)| s.player(PlayerId(i as u8))).collect();
    let mut g = Game::new(db, registry, settings, players, crate::rng::Rng::named(&format!("play:{seed}")));
    if trace {
        let names: Vec<&str> = g.players.iter().map(|q| q.name).collect();
        g.log = Some(vec![format!("Seat order: {}", names.join(", "))]);
    }
    for i in 0..g.players.len() {
        let p = PlayerId(i as u8);
        let mut r = crate::rng::Rng::named(&format!("lib:{seed}:{}", g.player(p).key));
        let mut lib = std::mem::take(&mut g.player_mut(p).library);
        r.shuffle(&mut lib);
        g.player_mut(p).library = lib;
        if human.contains(&&*g.player(p).key) {
            mull_rngs.push((p, r));
            continue;
        }
        if crate::goldfish::is_inert(&g, p) {
            // --- scion: an inert goldfish seat keeps its first seven
            let pl = g.player_mut(p);
            for _ in 0..7 {
                if let Some(c) = pl.library.pop() {
                    pl.hand.push(c);
                }
            }
            continue;
        }
        mulligan(&mut g, p, &mut r);
        crate::impls::card_models::opening_hand_actions(&mut g, p); // Leyline, Gemstone Caverns (not the starting player)
        let hand = g.player(p).hand.clone();
        g.player_mut(p).seen.extend(hand);
    }
    crate::gf_audit::start(&mut g); // --- ai-audit: goldfish games only
    (g, mull_rngs)
}

/// One seat: the deck key, its display name, the commander and the full list (commander included).
#[derive(Debug, Clone)]
pub struct Seat {
    pub key: Sym,
    pub name: Sym,
    pub commander: CardId,
    /// a second commander with Partner (the Tymna decks); None for every other seat
    pub commander2: Option<CardId>,
    /// the colour identity (Python's IDENT / SEATS): Command Tower, Arcane Signet and Chromatic Lantern make these
    pub ident: crate::cards::Colors,
    pub cards: std::sync::Arc<[CardId]>,
}

impl Seat {
    /// the player for this seat: the commander (or the pair) in the command zone, the rest of the deck as the library
    pub fn player(&self, id: PlayerId) -> crate::state::Player {
        let mut p = crate::state::Player::new(id, self.key, self.name, self.ident, self.commander, self.cards.clone());
        p.set_partner(self.commander2);
        p
    }
}

/// play rounds until someone wins or max_rounds pass; a game still going then is won by the strongest player
/// (life + 2 x board power). Python's `_run_rounds`.
pub fn run_rounds(g: &mut Game, max_rounds: u32) {
    let r = (|| -> Res {
        for r in 1..=max_rounds {
            g.round = r;
            for i in 0..g.players.len() {
                let p = PlayerId(i as u8);
                if g.player(p).alive && !g.over && g.player(p).skip_turns > 0 {
                    g.player_mut(p).skip_turns -= 1;
                    crate::glog!(g, "  {} skips a turn", g.player(p).name);
                    continue;
                }
                if g.player(p).alive && !g.over {
                    // --- scion: nor for an inert goldfish seat
                    if r > 1 && !crate::human::is_human(g, p) && !crate::goldfish::is_inert(g, p) {
                        ai::end_of_turn_window(g, p)?; // not for a person's seat
                    }
                    if g.player(p).alive && !g.over {
                        play_turn(g, p)?;
                        ai::learned::turn_end(g, p); // --- phase4-eval: the recorder (AI_EVAL_RECORD)
                    }
                }
            }
            if g.over {
                break;
            }
        }
        Ok(())
    })();
    match r {
        Ok(()) => {}
        Err(Stop::OutOfWork) => {
            // a runaway loop: the game ends as a timeout
            g.stopped = true;
        }
        Err(Stop::Probe(pr)) => panic!("a trigger probe escaped to the turn loop: {pr:?}"),
        Err(Stop::Cancelled) => {
            // the session was closed or rewound: the game is abandoned (the session knows)
            g.stopped = true;
            return;
        }
    }
    if !g.over {
        let alive: Vec<PlayerId> = g.players.iter().filter(|q| q.alive).map(|q| q.id).collect();
        g.winner = max_by(&alive, |q| (g.player(q).life + board_power(g, q) * 2) as f64);
        g.wintype = Some("timeout");
    }
}
