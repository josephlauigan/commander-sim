//! The smaller choices, made by the person in the human seat: mulligans, discards, sacrifices, tutors, basic lands
//! searched for, and scry / surveil (Python's `play/choices.py`). The engine calls these where it would otherwise let
//! the AI decide, after `human_of(g, p)` says there is a person; they are never reached in a simulation.
//!
//! Every helper returns `Res`: a person's answer of `Answer::Cancel` (the session was closed or rewound) is
//! `Err(Stop::Cancelled)`, which unwinds the whole game through the engine's `?`.

use super::{Target, human_of, legal};
use crate::cards::{Colors, Types};
use crate::control::{Answer, Request};
use crate::dsl::model::{Effect, Num, To};
use crate::engine::cost::Paid;
use crate::engine::values::{is_artifact_perm, no_sac, protected_from, untargetable, untargetable_by_its_controller};
use crate::engine::zones::{self, Zone};
use crate::engine::{self};
use crate::flow::{Probe, Res, Stop};
use crate::hooks::{Call, Event, Sacrificed};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{Ctx, Game};
use crate::sym::intern;
use crate::tag::Tag;
use serde_json::{Value, json};

pub const BASICS: [&str; 6] = ["Plains", "Island", "Swamp", "Mountain", "Forest", "Wastes"];

/// 'Sheoldred, the Apocalypse {2}{B}{B}' (Python's `card_label`).
pub fn card_label(g: &Game, c: CardId) -> String {
    let d = g.db.get(c);
    let mut cost = String::new();
    if d.generic > 0 {
        cost.push_str(&format!("{{{}}}", d.generic));
    }
    for x in d.pips.chars() {
        cost.push_str(&format!("{{{x}}}"));
    }
    format!("{} {}", d.name, cost).trim().to_string()
}

/// Where each choice sits on the table, for the browser to click it there (Python's `human.table_refs`): a label
/// naming a permanent -> `{seat, perm}`; a player -> `{player}`; a card in p's hand -> `{hand}`; else null.
pub fn table_refs(g: &Game, p: PlayerId, labels: &[String]) -> Vec<Value> {
    let mut place: Vec<(String, Value)> = vec![];
    let mut put = |k: String, v: Value| {
        if !place.iter().any(|x| x.0 == k) {
            place.push((k, v));
        }
    };
    for q in g.players.iter().filter(|q| q.alive) {
        put(legal::describe_target(g, p, Target::Player(q.id)), json!({ "player": q.key }));
        for (i, &m) in q.perms.iter().enumerate() {
            put(legal::describe_target(g, p, Target::Perm(m)), json!({ "seat": q.key, "perm": i }));
        }
    }
    let mut hand: Vec<(String, usize)> = vec![];
    for (i, &c) in g.player(p).hand.iter().enumerate() {
        let k = card_label(g, c);
        if !hand.iter().any(|x| x.0 == k) {
            hand.push((k, i));
        }
    }
    labels
        .iter()
        .map(|lb| {
            if let Some(r) = place.iter().find(|x| &x.0 == lb) {
                return r.1.clone();
            }
            if let Some(h) = hand.iter().find(|x| &x.0 == lb) {
                return json!({ "hand": h.1 });
            }
            if lb.contains(" (") {
                // 'Archmage Emeritus (Veyran, 2/2) (X = 4)'
                if let Some(r) = place.iter().find(|x| lb.starts_with(&format!("{} ", x.0))) {
                    return r.1.clone();
                }
            }
            Value::Null
        })
        .collect()
}

/// Ask the person to pick one of `labels`; returns its index, or None if they cancel (the last choice, named by
/// `cancel`, e.g. 'no block'). `cancel: None` is a forced choice with no way out (after five bad answers: the
/// first). Python's `human.choose`.
pub fn choose(
    g: &Game,
    p: PlayerId,
    kind: &str,
    prompt: &str,
    labels: &[String],
    cancel: Option<&str>,
    data: Option<Value>,
) -> Res<Option<usize>> {
    let Some(h) = human_of(g, p) else { return Ok(if cancel.is_some() { None } else { Some(0) }) };
    if g.trig_probe && !g.trig_choosing {
        // a question to a person while the engine only probes whether a hook triggers: the hook asks before its window.
        // The probe ends here as "it triggers"; the question comes once, as the trigger resolves (and the audit lists it)
        let (src, controller) = g.trig_ctl.map_or((None, p), |(s, q)| (Some(s), q));
        return Err(Stop::Probe(Probe { prompt: true, ..Probe::at(controller, src, "trigger", 3.0) }));
    }
    let mut shown: Vec<String> = labels.to_vec();
    if let Some(c) = cancel {
        shown.push(c.to_string());
    }
    let mut data = match data {
        Some(Value::Object(m)) => m,
        _ => serde_json::Map::new(),
    };
    if h.live() {
        let refs = table_refs(g, p, labels);
        if refs.iter().any(|r| !r.is_null()) {
            data.insert("refs".into(), Value::Array(refs));
        }
    }
    let req = Request { kind: intern(kind), prompt: prompt.to_string(), choices: shown, data: Value::Object(data) };
    for _ in 0..5 {
        match h.ask(g, p, req.clone()) {
            Answer::Cancel => return Err(Stop::Cancelled),
            Answer::Decline if cancel.is_some() => return Ok(None),
            Answer::Pick(i) if cancel.is_some() && i == labels.len() => return Ok(None),
            Answer::Pick(i) if i < labels.len() => return Ok(Some(i)),
            _ => {}
        }
        h.tell(
            p,
            "invalid",
            if cancel.is_some() { "Pick one of the numbers, or cancel." } else { "Pick one of the numbers." },
        );
    }
    Ok(if cancel.is_some() { None } else { Some(0) })
}

/// `choose` for a forced choice (no way out): the index.
pub fn choose_one(g: &Game, p: PlayerId, kind: &str, prompt: &str, labels: &[String]) -> Res<usize> {
    Ok(choose(g, p, kind, prompt, labels, None, None)?.unwrap_or(0))
}

/// The person picks n of `cards` (fewer if there are fewer); no cancelling. Returns the picked cards.
pub fn pick_cards(g: &Game, p: PlayerId, cards: &[CardId], n: usize, prompt: &str, kind: &str) -> Res<Vec<CardId>> {
    let mut left: Vec<CardId> = cards.to_vec();
    let mut picked = vec![];
    let total = n.min(cards.len());
    for i in 0..total {
        let labels: Vec<String> = left.iter().map(|&c| card_label(g, c)).collect();
        let k = choose_one(g, p, kind, &format!("{prompt} ({} of {total})", i + 1), &labels)?;
        picked.push(left.remove(k));
    }
    Ok(picked)
}

/// The person picks any number of `cards` ("you may put any number of ..."), one at a time until they choose
/// `done`. Returns the picked cards in the order picked.
pub fn pick_any(g: &Game, p: PlayerId, cards: &[CardId], prompt: &str, done: &str) -> Res<Vec<CardId>> {
    let mut left: Vec<CardId> = cards.to_vec();
    let mut picked = vec![];
    while !left.is_empty() {
        let labels: Vec<String> = left.iter().map(|&c| card_label(g, c)).collect();
        let pr = format!("{prompt} ({} picked)", picked.len());
        let Some(k) = choose(g, p, "choose", &pr, &labels, Some(done), None)? else { break };
        picked.push(left.remove(k));
    }
    Ok(picked)
}

