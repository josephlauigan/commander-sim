//! Tutors and the Game Changer mechanics (engine.py: tutor, atraxa_reveal ... ad_nauseam).

use crate::ai;
use crate::engine::life::lose_life;
use crate::engine::mana::total_mana;
use crate::engine::pool::Kind;
use crate::engine::values::{commander_out, threat};
use crate::engine::zones::*;
use crate::flow::Res;
use crate::ids::{CardId, PermId, PlayerId};
use crate::pysum::PySum;
use crate::state::Game;
use crate::tag::Tag;

/// The tutors whose Oracle text reveals the card found ("search your library for ..., reveal it, ..."): the table
/// sees it, so the log names it for everyone (`log_found`). `tests/reveal_tutors.rs` checks the list against the
/// Scryfall cache and the decks.
pub const REVEALS: &[&str] = &[
    "Angel of the Ruins",
    "Ash Barrens",
    "Captain Sisay",
    "Cloud, Midgar Mercenary",
    "Clutch of the Undercity",
    "Cultivate",
    "Demonic Counsel",
    "Dimir House Guard",
    "Dizzy Spell",
    "Drift of Phantasms",
    "Eladamri's Call",
    "Elvish Harbinger",
    "Enlightened Tutor",
    "Expedition Map",
    "Fabricate",
    "Fauna Shaman",
    "Fierce Empath",
    "Fighter Class",
    "Forerunner of the Legion",
    "Formidable Speaker",
    "Gifts Ungiven",
    "Goblin Matron",
    "Goblin Recruiter",
    "Grim Servant",
    "Heliod's Pilgrim",
    "Higure, the Still Wind",
    "Idyllic Tutor",
    "Imperial Recruiter",
    "Intuition",
    "Inventors' Fair",
    "Kodama's Reach",
    "Kura, the Boundless Sky",
    "Land Tax",
    "Maelstrom of the Spirit Dragon",
    "Merchant Scroll",
    "Moon-Blessed Cleric",
    "Moonsilver Key",
    "Muddle the Mixture",
    "Mystical Tutor",
    "Open the Armory",
    "Perplex",
    "Personal Tutor",
    "Plea for Guidance",
    "Ranger-Captain of Eos",
    "Realms Uncharted",
    "Recruiter of the Guard",
    "Ringsight",
    "Solve the Equation",
    "Spellseeker",
    "Steelshaper's Gift",
    "Sterling Grove",
    "Stoneforge Mystic",
    "Strixhaven Skycoach",
    "Sylvan Scrying",
    "Tezzeret, Cruel Captain",
    "Three Dreams",
    "Tiamat",
    "Tribute Mage",
    "Trinket Mage",
    "Trophy Mage",
    "Vibrance",
    "Vinelasher Adept",
    "Weathered Wayfarer",
    "Worldly Tutor",
];

/// the tutor card `by` reveals what it finds
pub fn reveals(by: &str) -> bool {
    REVEALS.contains(&by)
}

/// The log line for card c, which p tutored with the card `by` into their hand (`to` "hand") or on top of their
/// library ("top"): where it went, and the card named for everyone when `by` reveals it, otherwise only for p.
pub fn log_found(g: &mut Game, p: PlayerId, c: CardId, to: &str, by: &str) {
    if g.log.is_none() && g.link.sink.is_none() {
        return; // not traced: nothing to format
    }
    let (pn, cn) = (g.player(p).name, g.db.get(c).name.to_string());
    let place = if to == "top" { "on top of their library" } else { "into their hand" };
    if reveals(by) {
        crate::glog!(g, "    {pn} reveals {cn} and puts it {place}");
    } else if to == "top" {
        g.log_secret(p, &format!("    {pn} puts a card {place}"), &format!("    {pn} puts {cn} {place}"));
    } else {
        g.log_secret(p, &format!("    {pn} tutors a card {place}"), &format!("    {pn} tutors {cn} {place}"));
    }
}

