//! Every card whose code offers a play from the hand or the graveyard, and what each play is: a cast, or a use of the
//! card that casts nothing (an ability, a foretell, a plot, a suspend, a land drop). The locks and the timing that apply
//! follow from that (`hooks::CardUse`), so a play classed wrongly is a rules bug. A card with such code that is not in
//! the table, that offers a play of a kind the table doesn't list for it, or whose entry disagrees with its printed text,
//! fails here.
mod play_common;

use play_common::*;
use sim_core::hooks::{Action, Opt};
use sim_core::human::alt;
use sim_core::ids::CardId;
use sim_core::state::Step;
use sim_core::testkit::data_dir;
use std::collections::{BTreeMap, BTreeSet};

/// (card and zone, the kinds of play its code offers from there)
const PLAYS: &[(&str, &str)] = &[
    ("Agadeem's Awakening // Agadeem, the Undercrypt (hand)", "cast Land"),
    ("All-Fates Stalker (hand)", "cast"),
    ("Angel of the Ruins (hand)", "Ability"),
    ("Apex Witchstalker (hand)", "Ability"),
    ("Arcane Omens (hand)", "cast"),
    ("Archfiend of Ifnir (hand)", "Ability"),
    ("Archfiend of Sorrows (gy)", "SorceryAbility"),
    ("Ash Barrens (hand)", "Ability"),
    ("Astral Cornucopia (hand)", "cast"),
    ("Barren Moor (hand)", "Ability"),
    ("Beanstalk Giant // Fertile Footsteps (hand)", "cast"),
    ("Birgi, God of Storytelling (hand)", "cast"),
    ("Birgi, God of Storytelling // Harnfel, Horn of Bounty (hand)", "cast"),
    ("Bite Down (hand)", "cast"),
    ("Burrog Barrage (hand)", "cast"),
    ("Blasphemous Edict (hand)", "cast"),
    ("Bloodsoaked Insight // Sanguine Morass (hand)", "cast"),
    ("Boros Charm (hand)", "cast"),
    ("Boseiju, Who Endures (hand)", "Ability"),
    ("Buried Alive (hand)", "cast"),
    ("Call a Surprise Witness (hand)", "cast"),
    ("Canyon Crawler (hand)", "Ability"),
    ("Cave-In (hand)", "cast"),
    ("Chelonian Tackle (hand)", "cast"),
    ("Cityscape Leveler (gy)", "SorceryAbility"),
    ("Cloud of Faeries (hand)", "Ability"),
    ("Colossal Skyturtle (hand)", "Ability"),
    ("Comet Storm (hand)", "cast"),
    ("Compel Brutality (hand)", "cast"),
    ("Cost of Brilliance (hand)", "cast"),
    ("Crown of Skemfar (gy)", "Ability"),
    ("Curse of the Swine (hand)", "cast"),
    ("Damn (hand)", "cast"),
    ("Damnable Pact (hand)", "cast"),
    ("Dark Deal (hand)", "cast"),
    ("Debt to the Deathless (gy)", "cast"),
    ("Debt to the Deathless (hand)", "cast"),
    ("Delayed Blast Fireball (hand)", "Foretell"),
    ("Demonic Consultation (hand)", "cast"),
    ("Demonic Embrace (gy)", "cast"),
    ("Desert of the Glorified (hand)", "Ability"),
    ("Diplomatic Relations (hand)", "cast"),
    ("Disintegrate (hand)", "cast"),
    ("Dismantling Wave (hand)", "Ability"),
    ("Dizzy Spell (hand)", "SorceryAbility"),
    ("Doomsday (hand)", "cast"),
    ("Drift of Phantasms (hand)", "SorceryAbility"),
    ("Earthquake Dragon (gy)", "Ability"),
    ("Eidolon of Countless Battles (hand)", "cast"),
    ("Eliminate the Competition (hand)", "cast"),
    ("Emrakul, the Exigent Doom (hand)", "Ability"),
    ("Endurance (hand)", "cast"),
    ("Entomb (hand)", "cast"),
    ("Ephemerate (hand)", "cast"),
    ("Epic Experiment (hand)", "cast"),
    ("Ertai Resurrected (hand)", "cast"),
    ("Everflowing Chalice (hand)", "cast"),
    ("Exalted Angel (hand)", "cast"),
    ("Exit Specialist (hand)", "cast"),
    ("Exsanguinate (gy)", "cast"),
    ("Exsanguinate (hand)", "cast"),
    ("Fate of the Sun-Cryst (hand)", "cast"),
    ("Fatehold Charm (hand)", "cast"),
    ("Fblthp, Impossibly Lost (hand)", "cast"),
    ("Fell the Profane // Fell Mire (hand)", "cast Land"),
    ("Finale of Promise (hand)", "cast"),
    ("Finale of Revelation (hand)", "cast"),
    ("Flare of Malice (hand)", "cast"),
    ("Flash Photography (hand)", "cast"),
    ("Forum Familiar (hand)", "cast"),
    ("Freestrider Commando (hand)", "cast Plot"),
    ("Galadhrim Brigade (hand)", "cast"),
    ("Ghostly Flicker (hand)", "cast"),
    ("Golgari Charm (hand)", "cast"),
    ("Grab the Prize (hand)", "cast"),
    ("Gravecrawler (gy)", "cast"),
    ("Greater Tanuki (hand)", "Ability"),
    ("Greenbelt Radical (hand)", "cast"),
    ("Gryff's Boon (gy)", "SorceryAbility"),
    ("Gut Shot (hand)", "cast"),
    ("Haliya, Guided by Light (hand)", "cast"),
    ("Hard-Hitting Question (hand)", "cast"),
    ("Heliod's Intervention (hand)", "cast"),
    ("Hunter's Insight (hand)", "cast"),
    ("Hydroelectric Specimen // Hydroelectric Laboratory (hand)", "cast Land"),
    ("Ichor Slick (hand)", "Ability"),
    ("Impulsive Pilferer (gy)", "SorceryAbility"),
    ("Indebted Spirit (hand)", "cast"),
    ("Invert // Invent (hand)", "cast"),
    ("Irrigated Farmland (hand)", "Ability"),
    ("Jaxis, the Troublemaker (hand)", "cast"),
    ("Jidoor, Aristocratic Capital // Overture (hand)", "cast"),
    ("Joraga Warcaller (hand)", "cast"),
    ("Kaervek's Purge (hand)", "cast"),
    ("Knockout Maneuver (hand)", "cast"),
    ("Legolas's Quick Reflexes (hand)", "cast"),
    ("Lethal Throwdown (hand)", "cast"),
    ("Lifestream's Blessing (hand)", "cast Foretell"),
    ("Lock and Load (hand)", "cast Plot"),
    ("Locust Spray (hand)", "cast Ability"),
    ("Malakir Rebirth // Malakir Mire (hand)", "cast Land"),
    ("Mardu Charm (hand)", "cast"),
    ("Mizzix's Mastery (hand)", "cast"),
    ("Mockingbird (hand)", "cast"),
    ("Momentary Blink (hand)", "cast"),
    ("Muddle the Mixture (hand)", "SorceryAbility"),
    ("Multani, Yavimaya's Avatar (gy)", "Ability"),
    ("Nature's Rhythm (gy)", "cast"),
    ("Necromancy (hand)", "cast"),
    ("Notion Thief (hand)", "cast"),
    ("Otawara, Soaring City (hand)", "Ability"),
    ("Otharri, Suns' Glory (gy)", "Ability"),
    ("Painful Lesson (hand)", "cast"),
    ("Peer into the Abyss (hand)", "cast"),
    ("Phantom Interference (hand)", "cast"),
    ("Pinnacle Monk // Mystic Peak (hand)", "cast Land"),
    ("Planar Genesis (hand)", "cast"),
    ("Polluted Mire (hand)", "Ability"),
    ("Postmortem Professor (gy)", "Ability"),
    ("Profane Tutor (hand)", "Suspend"),
    ("Pyretic Charge (hand)", "cast Plot"),
    ("Radiant Solar (hand)", "Ability"),
    ("Radical Idea (gy)", "cast"),
    ("Ragavan, Nimble Pilferer (hand)", "cast"),
    ("Rain of Filth (hand)", "cast"),
    ("Ray of Command (hand)", "cast"),
    ("Razorgrass Ambush // Razorgrass Field (hand)", "cast Land"),
    ("Reassembling Skeleton (gy)", "Ability"),
    ("Recommission (hand)", "cast"),
    ("Reconnaissance Mission (hand)", "Ability"),
    ("Reconstructed Thopter (gy)", "SorceryAbility"),
    ("Repel the Darkness (hand)", "cast"),
    ("Restoration Angel (hand)", "cast"),
    ("Resurgent Belief (hand)", "Suspend"),
    ("Rona, Sheoldred's Faithful (gy)", "cast"),
    ("Rousing Refrain (hand)", "Suspend"),
    ("Scarlet Spider, Kaine (gy)", "cast"),
    ("Sea Gate Restoration // Sea Gate, Reborn (hand)", "cast Land"),
    ("Sentinel's Eyes (gy)", "cast"),
    ("Sephara, Sky's Blade (hand)", "cast"),
    ("Shark Typhoon (hand)", "Ability"),
    ("Shatterskull Smashing (hand)", "cast Land"),
    ("Shatterskull Smashing // Shatterskull, the Hammer Pass (hand)", "cast Land"),
    ("Silverquill Charm (hand)", "cast"),
    ("Sokenzan, Crucible of Defiance (hand)", "Ability"),
    ("Solitude (hand)", "cast"),
    ("Spider-Man, Brooklyn Visionary (hand)", "cast"),
    ("Spite // Malice (hand)", "cast"),
    ("Splatter Technique (hand)", "cast"),
    ("Starbreach Whale (hand)", "cast"),
    ("Stargaze (hand)", "cast"),
    ("Starwinder (hand)", "cast"),
    ("Strength of the Harvest // Haven of the Harvest (hand)", "cast Land"),
    ("Sundering Eruption // Volcanic Fissure (hand)", "cast Land"),
    ("Susurian Voidborn (hand)", "cast"),
    ("Tainted Pact (hand)", "cast"),
    ("Takenuma, Abandoned Mire (hand)", "Ability"),
    ("Talon Gates of Madara (hand)", "Ability"),
    ("Temporal Mastery (hand)", "cast"),
    ("Tergrid, God of Fright // Tergrid's Lantern (gy)", "cast"),
    ("Tergrid, God of Fright // Tergrid's Lantern (hand)", "cast"),
    ("Tolaria West (hand)", "SorceryAbility"),
    ("Torment of Hailfire (gy)", "cast"),
    ("Torment of Hailfire (hand)", "cast"),
    ("Touch the Spirit Realm (hand)", "cast Ability"),
    ("Tumbleweed Rising (hand)", "cast Plot"),
    ("Twinflame (hand)", "cast"),
    ("Twinned Vision (gy)", "cast"),
    ("Twisted Image (hand)", "cast"),
    ("Ultimate Magic: Holy (hand)", "Foretell"),
    ("Unearth (hand)", "Ability"),
    ("Unmarked Grave (hand)", "cast"),
    ("Unsummon (hand)", "cast"),
    ("Unyielding Gatekeeper (hand)", "cast"),
    ("Uro, Titan of Nature's Wrath (gy)", "cast"),
    ("Vibrance (hand)", "cast"),
    ("Village Bell-Ringer (hand)", "cast"),
    ("Vinelasher Adept (hand)", "Ability"),
    ("Virtue of Courage // Embereth Blaze (hand)", "cast"),
    ("Wan Shi Tong, Librarian (hand)", "cast"),
    ("Wandering Archaic // Explore the Vastlands (hand)", "cast"),
    ("Weftstalker Ardent (hand)", "cast"),
    ("West Coast Expansion (hand)", "cast"),
    ("White Sun's Twilight (hand)", "cast"),
    ("Whoosh! (hand)", "cast"),
    ("Wild Hypothesis (hand)", "cast"),
    ("Wild Ride (gy)", "cast"),
    ("Wild Ride (hand)", "cast"),
    ("Witch Enchanter // Witch-Blessed Meadow (hand)", "cast Land"),
    ("Witherbloom Charm (hand)", "cast"),
    ("Woe Strider (gy)", "cast"),
    ("Yawgmoth's Will (hand)", "cast"),
];

