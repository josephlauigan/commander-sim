//! Adversarial review of the fifth repair round of the mana set (69480b3fc..adc8dc5b9): what a payment leaves, abilities
//! that cost mana, a person's payments. The oracle here is written from the card texts alone. An ignored test is an open
//! defect: it fails with `--ignored`.
mod play_common;
use play_common::*;
use serde_json::json;
use sim_core::cards::Colors;
use sim_core::engine::mana::{can_pay, next_turn_mana, pay, pay_spell, total_mana};
use sim_core::human::human;
use sim_core::human::mana::{self as hm};
use sim_core::state::{DataKey, Step, Val};
use std::collections::HashSet;

fn board(ident: &str) -> Game {
    let mut g = table(&["kefka", "seph", "kefka"]);
    for p in [P0, P1, P2] {
        g.player_mut(p).hand.clear();
        g.player_mut(p).cmd_in_zone = false;
    }
    g.player_mut(P0).ident = Colors::from_letters(ident);
    g.player_mut(P0).turns = 10;
    g.step = Step::Main1;
    g.active = Some(P0);
    g
}

fn on(g: &mut Game, name: &str) -> PermId {
    let m = if g.db.get(card(g, name)).land { lands(g, P0, name, 1, false)[0] } else { perm(g, P0, name) };
    if name == "Three Tree City" {
        g.perm_mut(m).data.set(DataKey::Ctype, Val::Str(sim_core::sym::intern("elf")));
    }
    if name == "Uthros, Titanic Godcore" {
        g.perm_mut(m).data.set(DataKey::Charge, Val::Int(12));
    }
    m
}

fn with(ident: &str, names: &[&str]) -> Game {
    let mut g = board(ident);
    for n in names {
        on(&mut g, n);
    }
    g
}

fn mine(g: &Game) -> Vec<PermId> {
    let pl = g.player(P0);
    pl.lands.iter().chain(&pl.perms).copied().collect()
}

fn find(g: &Game, name: &str) -> PermId {
    mine(g).into_iter().find(|&m| g.perm(m).name == name).unwrap()
}

fn tapped(g: &Game, name: &str) -> usize {
    mine(g).into_iter().filter(|&m| g.perm(m).name == name && g.perm(m).tapped).count()
}

/// the person taps `name` for `colour`; `act`: with its ability that costs mana
fn tap(g: &mut Game, name: &str, act: bool, colour: Option<char>) -> Option<String> {
    let s = hm::sources(g, P0);
    let of: Vec<_> = s.iter().filter(|x| x.name.starts_with(name)).collect();
    let id = (if act { of.last() } else { of.first() }).unwrap_or_else(|| panic!("no source {name}: {s:?}")).id;
    hm::tap(g, P0, id as i64, colour).unwrap()
}

// ------------------------------------------------------------------ what a payment leaves
/// every payment here can be made so that the second cost is payable after it (both together are payable)
fn strands(cases: &[(&str, &[&str], (u32, &str), (u32, &str))]) -> Vec<String> {
    let mut bad = vec![];
    for &(ident, names, (n, pips), (then, then_pips)) in cases {
        let g = with(ident, names);
        assert!(can_pay(&g, P0, n + then, &format!("{pips}{then_pips}"), false), "{names:?}: both can be paid");
        // the AI, then a person's automatic payment
        let mut h = g.clone();
        assert!(pay(&mut h, P0, n, pips, false).unwrap());
        let ai = can_pay(&h, P0, then, then_pips, false);
        let mut h = g.clone();
        seat(&mut h, P0, vec![]);
        assert!(hm::tap_to_pay(&mut h, P0, n, pips).unwrap() && hm::pay_from_pool(&mut h, P0, n, pips).is_none());
        let person = hm::can_tap_to_pay(&h, P0, then, then_pips);
        if !ai || !person {
            bad.push(format!("{names:?} pays {n}+{pips}, then {then}+{then_pips}: AI {ai}, person {person}"));
        }
    }
    bad
}