/// p searches for a card of this kind and puts it in hand ('any', 'cre2', 'art' ...) with the card `by` (named in
/// the log when it reveals the card): the deck's AI picks
pub fn tutor(g: &mut Game, p: PlayerId, kind: &str, by: &str) -> Res {
    if crate::human::is_human(g, p) {
        let named = crate::ai::decks::tutor_ok_known(kind) != "any"; // "a card" with no quality named must be found
        let kind = kind.to_string();
        let found = crate::human::choices::search(
            g,
            p,
            &|g: &Game, c: CardId| crate::ai::decks::tutor_ok(g, &kind, c),
            1,
            "Search your library",
            named,
        )?;
        for c in found {
            let pl = g.player_mut(p);
            pl.hand.push(c);
            pl.stat("tutored", 1);
            pl.seen.insert(c);
            log_found(g, p, c, "hand", by);
        }
        return Ok(());
    }
    if agent_search_kind(g, p, kind)? {
        return Ok(()); // Opposition Agent: its controller made the search
    }
    let wanted = g.loop_wants.iter().copied().find(|c| g.player(p).library.contains(c));
    let name = wanted.or_else(|| ai::tutor_pick(g, p, kind));
    let Some(c) = name.and_then(|name| searchable(g, p).into_iter().find(|&c| c == name)) else {
        shuffle_library(g, p); // a search that finds nothing is still a search
        return Ok(());
    };
    if !take_found(g, p, c) {
        shuffle_library(g, p);
        return Ok(());
    }
    let pl = g.player_mut(p);
    pl.hand.push(c);
    pl.stat("tutored", 1);
    pl.seen.insert(c);
    log_found(g, p, c, "hand", by);
    crate::ai::rules::mark_tutored(g, p, c); // --- phase4-rules
    shuffle_library(g, p);
    Ok(())
}

/// `zones::agent_search` for a tutor of this kind: one card, which must be found when the kind names no quality
fn agent_search_kind(g: &mut Game, p: PlayerId, kind: &str) -> Res<bool> {
    let legal: Vec<CardId> = searchable(g, p).into_iter().filter(|&c| crate::ai::decks::tutor_ok(g, kind, c)).collect();
    crate::engine::zones::agent_search(g, p, &legal, 1, "search for a card", crate::ai::decks::unrestricted(kind))
}

/// p shuffles their library. A shuffle is not a search: what a search sets off (Archivist of Oghma, Wan Shi Tong)
/// is `shuffle_library`'s.
pub fn shuffle_only(g: &mut Game, p: PlayerId) {
    let mut lib = std::mem::take(&mut g.player_mut(p).library);
    g.rng.shuffle(&mut lib);
    g.player_mut(p).library = lib;
    g.player_mut(p).known_top.clear(); // --- ai-fix: B: a shuffle ends what p knew of its top cards
    g.player_mut(p).scried.clear();
}

/// p shuffles their library after a search
pub fn shuffle_library(g: &mut Game, p: PlayerId) {
    shuffle_only(g, p);
    searched(g, p);
}

/// p searched their library (a search that ends without a shuffle, Doomsday's, comes here itself)
pub fn searched(g: &mut Game, p: PlayerId) {
    crate::impls::t45_heliod_zur::searched(g, p); // --- Tiers 4/5 (heliod-zur): Archivist of Oghma
    crate::impls::t6_legends2::searched(g, p); // --- card-models-2: Wan Shi Tong, Librarian
}

// --- ai-fix: B
/// p puts its card c on top of its library and knows it is there (a tutor to the top of the library)
pub fn put_known_top(g: &mut Game, p: PlayerId, c: CardId) {
    let pl = g.player_mut(p);
    pl.library.push(c);
    pl.known_top.push(c);
}

// --- ai-fix: B
/// the cards p knows are on top of its library, top last (`Player::known_top`). A card drawn (or moved) since drops
/// out; the record ends once its cards are no longer the top of the library (a shuffle, or a card put above them).
pub fn known_top(g: &Game, p: PlayerId) -> Vec<CardId> {
    let pl = g.player(p);
    if pl.known_top.is_empty() {
        return vec![];
    }
    let rec: Vec<CardId> = pl.known_top.iter().copied().filter(|c| pl.library.contains(c)).collect();
    if pl.library.ends_with(&rec) { rec } else { vec![] }
}