// ------------------------------------------------------------------ mulligan
/// London mulligan with a free first mulligan (multiplayer Commander): draw seven, keep or shuffle back and draw
/// seven again; on keeping after k mulligans, put k - 1 cards on the bottom.
pub fn mulligan(g: &mut Game, p: PlayerId, rng: &mut crate::rng::Rng) -> Res {
    let Some(h) = human_of(g, p) else { return Ok(()) };
    let mut k = 0usize;
    loop {
        {
            let pl = g.player_mut(p);
            let hand = std::mem::take(&mut pl.hand);
            pl.library.extend(hand);
            rng.shuffle(&mut pl.library);
            for _ in 0..7 {
                let c = pl.library.pop().unwrap();
                pl.hand.push(c);
            }
        }
        let bottom = k.saturating_sub(1);
        let note =
            if bottom == 0 { String::new() } else { format!(" If you keep, you put {bottom} card(s) on the bottom.") };
        if k >= 6 {
            break;
        }
        let hand = g.player(p).hand.clone();
        let req = Request {
            kind: "mulligan",
            prompt: format!("Your opening hand ({} to keep).{note}", 7 - bottom),
            choices: vec!["keep".into(), "mulligan".into()],
            data: json!({
                "hand": hand.iter().map(|&c| card_label(g, c)).collect::<Vec<_>>(),
                "names": hand.iter().map(|&c| g.db.get(c).name.to_string()).collect::<Vec<_>>(),
                "mulligans": k, // how many mulligans so far (the hint judges a later hand as the AI would)
            }),
        };
        match h.ask(g, p, req) {
            Answer::Cancel => return Err(Stop::Cancelled),
            Answer::Pick(0) | Answer::Yes => break,
            _ => k += 1,
        }
    }
    let bottom = k.saturating_sub(1);
    if bottom > 0 {
        let hand = g.player(p).hand.clone();
        for c in pick_cards(g, p, &hand, bottom, "Put a card on the bottom of your library", "choose")? {
            let pl = g.player_mut(p);
            let i = pl.hand.iter().position(|&x| x == c).unwrap();
            pl.hand.remove(i);
            pl.library.insert(0, c);
        }
    }
    g.player_mut(p).stats.insert("mulls", k as i64);
    let (n, name) = (g.player(p).hand.len(), g.player(p).name);
    if k > 0 {
        crate::glog!(g, "{} keeps {} cards after {} mulligan(s)", name, n, k);
    } else {
        crate::glog!(g, "{} keeps {} cards", name, n);
    }
    Ok(())
}

// ------------------------------------------------------------------ discards and sacrifices
/// p discards n cards of their choice.
pub fn discard(g: &mut Game, p: PlayerId, n: usize, why: &str) -> Res {
    let hand = engine::values::hand_proper(g, p); // (not the exiled cards held in the hand: impulse, Prosper)
    let cards = pick_cards(g, p, &hand, n, why, "choose")?;
    if !cards.is_empty() {
        zones::discard_cards(g, p, &cards)?;
    }
    Ok(())
}

pub fn discard_to_hand_size(g: &mut Game, p: PlayerId, size: usize) -> Res {
    let over = engine::values::hand_count(g, p).saturating_sub(size);
    if over > 0 {
        discard(g, p, over, &format!("End of turn: discard down to {size}"))?;
    }
    Ok(())
}

/// q sacrifices one of `cands` (their creatures).
pub fn sacrifice_creature(g: &mut Game, q: PlayerId, cands: &[PermId], why: &str) -> Res {
    if cands.is_empty() {
        return Ok(());
    }
    let labels: Vec<String> = cands.iter().map(|&m| legal::describe_target(g, q, Target::Perm(m))).collect();
    let k = choose_one(g, q, "choose", why, &labels)?;
    zones::die(g, cands[k], "sac")
}

/// q sacrifices one of `cands` (any permanents: the same prompt as a creature).
pub fn sacrifice_permanent(g: &mut Game, q: PlayerId, cands: &[PermId], why: &str) -> Res {
    sacrifice_creature(g, q, cands, why)
}

// ------------------------------------------------------------------ searching the library
/// p searches their library for up to k cards matching `pred`, no two with one name; returns them (taken out of the
/// library, not yet put anywhere). Then the library is shuffled, found or not (`tutors::shuffle_library`: what watches
/// searches sees it). Under an opponent's Opposition Agent its controller searches and nothing is
/// returned. `allow_none`: only where the card's text names a quality, or says "up to" (CR 701.23b, d).
pub fn search(
    g: &mut Game,
    p: PlayerId,
    pred: &dyn Fn(&Game, CardId) -> bool,
    k: usize,
    prompt: &str,
    allow_none: bool,
) -> Res<Vec<CardId>> {
    search_cards(g, p, pred, k, prompt, allow_none, true)
}

/// `search`, taking two cards with one name where the text allows it (`distinct` false). What Opposition Agent takes is
/// not returned (`zones::take_found`).
pub fn search_cards(
    g: &mut Game,
    p: PlayerId,
    pred: &dyn Fn(&Game, CardId) -> bool,
    k: usize,
    prompt: &str,
    allow_none: bool,
    distinct: bool,
) -> Res<Vec<CardId>> {
    let legal: Vec<CardId> = zones::searchable(g, p).into_iter().filter(|&c| pred(g, c)).collect();
    if zones::agent_search(g, p, &legal, k, prompt, !allow_none)? {
        return Ok(vec![]); // Opposition Agent: its controller searched
    }
    let mut got = vec![];
    let mut taken: Vec<CardId> = vec![]; // every card picked, what an Opposition Agent took too
    let mut seen = zones::searchable(g, p); // what the search saw as it began (Aven Mindcensor: the top four)
    for i in 0..k {
        let mut pool: Vec<CardId> = vec![];
        for &c in &seen {
            let same = |x: CardId| g.db.get(x).name == g.db.get(c).name;
            if pred(g, c) && !pool.iter().any(|&x| same(x)) && !(distinct && taken.iter().any(|&x| same(x))) {
                pool.push(c);
            }
        }
        if pool.is_empty() {
            break;
        }
        pool.sort_by(|&a, &b| g.db.get(a).name.cmp(&g.db.get(b).name));
        let labels: Vec<String> = pool.iter().map(|&c| card_label(g, c)).collect();
        let pr = if k > 1 { format!("{prompt} ({} of {k})", i + 1) } else { prompt.to_string() };
        let j = choose(g, p, "search", &pr, &labels, if allow_none { Some("find nothing") } else { None }, None)?;
        let Some(j) = j else { break };
        let c = pool[j];
        seen.remove(seen.iter().position(|&x| x == c).unwrap());
        taken.push(c);
        if zones::take_found(g, p, c) {
            got.push(c);
        }
    }
    crate::engine::tutors::shuffle_library(g, p);
    Ok(got)
}