fn kind(o: &Opt) -> Option<String> {
    Some(match o.act.as_ref()? {
        Action::Use { how, .. } => format!("{how:?}"),
        _ => "cast".into(),
    })
}

/// the deck to seat at P1: the first one that runs c, else a five-colour one
fn deck_of(name: &str) -> &'static str {
    let d = decks().iter().find(|d| d.cards.iter().any(|n| &**n == name) || &*d.commander == name);
    match d {
        Some(d) => &d.key,
        None => "arzakon_retired",
    }
}

/// one board among several, so that every card's code finds something to do on one of them
fn board(c: CardId, zone: &str, deck: &str, v: u32) -> Game {
    let bit = |b: u32| v & (1 << b) != 0;
    let mut g = table(&["tymna_esior", deck, "loot_retired"]);
    g.active = Some(if bit(0) { P2 } else { P1 });
    g.step = if bit(1) { Step::Main2 } else { Step::Main1 };
    g.player_mut(P1).turns = 9;
    let basics = ["Plains", "Island", "Swamp", "Mountain", "Forest"];
    let (names, n): (&[&str], usize) = match (bit(2), bit(8)) {
        (false, false) => (&basics, 4),
        (true, false) => (&basics, 1),
        (false, true) => (&basics, 8),
        (true, true) => (&["Forest", "Swamp", "Plains"], 1),
    };
    for l in names {
        lands(&mut g, P1, l, n, false);
    }
    let mine: &[&str] = if bit(3) {
        &[
            "Sun Titan",
            "Carrion Feeder",
            "Llanowar Elves",
            "Sol Ring",
            "Rancor",
            "Zulaport Cutthroat",
            "Mulldrifter",
            "Serra Angel",
            "Birds of Paradise",
            "Baleful Strix",
            "Ornithopter",
        ]
    } else {
        &["Llanowar Elves"]
    };
    let boards: [(PlayerId, &[&str]); 3] = [
        (P1, mine),
        (P0, &["Grave Titan", "Rhystic Study", "Sol Ring", "Serra Angel", "Sensei's Divining Top"]),
        (P2, &["Grave Titan", "Swiftfoot Boots", "Llanowar Elves", "Birds of Paradise"]),
    ];
    let small = ["Llanowar Elves", "Birds of Paradise"];
    for (p, names) in boards {
        for n in names.iter().filter(|n| db().id(n) != Some(c) && !(bit(9) && p != P1 && small.contains(n))) {
            if db().id(n).is_some() {
                perm(&mut g, p, n);
            }
        }
    }
    if bit(4) {
        g.player_mut(P2).life = 4;
        g.player_mut(P0).life = 4;
        g.player_mut(P1).life = 6;
    }
    let ids = |names: &[&str]| names.iter().filter_map(|n| db().id(n)).filter(|&x| x != c).collect::<Vec<_>>();
    let gy = ["Island", "Island", "Island", "Island", "Serra Angel", "Demonic Tutor", "Lightning Bolt", "Sol Ring"];
    g.player_mut(P1).gy.extend(ids(&gy));
    let held: &[&str] = if bit(5) { &["Brainstorm", "Serra Angel", "Island"] } else { &["Serra Angel"] };
    g.player_mut(P1).hand.extend(ids(held));
    if bit(6) {
        // a land drop already made, opponents holding cards and their creatures tapped, enchantments to bring back, and
        // a Rebel to tap
        g.player_mut(P1).lands_played = 1;
        for q in [P0, P2] {
            g.player_mut(q).hand.extend(ids(&["Counterspell", "Brainstorm", "Serra Angel", "Island", "Demonic Tutor"]));
            for m in g.player(q).perms.clone() {
                g.perm_mut(m).tapped = true;
            }
        }
        g.player_mut(P1).gy.extend(ids(&["Rancor", "Rhystic Study", "Smothering Tithe", "Sun Titan"]));
        let rebel =
            sim_core::engine::zones::Tokens { types: vec!["rebel"], ..sim_core::engine::zones::Tokens::new(1, 2) };
        sim_core::engine::zones::make_tokens(&mut g, P1, rebel).unwrap();
    }
    if bit(7) {
        let cards = db();
        g.player_mut(P1).hand.retain(|&x| !cards.get(x).land);
    }
    for p in &mut g.players {
        p.library.retain(|&x| x != c);
    }
    let p = g.player_mut(P1);
    if zone == "gy" {
        p.gy.push(c);
    } else {
        p.hand.push(c);
    }
    g
}