/// how many cards on top of p's library p knows: those it put there (`known_top`), else the one it may see
/// (`legal::top_visible`). A copy that hides the library leaves them where they are
pub fn seen_top(g: &Game, p: PlayerId) -> usize {
    let known = known_top(g, p).len();
    if known == 0 && !g.player(p).library.is_empty() && crate::human::legal::top_visible(g, p) { 1 } else { known }
}

/// Atraxa, Grand Unifier: reveal the top ten; for each card type put one card of that type into your hand (a
/// multi-type card fills one type); the rest go to the bottom in a random order
pub fn atraxa_reveal(g: &mut Game, p: PlayerId) -> Res {
    let n = g.player(p).library.len().min(10);
    let top: Vec<CardId> = (0..n).map(|_| g.player_mut(p).library.pop().unwrap()).collect();
    let mut free: Vec<char> = "ABCEILPS".chars().collect(); // artifact, battle, creature ... sorcery
    let mut taken = vec![];
    if crate::human::is_human(g, p) {
        taken = crate::human::choices::atraxa_pick(g, p, &top)?; // practice mode: your picks, type by type
    }
    let mut order = if taken.is_empty() && !crate::human::is_human(g, p) { top.clone() } else { vec![] };
    order.sort_by(|&a, &b| card_worth(g, p, b, false).total_cmp(&card_worth(g, p, a, false)));
    for c in order {
        let codes = type_codes(g, c);
        let ts: Vec<char> = codes.into_iter().filter(|t| free.contains(t)).collect();
        if ts.is_empty() {
            continue;
        }
        // the scarcer type slot
        let scarce =
            *ts.iter().min_by_key(|&&t| top.iter().filter(|&&x| type_codes(g, x).contains(&t)).count()).unwrap();
        free.retain(|&t| t != scarce);
        taken.push(c);
    }
    let mut rest: Vec<CardId> = top.iter().copied().filter(|c| !taken.contains(c)).collect();
    g.rng.shuffle(&mut rest);
    let pl = g.player_mut(p);
    pl.library.splice(0..0, rest);
    pl.hand.extend(&taken);
    crate::glog!(
        g,
        "    Atraxa reveals ten: {} to hand",
        taken.iter().map(|&c| g.db.get(c).name.to_string()).collect::<Vec<_>>().join(", ")
    );
    Ok(())
}

/// a card's one-letter type codes, in the order Python's `types` string has them
fn type_codes(g: &Game, c: CardId) -> Vec<char> {
    let d = g.db.get(c);
    let mut v = vec![];
    for (t, ch) in [
        (crate::cards::Types::LAND, 'L'),
        (crate::cards::Types::CREATURE, 'C'),
        (crate::cards::Types::INSTANT, 'I'),
        (crate::cards::Types::SORCERY, 'S'),
        (crate::cards::Types::ARTIFACT, 'A'),
        (crate::cards::Types::ENCHANTMENT, 'E'),
        (crate::cards::Types::PLANESWALKER, 'P'),
    ] {
        if d.types.has(t) {
            v.push(ch);
        }
    }
    v
}

/// how much p's AI wants card c in hand (or, in_gy, in the graveyard: flashback cards keep most of their value)
pub fn card_worth(g: &Game, p: PlayerId, c: CardId, in_gy: bool) -> f64 {
    let mut v = ai::deck_prio(g, p, c);
    let d = g.db.get(c);
    if v <= 0.0 && crate::ai::values::on(g, p) {
        v = crate::ai::values::card_worth(g, p, c); // --- phase4-values: its worth now, held interaction included
    }
    if v <= 0.0 && d.has_dsl() {
        v = crate::dsl::card_value(g, p, c) * 10.0;
    }
    if v <= 0.0 {
        // held interaction has no cast priority but is worth keeping
        let t = &d.tags;
        v = if t.str(Tag::Wipe) == Some("rift") {
            60.0
        } else if t.has(Tag::Ctr) {
            55.0
        } else if t.has(Tag::Mastery) || t.has(Tag::Crackle) {
            50.0
        } else if t.has(Tag::Rem) || t.has(Tag::Wipe) {
            45.0
        } else if t.has(Tag::Prot) || t.has(Tag::X) {
            40.0
        } else {
            0.0
        };
    }
    if d.land {
        let pl = g.player(p);
        let lands = pl.lands.len() + pl.hand.iter().filter(|&&x| g.db.get(x).land).count();
        v = if lands < 7 { 25.0 } else { 5.0 };
    }
    if in_gy {
        return if d.tag(Tag::Fb) || d.tag(Tag::Fbnib) { v * 0.8 } else { 0.0 };
    }
    v
}