/// One basic land card of p's choice (by name) among `basics` (what the search saw), removed from `basics`, or None.
/// The caller takes it (`zones::take_found`) and shuffles.
pub fn pick_basic(g: &mut Game, p: PlayerId, prompt: &str, basics: &mut Vec<CardId>) -> Res<Option<CardId>> {
    let mut names: Vec<&str> = vec![];
    for &c in basics.iter() {
        let d = g.db.get(c);
        if BASICS.contains(&&*d.name) && !names.contains(&&*d.name) {
            names.push(&d.name);
        }
    }
    names.sort_unstable();
    if names.is_empty() {
        return Ok(None);
    }
    let labels: Vec<String> = names.iter().map(|s| s.to_string()).collect();
    let Some(j) = choose(g, p, "search", prompt, &labels, Some("find nothing"), None)? else { return Ok(None) };
    let at = basics.iter().position(|&c| *g.db.get(c).name == *labels[j]).unwrap();
    Ok(Some(basics.remove(at)))
}

// ------------------------------------------------------------------ the top of the library
/// Scry n (`to_gy` false: the rest on the bottom) or surveil n (`to_gy` true): each card on top or away, then the order
/// of the cards kept on top (not asked for one card).
pub fn scry(g: &mut Game, p: PlayerId, n: usize, to_gy: bool) -> Res {
    let n = n.min(g.player(p).library.len());
    if n == 0 {
        return Ok(());
    }
    let top: Vec<CardId> = (0..n).map(|_| g.player_mut(p).library.pop().unwrap()).collect(); // top card first
    let away_word = if to_gy { "your graveyard" } else { "the bottom" };
    let (mut keep, mut away) = (vec![], vec![]);
    for &c in &top {
        let labels = vec!["keep on top".to_string(), format!("put on {away_word}")];
        let prompt = format!("{}: {}", if to_gy { "Surveil" } else { "Scry" }, card_label(g, c));
        let k = choose_one(g, p, "choose", &prompt, &labels)?;
        if k == 0 { keep.push(c) } else { away.push(c) }
    }
    let binned = if to_gy {
        crate::engine::zones::surveil_bin(g, p, &away) // heard in the graveyard once the library is whole
    } else {
        // "put any number of them on the bottom of your library in any order" (CR 701.22a): while two or more are left
        // the person picks the one that goes lowest; listed in their current order, so answering 0 each time keeps the
        // order this had before
        let mut left = away;
        let mut bottom: Vec<CardId> = vec![];
        while left.len() >= 2 {
            let labels: Vec<String> = left.iter().map(|&c| card_label(g, c)).collect();
            let k = choose_one(
                g,
                p,
                "choose",
                "Order the cards put on the bottom: which goes to the very bottom now?",
                &labels,
            )?;
            bottom.push(left.remove(k));
        }
        bottom.extend(left);
        g.player_mut(p).library.splice(0..0, bottom); // index 0 is the very bottom
        vec![]
    };
    // the kept cards go back "in any order": the person picks which goes on top while two or more are left, the cards are
    // listed in their current order (top first), so answering 0 each time keeps that order
    let mut left = keep;
    let mut order: Vec<CardId> = vec![];
    while left.len() >= 2 {
        let labels: Vec<String> = left.iter().map(|&c| card_label(g, c)).collect();
        let k = choose_one(g, p, "choose", "Order the cards kept on top: which goes on top now?", &labels)?;
        order.push(left.remove(k));
    }
    order.extend(left);
    let pl = g.player_mut(p);
    for &c in order.iter().rev() {
        pl.library.push(c); // the first pick ends on top
    }
    pl.saw(order.iter().copied());
    let name = pl.name;
    crate::glog!(g, "  {} {} {}: {} on top", name, if to_gy { "surveils" } else { "scries" }, n, order.len());
    crate::engine::zones::heard_in_gy(g, p, binned)?;
    Ok(())
}

// ------------------------------------------------------------------ modes and "you may"
fn effect_word(k: &str) -> Option<&'static str> {
    Some(match k {
        "regrow" => "return a card from your graveyard to your hand",
        "discard" => "a player discards",
        "destroy" => "destroy",
        "exile" => "exile",
        "damage" => "deal damage",
        "draw" => "draw cards",
        "bounce" => "return a permanent to its owner's hand",
        "tap" => "tap",
        "untap" => "untap",
        "counter_spell" => "counter a spell",
        "token" => "create tokens",
        "grant" => "give an ability",
        "sacrifice" => "a player sacrifices",
        "gain_life" => "gain life",
        "lose_life" => "lose life",
        "counters" => "put counters",
        "pump" => "pump",
        "mill" => "mill",
        "search" => "search your library",
        "reanimate" => "return a creature to the battlefield",
        _ => return None,
    })
}

/// 'deal damage 2' / 'destroy (artifact)': a short label for one mode (a list of effects).
pub fn describe_mode(ms: &[Effect]) -> String {
    let mut out = vec![];
    for e in ms {
        let mut w = match effect_word(&e.kind) {
            Some(s) => s.to_string(),
            None => e.kind.replace('_', " "),
        };
        if let Some(Num::Int(n)) = e.n
            && (n > 1 || e.kind == "damage")
        {
            w += &format!(" {n}");
        }
        let filter = match (&e.what, &e.to) {
            (Some(s), _) => s.filter.as_ref(),
            (None, Some(To::Sel(s))) => s.filter.as_ref(),
            (None, _) if e.kind == "sacrifice" => e.filter.as_ref(), // "a player sacrifices (nontoken creature)"
            _ => None,
        };
        if let Some(t) = filter.and_then(|f| f.kind.as_ref()).filter(|t| !t.is_empty()) {
            let t = if t == "ae" { "artifact or enchantment".to_string() } else { t.replace('_', " ") };
            // a sacrifice mode names the tokens it takes or spares, so a person can tell the modes apart
            match filter {
                Some(f) if e.kind == "sacrifice" && f.nontoken == Some(true) => w += &format!(" (nontoken {t})"),
                Some(f) if e.kind == "sacrifice" && f.token == Some(true) => w += &format!(" ({t} token)"),
                _ => w += &format!(" ({t})"),
            }
        }
        out.push(w);
    }
    out.join(", then ")
}

/// The person chooses k different modes; returns their indexes in `modes`, in the order picked.
pub fn pick_modes(g: &Game, p: PlayerId, modes: &[Vec<Effect>], k: usize, name: &str) -> Res<Vec<usize>> {
    let mut left: Vec<usize> = (0..modes.len()).collect();
    let mut got = vec![];
    for i in 0..k {
        if left.is_empty() {
            break;
        }
        let labels: Vec<String> = left.iter().map(|&x| describe_mode(&modes[x])).collect();
        let prompt =
            if k > 1 { format!("{name}: choose a mode ({} of {k})", i + 1) } else { format!("{name}: choose a mode") };
        let j = choose_one(g, p, "choose", &prompt, &labels)?;
        got.push(left.remove(j));
    }
    Ok(got)
}