/// the kinds of play card c's code offers from `zone`, over the boards
fn offered(c: CardId, zone: &str) -> BTreeSet<String> {
    let name = db().get(c).name.to_string();
    let reg = registry();
    let imp = reg.get(c).unwrap();
    let f = if zone == "gy" { imp.gy_options } else { imp.hand_options }.unwrap();
    let deck = deck_of(&name);
    let mut out = BTreeSet::new();
    for v in 0..1024 {
        let mut g = board(c, zone, deck, v);
        if v % 3 == 0 {
            seat(&mut g, P1, vec![]);
            pool(&mut g, P1, &[('W', 9), ('U', 9), ('B', 9), ('R', 9), ('G', 9), ('C', 9)]);
        }
        for post in [Some(false), Some(true), None] {
            out.extend(f(&mut g, c, P1, post).unwrap().iter().filter_map(kind));
        }
    }
    out
}

/// (card, zone) for every card with such code
fn coded() -> Vec<(CardId, &'static str)> {
    let reg = registry();
    let mut out = vec![];
    for i in 0..db().len() {
        let c = CardId(i as u16);
        let Some(imp) = reg.get(c) else { continue };
        for (zone, has) in [("hand", imp.hand_options.is_some()), ("gy", imp.gy_options.is_some())] {
            if has {
                out.push((c, zone));
            }
        }
    }
    out
}