/// Search for n cards with different names (Gifts Ungiven says so; Intuition does not, a known limit that matters only
/// for basic lands) and split them as the opponent chooses (Gifts Ungiven, n = 4: they choose
/// `keep` = 2 for your graveyard, the rest, fewer when the pile is short, go to your hand; Intuition, n = 3: they
/// choose `keep` = 1 for your hand, the rest go to your graveyard). You pick the pile that is best against their
/// choice; a person who is the opponent makes the choice themselves.
pub fn pile_tutor(g: &mut Game, p: PlayerId, n: usize, keep: usize) -> Res {
    let gifts = n == 4; // (Gifts Ungiven; Intuition has n = 3)
    // "up to four": the Doomsday line's Gifts Ungiven (`Game::gifts_intent`, set by `impls::doomsday`) takes its cards only
    // while Doctor Doom is ready to draw the rest of the pile; with Doom gone it chooses none and the five stay
    if gifts && g.gifts_intent.is_some_and(|(q, _)| q == p) && crate::impls::library_out::doom_ready(g, p).is_none() {
        return Ok(());
    }
    let opps: Vec<PlayerId> = g.opps(p).collect();
    // "target opponent": with none that can be targeted nothing happens
    let colours = crate::cards::Colors::from_letters("U");
    let legal = crate::engine::values::target_opponents(g, p, colours);
    if legal.is_empty() && !opps.is_empty() {
        return Ok(());
    }
    let mut opp = max_by(&legal, |q| threat(g, p, q));
    if opps.len() > 1 && crate::human::is_human(g, p) {
        // with several, the person picks who splits the pile. One opponent who can be targeted is forced, however many
        // are alive
        if let [only] = legal[..] {
            opp = Some(only);
        } else {
            let by = if n == 4 { "Gifts Ungiven" } else { "Intuition" };
            opp = crate::human::choices::target_opponent(g, p, by, colours)?;
        }
    }
    // the Doomsday line's Gifts takes four different names, whatever the pile holds (basic lands repeat a name)
    let names = gifts && g.gifts_intent.is_some_and(|(q, _)| q == p);
    let mut cs: Vec<CardId> = vec![];
    for c in searchable(g, p) {
        if !cs.contains(&c) && !(names && cs.iter().any(|&x| g.db.get(x).name == g.db.get(c).name)) {
            cs.push(c);
        }
    }
    if cs.is_empty() {
        shuffle_library(g, p); // it searched and found nothing
        return Ok(());
    }
    let found = searchable(g, p);
    if crate::engine::zones::agent_search(g, p, &found, n, "search for a pile of cards", false)? {
        return Ok(());
    }
    if crate::human::is_human(g, p) {
        // practice mode: you pick the cards; the opponent (the AI) still splits them. Only the chosen cards are scored,
        // with no person seated: the AI's scoring of a card can run its targeting, which asked the person (six stray
        // "choose a target" questions before the search)
        let prompt = if gifts {
            format!("Search for up to {n} cards with different names")
        } else {
            format!("Search for {n} cards")
        };
        // Gifts Ungiven says "up to"; Intuition's three cards have no quality to fail to find
        let pile = crate::human::choices::search(g, p, &|_: &Game, _: CardId| true, n, &prompt, gifts)?;
        if pile.is_empty() {
            return Ok(());
        }
        let hn = hand_count(gifts, keep, pile.len());
        let hand = if let Some(h) = opp_choice(g, p, opp, &pile, gifts, keep)? {
            h
        } else {
            let seats = std::mem::take(&mut g.humans);
            let hv: Vec<(CardId, f64)> = pile.iter().map(|&c| (c, ai::tutor_value(g, p, c))).collect();
            let gv: Vec<(CardId, f64)> =
                pile.iter().map(|&c| (c, card_worth(g, p, c, true).max(15.0 * ai::gy_worth(g, p, c)))).collect();
            g.humans = seats;
            let val = |v: &[(CardId, f64)], c: CardId| v.iter().find(|x| x.0 == c).unwrap().1;
            // the opponent's split: the one that leaves you the least value
            let mut best: Option<(f64, Vec<CardId>)> = None;
            for hand in combinations(&pile, hn) {
                let v: f64 = hand.iter().map(|&c| val(&hv, c)).psum()
                    + pile.iter().filter(|c| !hand.contains(c)).map(|&c| val(&gv, c)).psum();
                if best.as_ref().is_none_or(|b| v < b.0) {
                    best = Some((v, hand));
                }
            }
            best.map(|b| b.1).unwrap_or_else(|| pile.clone())
        };
        return finish_pile(g, p, opp, &pile, &hand, false);
    }
    let mut hv: Vec<(CardId, f64)> = cs.iter().map(|&c| (c, ai::tutor_value(g, p, c))).collect();
    let gv: Vec<(CardId, f64)> =
        cs.iter().map(|&c| (c, card_worth(g, p, c, true).max(15.0 * ai::gy_worth(g, p, c)))).collect();
    if let Some(want) = ai::tutor_pick(g, p, "any")
        && let Some(x) = hv.iter_mut().find(|x| x.0 == want)
    {
        x.1 += 50.0; // the deck's tutor target goes in the pile
    }
    let val = |v: &[(CardId, f64)], c: CardId| v.iter().find(|x| x.0 == c).unwrap().1;
    let mut by_h = cs.clone();
    by_h.sort_by(|&a, &b| val(&hv, b).total_cmp(&val(&hv, a)));
    let mut by_g = cs.clone();
    by_g.sort_by(|&a, &b| val(&gv, b).total_cmp(&val(&gv, a)));
    let mut pool: Vec<CardId> = vec![];
    for c in by_h.into_iter().take(8).chain(by_g.into_iter().take(3)) {
        if !pool.contains(&c) {
            pool.push(c);
        }
    }
    let k = n.min(pool.len());
    // the opponent's choice: the split that leaves you the least value
    let result = |pile: &[CardId]| -> (f64, Vec<CardId>) {
        let mut best: Option<(f64, Vec<CardId>)> = None;
        for hand in combinations(pile, hand_count(gifts, keep, pile.len())) {
            let v: f64 = hand.iter().map(|&c| val(&hv, c)).psum()
                + pile.iter().filter(|c| !hand.contains(c)).map(|&c| val(&gv, c)).psum();
            if best.as_ref().is_none_or(|b| v < b.0) {
                best = Some((v, hand));
            }
        }
        best.unwrap()
    };
    let mut best: Option<(f64, Vec<CardId>, Vec<CardId>)> = None;
    for pl in combinations(&pool, k) {
        let r = result(&pl);
        if best.as_ref().is_none_or(|b| r.0 > b.0) {
            best = Some((r.0, pl, r.1));
        }
    }
    let (_, pile, mut hand) = best.unwrap();
    if let Some(h) = opp_choice(g, p, opp, &pile, gifts, keep)? {
        hand = h; // a person who is the opponent chooses the split themselves
    }
    let pile: Vec<CardId> = pile.into_iter().filter(|&c| take_found(g, p, c)).collect();
    if pile.is_empty() {
        shuffle_library(g, p);
        return Ok(());
    }
    finish_pile(g, p, opp, &pile, &hand, true)
}