/// the targets of spell c as a person casts it: a modal spell's mode is chosen first, and the targets are that mode's
/// (CR 601.2b-c). None: it targets nothing, the chosen modes included
pub fn cast_aim(g: &Game, p: PlayerId, c: CardId, ctx: &mut Ctx) -> Res<Option<Vec<Target>>> {
    let all = legal::spell_targets(g, p, c);
    let Some((modes, k)) = crate::engine::removal::cast_modes(g, c).filter(|_| all.is_some()) else { return Ok(all) };
    let open = crate::dsl::open_modes(g, p, c).unwrap_or_default();
    if open.is_empty() {
        return Ok(Some(vec![]));
    }
    // (nothing to choose between: not asked)
    ctx.modes = if open.len() <= k { Some(open) } else { crate::dsl::cast_modes(g, p, c, ctx)? };
    Ok(ctx.modes.iter().flatten().find_map(|&i| legal::mode_targets(g, p, c, &modes[i])))
}

pub fn yes_no(g: &Game, p: PlayerId, prompt: &str) -> Res<bool> {
    Ok(choose_one(g, p, "choose", prompt, &["yes".to_string(), "no".to_string()])? == 0)
}

// ------------------------------------------------------------------ "deals N damage to any target"
/// Everything a damage ability may hit: creatures and planeswalkers (hexproof, shroud, protection respected) and
/// players (not under protection from everything).
pub fn damage_targets(g: &Game, p: PlayerId, colours: crate::cards::Colors) -> Vec<Target> {
    let mut out = vec![];
    for q in g.players.iter().filter(|q| q.alive) {
        for &m in &q.perms {
            let x = g.perm(m);
            let pw = crate::engine::values::ptypes(g, m).has(Types::PLANESWALKER);
            if x.phased || !(g.is_creature(m) || pw || crate::impls::model_gaps_a4::is_battle(g, m)) {
                continue;
            }
            // shroud (the keyword, Lightning Greaves, Whispersilk Cloak) stops its controller too; hexproof does not
            let hidden = if x.owner == p { untargetable_by_its_controller(g, m, colours) } else { untargetable(g, m) };
            if hidden || (!colours.is_empty() && protected_from(g, m, colours)) {
                continue;
            }
            out.push(Target::Perm(m));
        }
    }
    out.extend(crate::engine::values::target_players(g, p, colours).into_iter().map(Target::Player));
    out
}

/// "Whenever a creature enters, it deals damage to any target" (Terror of the Peaks, Scourge of Valkas, Dragon Tempest),
/// when a batch of tokens or a loop makes dozens of them: the person is asked once whether every one goes to the same
/// target, instead of once per token. Open the scope with `batch_begin` around the batch and close it with `batch_end`.
#[derive(Debug, Clone, Default)]
pub struct DamageBatch {
    /// the question has been asked in this scope (and not been reset by the target going away)
    pub asked: bool,
    /// the target every trigger of the batch goes to, once the person chose "the same target"
    pub same: Option<Target>,
}

/// start a damage batch for p (a person), if none is running. True: this call opened it (and must close it).
pub fn batch_begin(g: &mut Game, p: PlayerId) -> bool {
    if g.damage_batch.is_some() || !super::is_human(g, p) {
        return false;
    }
    g.damage_batch = Some(DamageBatch::default());
    true
}

/// close the batch `batch_begin` opened (`opened`: its return value)
pub fn batch_end(g: &mut Game, opened: bool) {
    if opened {
        g.damage_batch = None;
    }
}

/// `deal_damage` for one trigger of a batch: with a batch running, the first trigger asks "the same target for every
/// one?" and, if yes, the target once; later ones go to that target while it is still a legal target (else the person
/// is asked again). With no batch it is `deal_damage`.
pub fn deal_damage_batched(g: &mut Game, p: PlayerId, n: i32, source: &str, kind: &str) -> Res {
    deal_damage_batched_by(g, p, n, source, kind, None)
}

/// `deal_damage_batched` for a permanent's trigger: a source with lifelink gains what it dealt
pub fn deal_damage_batched_by(g: &mut Game, p: PlayerId, n: i32, source: &str, kind: &str, by: By) -> Res {
    if n <= 0 {
        return Ok(());
    }
    let Some(mut b) = g.damage_batch.clone() else { return deal_damage_by(g, p, n, source, kind, by) };
    let tg = targets_by(g, p, by);
    if let Some(t) = b.same {
        if tg.contains(&t) {
            return apply_damage_by(g, p, t, n, source, kind, by).map(|_| ());
        }
        b = DamageBatch::default(); // the target is gone: ask again for the rest
    }
    if !b.asked {
        b.asked = true;
        let prompt =
            format!("{source}: this triggers once for each creature that enters. Aim all of them at the same target?");
        let labels =
            vec!["yes, the same target for all of them".to_string(), "no, I'll choose each target".to_string()];
        if !tg.is_empty() && choose_one(g, p, "choose", &prompt, &labels)? == 0 {
            let tl: Vec<String> = tg.iter().map(|&x| legal::describe_target(g, p, x)).collect();
            let k = choose_one(g, p, "target", &format!("{source}: which target for all of them?"), &tl)?;
            b.same = Some(tg[k]);
            g.damage_batch = Some(b);
            return apply_damage_by(g, p, tg[k], n, source, kind, by).map(|_| ());
        }
    }
    g.damage_batch = Some(b);
    deal_damage_by(g, p, n, source, kind, by)
}

/// who deals the damage when it is dealt by a permanent: the permanent, and whether it had lifelink when the ability
/// was activated or triggered (last known information, used only if the permanent has left by the time the damage is dealt:
/// CR 702.15c; a permanent still on the battlefield is read again then)
pub type By = Option<(PermId, bool)>;

/// `m` as the source of damage now: its lifelink is read now
pub fn by(g: &Game, m: Option<PermId>) -> By {
    m.map(|m| (m, engine::life::has_lifelink(g, m)))
}

/// what damage from `by` may target: its colours count (protection, hexproof from them), and a creature can't target a
/// player protected from creatures (Serra's Emissary)
pub fn targets_by(g: &Game, p: PlayerId, by: By) -> Vec<Target> {
    let src = by.map(|b| b.0);
    let colours = src.map_or(Default::default(), |m| crate::engine::values::colors_of(g, m));
    let mut out = damage_targets(g, p, colours);
    if let Some(m) = src
        && g.is_creature(m)
    {
        out.retain(|&t| !matches!(t, Target::Player(q) if crate::impls::t12_kaalia_sythis::emissary_shields(g, q)));
    }
    out
}

/// p's `source` deals n damage to a target p picks: a creature dies if n reaches its toughness, a planeswalker
/// loses that much loyalty, a player loses that much life.
pub fn deal_damage(g: &mut Game, p: PlayerId, n: i32, source: &str, kind: &str) -> Res {
    deal_damage_by(g, p, n, source, kind, None)
}

/// `deal_damage` for a permanent's damage: a source with lifelink gains what it dealt
pub fn deal_damage_by(g: &mut Game, p: PlayerId, n: i32, source: &str, kind: &str, by: By) -> Res {
    if n <= 0 {
        return Ok(());
    }
    let tg = targets_by(g, p, by);
    if tg.is_empty() {
        return Ok(());
    }
    let labels: Vec<String> = tg.iter().map(|&x| legal::describe_target(g, p, x)).collect();
    let k = choose_one(g, p, "target", &format!("{source}: deal {n} damage to which target?"), &labels)?;
    apply_damage_by(g, p, tg[k], n, source, kind, by).map(|_| ())
}