#[test]
#[ignore = "adv6: a payment taps coloured sources and keeps a land that needs mana for a colour, open"]
fn a_payment_does_not_strand_the_coloured_mana_of_the_rest() {
    let bad = strands(&[
        // jin_gitaxias, dack, rograkh-thrasios: {1}, then Counterspell
        ("U", &["Island", "Island", "Talon Gates of Madara"], (1, ""), (0, "UU")),
        ("U", &["Talon Gates of Madara", "Island", "Island"], (1, ""), (0, "UU")),
        ("U", &["Island", "Island", "Island", "Talon Gates of Madara"], (1, "U"), (0, "UU")),
        ("U", &["Island", "Island", "Island", "Talon Gates of Madara", "Mind Stone"], (2, ""), (1, "UU")),
        // molecule_man
        ("UB", &["Island", "Swamp", "Conduit Pylons"], (1, ""), (0, "UB")),
        ("UB", &["Island", "Swamp", "Crystal Grotto", "Hidden Grotto"], (2, ""), (0, "UB")),
        // captain_sisay
        ("GW", &["Forest", "Forest", "Three Tree City", "Llanowar Elves"], (1, ""), (0, "GGG")),
        ("GW", &["Plains", "Forest", "Three Tree City", "Llanowar Elves", "Llanowar Elves"], (2, ""), (0, "GGW")),
        // yawgmoth, tergrid; krenko
        ("B", &["Swamp", "Swamp", "Swamp", "Cabal Stronghold"], (1, ""), (0, "BBB")),
        ("B", &["Swamp", "Swamp", "Swamp", "Cabal Stronghold"], (2, ""), (0, "BB")),
        ("R", &["Mountain", "Mountain", "Nykthos, Shrine to Nyx", "Goblin Chieftain"], (1, ""), (0, "RR")),
        ("U", &["Island", "Island", "Prismatic Lens"], (1, ""), (0, "UU")),
    ]);
    assert!(bad.is_empty(), "{} stranded:\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn a_payment_taps_a_plain_colourless_land_before_the_colours() {
    let bad = strands(&[
        ("U", &["Island", "Island", "Karn's Bastion"], (1, ""), (0, "UU")),
        ("GW", &["Plains", "Forest", "Karn's Bastion", "Llanowar Elves"], (1, ""), (0, "GGW")),
        ("RW", &["Mountain", "Plains", "Rugged Prairie"], (1, ""), (0, "RW")),
        ("BR", &["Swamp", "Mountain", "Graven Cairns"], (1, ""), (0, "BR")),
        ("UB", &["Island", "Swamp", "Dimir Signet"], (1, ""), (0, "UB")),
    ]);
    assert!(bad.is_empty(), "{bad:?}");
}

/// a pip a painless source can pay costs no life, whatever the order on the battlefield
#[test]
fn a_painless_source_pays_the_coloured_pip() {
    for (pain, free) in [
        ("City of Brass", "Command Tower"),
        ("Underground River", "Morphic Pool"),
        ("City of Brass", "Morphic Pool"),
        ("Underground River", "Command Tower"),
        ("Mana Confluence", "Island"),
    ] {
        for names in [[pain, free], [free, pain]] {
            for (n, pips) in [(0, "U"), (1, "")] {
                let mut g = with("UB", &names);
                assert!(pay(&mut g, P0, n, pips, false).unwrap());
                assert_eq!(g.player(P0).life, 40, "{names:?} {n}+{pips}");
            }
        }
    }
}

// ------------------------------------------------------------------ the AI's reading of a land's colours
#[test]
#[ignore = "adv6: the AI's land drop counts a colour that costs three mana as one it has, open"]
fn the_land_drop_wants_a_colour_no_land_makes_for_itself() {
    let mut g = with("GW", &["Three Tree City", "Forest", "Fyndhorn Elves"]);
    hand(&mut g, P0, &["Plains", "Karn's Bastion", "Captain Sisay"]);
    let why = sim_core::engine::turn::land_reasons(&g, P0);
    let score = |n: &str| why.iter().find(|w| g.db.get(w.card).name.as_ref() == n).unwrap().score;
    // with the Plains Captain Sisay ({2}{G}{W}) is cast this turn; with the Bastion there is no {W} for her
    assert!(
        score("Plains") > score("Karn's Bastion"),
        "Plains {} against Karn's Bastion {}",
        score("Plains"),
        score("Karn's Bastion")
    );
}

#[test]
#[ignore = "adv6: next_turn_mana counts a land that was exerted and will not untap, open"]
fn an_exerted_land_makes_no_mana_next_turn() {
    let mut g = with("R", &["Mountain", "Mountain", "Arena of Glory"]);
    let arena = find(&g, "Arena of Glory");
    g.perm_mut(arena).tapped = true;
    g.perm_mut(arena).data.set(DataKey::Frozen, Val::Int(1));
    assert_eq!(next_turn_mana(&g, P0), 2);
}

// ------------------------------------------------------------------ a person taps by hand
#[test]
#[ignore = "adv6: cancelling the colour of the second mana loses the mana that paid the activation, open"]
fn a_cancelled_colour_choice_gives_the_activation_cost_back() {
    let mut bad = vec![];
    for (feed, src, colour) in [
        ("Swamp", "Graven Cairns", 'B'),
        ("Plains", "Rugged Prairie", 'W'),
        ("Forest", "Selvala, Heart of the Wilds", 'G'),
    ] {
        let mut g = with("WUBRG", &[feed, src]);
        seat(&mut g, P0, vec![cancel()]);
        assert_eq!(tap(&mut g, feed, false, None), None);
        let before = pool_text(&g, P0);
        let why = tap(&mut g, src, true, Some(colour));
        assert!(why.is_some_and(|w| w.contains("Nothing was tapped")));
        assert_eq!(tapped(&g, src), 0);
        if pool_text(&g, P0) != before {
            bad.push(format!("{src}: the pool had {before} and has {:?}", pool_text(&g, P0)));
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

#[test]
#[ignore = "adv6: a refused colour loses the mana that paid the activation, open"]
fn a_refused_colour_gives_the_activation_cost_back() {
    let mut g = with("WUBRG", &["Swamp", "Graven Cairns"]);
    seat(&mut g, P0, vec![]);
    assert_eq!(tap(&mut g, "Swamp", false, None), None);
    assert!(tap(&mut g, "Graven Cairns", true, Some('C')).is_some(), "it can't make that");
    assert_eq!(pool_text(&g, P0), "{B}");
}

#[test]
#[ignore = "adv6: Arena of Glory tapped by hand before the cast gives no haste, open"]
fn arena_of_glory_tapped_by_hand_gives_the_creature_haste() {
    let mut g = with("R", &["Mountain", "Arena of Glory"]);
    hand(&mut g, P0, &["Goblin Piledriver"]);
    seat(&mut g, P0, vec![]);
    assert_eq!(tap(&mut g, "Mountain", false, None), None);
    assert_eq!(tap(&mut g, "Arena of Glory", true, Some('R')), None);
    assert_eq!(pool_text(&g, P0), "{R}{R}");
    assert_eq!(human::apply(&mut g, P0, &json!({"do": "cast", "card": 0})).unwrap(), None);
    let m = find(&g, "Goblin Piledriver");
    assert!(!sim_core::engine::combat::tap_sick(&g, m), "the exerted mana was spent on it: it has haste");
}

#[test]
#[ignore = "adv6: the AI never exerts Arena of Glory for a creature's haste, open"]
fn the_ai_exerts_arena_of_glory_for_a_hasty_creature() {
    // {R} into Arena and {R}{R} out: the same two mana as tapping it plainly, and the creature can attack
    let mut g = with("R", &["Mountain", "Arena of Glory"]);
    let c = card(&g, "Goblin Piledriver");
    assert!(pay_spell(&mut g, P0, c, 1, "R", false).unwrap());
    assert!(g.haste_cast.is_some(), "the exert costs no mana here and gives haste");
}

#[test]
#[ignore = "adv6: the haste of a creature spell that was countered stays for its next cast, open"]
fn arenas_haste_ends_with_the_spell_it_was_spent_on() {
    // Nyxbloom Ancient: three from the Mountain, one of them into Arena, six out of it
    let mut g = with("R", &["Nyxbloom Ancient", "Mountain", "Arena of Glory"]);
    let c = hand(&mut g, P0, &["Goblin Piledriver"])[0];
    assert!(pay_spell(&mut g, P0, c, 7, "R", false).unwrap());
    assert!(g.haste_cast.is_some(), "taxed to eight: the exert is needed");
    // the spell is countered and the card returned to the hand (Remand); it is cast again with other mana
    pool(&mut g, P0, &[('R', 2)]);
    seat(&mut g, P0, vec![]);
    assert_eq!(human::apply(&mut g, P0, &json!({"do": "cast", "card": 0})).unwrap(), None);
    let m = find(&g, "Goblin Piledriver");
    assert!(sim_core::engine::combat::tap_sick(&g, m), "none of the exerted mana was spent on this cast");
}

#[test]
#[ignore = "adv6: Castle Garenbrig's mana does not pay a creature's ability, open"]
fn castle_garenbrigs_mana_activates_a_creatures_ability() {
    let mut g = with("G", &["Forest", "Forest", "Forest", "Forest", "Castle Garenbrig", "Ezuri, Renegade Leader"]);
    seat(&mut g, P0, vec![]);
    for _ in 0..4 {
        assert_eq!(tap(&mut g, "Forest", false, None), None);
    }
    assert_eq!(tap(&mut g, "Castle Garenbrig", true, Some('G')), None);
    let m = find(&g, "Ezuri, Renegade Leader");
    let name = "Ezuri, Renegade Leader";
    let of = sim_core::human::model_gaps_a4::abilities(&g, P0, m, name).unwrap();
    let why = (of[0].act)(&mut g, P0, m).unwrap();
    assert!(why.is_none(), "six {{G}} for creatures' spells and abilities, Ezuri asks {{2}}{{G}}{{G}}{{G}}: {why:?}");
}

/// "you may pay": with untapped lands a person is asked, as with mana already in the pool
#[test]
#[ignore = "adv6: may-pay triggers are not offered to a person whose lands are untapped (Emiel, extort), open"]
fn a_person_with_untapped_lands_is_offered_a_may_pay_trigger() {
    let mut bad = vec![];
    for (land, who) in [
        ("Plains", "Emiel the Blessed"),
        ("Swamp", "Crypt Ghast"),
        ("Plains", "Blind Obedience"),
        ("Forest", "Leaf-Crowned Visionary"),
    ] {
        let mut g = with("WUBRG", &[land, land, land, land, who]);
        g.player_mut(P0).pool.add('G', 1);
        hand(&mut g, P0, &["Llanowar Elves"]);
        let s = seat(&mut g, P0, vec![yes(), yes(), yes()]);
        let done = human::apply(&mut g, P0, &json!({"do": "cast", "card": 0}));
        if s.asked().is_empty() && tapped(&g, land) == 0 {
            bad.push(format!("{who}: {done:?}, never asked"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

// ------------------------------------------------------------------ Wirewood Lodge
#[test]
#[ignore = "adv6: Wirewood Lodge untaps an Elf that was never tapped, and its first mana is lost, open"]
fn wirewood_lodge_untaps_an_elf_the_payment_tapped() {
    // Priest: 3, {G} of it into the Lodge, Priest again: 3. Five mana with one Priest and the Lodge, or with both
    // Priests and no Lodge; never both Priests and the Lodge
    let mut bad = vec![];
    for g_pips in 0..=5 {
        let mut g =
            with("G", &["Wirewood Lodge", "Priest of Titania", "Priest of Titania", "Llanowar Elves", "Forest"]);
        assert!(pay(&mut g, P0, 5 - g_pips, &"G".repeat(g_pips as usize), false).unwrap());
        if tapped(&g, "Priest of Titania") == 2 && tapped(&g, "Wirewood Lodge") == 1 {
            bad.push(format!("{}+{g_pips} G", 5 - g_pips));
        }
    }
    for g_pips in 0..=3 {
        let mut g = with("G", &["Wirewood Lodge", "Priest of Titania", "Priest of Titania"]);
        assert!(pay(&mut g, P0, 3 - g_pips, &"G".repeat(g_pips as usize), false).unwrap());
        if tapped(&g, "Priest of Titania") == 2 && tapped(&g, "Wirewood Lodge") == 1 {
            bad.push(format!("two Elves: {}+{g_pips} G", 3 - g_pips));
        }
    }
    assert!(bad.is_empty(), "an Elf tapped for nothing: {bad:?}");
}

#[test]
#[ignore = "adv6: Wirewood Lodge ignores what its Elf's mana costs and how it divides, open"]
fn wirewood_lodge_reads_the_elf_it_untaps() {
    let elf_tapped = |elf: &str| {
        let mut g = with("WUBRG", &["Forest", "Wirewood Lodge", elf]);
        let m = find(&g, elf);
        g.perm_mut(m).tapped = true;
        g
    };
    let mut bad = vec![];
    let mut g = with("WUBRG", &["Forest", "Wirewood Lodge", "Bloom Tender", "Baleful Strix"]);
    let m = find(&g, "Bloom Tender");
    g.perm_mut(m).tapped = true;
    if can_pay(&g, P0, 0, "UU", false) {
        bad.push("Bloom Tender makes one mana of each colour, not {U}{U}");
    }
    let mut g = elf_tapped("Elves of Deep Shadow");
    assert!(pay(&mut g, P0, 0, "B", false).unwrap());
    if g.player(P0).life == 40 {
        bad.push("Elves of Deep Shadow deals 1 damage each time");
    }
    let mut g = elf_tapped("Priest of Titania");
    perm(&mut g, P0, "Llanowar Elves");
    perm(&mut g, P0, "Llanowar Elves");
    perm(&mut g, P1, "Cursed Totem");
    if total_mana(&g, P0, false) > 2 {
        bad.push("under Cursed Totem no Elf's mana ability can be activated");
    }
    assert!(bad.is_empty(), "{bad:?}");
}

// ------------------------------------------------------------------ amounts
#[test]
#[ignore = "adv6: Uthros counts the artifact sacrificed to pay for it, open"]
fn uthros_counts_the_artifacts_left_as_it_resolves() {
    // the Petal pays the {U}: two artifacts are left
    let names = ["Uthros, Titanic Godcore", "Lotus Petal", "Ornithopter", "Ornithopter"];
    let g = with("U", &names);
    assert!(can_pay(&g, P0, 0, "UU", false));
    let mut h = g.clone();
    seat(&mut h, P0, vec![]);
    assert_eq!(tap(&mut h, "Lotus Petal", false, Some('U')), None);
    assert_eq!(tap(&mut h, "Uthros", true, Some('U')), None);
    assert_eq!(pool_text(&h, P0), "{U}{U}", "by hand the count is right");
    assert_eq!(total_mana(&g, P0, false), 2);
    assert!(!can_pay(&g, P0, 0, "UUU", false));
}

#[test]
#[ignore = "adv6: Nykthos gives a colour with less devotion the amount of the largest, open"]
fn nykthos_makes_each_colour_by_its_own_devotion() {
    // Kinnan: Sol Ring makes three. Two pay Nykthos: {U}, or {B}{B} (one {U} pip, two {B})
    let g = with("UB", &["Kinnan, Bonder Prodigy", "Sol Ring", "Nykthos, Shrine to Nyx", "Gray Merchant of Asphodel"]);
    assert!(can_pay(&g, P0, 1, "U", false) && can_pay(&g, P0, 1, "BB", false));
    assert!(!can_pay(&g, P0, 2, "U", false), "one {{U}} and one left of Sol Ring's three");
}

#[test]
#[ignore = "adv6: a payable cost is refused with Nykthos, Nyxbloom Ancient and a Petal, open"]
fn nykthos_with_nyxbloom_and_a_petal_pays_a_blue_and_a_black() {
    // the Petal: {U}{U}{U}. Two pay Nykthos: {B} for each of two pips, three times over. Seven mana, one of it {U}
    let names = ["Nyxbloom Ancient", "Lotus Petal", "Nykthos, Shrine to Nyx", "Gray Merchant of Asphodel"];
    let g = with("WUBRG", &names);
    assert!(can_pay(&g, P0, 1, "BB", false) && can_pay(&g, P0, 0, "UB", false));
    assert!(can_pay(&g, P0, 1, "UB", false));
}

#[test]
#[ignore = "adv6: the last starter is counted both as the start and as the ability it then has, open"]
fn a_source_that_starts_the_others_is_not_activated_itself() {
    // Nykthos taps for {C}, that turns a Signet, that the other: three mana. No {2} is there while Nykthos is untapped
    let mut g = with("UBR", &["Nykthos, Shrine to Nyx", "Dimir Signet", "Izzet Signet"]);
    for _ in 0..3 {
        perm(&mut g, P0, "Gray Merchant of Asphodel");
    }
    let most = (0..12).take_while(|&n| can_pay(&g, P0, n, "", false)).last().unwrap();
    assert_eq!(total_mana(&g, P0, false), most);
}

#[test]
#[ignore = "adv6: more than 32 sources activated in one payment panic, open"]
fn thirty_four_signets_do_not_panic() {
    let mut g = with("UB", &["Island"]);
    for _ in 0..34 {
        perm(&mut g, P0, "Dimir Signet");
    }
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| pay(&mut g, P0, 35, "", false).unwrap()));
    assert_eq!(r.ok(), Some(true));
}

// ------------------------------------------------------------------ the oracle: what the card texts let a board pay
type Mana = [u8; 6];
const SYMBOLS: &str = "WUBRGC";

fn mana(s: &str) -> Mana {
    let mut m = [0; 6];
    for c in s.chars() {
        m[SYMBOLS.find(c).unwrap()] += 1;
    }
    m
}

/// one way to use a card: its cost ({n}, pips, either of two colours), life, sacrifice, what it makes
struct Way {
    generic: u8,
    either: &'static str,
    life: i32,
    gone: bool,
    makes: Vec<Mana>,
}

fn way(makes: &[&str]) -> Way {
    Way { generic: 0, either: "", life: 0, gone: false, makes: makes.iter().map(|s| mana(s)).collect() }
}

const ANY: [&str; 5] = ["W", "U", "B", "R", "G"];

/// the ways of a card, from its text; `swamps`: the lands with the type, all basic here
fn text(name: &str, swamps: usize) -> Vec<Way> {
    let blacks = |n: usize| "B".repeat(n);
    let hybrid = |e: &'static str| {
        let (a, b) = e.split_at(1);
        let two = [format!("{a}{a}"), format!("{a}{b}"), format!("{b}{b}")];
        let pair = Way { either: e, ..way(&[&two[0], &two[1], &two[2]]) };
        vec![way(&["C"]), pair]
    };
    match name {
        "Island" => vec![way(&["U"])],
        "Swamp" => vec![way(&["B"])],
        "Mountain" => vec![way(&["R"])],
        "Command Tower" => vec![way(&ANY)],
        "Morphic Pool" => vec![way(&["U", "B"])],
        "Underground River" => vec![way(&["C"]), Way { life: 1, ..way(&["U", "B"]) }],
        "Talisman of Dominance" => vec![way(&["C"]), Way { life: 1, ..way(&["U", "B"]) }],
        "City of Brass" => vec![Way { life: 1, ..way(&ANY) }],
        "Ancient Tomb" => vec![Way { life: 2, ..way(&["CC"]) }],
        "Sol Ring" => vec![way(&["CC"])],
        "Lotus Petal" => vec![Way { gone: true, ..way(&ANY) }],
        "Chromatic Star" => vec![Way { generic: 1, gone: true, ..way(&ANY) }],
        "Dimir Signet" => vec![Way { generic: 1, ..way(&["UB"]) }],
        "Izzet Signet" => vec![Way { generic: 1, ..way(&["UR"]) }],
        "Talon Gates of Madara" | "Crystal Grotto" => vec![way(&["C"]), Way { generic: 1, ..way(&ANY) }],
        "Graven Cairns" => hybrid("BR"),
        "Cabal Coffers" => vec![Way { generic: 2, ..way(&[&blacks(swamps)]) }],
        "Cabal Stronghold" => vec![way(&["C"]), Way { generic: 3, ..way(&[&blacks(swamps)]) }],
        _ => panic!("{name}"),
    }
}

/// (cards used, cards gone, floating mana, life lost)
type At = (u16, u16, Mana, i32);

/// every state the board can reach, from its card texts
fn reach(names: &[&str], life: i32) -> HashSet<At> {
    let swamps = names.iter().filter(|&&n| n == "Swamp").count(); // (Morphic Pool has no basic land type)
    let ways: Vec<Vec<Way>> = names.iter().map(|n| text(n, swamps)).collect();
    let mut seen: HashSet<At> = HashSet::new();
    let mut todo: Vec<At> = vec![(0, 0, [0; 6], 0)];
    while let Some(at) = todo.pop() {
        if !seen.insert(at) {
            continue;
        }
        let (used, gone, pool, lost) = at;
        for (i, ways) in ways.iter().enumerate().filter(|(i, _)| used >> i & 1 == 0) {
            for w in ways.iter().filter(|w| w.life == 0 || lost + w.life < life) {
                let mut pools = vec![pool];
                let either = (!w.either.is_empty()).then(|| mana(w.either));
                for ask in either.into_iter().chain((0..w.generic).map(|_| [1; 6])) {
                    pools = pools
                        .iter()
                        .flat_map(|&p| {
                            (0..6).filter(move |&k| ask[k] > 0 && p[k] > 0).map(move |k| {
                                let mut p = p;
                                p[k] -= 1;
                                p
                            })
                        })
                        .collect();
                }
                for p in pools {
                    for m in &w.makes {
                        let sum = std::array::from_fn(|k| p[k] + m[k]);
                        todo.push((used | 1 << i, gone | u16::from(w.gone) << i, sum, lost + w.life));
                    }
                }
            }
        }
    }
    seen
}

/// random boards: payable exactly when the texts say so, at no more last resorts and life than needed, the total right,
/// for the AI and for a person's automatic payment
#[test]
fn random_boards_pay_what_the_card_texts_let_them() {
    let names = [
        "Island",
        "Swamp",
        "Mountain",
        "Command Tower",
        "Morphic Pool",
        "Underground River",
        "City of Brass",
        "Talisman of Dominance",
        "Ancient Tomb",
        "Sol Ring",
        "Lotus Petal",
        "Chromatic Star",
        "Dimir Signet",
        "Izzet Signet",
        "Talon Gates of Madara",
        "Crystal Grotto",
        "Graven Cairns",
        "Cabal Coffers",
        "Cabal Stronghold",
    ];
    let mut rng = sim_core::rng::Rng::from_u64(0xad6);
    let mut wrong = vec![];
    for _ in 0..400 {
        let cards: Vec<&str> = (0..2 + rng.below(4)).map(|_| names[rng.below(names.len() as u64) as usize]).collect();
        let life = [2, 6, 40][rng.below(3) as usize];
        let mut g = with("WUBRG", &cards);
        g.player_mut(P0).life = life;
        let all = reach(&cards, life);
        let most = all.iter().map(|s| s.2.iter().map(|&n| u32::from(n)).sum::<u32>()).max().unwrap();
        if total_mana(&g, P0, false) != most {
            wrong.push(format!("{cards:?} life {life}: total {}, the texts {most}", total_mana(&g, P0, false)));
        }
        for (n, pips) in [(1, ""), (3, ""), (0, "U"), (2, "B"), (1, "UB"), (0, "BB"), (1, "R"), (0, "UBR"), (0, "C")] {
            let need = mana(pips);
            let total = n + pips.len() as u32;
            // low life counts first, as the brief of the set says: then last resorts, then life
            let rank =
                |gone: u32, lost: i32| if life - lost <= 5 { (1, lost as u32, gone) } else { (0, gone, lost as u32) };
            let want = all
                .iter()
                .filter(|s| {
                    (0..6).all(|k| s.2[k] >= need[k]) && s.2.iter().map(|&x| u32::from(x)).sum::<u32>() >= total
                })
                .map(|s| rank(s.1.count_ones(), s.3))
                .min();
            let price = |h: &Game| {
                let left = mine(h).len();
                rank((cards.len() - left) as u32, life - h.player(P0).life)
            };
            let mut h = g.clone();
            let ai = pay(&mut h, P0, n, pips, false).unwrap().then(|| price(&h));
            if ai != want || can_pay(&g, P0, n, pips, false) != want.is_some() {
                wrong.push(format!("{cards:?} life {life} {n}+{pips}: the AI {ai:?}, the texts {want:?}"));
            }
            let mut h = g.clone();
            seat(&mut h, P0, vec![pick(0), pick(0), pick(0)]); // (which last resort to use up)
            let person = (hm::can_tap_to_pay(&h, P0, n, pips)
                && hm::tap_to_pay(&mut h, P0, n, pips).unwrap()
                && hm::pay_from_pool(&mut h, P0, n, pips).is_none())
            .then(|| price(&h));
            if person != want && want.is_some() {
                wrong.push(format!("{cards:?} life {life} {n}+{pips}: a person {person:?}, the texts {want:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{} wrong, first: {:#?}", wrong.len(), &wrong[..wrong.len().min(8)]);
}

/// the exert pays with Arena of Glory's own cost and only when it is needed
#[test]
fn arena_of_glory_is_exerted_only_when_the_mana_is_needed() {
    let mut g = with("R", &["Mountain", "Mountain", "Arena of Glory"]);
    let arena = find(&g, "Arena of Glory");
    assert_eq!(total_mana(&g, P0, false), 3);
    let c = card(&g, "Goblin Piledriver");
    assert!(pay_spell(&mut g, P0, c, 1, "R", false).unwrap());
    assert_eq!(g.perm(arena).data.int(DataKey::Frozen), 0);
}