/// how many of a pile of `len` cards go to the hand: Gifts Ungiven puts the two the opponent chooses (or all of a
/// smaller pile) into the graveyard and the rest into the hand; Intuition puts the one card chosen into the hand
fn hand_count(gifts: bool, keep: usize, len: usize) -> usize {
    if gifts { len - keep.min(len) } else { keep.min(len) }
}

/// the cards of `pile` that go to the hand, when the opponent is a person with a choice to make (Gifts Ungiven: they
/// choose the cards for the graveyard; Intuition: the card for the hand); None when the AI's scoring splits the pile
fn opp_choice(
    g: &Game,
    p: PlayerId,
    opp: Option<PlayerId>,
    pile: &[CardId],
    gifts: bool,
    keep: usize,
) -> Res<Option<Vec<CardId>>> {
    let hn = hand_count(gifts, keep, pile.len());
    let Some(o) = opp.filter(|&o| crate::human::is_human(g, o) && hn > 0 && hn < pile.len()) else {
        return Ok(None);
    };
    let by = format!("{}'s {}", g.player(p).name, if gifts { "Gifts Ungiven" } else { "Intuition" });
    Ok(Some(if gifts {
        let prompt = format!("{by}: choose cards to put into their graveyard");
        let bin = crate::human::choices::pick_cards(g, o, pile, pile.len() - hn, &prompt, "choose")?;
        pile.iter().copied().filter(|c| !bin.contains(c)).collect()
    } else {
        let prompt = format!("{by}: choose the card to put into their hand");
        crate::human::choices::pick_cards(g, o, pile, hn, &prompt, "choose")?
    }))
}