/// `deal_damage` for a trigger of permanent `src`: Niv-Mizzet's pings go where the person's standing choice says (set from the
/// prompt itself, or from its ability), until the turn ends; the prompt offers each opponent as "all of its pings".
/// `src` is the source of the damage: if it has lifelink, its controller gains what it dealt.
pub fn deal_damage_from(g: &mut Game, p: PlayerId, n: i32, source: &str, kind: &str, src: Option<PermId>) -> Res {
    if let Some(t) = pick_damage_from(g, p, n, source, src)? {
        apply_damage_by(g, p, t, n, source, kind, by(g, src))?;
    }
    Ok(())
}

/// Choose the recipient without applying damage; multi-effect abilities settle all of their wards first.
pub fn pick_damage_from(g: &mut Game, p: PlayerId, n: i32, source: &str, src: Option<PermId>) -> Res<Option<Target>> {
    if n <= 0 {
        return Ok(None);
    }
    let niv = src.filter(|&s| g.perm(s).cd.is_some() && super::combos::is_niv(g, s));
    if let Some(s) = niv {
        if let Some(q) = super::combos::standing_ping(g, s) {
            crate::glog!(g, "  {source}: {n} damage to {} (your standing choice)", g.player(q).name);
            return Ok(Some(Target::Player(q)));
        }
    }
    let tg = targets_by(g, p, by(g, src));
    if tg.is_empty() {
        return Ok(None);
    }
    let mut labels: Vec<String> = tg.iter().map(|&x| legal::describe_target(g, p, x)).collect();
    let opps: Vec<_> =
        tg.iter().filter_map(|x| if let Target::Player(q) = x { (*q != p).then_some(*q) } else { None }).collect();
    if niv.is_some() {
        for &q in &opps {
            labels.push(format!("every {source} ping this turn: {} ({} life)", g.player(q).name, g.player(q).life));
        }
    }
    let k = choose_one(g, p, "target", &format!("{source}: deal {n} damage to which target?"), &labels)?;
    if k >= tg.len() {
        let q = opps[k - tg.len()];
        super::combos::set_standing_ping(g, niv.unwrap(), Some(q));
        Ok(Some(Target::Player(q)))
    } else {
        Ok(Some(tg[k]))
    }
}

/// `n` damage from p's `source` to one target (a creature dies if n reaches its toughness, a planeswalker loses that
/// much loyalty, a player loses that much life).
pub fn apply_damage(g: &mut Game, p: PlayerId, t: Target, n: i32, source: &str, kind: &str) -> Res {
    apply_damage_by(g, p, t, n, source, kind, None).map(|_| ())
}

/// `apply_damage` by a permanent: returns the damage dealt, and a source with lifelink (`by`) gains that much
pub fn apply_damage_by(g: &mut Game, p: PlayerId, t: Target, n: i32, source: &str, kind: &str, by: By) -> Res<i32> {
    if n <= 0 {
        return Ok(0); // 0 damage is no damage (CR 120.8): no loyalty change, no lifelink
    }
    let src = by.map(|b| b.0);
    let m = match t {
        Target::Player(q) => {
            let dealt = crate::impls::noncombat_damage::dealing_from(g, src, |g| {
                engine::life::lose_life_dealt(g, q, n, Some(p), intern(kind), None)
            })?;
            if let Some((s, ll)) = by {
                engine::life::lifelink(g, s, ll, dealt)?;
            }
            return Ok(dealt);
        }
        Target::Perm(m) => m,
    };
    if crate::impls::model_gaps_a4::is_battle(g, m) {
        let d = engine::damage::battle(g, p, src, m, n)?;
        if let Some((s, ll)) = by {
            engine::life::lifelink(g, s, ll, d)?;
        }
        return Ok(d);
    }
    let name = g.perm(m).name;
    let creature = g.is_creature(m);
    let mut dealt = 0;
    if creature {
        dealt = engine::life::aimed_damage(g, p, src, m, n, None)?;
        if dealt > 0 && g.perm(m).on_bf && !crate::engine::damage::dying(g, m) && engine::values::etgh(g, m) > 0 {
            crate::glog!(g, "    {} deals {} damage to {} (it survives)", source, dealt, name);
        }
    }
    let x = g.perm(m);
    let pw = crate::engine::values::ptypes(g, m).has(Types::PLANESWALKER);
    if x.on_bf && pw && x.loyalty.is_some() {
        // a planeswalker that is a creature too loses that much loyalty as well
        let d = if creature { dealt } else { crate::engine::damage::planeswalker(g, p, src, m, n, None)? };
        if creature && d > 0 {
            crate::engine::damage::lose_loyalty(g, m, d);
            if g.perm(m).loyalty.is_some_and(|l| l <= 0) && g.perm(m).on_bf {
                zones::leave(g, m)?;
                zones::to_zone_card(g, m, Zone::Gy);
            }
        }
        if d > 0 {
            let l = g.perm(m).loyalty.unwrap_or(0).max(0);
            crate::glog!(g, "    {} deals {} damage to {} (loyalty {})", source, d, name, l);
        }
        dealt = d;
    }
    if let Some((s, ll)) = by {
        engine::life::lifelink(g, s, ll, dealt)?;
    }
    engine::life::check_state(g)?;
    Ok(dealt)
}

/// "N damage divided as you choose among any number of targets" (Inferno Titan): one question per point, so a
/// target may take several. Damage is dealt to each target chosen, in the order first picked.
pub fn divide_damage(g: &mut Game, p: PlayerId, n: i32, source: &str, kind: &str, src: Option<PermId>) -> Res {
    let tg = targets_by(g, p, by(g, src));
    if tg.is_empty() || n <= 0 {
        return Ok(());
    }
    let labels: Vec<String> = tg.iter().map(|&x| legal::describe_target(g, p, x)).collect();
    let mut shares: Vec<(Target, i32)> = vec![];
    for i in 0..n {
        let pr = format!("{source}: point {} of {n} of the damage goes to which target?", i + 1);
        let k = choose_one(g, p, "target", &pr, &labels)?;
        match shares.iter_mut().find(|s| s.0 == tg[k]) {
            Some(s) => s.1 += 1,
            None => shares.push((tg[k], 1)),
        }
    }
    let targets: Vec<_> = shares
        .iter()
        .filter_map(|s| match s.0 {
            Target::Perm(m) => Some(m),
            _ => None,
        })
        .collect();
    crate::engine::damage::targeted(g, p, &targets, |g| {
        for (t, d) in shares {
            if g.over {
                break;
            }
            let by = by(g, src);
            apply_damage_by(g, p, t, d, source, kind, by)?;
        }
        Ok(())
    })
}

// ------------------------------------------------------------------ the Ring
pub fn ring_bearer(g: &Game, p: PlayerId, cands: &[PermId]) -> Res<PermId> {
    let labels: Vec<String> = cands.iter().map(|&m| legal::describe_target(g, p, Target::Perm(m))).collect();
    let k = choose_one(g, p, "choose", "The Ring tempts you: choose your Ring-bearer", &labels)?;
    Ok(cands[k])
}