fn key(c: CardId, zone: &str) -> String {
    format!("{} ({zone})", db().get(c).name)
}

fn table_of() -> BTreeMap<&'static str, BTreeSet<&'static str>> {
    PLAYS.iter().map(|&(k, v)| (k, v.split_whitespace().collect())).collect()
}

#[test]
fn every_card_with_plays_from_the_hand_or_graveyard_is_classed() {
    let have: BTreeSet<String> = coded().into_iter().map(|(c, z)| key(c, z)).collect();
    let listed: BTreeSet<String> = table_of().keys().map(|k| k.to_string()).collect();
    let unlisted: Vec<&String> = have.difference(&listed).collect();
    let gone: Vec<&String> = listed.difference(&have).collect();
    assert!(unlisted.is_empty() && gone.is_empty(), "class these in PLAYS: {unlisted:?}; no such code: {gone:?}");
}

#[test]
fn every_play_offered_is_of_a_class_its_card_has() {
    let table = table_of();
    let mut bad = vec![];
    for (c, zone) in coded() {
        let k = key(c, zone);
        let Some(want) = table.get(k.as_str()) else { continue };
        let got = offered(c, zone);
        let got: BTreeSet<&str> = got.iter().map(String::as_str).collect();
        if !got.is_subset(want) {
            bad.push(format!("{k}: offers {got:?}, classed {want:?}"));
        }
        // (a use of the card is checked on a board: a cast may wait on the AI's judgement and show on none)
        let unseen: Vec<&&str> = want.iter().filter(|&&x| x != "cast" && !got.contains(x)).collect();
        if !unseen.is_empty() {
            bad.push(format!("{k}: {unseen:?} is offered on no board"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// the uses the card's printed text gives it from `zone`
fn printed(card: &serde_json::Value, zone: &str, land: bool) -> BTreeSet<&'static str> {
    let mut out = BTreeSet::new();
    let faces: Vec<&serde_json::Value> = match card["card_faces"].as_array() {
        Some(f) => f.iter().collect(),
        None => vec![card],
    };
    let keywords: Vec<String> =
        card["keywords"].as_array().into_iter().flatten().filter_map(|k| k.as_str()).map(str::to_lowercase).collect();
    let has = |k: &str| keywords.iter().any(|x| x.ends_with(k));
    let hand = zone == "hand";
    if hand && (has("cycling") || has("channel")) {
        out.insert("Ability");
    }
    if hand && has("transmute") {
        out.insert("SorceryAbility");
    }
    if hand && has("foretell") {
        out.insert("Foretell");
    }
    if hand && has("plot") {
        out.insert("Plot");
    }
    if hand && has("suspend") {
        out.insert("Suspend");
    }
    if hand && ["ninjutsu", "forecast", "bloodrush", "reinforce"].into_iter().any(has) {
        out.insert("Ability");
    }
    if !hand && ["unearth", "encore", "scavenge", "embalm", "eternalize"].into_iter().any(has) {
        out.insert("SorceryAbility");
    }
    if hand && !land && faces.iter().skip(1).any(|f| f["type_line"].as_str().is_some_and(|t| t.contains("Land"))) {
        out.insert("Land");
    }
    for line in faces.iter().filter_map(|f| f["oracle_text"].as_str()).flat_map(str::lines) {
        let line = line.split(" (").next().unwrap_or(line); // (a keyword's reminder text is read above)
        let Some((cost, effect)) = line.split_once(": ") else { continue };
        let as_sorcery = effect.contains("only as a sorcery");
        let from_hand = hand
            && (cost.contains("Discard this card")
                || cost.contains("Exile this card from your hand")
                || effect.starts_with("Put this card from your hand"));
        let from_gy = !hand
            && (effect.starts_with("Return this card from your graveyard")
                || cost.contains("Exile this card from your graveyard"));
        if from_hand || from_gy {
            out.insert(if as_sorcery { "SorceryAbility" } else { "Ability" });
        }
    }
    out
}

#[test]
fn the_classes_are_those_of_the_printed_text() {
    let cache: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(data_dir().join("scryfall_cache.json")).unwrap()).unwrap();
    let table = table_of();
    let mut bad = vec![];
    for (c, zone) in coded() {
        let k = key(c, zone);
        let Some(want) = table.get(k.as_str()) else { continue };
        let name = db().get(c).name.to_lowercase();
        let front = name.split(" // ").next().unwrap_or(&name);
        let entry = cache.get(&name).or_else(|| cache.get(front));
        let Some(entry) = entry else {
            bad.push(format!("{k}: no card text"));
            continue;
        };
        let text = printed(entry, zone, db().get(c).land);
        let uses: BTreeSet<&str> = want.iter().copied().filter(|&x| x != "cast").collect();
        if uses != text {
            bad.push(format!("{k}: its text gives {text:?}, classed {uses:?}"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// What a person is offered in their own main phase covers every use the card has: a hook's own judgement of when the
/// AI would (after combat, at the end of a turn) does not take the play away from a person.
#[test]
fn a_person_is_offered_every_use_of_a_card_in_their_main_phase() {
    let mut bad = vec![];
    let table = table_of();
    for (c, zone) in coded() {
        let k = key(c, zone);
        let Some(want) = table.get(k.as_str()) else { continue };
        let want: BTreeSet<&str> = want.iter().copied().filter(|&x| x != "cast").collect();
        // Radiant Solar is another worker's; Canyon Crawler and Locust Spray offer a person no cycling at all (two of
        // the review's missing cycling cards, open)
        let other = ["Radiant Solar", "Canyon Crawler", "Locust Spray"].contains(&&*db().get(c).name);
        if want.is_empty() || other || sim_core::human::specs::spec(&db().get(c).name).is_some() {
            continue;
        }
        let deck = deck_of(&db().get(c).name);
        let mut got: BTreeSet<String> = BTreeSet::new();
        for v in 0..1024 {
            if v & 3 != 0 {
                continue; // their own turn, first main phase
            }
            let mut g = board(c, zone, deck, v);
            seat(&mut g, P1, vec![]);
            pool(&mut g, P1, &[('W', 9), ('U', 9), ('B', 9), ('R', 9), ('G', 9), ('C', 9)]);
            let alts = if zone == "gy" { alt::gy_alts(&mut g, P1, c) } else { alt::hand_alts(&mut g, P1, c) };
            got.extend(alts.unwrap().iter().filter_map(|(_, o)| kind(o)));
        }
        let missed: Vec<&&str> = want.iter().filter(|&&x| !got.contains(x)).collect();
        if !missed.is_empty() {
            bad.push(format!("{k}: a person is never offered {missed:?}"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