/// the pile's cards (already out of the library) go to the hand or the graveyard
fn finish_pile(
    g: &mut Game,
    p: PlayerId,
    opp: Option<PlayerId>,
    pile: &[CardId],
    hand: &[CardId],
    shuffle: bool,
) -> Res {
    for &c in pile {
        let pl = g.player_mut(p);
        if hand.contains(&c) {
            pl.hand.push(c);
            pl.seen.insert(c);
        } else {
            pl.gy.push(c);
        }
    }
    g.player_mut(p).stat("tutored", 1);
    let binned: Vec<CardId> = pile.iter().copied().filter(|c| !hand.contains(c)).collect();
    crate::engine::gycast::order_batch(g, p, &binned)?; // --- gycast: the pile that goes to the graveyard arrived together
    for &c in pile.iter().filter(|c| hand.contains(c)) {
        crate::ai::rules::mark_tutored(g, p, c); // --- phase4-rules
    }
    if shuffle {
        shuffle_library(g, p);
    }
    let names = |v: &[CardId]| v.iter().map(|&c| g.db.get(c).name.to_string()).collect::<Vec<_>>().join(", ");
    crate::glog!(
        g,
        "    {} gets {}{}",
        g.player(p).name,
        names(&hand),
        opp.map_or(String::new(), |o| format!("; {} bins {}", g.player(o).name, names(&binned)))
    );
    Ok(())
}

/// every k-element subset of xs, in Python's itertools.combinations order
pub fn combinations<T: Copy>(xs: &[T], k: usize) -> Vec<Vec<T>> {
    let n = xs.len();
    if k > n {
        return vec![];
    }
    let mut out = vec![];
    let mut idx: Vec<usize> = (0..k).collect();
    loop {
        out.push(idx.iter().map(|&i| xs[i]).collect());
        let Some(i) = (0..k).rev().find(|&i| idx[i] != i + n - k) else { break };
        idx[i] += 1;
        for j in i + 1..k {
            idx[j] = idx[j - 1] + 1;
        }
    }
    out
}