// ------------------------------------------------------------------ the one target of the ability language
/// p's pick for the target slot (`dsl::Slot`) of `name`. None: backed out (`cancel`). "No target" is an empty pair
pub fn slot_target(
    g: &Game,
    p: PlayerId,
    slot: &crate::dsl::Slot,
    src: Option<PermId>,
    spell: Option<CardId>,
    name: &str,
    cancel: Option<&'static str>,
) -> Res<Option<(Option<PermId>, Option<PlayerId>)>> {
    let tg = crate::dsl::slot_targets(g, p, slot, src, spell);
    if tg.is_empty() {
        return Ok(Some((None, None)));
    }
    let mut labels: Vec<String> = tg.iter().map(|&x| legal::describe_target(g, p, x)).collect();
    if slot.upto {
        labels.push("no target".to_string());
    }
    let prompt = format!("{name}: choose a target");
    let Some(k) = choose(g, p, "target", &prompt, &labels, cancel, None)? else { return Ok(None) };
    Ok(Some(match tg.get(k) {
        Some(&Target::Perm(m)) => (Some(m), None),
        Some(&Target::Player(q)) => (None, Some(q)),
        None => (None, None),
    }))
}

// ------------------------------------------------------------------ creatures that remove something when they enter
/// Noxious Gearhulk and similar: "when this enters, you may destroy another target creature" (pick, or none).
pub fn etb_removal(g: &mut Game, p: PlayerId, m: PermId) -> Res {
    let Some(cd) = g.perm(m).cd else { return Ok(()) };
    let tg: Vec<PermId> = legal::spell_targets(g, p, cd)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|x| match x {
            Target::Perm(x) if x != m => Some(x),
            _ => None,
        })
        .collect();
    if tg.is_empty() {
        return Ok(());
    }
    let labels: Vec<String> = tg.iter().map(|&x| legal::describe_target(g, p, Target::Perm(x))).collect();
    let name = g.perm(m).name;
    let Some(k) = choose(g, p, "target", &format!("{name} enters: choose a target"), &labels, Some("no target"), None)?
    else {
        return Ok(());
    };
    let rem = g.db.get(cd).tags.str(Tag::Rem).unwrap_or("").to_string();
    engine::removal::apply_removal(g, Some(p), tg[k], &rem, Some(cd))
}

// ------------------------------------------------------------------ taxes: "unless that player pays {N}"
/// An opponent's tax (Rhystic Study, Smothering Tithe, Mystic Remora): ask p whether to pay {n}. Paid from p's
/// floating mana first, then by tapping p's sources (as you would at the table). Returns true if paid.
pub fn pay_tax(g: &mut Game, p: PlayerId, n: u32, what: &str) -> Res<bool> {
    super::mana::pay_tax(g, p, n, what).map(Paid::ok)
}

// ------------------------------------------------------------------ reanimation and filling the graveyard
/// Animate Dead, Necromancy, Reanimate: any graveyard.
pub const ANY_GRAVEYARD: [&str; 3] = ["animate", "necro", "reanimate"];

/// [(creature card, graveyard owner)] a reanimation spell of this kind may return.
pub fn rean_candidates(g: &Game, p: PlayerId, kind: &str) -> Vec<(CardId, PlayerId)> {
    let owners: Vec<PlayerId> = if ANY_GRAVEYARD.contains(&kind) {
        g.players.iter().filter(|q| q.alive).map(|q| q.id).collect()
    } else {
        vec![p]
    };
    owners
        .iter()
        .flat_map(|&q| g.player(q).gy.iter().filter(|&&c| g.db.get(c).creature).map(move |&c| (c, q)))
        .collect()
}

/// The target of reanimation spell c: (card, owner), or None if cancelled / nothing to return.
pub fn choose_rean(g: &Game, p: PlayerId, c: CardId) -> Res<Option<(CardId, PlayerId)>> {
    let d = g.db.get(c);
    let cands = rean_candidates(g, p, d.tags.str(Tag::Rean).unwrap_or("animate"));
    if cands.is_empty() {
        return Ok(None);
    }
    let labels: Vec<String> = cands
        .iter()
        .map(|&(x, q)| {
            let whose = if q == p { "your graveyard".to_string() } else { format!("{}'s graveyard", g.player(q).name) };
            format!("{} ({whose})", card_label(g, x))
        })
        .collect();
    let k = choose(g, p, "target", &format!("{}: return which creature card?", d.name), &labels, Some("cancel"), None)?;
    Ok(k.map(|k| cands[k]))
}

/// Entomb, Buried Alive, Unmarked Grave, Grisly Salvage, Deadly Dispute: the person picks what goes where.
pub fn fill(g: &mut Game, p: PlayerId, kind: &str) -> Res {
    match kind {
        "entomb" => {
            // "a card", no quality named: one must be found (CR 701.23d)
            for c in search(g, p, &|_, _| true, 1, "Entomb: put a card from your library into your graveyard", false)? {
                g.player_mut(p).gy.push(c);
            }
        }
        "buried" => {
            let pr = "Buried Alive: up to three creature cards into your graveyard";
            for c in search(g, p, &|g, c| g.db.get(c).creature, 3, pr, true)? {
                g.player_mut(p).gy.push(c);
            }
        }
        "unmarked" => {
            let pr = "Unmarked Grave: a nonlegendary card into your graveyard";
            for c in search(g, p, &|g, c| !g.db.get(c).tags.has(Tag::Leg), 1, pr, true)? {
                g.player_mut(p).gy.push(c);
            }
        }
        "grisly" => {
            let n = g.player(p).library.len().min(5);
            let mut top: Vec<CardId> = (0..n).map(|_| g.player_mut(p).library.pop().unwrap()).collect();
            let ok: Vec<CardId> = top.iter().copied().filter(|&c| g.db.get(c).creature || g.db.get(c).land).collect();
            if !ok.is_empty() {
                let labels: Vec<String> = ok.iter().map(|&c| card_label(g, c)).collect();
                let pr = "Grisly Salvage: put a creature or land card into your hand?";
                if let Some(k) = choose(g, p, "choose", pr, &labels, Some("none"), None)? {
                    let at = top.iter().position(|&x| x == ok[k]).unwrap();
                    top.remove(at);
                    g.player_mut(p).hand.push(ok[k]);
                }
            }
            g.player_mut(p).gy.extend(top);
            let name = g.player(p).name;
            crate::glog!(g, "  {} reveals five with Grisly Salvage", name);
        }
        "dispute" => zones::add_treasure(g, p, 1)?,
        _ => {}
    }
    Ok(())
}

/// An additional cost: sacrifice an artifact or creature (an artifact land and every artifact token count). False if p
/// has none.
pub fn sac_artifact_or_creature(g: &mut Game, p: PlayerId, what: &str) -> Res<bool> {
    let pl = g.player(p);
    let lands = pl.lands.iter().filter(|l| !pl.perms.contains(l));
    let cands: Vec<PermId> = pl
        .perms
        .iter()
        .chain(lands)
        .copied()
        .filter(|&m| (g.is_creature(m) || is_artifact_perm(g, m)) && !g.perm(m).phased && !no_sac(g, m))
        .collect();
    let mut labels: Vec<String> = cands.iter().map(|&m| legal::describe_target(g, p, Target::Perm(m))).collect();
    let held = [pl.treasures > 0, pl.clues > 0, pl.foods > 0, pl.bloods > 0, pl.incubator > 0];
    let tokens: Vec<&str> =
        ["Treasure", "Clue", "Food", "Blood", "Incubator"].into_iter().zip(held).filter(|x| x.1).map(|x| x.0).collect();
    labels.extend(tokens.iter().map(|t| format!("a {t} token")));
    if labels.is_empty() {
        return Ok(false);
    }
    let k = choose_one(g, p, "choose", &format!("{what}: sacrifice an artifact or creature"), &labels)?;
    let Some(&m) = cands.get(k) else {
        sac_artifact_token(g, p, tokens[k - cands.len()])?;
        return Ok(true);
    };
    if g.player(p).perms.contains(&m) {
        zones::die(g, m, "sac")?;
    } else {
        // an artifact land
        let cd = g.perm(m).card();
        crate::engine::turn::remove_land(g, p, m, Some(Zone::Gy));
        if !g.hooks.is_empty() {
            let what = Call::Sacrifice { p, what: Sacrificed::Card(cd) };
            crate::engine::hooks::fire_trigger_for_land(g, m, Event::Sacrifice, what)?;
        }
    }
    Ok(true)
}

