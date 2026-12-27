//! Independent review of the seventh repair round of the card choices (f7a4caf21..b2032b789). Oracle source:
//! code/data/scryfall_cache.json. An open defect is ignored only after its assertion was seen to fail.

use sim_core::ai::{act, brain};
use sim_core::control::{Answer, Request};
use sim_core::engine::mana;
use sim_core::engine::reserve::{self, Later};
use sim_core::engine::zones;
use sim_core::human::script::ScriptHuman;
use sim_core::human::{human, legal};
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::impls::combos;
use sim_core::state::{Game, Step};
use sim_core::testkit::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const SISAY: &str = "sisay-legends-toolbox";
const KRAUM: &str = "kraum-tymna-blue-breach-midrange";
const DACK: &str = "dack-fayden-white-stax";
const TEYSA: &str = "teysa-orzhov-aristocrats";

fn board(deck: &str) -> Game {
    let mut g = table_with(&[deck, SISAY, KRAUM], 1, 40);
    for p in &mut g.players {
        p.hand.clear();
    }
    g.active = Some(P);
    g.step = Step::Main1;
    g
}

fn ready_perm(g: &mut Game, p: PlayerId, name: &str) -> PermId {
    let m = perm(g, p, name);
    g.perm_mut(m).sick = false;
    m
}

fn scion(g: &mut Game) {
    let spec = zones::Tokens { sick: false, types: vec!["eldrazi", "scion"], ..zones::Tokens::new(1, 1) };
    zones::make_tokens(g, P, spec).unwrap();
}

fn has(g: &Game, p: PlayerId, name: &str) -> bool {
    g.player(p).perms.iter().any(|&m| g.perm(m).name == name)
}

/// each main-phase play of the AI with `name` in its label, played on a copy of the game
fn plays(g: &mut Game, name: &str) -> Vec<(String, Game)> {
    let opts = brain::main_options(g, P, false).unwrap();
    let mut out = vec![];
    for o in opts.iter().filter(|o| o.label.starts_with(name)) {
        let mut t = g.clone();
        if act::perform(&mut t, P, o.act.as_ref().unwrap()).unwrap() {
            out.push((o.label.clone(), t));
        }
    }
    out
}

/// a person who answers with `f` (None: the first choice)
fn person(g: &mut Game, f: impl Fn(&Request) -> Option<Answer> + Send + Sync + 'static) -> Arc<ScriptHuman> {
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do":"pass"}));
        }
        f(r).unwrap_or(if r.choices.is_empty() { Answer::Yes } else { Answer::Pick(0) })
    }));
    g.humans.add(P, h.clone());
    h
}

fn full_pool(g: &mut Game) {
    for k in "WUBRGC".chars() {
        g.player_mut(P).pool.add(k, 10);
    }
}