/// Jeska's Will: add {R} for each card in target opponent's hand, and/or exile the top three cards of your library,
/// playable this turn (both if you control your commander)
pub fn jeskas_will(g: &mut Game, p: PlayerId) -> Res {
    if crate::human::is_human(g, p) && crate::human::cards::jeskas_will(g, p)? {
        return Ok(());
    }
    let red = crate::cards::Colors::from_letters("R");
    let targets = crate::engine::values::target_opponents(g, p, red);
    let most = targets.iter().map(|&q| crate::engine::values::hand_count(g, q)).max().unwrap_or(0) as u32;
    let both = commander_out(g, p);
    let need: i64 =
        g.player(p).hand.iter().filter(|&&x| !g.db.get(x).land).map(|&x| g.db.get(x).cmc as i64).sum::<i64>()
            - total_mana(g, p, false) as i64;
    let mana = both || g.jeska_mana || (most >= 4 && need >= 3); // (the Breach line: always mana)
    if mana {
        g.player_mut(p).mana.add(Kind::R, most);
        crate::glog!(g, "    Jeska's Will adds {} red mana", most);
    }
    if both || !mana {
        let n = g.player(p).library.len().min(3);
        let top: Vec<CardId> = (0..n).map(|_| g.player_mut(p).library.pop().unwrap()).collect();
        let pl = g.player_mut(p);
        for &c in &top {
            pl.hand.push(c);
            pl.seen.insert(c);
        }
        pl.impulse.extend(&top);
        crate::glog!(
            g,
            "    Jeska's Will exiles {} (playable this turn)",
            top.iter().map(|&c| g.db.get(c).name.to_string()).collect::<Vec<_>>().join(", ")
        );
        if let Some(&l) = top.iter().find(|&&c| g.db.get(c).land)
            && g.player(p).land_turn != g.player(p).turns as i32
        {
            let pl = g.player_mut(p);
            pl.hand.retain(|&c| c != l);
            pl.impulse.retain(|&c| c != l);
            crate::engine::turn::play_land_card(g, p, l, "plays")?;
        }
    }
    Ok(())
}

// --- t6 fast mana
/// the cards in p's hand Chrome Mox would imprint (nonartifact, nonland): the AI's coloured ones, since a colourless
/// card gives it no mana; a person's any (a colourless one too). A Tier 6 AI never imprints a piece of the deck's own
/// lines (Demonic Consultation, Underworld Breach)
pub fn chrome_imprint_cands(g: &Game, p: PlayerId) -> Vec<CardId> {
    let human = crate::human::is_human(g, p);
    let t6_ai = !human && crate::impls::t6_plans::is_t6(g, p);
    g.player(p)
        .hand
        .iter()
        .copied()
        .filter(|&c| {
            let d = g.db.get(c);
            !d.land
                && !d.types.has(crate::cards::Types::ARTIFACT)
                && (human || !d.colors.is_empty())
                && !(t6_ai && crate::impls::t6_pieces::is_line_piece(g, p, &d.name))
        })
        .collect()
}

/// Chrome Mox: you may exile a nonartifact, nonland card from your hand; it taps for that card's colours
pub fn chrome_imprint(g: &mut Game, p: PlayerId, m: PermId) -> Res {
    let cs = chrome_imprint_cands(g, p); // --- t6 fast mana: the filter is shared with the Tier 6 must-cast rule
    let c = if crate::human::is_human(g, p) {
        let labels: Vec<String> = cs.iter().map(|&c| crate::human::choices::card_label(g, c)).collect();
        let prompt = "Chrome Mox: exile a nonartifact, nonland card from your hand?";
        let pick = if cs.is_empty() {
            None
        } else {
            crate::human::choices::choose(g, p, "choose", prompt, &labels, Some("exile nothing"), None)?
        };
        pick.map(|k| cs[k])
    } else {
        min_by(&cs, |c| card_worth(g, p, c, false))
    };
    let Some(c) = c else { return Ok(()) };
    let pl = g.player_mut(p);
    let i = pl.hand.iter().position(|&x| x == c).unwrap();
    pl.hand.remove(i);
    pl.exile.push(c);
    let cols = g.db.get(c).colors;
    g.perm_mut(m).colors = cols;
    crate::glog!(g, "    Chrome Mox imprints {}", g.db.get(c).name);
    Ok(())
}