/// p sacrifices one artifact token of `kind` that they have (the engine keeps them as numbers)
fn sac_artifact_token(g: &mut Game, p: PlayerId, kind: &'static str) -> Res {
    let name = g.player(p).name;
    crate::glog!(g, "  {} sacrifices a {kind} token", name);
    if kind == "Treasure" {
        crate::impls::model_gaps_a4::sac_treasure(g, p)?; // fires the Sacrifice event (Mirkwood Bats, Marionette Apprentice)
        return Ok(());
    }
    let pl = g.player_mut(p);
    match kind {
        "Clue" => pl.clues -= 1,
        "Food" => pl.foods -= 1,
        "Blood" => pl.bloods -= 1,
        _ => pl.incubator = 0,
    }
    if !g.hooks.is_empty() {
        let what = Call::Sacrifice { p, what: Sacrificed::Token(kind) };
        crate::engine::hooks::fire_trigger(g, Event::Sacrifice, what)?;
    }
    Ok(())
}

/// p picks a target opponent (Archon of Cruelty). None: no opponent can be targeted, and nothing happens
pub fn target_opponent(g: &Game, p: PlayerId, source: &str, colours: Colors) -> Res<Option<PlayerId>> {
    let opps = crate::engine::values::target_opponents(g, p, colours);
    if opps.is_empty() {
        return Ok(None);
    }
    let labels: Vec<String> = opps.iter().map(|&q| legal::describe_target(g, p, Target::Player(q))).collect();
    let k = choose_one(g, p, "target", &format!("{source}: target opponent?"), &labels)?;
    Ok(Some(opps[k]))
}

/// Alania, Divergent Storm: copy spell c by having a target opponent draw a card? That opponent, or None.
pub fn alania(g: &Game, p: PlayerId, c: CardId, opps: &[PlayerId]) -> Res<Option<PlayerId>> {
    let labels: Vec<String> = opps.iter().map(|&q| legal::describe_target(g, p, Target::Player(q))).collect();
    let pr = format!("Alania: have an opponent draw a card to copy {}?", g.db.get(c).name);
    Ok(choose(g, p, "target", &pr, &labels, Some("no copy"), None)?.map(|k| opps[k]))
}

