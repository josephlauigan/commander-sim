//! Vivi review 5: one property per defect of `adv_vivi_cards5.rs`, over the class the defect stands for.
use sim_core::ai::{act, brain, guards, lethal};
use sim_core::control::{Answer, Human, Request};
use sim_core::engine::pool::Kind;
use sim_core::engine::{cast, combat, life, mana, stack, turn};
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::state::{Ctx, Game, StackItem, StackKind, Step};
use sim_core::tag::Tag;
use sim_core::testkit::*;
use std::sync::{Arc, Mutex};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);

/// P's first main phase at a three-player table: no hands, libraries of Wastes
fn seat(key: &str) -> Game {
    let mut g = table(&[key, "yshtola", "cloud"]);
    g.active = Some(P);
    g.step = Step::Main1;
    g.round = 6;
    for q in [P, Q, R] {
        g.player_mut(q).hand.clear();
        fill(&mut g, q, 40);
    }
    g
}

/// q's library is n Wastes
fn fill(g: &mut Game, q: PlayerId, n: usize) {
    let w = card(g, "Wastes");
    g.player_mut(q).library = vec![w; n];
}

/// answers a question with the first choice holding one of its words (else the first choice), says yes to the rest, and
/// passes priority
struct Aim(Vec<&'static str>, Mutex<Vec<String>>);
impl Human for Aim {
    fn ask(&self, _: &Game, _: PlayerId, r: Request) -> Answer {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do": "pass"}));
        }
        let choices: Vec<String> = r.choices.iter().map(|c| c.to_string()).collect();
        self.1.lock().unwrap().push(format!("{}: {choices:?}", r.prompt));
        if choices.is_empty() {
            return Answer::Yes;
        }
        let hit = self.0.iter().find_map(|w| choices.iter().position(|c| c.contains(w)));
        Answer::Pick(hit.unwrap_or(0))
    }
    fn tell(&self, _: PlayerId, _: &'static str, _: &str) {}
}

fn person(g: &mut Game, words: &[&'static str]) {
    g.humans.add(P, Arc::new(Aim(words.to_vec(), Mutex::new(vec![]))));
}

/// what card c costs P with `more` generic and `syms` in the cost: the whole total through the increases, the reductions
/// and Trinisphere (CR 601.2f)
fn total(g: &Game, c: CardId, more: u32, syms: &str) -> usize {
    // (`cost_of_with` adds `more` to the printed generic part)
    let (gn, pips) = mana::cost_of_with(g, P, c, more as i32, &format!("{}{syms}", g.db.get(c).pips)).parts();
    gn as usize + pips.len()
}

/// the modifiers of a price: none, an increase, the minimum
const MODS: &[&str] = &["", "Thalia, Guardian of Thraben", "Trinisphere"];

// ------------------------------------------------------------------ D1: the whole price
/// a person's X spell is cast for the largest X the whole price can be paid for: with `n` mana it takes X, and no more
/// than n is taken
#[test]
fn a_persons_x_is_bounded_by_the_whole_price() {
    let mut wrong = vec![];
    for mine in ["", "Thalia, Guardian of Thraben", "Trinisphere", "Jet Medallion"] {
        for n in [3usize, 4, 6] {
            let mut g = seat("tergrid-mono-black-disruption");
            if !mine.is_empty() {
                perm(&mut g, P, mine);
            }
            let c = hand(&mut g, P, &["Damnable Pact"])[0];
            let x = (0..=n).rev().find(|&x| total(&g, c, x as u32, "") <= n);
            let Some(x) = x else { continue };
            person(&mut g, &["X = 9", "X = 8", "X = 7", "X = 6", "X = 5", "X = 4", "X = 3", "X = 2", "X = 1", "P0"]);
            // (the person targets themselves: the first player offered)
            g.player_mut(P).mana.add(Kind::B, n as u32);
            let lib = g.player(P).library.len();
            sim_core::human::human::cast(&mut g, P, c, "hand").unwrap();
            let drew = lib - g.player(P).library.len();
            if drew != x || !g.player(P).gy.contains(&c) {
                wrong.push(format!("{mine:?}, {n} mana: drew {drew}, X = {x} is payable"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// a kicker a person's spell asks for is part of the total: the least mana it is paid with is the whole price
#[test]
fn a_persons_kicker_is_part_of_the_total() {
    let mut wrong = vec![];
    for mine in ["", "Thalia, Guardian of Thraben", "Trinisphere", "Pearl Medallion"] {
        let mut base = seat("dack-fayden-white-stax");
        if !mine.is_empty() {
            perm(&mut base, P, mine);
        }
        let c = hand(&mut base, P, &["Orim's Chant"])[0];
        let right = total(&base, c, 0, "W");
        // the least mana for which the kicker is offered, and what is then left of it
        let kicked = (0..=8usize).find_map(|k| {
            let mut g = base.clone();
            let aim = Arc::new(Aim(vec!["kick it"], Mutex::new(vec![])));
            g.humans.add(P, aim.clone());
            g.player_mut(P).mana.add(Kind::W, k as u32);
            sim_core::human::human::cast(&mut g, P, c, "hand").unwrap();
            let asked = aim.1.lock().unwrap().iter().any(|q| q.contains("pay the kicker"));
            asked.then(|| (k, g.player(P).mana.total() as usize))
        });
        if kicked != Some((right, 0)) {
            wrong.push(format!("{mine:?}: (mana, left) {kicked:?}, costs {right}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Bloodchief's Thirst at a permanent of mana value over 2 is kicked: the AI and a person pay the total, once
#[test]
fn a_kicked_removal_spell_pays_the_total() {
    let mut wrong = vec![];
    for mine in ["", "Thalia, Guardian of Thraben", "Trinisphere", "Jet Medallion"] {
        for by_hand in [false, true] {
            let mut g = seat("tergrid-mono-black-disruption");
            if !mine.is_empty() {
                perm(&mut g, P, mine);
            }
            let m = perm(&mut g, Q, "Serra Angel");
            let c = hand(&mut g, P, &["Bloodchief's Thirst"])[0];
            let right = total(&g, c, 2, "B");
            let paid = if by_hand {
                (0..=10usize).find(|&k| {
                    let mut h = g.clone();
                    person(&mut h, &["Serra Angel"]);
                    h.player_mut(P).mana.add(Kind::B, k as u32);
                    sim_core::human::human::cast(&mut h, P, c, "hand").unwrap();
                    !h.perm(m).on_bf
                })
            } else {
                lands(&mut g, P, "Swamp", 10, false);
                brain::cast_removal(&mut g, P, c, &[m], 0, None).unwrap();
                let left = g.player(P).lands.iter().filter(|&&l| !g.perm(l).tapped).count();
                (!g.perm(m).on_bf).then_some(10 - left)
            };
            if paid != Some(right) {
                wrong.push(format!("{mine:?}, by hand {by_hand}: paid {paid:?}, costs {right}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// strive is in the total: a person's Twinflame at two creatures
#[test]
fn a_persons_strive_is_part_of_the_total() {
    for mine in MODS {
        let mut base = seat("krenko-mono-red-goblins");
        if !mine.is_empty() {
            perm(&mut base, P, mine);
        }
        token(&mut base, P, 1);
        token(&mut base, P, 2);
        let c = hand(&mut base, P, &["Twinflame"])[0];
        let right = total(&base, c, 2, "R");
        let creatures = |g: &Game| g.player(P).perms.iter().filter(|&&m| g.is_creature(m)).count();
        let had = creatures(&base);
        let paid = (0..=10usize).find(|&k| {
            let mut g = base.clone();
            g.humans.add(P, Arc::new(Both(Mutex::new(0))));
            g.player_mut(P).mana.add(Kind::R, k as u32);
            let _ = sim_core::human::cards::cast_from_hand(&mut g, P, c).unwrap();
            creatures(&g) == had + 2
        });
        assert_eq!(paid, Some(right), "{mine:?}");
    }
}

/// picks each of the first two things it is offered once, then is done
struct Both(Mutex<usize>);
impl Human for Both {
    fn ask(&self, _: &Game, _: PlayerId, r: Request) -> Answer {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do": "pass"}));
        }
        if r.choices.is_empty() {
            return Answer::Yes;
        }
        let mut n = self.0.lock().unwrap();
        *n += 1;
        if *n > 2 {
            return Answer::Pick(r.choices.len() - 1);
        }
        // (the two tokens: Thalia is offered first, and a copy of her dies to the legend rule)
        Answer::Pick(r.choices.iter().position(|c| c.starts_with("Token")).unwrap_or(0))
    }
    fn tell(&self, _: PlayerId, _: &'static str, _: &str) {}
}

// ------------------------------------------------------------------ D2: what a counterspell takes
fn on_stack(g: &mut Game, who: PlayerId, id: u32, name: &str) -> CardId {
    let c = card(g, name);
    g.stack.push(StackItem {
        id,
        controller: who,
        card: Some(c),
        ctx: Ctx::default(),
        zone: "hand",
        imp: 8.0,
        aff: vec![],
        generic: true,
        kind: StackKind::Spell,
        name: name.into(),
        passed: vec![],
        countered: false,
        countered_by: None,
    });
    c
}

/// is Q's spell offered to P's counterspell, to the person and to the AI's reading
fn takes(ctr: &str, spell: &str) -> bool {
    let mut g = seat("cloud");
    on_stack(&mut g, Q, 77, spell);
    // (held in hand, where a counterspell is offered from)
    let c = hand(&mut g, P, &[ctr])[0];
    let s = card(&g, spell);
    let person = !sim_core::human::human::counter_cands(&g, P, c).is_empty();
    let ai = stack::counter_ok(&g, c, s) && stack::counter_aim_card(&g, P, c, s);
    assert_eq!(person, ai, "{ctr} at {spell}: the person and the AI read it alike");
    ai
}

#[test]
fn a_counterspell_takes_only_the_kind_of_spell_its_text_names() {
    let mut wrong = vec![];
    for (ctr, spell, want) in [
        ("Dispel", "Brainstorm", true),
        ("Dispel", "Divination", false),
        ("Dispel", "Phyrexian Arena", false),
        ("Flusterstorm", "Brainstorm", true),
        ("Flusterstorm", "Divination", true),
        ("Flusterstorm", "Phyrexian Arena", false),
        ("Warping Wail", "Divination", true),
        ("Warping Wail", "Brainstorm", false),
        ("Warping Wail", "Phyrexian Arena", false),
        ("Swan Song", "Phyrexian Arena", true),
        ("Swan Song", "Courser of Kruphix", true),
        ("Swan Song", "Grave Titan", false),
        ("Precise Redaction", "Grave Titan", true),
        ("Precise Redaction", "Serra Angel", true),
        ("Precise Redaction", "Brainstorm", false),
        ("Precise Redaction", "Sol Ring", false),
        ("Hope-Ender Coatl", "Brainstorm", true),
        ("Spellstutter Sprite", "Brainstorm", true),
        ("Spellstutter Sprite", "Divination", false),
    ] {
        if takes(ctr, spell) != want {
            wrong.push(format!("{ctr} at {spell}: want {want}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// "an opponent controls" and "that targets a permanent you control": whose spell, and what it is aimed at
#[test]
fn a_counterspell_takes_only_the_spells_its_text_allows_by_controller_and_target() {
    for own in ["Sink into Stupor // Soporific Springs", "Hope-Ender Coatl"] {
        let mut g = seat("cloud");
        on_stack(&mut g, P, 77, "Divination");
        on_stack(&mut g, Q, 78, "Brainstorm");
        let c = card(&g, own);
        let at: Vec<u32> = sim_core::human::human::counter_cands(&g, P, c).iter().map(|x| x.id).collect();
        assert_eq!(at, [78], "{own}");
        let s = card(&g, "Divination");
        assert!(!stack::counter_aim_card(&g, P, c, s), "{own}: the AI, at its own spell");
    }
    let mut g = seat("cloud");
    let mine = perm(&mut g, P, "Sol Ring");
    let theirs = perm(&mut g, R, "Sol Ring");
    let c = card(&g, "Rebuff the Wicked");
    let s = card(&g, "Swords to Plowshares");
    for (at, want) in [(None, false), (Some(theirs), false), (Some(mine), true)] {
        g.stack.clear();
        on_stack(&mut g, Q, 77, "Swords to Plowshares");
        g.stack[0].ctx.target = at;
        assert_eq!(!sim_core::human::human::counter_cands(&g, P, c).is_empty(), want, "{at:?}");
        assert_eq!(stack::counter_aim_card(&g, P, c, s), want, "the AI, {at:?}");
    }
}

/// every card cast as a counterspell (`ctr`), against its text: it can be cast while a spell is on the stack, and those
/// that limit what they take are listed here with how they are held to it. A new one fails until it is read
#[test]
fn every_counterspell_that_limits_what_it_takes_is_listed() {
    /// the `ctr` kinds that carry their card's whole limit
    // (merged with the counterspell repairs: the limits this file once held by the card's name are `ctr` kinds now)
    const BY_TAG: &[&str] = &[
        "nc", "ise", "is", "mv4", "cre", "mv1", "cre2", "blue", "crleg", "mvx", "inst", "sor", "eis", "wb", "yours",
        "faeries", "opp",
    ];
    /// read by name: `counter_text_ok` and `counter_aim_ok`
    const BY_NAME: &[&str] = &[
        "Dispel",
        "Flusterstorm",
        "Warping Wail",
        "Precise Redaction",
        "Sink into Stupor // Soporific Springs",
        "Hope-Ender Coatl",
        "Rebuff the Wicked",
        "Spellstutter Sprite",
    ];
    /// "counter target spell" (or "spell or ability"), no limit
    const ANY: &[&str] = &[
        "Absorb",
        "Amazing Acrobatics",
        "Arcane Denial",
        "Archmage's Charm",
        "Bilbo's Gambit",
        "Brush Off",
        "Cancel",
        "Counterspell",
        "Cryptic Command",
        "Daze",
        "Deprive",
        "Desertion",
        "Disallow",
        "Dismiss",
        "Dissipate",
        "Ertai Resurrected",
        "Fatehold Charm",
        "Flare of Denial",
        "Force of Will",
        "Mana Drain",
        "Mana Leak",
        "Memory Lapse",
        "Mindbreak Trap",
        "Mystic Confluence",
        "Mystic Snake",
        "Neutralize",
        "Pact of Negation",
        "Perplex",
        "Phantom Interference",
        "Reprieve",
        "Rewind",
        "Statute of Denial",
        "Sudden Setback",
        "Tibalt's Trickery",
        "Undermine",
        "Wizard's Retort",
    ];
    let g = seat("cloud");
    let mut unread = vec![];
    for c in (0..g.db.len()).map(|i| CardId(i as u16)) {
        let d = g.db.get(c);
        let Some(kind) = d.tags.str(Tag::Ctr) else { continue };
        let name = &*d.name;
        let read = BY_NAME.contains(&name) || BY_TAG.contains(&kind) || (kind == "any" && ANY.contains(&name));
        let timing = d.instant || d.tag(Tag::Flash) || d.has_kw("flash");
        if !read || !timing {
            unread.push(format!("{name} ({kind}): read {read}, cast at instant speed {timing}"));
        }
    }
    assert!(unread.is_empty(), "{unread:#?}");
}

// ------------------------------------------------------------------ D11: a claimed kill is a kill
/// (power, toughness, keywords; "deathtouch" sets the flag)
type Body = (i32, i32, &'static [&'static str]);

fn body(g: &mut Game, p: PlayerId, (pow, tgh, kws): Body) -> PermId {
    let m = token(g, p, 1);
    let x = g.perm_mut(m);
    (x.pow, x.tgh) = (pow, tgh);
    x.sick = false;
    for &k in kws {
        match k {
            "deathtouch" => x.dt = true,
            _ => x.eot_kw.push(sim_core::sym::intern(k)),
        }
    }
    m
}

/// every way the blockers can block, one attacker each (one blocker for an attacker: what the engine's combat takes)
fn all_blocks(g: &Game, atk: &[PermId], blockers: &[PermId]) -> Vec<Vec<(PermId, PermId)>> {
    let Some((&b, rest)) = blockers.split_first() else { return vec![vec![]] };
    let mut out = vec![];
    for tail in all_blocks(g, atk, rest) {
        for &a in atk {
            if combat::can_block(g, b, a) && !tail.iter().any(|x| x.0 == a) {
                let mut with = tail.clone();
                with.push((a, b));
                out.push(with);
            }
        }
        out.push(tail);
    }
    out
}

/// small boards against the real combat: a kill the AI claims happens however the defender blocks, and with one
/// attacker every kill that happens is claimed
#[test]
fn a_claimed_kill_is_a_kill_however_the_blocks_fall() {
    const ATTACKERS: &[Body] = &[
        (1, 1, &[]),
        (3, 3, &["trample"]),
        (5, 2, &["trample"]),
        (4, 4, &[]),
        (3, 3, &["trample", "double strike"]),
        (6, 6, &["trample", "infect"]),
        (4, 1, &["trample", "first strike"]),
        (3, 3, &["trample", "first strike"]),
        (6, 1, &["trample"]),
        (2, 2, &["double strike"]),
    ];
    const BLOCKERS: &[Body] =
        &[(1, 1, &[]), (0, 4, &[]), (2, 2, &["first strike"]), (1, 1, &["deathtouch"]), (5, 5, &[]), (2, 5, &[])];
    let mut boards: Vec<(Vec<Body>, Vec<Body>)> = vec![];
    for (i, &a) in ATTACKERS.iter().enumerate() {
        for attackers in std::iter::once(vec![a]).chain(ATTACKERS[i..].iter().map(|&b| vec![a, b])) {
            boards.push((attackers.clone(), vec![]));
            for (j, &x) in BLOCKERS.iter().enumerate() {
                boards.push((attackers.clone(), vec![x]));
                for &y in &BLOCKERS[j..] {
                    boards.push((attackers.clone(), vec![x, y]));
                }
            }
        }
    }
    let base = seat("cloud");
    let (mut false_claims, mut missed, mut claimed) = (vec![], vec![], 0);
    for (attackers, blockers) in &boards {
        for life in [1, 2, 3, 4, 6, 9] {
            let mut g = base.clone();
            g.step = Step::Combat;
            g.player_mut(Q).life = life;
            let atk: Vec<PermId> = attackers.iter().map(|&x| body(&mut g, P, x)).collect();
            let blk: Vec<PermId> = blockers.iter().map(|&x| body(&mut g, Q, x)).collect();
            let claim = lethal::finishes_through(&g, P, Q, &atk, None);
            claimed += usize::from(claim);
            let kills = all_blocks(&g, &atk, &blk).into_iter().all(|assign| {
                let mut h = g.clone();
                combat::resolve_blocks(&mut h, P, atk.clone(), Q, assign, &mut 0).unwrap();
                life::check_state(&mut h).unwrap();
                !h.player(Q).alive
            });
            if claim && !kills {
                false_claims.push(format!("{attackers:?} into {blockers:?} at {life}"));
            }
            if !claim && kills && attackers.len() == 1 {
                missed.push(format!("{attackers:?} into {blockers:?} at {life}"));
            }
        }
    }
    assert!(claimed > 500, "{claimed}");
    assert!(
        false_claims.is_empty(),
        "{} false: {:#?}",
        false_claims.len(),
        &false_claims[..false_claims.len().min(12)]
    );
    assert!(missed.is_empty(), "{} missed: {:#?}", missed.len(), &missed[..missed.len().min(12)]);
}

// ------------------------------------------------------------------ D3, D4, D9: what the reserve counts
/// the bound behind `may_draw`'s shortcut: with every nonland permanent of a deck on the battlefield at once (far more
/// than a game holds), a library that holds just the forced draws up to p's next main phase is not taken to be safe for
/// one card more (the opponents' end steps return what was exiled until then, so a whole deck's board draws more than
/// `SMALL_LIBRARY`: such a board is sized by its permanents)
#[test]
fn a_whole_decks_exact_reserve_allows_an_extra_draw_only_when_empty_is_safe() {
    let mut worst = (0, "");
    let mut over = vec![];
    for d in decks() {
        let mut g = seat("cloud");
        let mut seen = std::collections::BTreeSet::new();
        for n in &d.cards {
            let c = card(&g, n);
            if g.db.get(c).perm && !g.db.get(c).land && seen.insert(n) {
                perm(&mut g, P, n);
            }
        }
        let kept = guards::library_reserve(&g, P);
        if kept >= worst.0 {
            worst = (kept, &d.key);
        }
        let c = card(&g, "Wastes");
        g.player_mut(P).library = vec![c; kept];
        if guards::may_draw(&g, P, 1) == guards::empty_is_loss(&g, P) {
            over.push(format!("{}: {kept}", d.key));
        }
    }
    eprintln!("the most forced draws on a whole deck's board: {} ({})", worst.0, worst.1);
    assert!(over.is_empty(), "{over:#?}");
}

// ------------------------------------------------------------------ D6: the last life
/// no land takes the AI's last life: not as it is played (shock lands, fetch lands) and not in paying with it
#[test]
fn no_land_takes_the_ais_last_life() {
    let db = db();
    let base = seat("arzakon_retired");
    let (mut played, mut paid) = (vec![], vec![]);
    for c in (0..db.len()).map(|i| CardId(i as u16)).filter(|&c| db.get(c).land) {
        let name = &*db.get(c).name;
        let mut g = base.clone();
        g.player_mut(P).life = 1;
        g.player_mut(P).hand = vec![c];
        turn::play_land(&mut g, P).unwrap();
        life::check_state(&mut g).unwrap();
        if !g.player(P).alive || g.player(P).life < 1 {
            played.push(name.to_string());
        }
        let mut g = base.clone();
        g.player_mut(P).life = 1;
        perm(&mut g, P, name);
        for (n, sym) in [(1, ""), (2, ""), (0, "W"), (0, "U"), (0, "B"), (0, "R"), (0, "G"), (0, "C")] {
            let mut h = g.clone();
            mana::pay(&mut h, P, n, sym, false).unwrap();
            if h.player(P).life < 1 {
                paid.push(format!("{name}: {{{n}}}{sym}"));
                break;
            }
        }
    }
    assert!(played.is_empty() && paid.is_empty(), "as played: {played:#?}\nin paying: {paid:#?}");
}

// ------------------------------------------------------------------ D7: doubled punishers
/// the AI's own wipe never kills it, whatever doubles the death triggers or the life they take
#[test]
fn a_wipe_never_kills_its_caster_through_stacked_doublers() {
    let doublers = [
        "Teysa Karlov",
        "Drivnod, Carnage Dominus",
        "Delney, Streetwise Lookout",
        "Roaming Throne",
        "Bloodletter of Aclazotz",
    ];
    let mut died = vec![];
    for punisher in ["Zulaport Cutthroat", "Blood Artist", "Bastion of Remembrance"] {
        for a in 0..doublers.len() {
            for b in a + 1..doublers.len() {
                for life in (1..=60).step_by(3) {
                    let mut g = seat("noctis");
                    lands(&mut g, P, "Swamp", 8, false);
                    for _ in 0..8 {
                        token(&mut g, Q, 3);
                    }
                    for n in [doublers[a], doublers[b], punisher] {
                        perm(&mut g, Q, n);
                    }
                    g.player_mut(P).life = life;
                    hand(&mut g, P, &["Damnation"]);
                    let opts = brain::main_options(&mut g, P, false).unwrap();
                    if let Some(o) = opts.iter().find(|o| o.act.is_some() && o.label.contains("Damnation")) {
                        act::perform(&mut g, P, o.act.as_ref().unwrap()).unwrap();
                        life::check_state(&mut g).unwrap();
                    }
                    if !g.player(P).alive {
                        died.push(format!("{punisher}, {} and {} at {life}", doublers[a], doublers[b]));
                    }
                }
            }
        }
    }
    assert!(died.is_empty(), "{} deaths: {:#?}", died.len(), &died[..died.len().min(20)]);
}

// ------------------------------------------------------------------ D8: the Demon's target
/// "target player draws a card and loses 1 life": someone is always the target; the AI takes itself while it can
/// afford it, an opponent when it can't, and the opponent it kills
#[test]
fn bloodgift_demon_picks_the_target_that_is_best_for_the_ai() {
    let upkeep = |life: i32, mine: usize, q_life: i32, r_cards: usize| {
        let mut g = seat("tergrid-mono-black-disruption");
        perm(&mut g, P, "Bloodgift Demon");
        g.player_mut(P).life = life;
        fill(&mut g, P, mine);
        g.player_mut(Q).life = q_life;
        fill(&mut g, R, r_cards);
        turn::step_start(&mut g, P).unwrap();
        life::check_state(&mut g).unwrap();
        // (the draw step takes one of P's)
        (40usize.min(mine).saturating_sub(g.player(P).library.len()), g.player(Q).clone(), g.player(R).clone())
    };
    let (mine, q, r) = upkeep(30, 40, 30, 40);
    assert_eq!((mine, q.life, r.life), (2, 30, 40), "itself");
    let (mine, q, r) = upkeep(5, 40, 20, 40);
    assert_eq!((mine, q.life, r.life), (1, 19, 40), "an opponent, at low life: the one with least");
    let (_, q, _) = upkeep(30, 40, 1, 40);
    assert!(!q.alive, "the opponent it kills");
    let (mine, _, r) = upkeep(30, 40, 30, 0);
    assert!(!r.alive, "the opponent with no card to draw");
    assert_eq!(mine, 1);
}

// ------------------------------------------------------------------ Q2: what a lock judges, and when
/// Lavinia is asked before a spell is paid: a free spell paid in mana is cast although the payment leaves none
#[test]
fn lavinia_is_asked_before_the_payment() {
    let mut g = seat("cloud");
    perm(&mut g, Q, "Lavinia, Azorius Renegade");
    lands(&mut g, P, "Island", 5, false);
    on_stack(&mut g, Q, 77, "Divination");
    let c = hand(&mut g, P, &["Force of Will"])[0];
    let ctx = Ctx { counter: Some(77), ..Ctx::default() };
    let pay = |h: &mut Game| sim_core::testkit::parts::pay_spell(h, P, c, 3, "UU", false);
    let got = cast::cast_held(&mut g, P, c, "hand", "hand", ctx, pay).unwrap();
    assert!(got.was_cast(), "{:?}", g.log);
    assert!(g.player(P).gy.contains(&c));
    // with its mana out of reach it is not cast for nothing past Lavinia
    let c = hand(&mut g, P, &["Force of Will"])[0];
    assert!(!cast::cast_allowed(&g, P, c, "hand"));
}

/// a lock judges the half that is cast, before it is paid: Void Winnower lets Invert (1) through and stops Invent (6),
/// and Lavinia at two lands lets Invert through although the whole card's mana value is 7
#[test]
fn a_lock_judges_the_half_of_a_split_card() {
    const CARD: &str = "Invert // Invent";
    for (lock, lands_n) in [("Void Winnower", 6), ("Lavinia, Azorius Renegade", 2)] {
        for half in ["Invert (", "Invent ("] {
            let mut g = seat("cloud");
            perm(&mut g, Q, lock);
            lands(&mut g, P, "Island", lands_n - 1, false);
            lands(&mut g, P, "Mountain", 1, false);
            perm(&mut g, Q, "Grave Titan");
            let c = hand(&mut g, P, &[CARD])[0];
            g.player_mut(P).mana.add(Kind::U, lands_n as u32);
            g.player_mut(P).mana.add(Kind::R, 1);
            let before = g.player(P).mana.total();
            person(&mut g, &[half]);
            let why = sim_core::human::human::cast(&mut g, P, c, "hand").unwrap();
            if half == "Invert (" {
                assert!(why.is_none() && g.player(P).gy.contains(&c), "{lock}: {why:?}");
            } else if lock == "Void Winnower" {
                assert!(why.is_some(), "{lock}");
                assert!(g.player(P).hand.contains(&c));
                assert_eq!(g.player(P).mana.total(), before, "nothing paid");
            }
        }
    }
}

/// the modes of a spell are carried out in the printed order, however they were chosen (CR 608.2c): Rankle's Prank
/// asks for the discards before the sacrifices, although the sacrifices are chosen first
#[test]
fn the_chosen_modes_resolve_in_printed_order() {
    let mut g = seat("tergrid-mono-black-disruption");
    for _ in 0..3 {
        token(&mut g, P, 1);
    }
    hand(&mut g, P, &["Wastes", "Swamp", "Island"]);
    let c = hand(&mut g, P, &["Rankle's Prank"])[0];
    let asked = Arc::new(Aim(vec!["sacrifice", "discard"], Mutex::new(vec![])));
    g.humans.add(P, asked.clone());
    g.player_mut(P).mana.add(Kind::B, 4);
    let why = sim_core::human::human::cast(&mut g, P, c, "hand").unwrap();
    assert!(why.is_none() && g.player(P).gy.contains(&c), "{why:?}");
    let asked = asked.1.lock().unwrap();
    let at = |word: &str| asked.iter().skip(2).position(|l| l.to_lowercase().contains(word));
    let (discard, sacrifice) = (at("discard"), at("sacrifice"));
    assert!(discard.is_some() && sacrifice.is_some() && discard < sacrifice, "{asked:#?}");
}

// ------------------------------------------------------------------ drawing out on a crowded board
/// past the look-ahead's board limit the offered plays are not all tried, but the one taken still is: the AI does not
/// cast what would draw it out (Elemental Bond draws for a creature of power 3 with no choice), and does cast it with a
/// card left to draw
#[test]
fn a_crowded_board_does_not_let_a_play_draw_the_ai_out() {
    for (tokens, cards) in [(10, 0), (160, 0), (160, 5)] {
        let mut g = seat("cloud");
        for _ in 0..tokens {
            token(&mut g, Q, 1);
        }
        perm(&mut g, P, "Elemental Bond");
        lands(&mut g, P, "Swamp", 6, false);
        fill(&mut g, P, cards);
        let c = hand(&mut g, P, &["Grave Titan"])[0];
        assert_eq!(guards::crowded(&g), tokens > 150);
        brain::main(&mut g, P, false).unwrap();
        life::check_state(&mut g).unwrap();
        assert!(g.player(P).alive, "{tokens} tokens, {cards} cards: {:?}", g.log);
        assert_eq!(g.player(P).hand.contains(&c), cards == 0, "{tokens} tokens, {cards} cards");
    }
}