/// Search for a card of this kind and put it on top of your library (Vampiric Tutor and Imperial Seal: any card,
/// 2 life; Mystical Tutor: an instant or sorcery, no life)
pub fn tutor_to_top(g: &mut Game, p: PlayerId, kind: &str, life: i32, by: &str) -> Res {
    if crate::human::is_human(g, p) {
        let named = crate::ai::decks::tutor_ok_known(kind) != "any";
        let kind = kind.to_string();
        let prompt = "Search your library for a card to put on top";
        let got = crate::human::choices::search(
            g,
            p,
            &|g: &Game, c: CardId| crate::ai::decks::tutor_ok(g, &kind, c),
            1,
            prompt,
            named,
        )?;
        if life > 0 {
            lose_life(g, p, life, Some(p), "other", None)?;
        }
        for c in got {
            let pl = g.player_mut(p);
            pl.library.push(c);
            pl.stat("tutored", 1);
            log_found(g, p, c, "top", by);
        }
        return Ok(());
    }
    g.player_mut(p).to_top = true;
    let name = ai::tutor_pick(g, p, kind);
    g.player_mut(p).to_top = false;
    if life > 0 {
        lose_life(g, p, life, Some(p), "other", None)?;
    }
    if agent_search_kind(g, p, kind)? {
        return Ok(()); // Opposition Agent: its controller made the search
    }
    let Some(c) = name.and_then(|name| searchable(g, p).into_iter().find(|&c| c == name)) else {
        shuffle_library(g, p);
        return Ok(());
    };
    if !take_found(g, p, c) {
        shuffle_library(g, p);
        return Ok(());
    }
    shuffle_library(g, p);
    put_known_top(g, p, c); // --- ai-fix: B: p knows the card it put there
    crate::ai::rules::mark_tutored(g, p, c); // --- phase4-rules
    let pl = g.player_mut(p);
    pl.stat("tutored", 1);
    log_found(g, p, c, "top", by);
    Ok(())
}

/// Ad Nauseam: reveal the top card, put it in hand, lose life equal to its mana value; repeat while it's safe: never
/// below what the table could hit you for (`adnaus_floor`), with room for a 7-drop, never past a hand you can use
/// (`adnaus_hand_cap`: the cleanup would discard the rest), and stop once a combo is ready
pub fn ad_nauseam(g: &mut Game, p: PlayerId, floor: Option<i32>) -> Res {
    let floor = floor.unwrap_or_else(|| ai::plans::adnaus_floor(g, p));
    // a Tier 6 win attempt ("Ad Nauseam into a win") digs for the line this turn: the cleanup's discard doesn't matter
    // if it wins, so the hand cap is off (with eight cards in hand it drew none and the line stopped)
    let cap = if g.t6_going == Some(p) { usize::MAX } else { ai::plans::adnaus_hand_cap(g, p) };
    let mut n = 0;
    // the cards the next draws need stay in the library (`guards::library_reserve`)
    let reserve = crate::ai::guards::library_reserve(g, p);
    while g.player(p).library.len() > reserve
        && g.player(p).alive
        && g.player(p).life - 7 > floor
        && g.player(p).hand.len() < cap
        && n < 15
    {
        let pl = g.player_mut(p);
        let c = pl.library.pop().unwrap();
        pl.hand.push(c);
        pl.seen.insert(c);
        n += 1;
        let mv = g.db.get(c).cmc as i32;
        lose_life(g, p, mv, Some(p), "other", None)?;
        crate::t6stats::flow_life(g, p, "Ad Nauseam", mv as i64); // --- ai-flow
        if crate::cardcode::combo_ready(g, p) {
            break; // enough: the combo is in hand
        }
    }
    g.player_mut(p).stat("adnaus_cards", n);
    crate::t6stats::flow_engine_cards(g, p, "Ad Nauseam", n); // --- ai-flow
    crate::glog!(g, "    Ad Nauseam: {} cards, life now {}", n, g.player(p).life);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::combinations;

    #[test]
    fn combinations_in_python_order() {
        assert_eq!(
            combinations(&[1, 2, 3, 4], 2),
            vec![vec![1, 2], vec![1, 3], vec![1, 4], vec![2, 3], vec![2, 4], vec![3, 4]]
        );
        assert_eq!(combinations(&[1, 2], 3), Vec::<Vec<i32>>::new());
        assert_eq!(combinations(&[7], 0), vec![Vec::<i32>::new()]);
    }
}