// ------------------------------------------------------------------ copies of spells
/// A copy of spell c (Thousand-Year Storm, Jin-Gitaxias, Ral, Return the Favor, Mizzix's Mastery): you may choose
/// new targets for it. Returns the copy's ctx.
pub fn copy_targets(g: &Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Ctx> {
    let mut ctx = ctx.clone();
    // card code's spells with several targets or modes
    if crate::impls::slotted::copy_person(g, p, c, &mut ctx)? {
        return Ok(ctx);
    }
    // several targets: each may be changed on its own, to what its own words allow (CR 707.10c)
    if ctx.slots.len() > 1 {
        let slots = crate::dsl::spell_slots(g, c, ctx.modes.as_deref());
        let mut picks = ctx.slots.clone();
        for (i, pick) in picks.iter_mut().enumerate() {
            let old = pick.0.map(Target::Perm).or(pick.1.map(Target::Player));
            let Some(old) = old else { continue };
            let tg = match (slots.get(i), ctx.modes.as_ref().and_then(|m| m.get(i))) {
                (Some(s), _) => crate::dsl::slot_targets(g, p, s, None, Some(c)),
                (None, Some(&mode)) => crate::impls::t6_redirects::command_targets(g, p, c, mode, ctx.x),
                (None, None) => continue,
            };
            let labels: Vec<String> = tg.iter().map(|&x| legal::describe_target(g, p, x)).collect();
            let keep = format!("keep the same target ({})", legal::describe_target(g, p, old));
            let pr = format!("The copy of {}: choose target {}", g.db.get(c).name, i + 1);
            match choose(g, p, "target", &pr, &labels, Some(&keep), None)?.map(|k| tg[k]) {
                Some(Target::Player(q)) => *pick = (None, Some(q)),
                Some(Target::Perm(m)) => *pick = (Some(m), None),
                None => {}
            }
        }
        crate::engine::cast::set_targets(&mut ctx, picks);
        return Ok(ctx);
    }
    let old = ctx.target.map(Target::Perm).or(ctx.face.map(Target::Player));
    // a spell that took no target ("up to") has none to change: a copy never gets more (CR 707.10c)
    if old.is_none() && ctx.announced {
        return Ok(ctx);
    }
    // its second targets (Return to Dust, fused Wear // Tear), each kept or changed on its own
    for i in 0..ctx.perms.len() {
        let o = ctx.perms[i];
        let mut tg = legal::spell_targets(g, p, c).unwrap_or_default();
        tg.retain(|t| match *t {
            Target::Perm(n) => {
                Some(n) != ctx.target && !ctx.perms.contains(&n) && crate::engine::removal::keeps_mode(g, c, o, n)
            }
            Target::Player(_) => false,
        });
        if tg.is_empty() {
            continue;
        }
        let labels: Vec<String> = tg.iter().map(|&x| legal::describe_target(g, p, x)).collect();
        let keep = format!("keep the same target ({})", legal::describe_target(g, p, Target::Perm(o)));
        let pr = format!("The copy of {}: choose target {}", g.db.get(c).name, i + 2);
        if let Some(Target::Perm(n)) = choose(g, p, "target", &pr, &labels, Some(&keep), None)?.map(|k| tg[k]) {
            ctx.perms[i] = n;
        }
    }
    let Some(mut tg) = legal::new_targets(g, p, c, &ctx) else { return Ok(ctx) };
    tg.retain(|t| !matches!(*t, Target::Perm(n) if ctx.perms.contains(&n)));
    if let Some(Target::Perm(o)) = old {
        tg.retain(|t| !matches!(*t, Target::Perm(n) if !crate::engine::removal::keeps_mode(g, c, o, n)));
    }
    if tg.is_empty() {
        return Ok(ctx);
    }
    let keep = old.is_some_and(|o| tg.contains(&o));
    let labels: Vec<String> = tg.iter().map(|&x| legal::describe_target(g, p, x)).collect();
    let cancel = if keep {
        Some(format!("keep the same target ({})", legal::describe_target(g, p, old.unwrap())))
    } else {
        None
    };
    let pr = format!("The copy of {}: choose its target", g.db.get(c).name);
    let Some(k) = choose(g, p, "target", &pr, &labels, cancel.as_deref(), None)? else { return Ok(ctx) };
    ctx.target = None;
    ctx.face = None;
    match tg[k] {
        Target::Player(q) => ctx.face = Some(q),
        Target::Perm(m) => ctx.target = Some(m),
    }
    Ok(ctx)
}

/// An Aura spell whose host is a target (Power Artifact), chosen as it is cast: any artifact it can target (an
/// opponent's too, Walking Ballista too; not one with hexproof, shroud or protection from it). None: nothing to
/// enchant, or `cancel` and the person backed out.
pub fn aura_cast_target(
    g: &Game,
    p: PlayerId,
    c: CardId,
    spec: &crate::impls::common::AuraSpec,
    cancel: bool,
) -> Res<Option<PermId>> {
    let hosts = crate::impls::common::cast_hosts(g, p, c, spec);
    if hosts.is_empty() {
        return Ok(None);
    }
    let labels: Vec<String> = hosts.iter().map(|&m| legal::describe_target(g, p, Target::Perm(m))).collect();
    let pr = format!("{}: enchant which {}?", g.db.get(c).name, spec.host.noun());
    Ok(choose(g, p, "target", &pr, &labels, cancel.then_some("cancel"), None)?.map(|k| hosts[k]))
}

/// A copy of an Aura spell whose host is a target (Power Artifact): the copy has the spell's target if it is still
/// legal (`kept`, offered first) and its controller may choose a new one. None: no legal target.
pub fn aura_copy_target(
    g: &Game,
    p: PlayerId,
    c: CardId,
    spec: &crate::impls::common::AuraSpec,
    kept: Option<PermId>,
) -> Res<Option<PermId>> {
    let hosts = crate::impls::common::cast_hosts(g, p, c, spec);
    if hosts.is_empty() {
        return Ok(None);
    }
    let labels: Vec<String> = hosts.iter().map(|&m| legal::describe_target(g, p, Target::Perm(m))).collect();
    let cancel = kept.map(|k| format!("keep the same target ({})", legal::describe_target(g, p, Target::Perm(k))));
    let pr = format!("The copy of {}: enchant which {}?", g.db.get(c).name, spec.host.noun());
    Ok(match choose(g, p, "target", &pr, &labels, cancel.as_deref(), None)? {
        Some(k) => Some(hosts[k]),
        None => kept,
    })
}

// ------------------------------------------------------------------ Atraxa, Grand Unifier (Sephiroth, the Savior)
pub const TYPE_NAMES: [(char, &str); 8] = [
    ('A', "artifact"),
    ('B', "battle"),
    ('C', "creature"),
    ('E', "enchantment"),
    ('I', "instant"),
    ('L', "land"),
    ('P', "planeswalker"),
    ('S', "sorcery"),
];

fn type_of(ch: char) -> Types {
    match ch {
        'A' => Types::ARTIFACT,
        'C' => Types::CREATURE,
        'E' => Types::ENCHANTMENT,
        'I' => Types::INSTANT,
        'L' => Types::LAND,
        'P' => Types::PLANESWALKER,
        'S' => Types::SORCERY,
        _ => Types::default(), // battles: no card has the type here
    }
}

/// Atraxa's enter trigger: the top ten revealed; for each card type you may put a card of that type into your hand
/// (a card with two types fills one of them). Returns the cards taken.
pub fn atraxa_pick(g: &mut Game, p: PlayerId, top: &[CardId]) -> Res<Vec<CardId>> {
    let names: Vec<String> = top.iter().map(|&c| g.db.get(c).name.to_string()).collect();
    let pname = g.player(p).name;
    crate::glog!(g, "    {} reveals the top {}: {}", pname, top.len(), names.join(", "));
    let mut taken: Vec<CardId> = vec![];
    for (t, word) in TYPE_NAMES {
        let ty = type_of(t);
        let cands: Vec<CardId> = top
            .iter()
            .copied()
            .filter(|&c| g.db.get(c).types.has(ty) && ty != Types::default() && !taken.contains(&c))
            .collect();
        if cands.is_empty() {
            continue;
        }
        let labels: Vec<String> = cands.iter().map(|&c| card_label(g, c)).collect();
        let art = if "aei".contains(word.chars().next().unwrap()) { "an" } else { "a" };
        let pr = format!("Atraxa: put {art} {word} card into your hand? (revealed: {})", names.join(", "));
        if let Some(k) = choose(g, p, "choose", &pr, &labels, Some(&format!("no {word}")), None)? {
            taken.push(cands[k]);
        }
    }
    Ok(taken)
}

// ------------------------------------------------------------------ board wipes with modes
fn wipe_mode_text(k: &str) -> &'static str {
    match k {
        "art" => "artifacts",
        "ench" => "enchantments",
        "cre" => "all creatures",
        "gy" => "all graveyards",
        "le3" => "creatures with mana value 3 or less",
        _ => "creatures with mana value 4 or greater",
    }
}

/// The person picks the modes of Farewell (any number) or Austere Command (exactly two) (`ais.wipe_modes`).
pub fn wipe_modes(g: &Game, p: PlayerId, kind: &str) -> Res<Vec<crate::sym::Sym>> {
    let keys: [&'static str; 4] =
        if kind == "farewell" { ["art", "ench", "cre", "gy"] } else { ["art", "ench", "le3", "ge4"] };
    let verb = if kind == "farewell" { "exile" } else { "destroy" };
    let mut picked: Vec<&'static str> = vec![];
    loop {
        let left: Vec<&'static str> = keys.iter().copied().filter(|k| !picked.contains(k)).collect();
        if left.is_empty() || (kind == "austere2" && picked.len() == 2) {
            break;
        }
        let done = if kind == "farewell" && !picked.is_empty() { Some("done") } else { None };
        let mut so_far: Vec<&str> = picked.clone();
        so_far.sort_unstable();
        let chosen = if so_far.is_empty() {
            "none".to_string()
        } else {
            so_far.iter().map(|k| wipe_mode_text(k)).collect::<Vec<_>>().join(", ")
        };
        let prompt = format!(
            "{}: {verb} which? ({}; chosen: {chosen})",
            if kind == "farewell" { "Farewell" } else { "Austere Command" },
            if kind == "farewell" { "one or more" } else { "choose two" },
        );
        let labels: Vec<String> = left.iter().map(|k| wipe_mode_text(k).to_string()).collect();
        let Some(k) = choose(g, p, "choose", &prompt, &labels, done, None)? else { break };
        picked.push(left[k]);
    }
    Ok(picked)
}

// ------------------------------------------------------------------ amounts
/// The amounts the person may pick from 0..=max: every number up to 24, then round ones (30, 40, 50 ... 1000) and
/// `max` itself, so a huge pool (infinite mana) does not make a thousand-line menu.
pub fn amount_choices(max: u32) -> Vec<u32> {
    let mut xs: Vec<u32> = (0..=max.min(24)).collect();
    for r in [30, 40, 50, 60, 80, 100, 150, 200, 300, 400, 500, 600, 800, 1000, 1500, 2000, 5000, 10000] {
        if r > 24 && r < max {
            xs.push(r);
        }
    }
    if max > 24 {
        xs.push(max);
    }
    xs
}