// ------------------------------------------------------------------ March of Otherworldly Light
/// "Exile target artifact, creature, or enchantment with mana value X or less": {W} alone (X = 0) exiles no Grave Titan
#[test]
#[ignore = "open: the AI's March exiles a creature of any mana value for {W} (its X is never chosen or paid)"]
fn march_exiles_only_what_its_x_covers() {
    let mut bad = vec![];
    for (plains, foe, may) in [(1, "Grave Titan", false), (3, "Grave Titan", false), (7, "Grave Titan", true)] {
        let mut g = board(DACK);
        lands(&mut g, P, "Plains", plains, false);
        ready_perm(&mut g, Q, foe);
        hand(&mut g, P, &["March of Otherworldly Light"]);
        for (label, t) in plays(&mut g, "March") {
            let paid = t.player(P).lands.iter().filter(|&&m| t.perm(m).tapped).count();
            if !has(&t, Q, foe) && (!may || paid < 7) {
                bad.push(format!("{plains} Plains: {label} exiled {foe} for {paid} mana"));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// the same for a person: X = 0 is a legal choice only with a target of mana value 0
#[test]
#[ignore = "open: a person aims March at a Grave Titan, chooses X = 0 and exiles it for {W}"]
fn a_persons_march_exiles_only_what_its_x_covers() {
    let mut g = board(DACK);
    ready_perm(&mut g, Q, "Grave Titan");
    let c = hand(&mut g, P, &["March of Otherworldly Light"])[0];
    person(&mut g, |_| None);
    g.player_mut(P).pool.add('W', 1);
    human::cast(&mut g, P, c, "hand").unwrap();
    assert!(has(&g, Q, "Grave Titan"), "exiled for {{W}}");
}

/// a spell that needs a target is not cast without one (CR 601.2c)
#[test]
#[ignore = "open: with no creature in play the AI casts March into nothing"]
fn march_is_not_cast_without_a_target() {
    let mut g = board(DACK);
    lands(&mut g, P, "Plains", 1, false);
    ready_perm(&mut g, Q, "The One Ring"); // mana value 4: no target for X = 0 either
    hand(&mut g, P, &["March of Otherworldly Light"]);
    let cast: Vec<String> = plays(&mut g, "March").into_iter().map(|x| x.0).collect();
    assert!(cast.is_empty(), "{cast:?}");
}

// ------------------------------------------------------------------ a sacrifice that goes unpaid
/// the plays of `name` that took something from Q and left all of P's `n` permanents and cards in place
fn unpaid(g: &mut Game, name: &str) -> Vec<String> {
    let own = |g: &Game| (g.player(P).perms.len(), g.player(P).hand.len(), g.player(P).treasures);
    let (perms, cards, tr) = own(g);
    let plays = plays(g, name);
    assert!(!plays.is_empty(), "{name} is not offered");
    plays.into_iter().filter(|(_, t)| own(t) == (perms, cards - 1, tr)).map(|x| x.0).collect()
}

/// "As an additional cost to cast this spell, sacrifice a nonland permanent."
#[test]
#[ignore = "open: `brain::cast_removal` never pays an additional cost: the aimed Rite of Oblivion sacrifices nothing"]
fn an_aimed_rite_of_oblivion_sacrifices() {
    let mut g = board(TEYSA);
    lands(&mut g, P, "Scrubland", 2, false);
    ready_perm(&mut g, P, "Sol Ring");
    ready_perm(&mut g, Q, "Grave Titan");
    hand(&mut g, P, &["Rite of Oblivion"]);
    let bad = unpaid(&mut g, "Rite of Oblivion");
    assert!(bad.is_empty(), "cast with no sacrifice: {bad:?}");
}

/// "sacrifice a creature or discard a card"
#[test]
#[ignore = "open, older than this round: the aimed Bone Shards pays no additional cost"]
fn an_aimed_bone_shards_pays_its_additional_cost() {
    let mut g = board("mikaeus");
    lands(&mut g, P, "Swamp", 1, false);
    ready_perm(&mut g, P, "Memnite");
    ready_perm(&mut g, Q, "Grave Titan");
    hand(&mut g, P, &["Bone Shards", "Swamp"]);
    let bad = unpaid(&mut g, "Bone Shards");
    assert!(bad.is_empty(), "cast for nothing more than {{B}}: {bad:?}");
}

/// "As an additional cost to cast this spell, return a land you control to its owner's hand."
#[test]
#[ignore = "open, older than this round: the AI's counterspells never pay an additional cost, so Deprive returns no land"]
fn the_ais_deprive_returns_a_land() {
    for seed in 0..12 {
        let mut g = board("tatyova-simic-landfall");
        g.rng = sim_core::rng::Rng::from_u64(seed);
        lands(&mut g, P, "Island", 2, false);
        hand(&mut g, P, &["Deprive"]);
        let h = Arc::new(ScriptHuman::from_fn(|r: &Request| {
            if r.kind == "priority" { Answer::Action(serde_json::json!({"do":"pass"})) } else { Answer::Pick(0) }
        }));
        g.humans.add(Q, h);
        for k in "WUBRGC".chars() {
            g.player_mut(Q).pool.add(k, 10);
        }
        g.active = Some(Q);
        let c = hand(&mut g, Q, &["Avenger of Zendikar"])[0];
        human::cast(&mut g, Q, c, "hand").unwrap();
        if g.player(P).gy.is_empty() {
            continue; // not countered on this seed
        }
        assert_eq!((g.player(P).lands.len(), g.player(P).hand.len()), (1, 1), "(lands, cards) after Deprive");
        return;
    }
    panic!("the AI never casts Deprive");
}

// ------------------------------------------------------------------ lines lost under a tax
fn is_ready(g: &Game, line: &str) -> bool {
    combos::ready_to_go(g, P, combos::combo_index(line).unwrap())
}

/// Gravecrawler {B} and a tax of {1}: Phyrexian Altar makes the {B}; the creature that died leaves a Scion (Pawn of
/// Ulamog, Sifter of Skulls), and the Scion is the {1}
#[test]
#[ignore = "open: `loop_tax`'s spare counts Pitiless Plunderer's Treasure and not Pawn of Ulamog's or Sifter's Scion"]
fn gravecrawler_pays_a_tax_with_the_scion_it_leaves() {
    let mut bad = vec![];
    for (extra, tax) in
        [("Pitiless Plunderer", true), ("Pawn of Ulamog", false), ("Pawn of Ulamog", true), ("Sifter of Skulls", true)]
    {
        for deck in [TEYSA, "mikaeus"] {
            let mut g = board(deck);
            for n in ["Gravecrawler", "Phyrexian Altar", "Butcher Ghoul", "Blood Artist", extra] {
                ready_perm(&mut g, P, n);
            }
            if tax {
                perm(&mut g, Q, "Sphere of Resistance");
            }
            if !is_ready(&g, "Gravecrawler + Phyrexian Altar") {
                bad.push(format!("{deck}, {extra}, taxed {tax}"));
            }
        }
    }
    assert!(bad.is_empty(), "refused: {bad:?}");
}

/// Ghostly Flicker {2}{U} and a tax of {1}: Peregrine Drake untaps three Islands and an Azorius Chancery, five mana, one
/// more than the round costs
#[test]
#[ignore = "open: the flicker loop's spare counts lands, not their mana"]
fn a_flicker_loop_with_a_bounce_land_pays_a_tax() {
    let board_of = |lands_: &[&str], tax: bool| {
        let mut g = board("brago-azorius-blink-control");
        for n in ["Peregrine Drake", "Archaeomancer", "Agent of Treachery"] {
            ready_perm(&mut g, P, n);
        }
        for l in lands_ {
            lands(&mut g, P, l, 1, false);
        }
        hand(&mut g, P, &["Ghostly Flicker"]);
        if tax {
            perm(&mut g, Q, "Sphere of Resistance");
        }
        is_ready(&g, "Peregrine Drake + Archaeomancer + Ghostly Flicker")
    };
    assert!(board_of(&["Island"; 4], false));
    assert!(board_of(&["Island"; 5], true), "five mana from five lands");
    assert!(board_of(&["Island", "Island", "Island", "Azorius Chancery"], true), "five mana from four lands");
}

/// a person with the mana of the loop in the pool may start it beside any tax or lock that leaves it payable
#[test]
#[ignore = "open: `runs_through` plays the trial without the person, so the mana in the person's pool is not seen"]
fn a_person_may_start_a_loop_beside_a_tax() {
    let mut bad = vec![];
    for (line, pieces) in [
        ("Astral Dragon + Cursed Mirror", vec!["Cursed Mirror"]),
        ("Miirym + Astral Dragon + Doubling Season", vec!["Miirym, Sentinel Wyrm", "Doubling Season"]),
    ] {
        for (who, hook) in [
            (P, ""),
            (P, "Urza's Incubator"),
            (Q, "Thalia, Guardian of Thraben"),
            (Q, "Damping Sphere"),
            (Q, "Drannith Magistrate"),
        ] {
            for a_person in [false, true] {
                let mut g = board("miirym-temur-dragons");
                for n in &pieces {
                    ready_perm(&mut g, P, n);
                }
                hand(&mut g, P, &["Astral Dragon"]);
                if !hook.is_empty() {
                    perm(&mut g, who, hook);
                }
                if a_person {
                    person(&mut g, |_| None);
                    full_pool(&mut g);
                } else {
                    lands(&mut g, P, "Command Tower", 12, false);
                }
                if !is_ready(&g, line) {
                    bad.push(format!("{line}, {hook:?}, a person {a_person}"));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Bolas's Citadel shows its controller the top card at any time: Sensei's Divining Top there is no hidden card. A lock
/// that stops nobody on this turn (Grand Abolisher on an opponent's side) takes nothing from the line
#[test]
#[ignore = "open: `runs_through` shuffles the known top card away, so the line is refused beside any cost or cast hook"]
fn a_line_with_a_known_top_card_is_offered_beside_a_lock() {
    let mut bad = vec![];
    for deck in ["prosper-rakdos-exile-treasure", "mikaeus"] {
        for (who, hook) in [(Q, ""), (Q, "Grand Abolisher"), (P, "Jet Medallion"), (P, "Urza's Incubator")] {
            let mut g = board(deck);
            for n in ["Bolas's Citadel", "Aetherflux Reservoir"] {
                ready_perm(&mut g, P, n);
            }
            let top = card(&g, "Sensei's Divining Top");
            g.player_mut(P).library.retain(|&c| c != top);
            g.player_mut(P).library.push(top);
            if !hook.is_empty() {
                perm(&mut g, who, hook);
            }
            if !is_ready(&g, "Bolas's Citadel + Sensei's Divining Top") {
                bad.push(format!("{deck}, {hook:?}"));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// Adeline, Resplendent Cathar makes "1/1 white Human creature tokens": two of them and a Plains pay the {W}{W}{W} of
/// Hour of Reckoning (convoke, CR 702.51a), four Swamps the rest
#[test]
#[ignore = "open: convoke reads a token's colour now and Adeline's tokens (Tag::Tokatk, Tokx, Mktok) have none recorded"]
fn white_tokens_convoke_white_mana() {
    let mut g = board("zurgo-mardu-surge");
    let a = ready_perm(&mut g, P, "Adeline, Resplendent Cathar");
    sim_core::engine::combat::attack_triggers(&mut g, P, &[a], Q).unwrap();
    for m in g.player(P).perms.clone() {
        g.perm_mut(m).tapped = m == a;
    }
    assert_eq!(g.player(P).perms.iter().filter(|&&m| g.perm(m).token).count(), 2, "one Human for each opponent");
    lands(&mut g, P, "Plains", 1, false);
    lands(&mut g, P, "Swamp", 4, false);
    for q in 1..3 {
        for _ in 0..2 {
            perm(&mut g, PlayerId(q), "Grave Titan");
        }
    }
    hand(&mut g, P, &["Hour of Reckoning"]);
    let opts = sim_core::ai::brain::main_options(&mut g, P, false).unwrap();
    assert!(opts.iter().any(|o| o.label.contains("Hour of Reckoning")), "not offered");
}

// ------------------------------------------------------------------ the payment search
fn cost(g: &Game, spell: &str, generic: u32, pips: &str) -> Later {
    let card = (!spell.is_empty()).then(|| card(g, spell));
    Later::Cost { card, generic, pips: pips.into(), convoke: spell == "Chord of Calling" }
}

fn put(g: &mut Game, name: &str) {
    match name {
        "Treasure" => g.player_mut(P).treasures += 1,
        "Scion" => scion(g),
        _ => {
            let c = card(g, name);
            if g.db.get(c).land {
                g.add_land(P, c, false);
            } else {
                ready_perm(g, P, name);
            }
        }
    }
}

type Plan<'a> = (&'a [&'a str], &'a [(&'a str, u32, &'a str)]);

/// the plans of `cases` that are refused, or that are taken up and not paid to their end
fn not_paid(cases: &[Plan]) -> Vec<String> {
    let mut bad = vec![];
    for (on, parts) in cases {
        let mut g = board(KRAUM);
        g.player_mut(P).ident = sim_core::cards::Colors::from_letters("WUBRG");
        for n in *on {
            put(&mut g, n);
        }
        let parts: Vec<Later> = parts.iter().map(|&(s, n, x)| cost(&g, s, n, x)).collect();
        if !reserve::payable(&g, P, &parts) {
            bad.push(format!("refused: {on:?}, {parts:?}"));
            continue;
        }
        for k in 0..parts.len() {
            if !reserve::pay_part(&mut g, P, &parts[k], &parts[k + 1..]).unwrap().ok() {
                bad.push(format!("part {k} of a payable plan is not paid: {on:?}, {parts:?}"));
                break;
            }
        }
    }
    bad
}

/// Goldspan Dragon: a Treasure makes two mana of one colour. {B}{B}, then {W} for a convoke spell, then {1}: one Treasure for
/// {B}{B}, one for {W}{W}. Each was paid on f7a4caf21
#[test]
#[ignore = "open: a plan with a convoke spell and a source of two or three of one colour is refused"]
fn a_doubled_treasure_pays_a_plan_with_a_convoke_spell() {
    let bad = not_paid(&[
        (&["Goldspan Dragon", "Treasure", "Treasure"], &[("", 0, "BB"), ("Chord of Calling", 0, "W"), ("", 1, "")]),
        (
            &["Goldspan Dragon", "Treasure", "Treasure", "Scion"],
            &[("Llanowar Elves", 1, "B"), ("", 2, ""), ("Chord of Calling", 0, "U")],
        ),
        (&["Goldspan Dragon", "Treasure", "Treasure", "Scion"], &[("Chord of Calling", 2, "UB"), ("", 2, "")]),
    ]);
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// {C} and {R}, then {R} and {B}: Fetid Heath taps for {C} by itself, the Cities make the {R}s and the Swamp the {B}
#[test]
#[ignore = "open, older than this round: a filter land's own {C} is not seen while a land can feed it"]
fn a_filter_land_pays_a_colourless_symbol() {
    let bad = not_paid(&[
        (
            &["Fetid Heath", "Plains", "Swamp", "City of Brass", "City of Brass"],
            &[("Captain Sisay", 0, "CR"), ("Captain Sisay", 0, "RB")],
        ),
        (&["Rugged Prairie", "Mountain", "Plains"], &[("Brainstorm", 0, "C")]),
    ]);
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Cavern of Souls, Delighted Halfling and Plaza of Heroes make coloured mana for some spells only: a plan taken up is
/// paid to its end, or refused before its first payment
#[test]
#[ignore = "open: a plan is found payable, its first part is paid, and the next one is not"]
fn a_plan_with_mana_for_legends_is_paid_to_its_end() {
    let bad: Vec<String> = not_paid(&[
        (&["Cavern of Souls", "Llanowar Elves", "Island", "Mountain"], &[("Captain Sisay", 1, "G"), ("", 0, "UC")]),
        (&["Cavern of Souls", "Circle of Dreams Druid"], &[("Captain Sisay", 0, "C"), ("", 1, "")]),
        (
            &["Delighted Halfling", "Forest", "Azorius Chancery", "Plains"],
            &[("", 2, "W"), ("Captain Sisay", 1, ""), ("", 0, "G")],
        ),
    ])
    .into_iter()
    .filter(|x| x.starts_with("part"))
    .collect();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// a creature tapped for convoke is tapped as the cost is paid, after every mana ability (CR 601.2g-h, 702.51a): the Scion
/// that was sacrificed for {C} is not there to convoke the same spell
#[test]
#[ignore = "open, older than this round: a Scion both convokes a spell and is sacrificed for its mana"]
fn a_scion_does_not_convoke_and_make_mana_for_one_spell() {
    let mut g = board(SISAY);
    scion(&mut g);
    lands(&mut g, P, "Forest", 3, false);
    let c = hand(&mut g, P, &["Chord of Calling"])[0];
    let pays = |x| mana::can_pay_spell(&g, P, c, &mana::cost_of_x(&g, P, c, x), true);
    assert!(pays(1), "three Forests and the Scion");
    assert!(!pays(2), "{{2}}{{G}}{{G}}{{G}} from three Forests and one Scion");
}

// ------------------------------------------------------------------ buyback
/// a spell that is countered does not resolve: it goes to the graveyard, its buyback paid or not (CR 702.27a)
#[test]
fn a_countered_buyback_spell_goes_to_the_graveyard() {
    for (name, deck) in [("Constant Mists", "lord-windgrace-jund-lands"), ("Corpse Dance", "mikaeus")] {
        for counter in [false, true] {
            let mut g = board(deck);
            lands(&mut g, P, "Forest", 5, false);
            let titan = card(&g, "Grave Titan");
            g.player_mut(P).gy.push(titan);
            if counter {
                // "Whenever an opponent casts their first artifact, instant, or sorcery spell each turn, counter that spell"
                ready_perm(&mut g, Q, "Jin-Gitaxias, Progress Tyrant");
            }
            let c = hand(&mut g, P, &[name])[0];
            let h = person(&mut g, |r| r.prompt.contains("buyback").then_some(Answer::Pick(1)));
            full_pool(&mut g);
            assert_eq!(human::cast(&mut g, P, c, "hand").unwrap(), None);
            assert!(h.asked().iter().any(|r| r.prompt.contains("buyback")));
            let at = (g.player(P).hand.contains(&c), g.player(P).gy.contains(&c));
            assert_eq!(at, (!counter, counter), "{name}, countered {counter}: (hand, graveyard)");
        }
    }
}

// ------------------------------------------------------------------ a person who backs out
type Has = (u32, i32, usize, usize, u32, usize, usize, usize);
fn owns(g: &Game) -> Has {
    let p = g.player(P);
    let up = p.lands.iter().chain(&p.perms).filter(|&&m| !g.perm(m).tapped).count();
    let on = p.lands.len() + p.perms.len();
    (p.pool.total(), p.life, p.hand.len(), on, p.treasures, p.exile.len(), p.gy.len(), up)
}

/// every spell of every deck, cast by a person from the hand, from the graveyard through Underworld Breach and from the
/// library through Bolas's Citadel, with and without a tax, backing out of each question in turn
fn backs_out(zone: &'static str, on: &[&str]) -> (usize, Vec<String>) {
    let base = {
        let mut g = board("arzakon");
        for n in ["Command Tower", "Forest", "Swamp", "Island", "Mountain", "Plains"] {
            lands(&mut g, P, n, 2, false);
        }
        for n in ["Llanowar Elves", "Memnite", "Sol Ring", "Captain Sisay", "Rhystic Study"] {
            ready_perm(&mut g, P, n);
        }
        g.player_mut(P).treasures = 2;
        for n in ["Grave Titan", "Sol Ring", "Rhystic Study", "Llanowar Elves"] {
            ready_perm(&mut g, Q, n);
        }
        for n in on {
            ready_perm(&mut g, P, n);
        }
        hand(&mut g, P, &["Swords to Plowshares", "Grave Titan", "Forest", "Brainstorm", "Lightning Bolt"]);
        for n in ["Grave Titan", "Brainstorm", "Sol Ring", "Forest", "Llanowar Elves"] {
            let x = card(&g, n);
            g.player_mut(P).gy.push(x);
        }
        full_pool(&mut g);
        g
    };
    let db = base.db.clone();
    let ids: Vec<CardId> = (0..db.len()).map(|i| CardId(i as _)).filter(|&c| !db.get(c).land).collect();
    let (mut backed, mut bad) = (0usize, vec![]);
    for c in ids {
        for stop in 0..8 {
            let mut g = base.clone();
            match zone {
                "hand" => g.player_mut(P).hand.push(c),
                "gy" => g.player_mut(P).gy.push(c),
                _ => g.player_mut(P).library.push(c),
            }
            let why = match zone {
                "hand" => legal::check_cast(&mut g, P, c, zone),
                "gy" => legal::check_cast_gy(&g, P, c),
                _ => {
                    // what Bolas's Citadel's own action refuses (`human::cards`)
                    use sim_core::tag::Tag;
                    let no =
                        [Tag::Ctr, Tag::X, Tag::Tokx, Tag::Xtutor, Tag::Xdrain, Tag::Crackle, Tag::Rean, Tag::Deluge];
                    no.iter().any(|&t| db.get(c).tag(t)).then(String::new)
                }
            };
            if why.is_some() {
                break;
            }
            let seen = Arc::new(AtomicUsize::new(0));
            let s = seen.clone();
            person(&mut g, move |r| {
                let k = s.fetch_add(1, Ordering::SeqCst);
                let can = r.choices.iter().any(|c| c.starts_with("cancel")) || r.choices.is_empty();
                (k == stop && can).then_some(Answer::Decline)
            });
            let before = owns(&g);
            human::cast(&mut g, P, c, zone).unwrap();
            if seen.load(Ordering::SeqCst) <= stop {
                break;
            }
            let p = g.player(P);
            let kept = match zone {
                "hand" => p.hand.contains(&c),
                "gy" => p.gy.contains(&c),
                _ => p.library.last() == Some(&c),
            };
            // (a spell that resolved and is back where it was cast from is no case: its cast is in the turn's record)
            if kept && p.spells_this_turn == 0 {
                backed += 1;
                if owns(&g) != before {
                    bad.push(format!("{} ({zone}), question {stop}: {before:?} -> {:?}", db.get(c).name, owns(&g)));
                }
            }
        }
    }
    (backed, bad)
}

#[test]
fn a_person_who_backs_out_of_any_spell_has_paid_nothing() {
    let mut all = vec![];
    for (zone, on) in [
        ("hand", &[][..]),
        ("hand", &["Sphere of Resistance"][..]),
        ("gy", &["Underworld Breach"][..]),
        ("citadel", &["Bolas's Citadel"][..]),
    ] {
        let (n, bad) = backs_out(zone, on);
        println!("{zone} {on:?}: backed out {n} times, {} wrong", bad.len());
        assert!(n > 50, "{zone}: {n}");
        all.extend(bad);
    }
    assert!(all.is_empty(), "{}:\n{}", all.len(), all.join("\n"));
}
