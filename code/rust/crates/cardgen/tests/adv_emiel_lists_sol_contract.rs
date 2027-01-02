//! Independent list-contract checks against the approved pairs and the frozen pre-PR list.
use serde_json::Value;
use sim_core::ai::plan_data;
use sim_core::testkit::{data_dir, deck};
use std::collections::{BTreeMap, BTreeSet};

const PAIRS: &[(&str, &str)] = &[
    ("Ennis, Debate Moderator", "Seedborn Muse"),
    ("Ugin, the Ineffable", "Natural Order"),
    ("Something Worth Saving", "Worldly Tutor"),
    ("Archon of Absolution", "Aura Shards"),
    ("Follow the Lumarets", "Enlightened Tutor"),
    ("Cartographer's Survey", "Teferi's Protection"),
    ("Heliod, Sun-Crowned", "Awakening Zone"),
    ("Archangel of Thune", "Parallel Lives"),
    ("Rhox Faithmender", "Eyeless Watcher"),
    ("Felidar Sovereign", "Kozilek's Predator"),
    ("Aetherflux Reservoir", "Village Bell-Ringer"),
    ("Mirri, Weatherlight Duelist", "Faeburrow Elder"),
    ("Branching Evolution", "Bloom Tender"),
    ("Kalonian Hydra", "Elvish Archdruid"),
    ("Innkeeper's Talent", "Badgermole Cub"),
    ("Sunblast Angel", "Overwhelming Stampede"),
    ("Guiding Hydra", "Dionus, Elvish Archdruid"),
    ("The Doctor, EMH", "Grand Abolisher"),
    ("Vinelasher Adept", "Priest of Titania"),
    ("Path to Exile", "Song of the Dryads"),
    ("Elder Gargaroth", "Ultima"),
];

// The four-deck reshuffle of 2026-12-11 changed three more cards of the live Emiel list (out, in) and made Akroma's Will a
// same-card proxy-to-have mark: they apply after the pairs above, to the same frozen baseline.
const PLACEMENTS: &[(&str, &str)] = &[
    ("Swords to Plowshares", "Path to Exile"),
    ("Arcane Signet", "The Mind Stone"),
    ("Green Sun's Zenith", "Birthing Pod"),
];

// The faster Bracket 4 package of 2026-12-13 (eleven more pairs, list-only PR "Emiel list: faster Bracket 4 package"): they apply
// last, to the list the pairs and placements above give. Forest => Emergence Zone takes one of the twelve Forests.
const FASTER_PAIRS: &[(&str, &str)] = &[
    ("Cultivate", "Avacyn's Pilgrim"),
    ("Malevolent Rumble", "Paradise Druid"),
    ("Serra Angel", "Finale of Devastation"),
    ("Felidar Retreat", "Chord of Calling"),
    ("Call of the Conclave", "Fyndhorn Elves"),
    ("Moss Diamond", "Eldritch Evolution"),
    ("Prayer of Binding", "Vedalken Orrery"),
    ("Austere Command", "Avenger of Zendikar"),
    ("Forest", "Emergence Zone"),
    ("Thalia, the Survivor", "Final Showdown"),
    ("Ephemerate", "Elven Chorus"),
];

// JD's later list change (2026-12-14): Trostani, Selesnya's Voice (in the 99) => Mirri, Weatherlight Duelist.
const MIRRI_PAIRS: &[(&str, &str)] = &[("Trostani, Selesnya's Voice", "Mirri, Weatherlight Duelist")];

// JD's list change (2026-12-18, from his physical list): Vedalken Orrery => Icetill Explorer.
const ICETILL_PAIRS: &[(&str, &str)] = &[("Vedalken Orrery", "Icetill Explorer")];

// JD's Bracket 3 move (2026-12-19, list-only PR): seven pairs, applied last, after Icetill Explorer.
const BRACKET3_PAIRS: &[(&str, &str)] = &[
    ("Avacyn's Pilgrim", "Delighted Halfling"),
    ("Flawless Maneuver", "Dragonlord Dromoka"),
    ("Enlightened Tutor", "Privileged Position"),
    ("Aura Shards", "Reclamation Sage"),
    ("Teferi's Protection", "Clever Concealment"),
    ("Dionus, Elvish Archdruid", "Wood Elves"),
    ("Village Bell-Ringer", "Eternal Witness"),
];

// JD's list change (2026-12-20, list-only): Elesh Norn, Mother of Machines (his copy, from Tymna/Esior) for Final Showdown,
// applied last, after the Bracket 3 pairs.
const NORN_PAIRS: &[(&str, &str)] = &[("Final Showdown", "Elesh Norn, Mother of Machines")];

// JD's list change (2026-12-20, list-only, not simulated): the Captain Sisay deck (key `captain_sisay`, was `emiel`). Nine
// pairs: Emiel the Blessed (commander) => Captain Sisay (commander), and Emiel moves into the 99 in place of Grand Abolisher.
// As a change of the 100 cards that is eight net pairs, applied last, after the Norn pair: Grand Abolisher leaves and Captain
// Sisay comes in (Emiel stays in the list, as the commander before and as a card of the 99 now).
const SISAY_PAIRS: &[(&str, &str)] = &[
    ("Grand Abolisher", "Captain Sisay"),
    ("Emergence Zone", "Three Tree City"),
    ("Clever Concealment", "Elspeth, Storm Slayer"),
    ("Wildwood Scourge", "Mondrak, Glory Dominus"),
    ("Genesis Hydra", "Ojer Taq, Deepest Foundation // Temple of Civilization"),
    ("Hardbristle Bandit", "Selvala, Heart of the Wilds"),
    ("Topiary Lecturer", "Master Chef"),
    ("Wall of Omens", "Inspiring Leader"),
];

// JD's Bracket 3 mana-base swaps (2026-12-21; list change only, not simulated): a proxy shockland out for a budget dual,
// and Gavony Township (a proxy) out for Karn's Bastion (JD's copy)
const MANA_PAIRS: &[(&str, &str)] = &[("Temple Garden", "Canopy Vista"), ("Gavony Township", "Karn's Bastion")];

// 2026-12-24 (JD): Master Chef (a proxy) out for Conjurer's Closet (JD's copy, from the Lurrus deck)
const CLOSET_PAIRS: &[(&str, &str)] = &[("Master Chef", "Conjurer's Closet")];

// 2026-12-26 (JD): two of JD's cards for two proxies
const DECEMBER_26_PAIRS: &[(&str, &str)] = &[
    ("Inspiring Leader", "All-Fates Stalker"),
    ("Ojer Taq, Deepest Foundation // Temple of Civilization", "Meltstrider Eulogist"),
];
// 2026-12-26 (JD's tagged list): the shockland is back
const GARDEN_PAIRS: &[(&str, &str)] = &[("Canopy Vista", "Temple Garden")];
// 2026-12-27 (JD): Fyndhorn Elves (a proxy) out for Umezawa's Jitte (JD's copy, from the broken-up Jin-Gitaxias deck)
const JITTE_PAIRS: &[(&str, &str)] = &[("Fyndhorn Elves", "Umezawa's Jitte")];

// 2026-12-27 (JD): the legends toolbox, twelve pairs, applied last, after the Jitte pair. One Plains becomes Minas Tirith;
// Yoshimaru and Minas Tirith are JD's copies, the other ten incoming cards are proxies (provisional)
const LEGEND_PAIRS: &[(&str, &str)] = &[
    ("Avenger of Zendikar", "Yoshimaru, Ever Faithful"),
    ("Plains", "Minas Tirith"),
    ("Parallel Lives", "Thousand-Year Elixir"),
    ("Eldritch Evolution", "Reki, the History of Kamigawa"),
    ("Eyeless Watcher", "Loran of the Third Path"),
    ("Kozilek's Predator", "Flowering of the White Tree"),
    ("Awakening Zone", "Shalai, Voice of Plenty"),
    ("Doubling Season", "Heroes' Podium"),
    ("Conjurer's Closet", "Thalia, Heretic Cathar"),
    ("Wood Elves", "Urza's Ruinous Blast"),
    ("Bloom Tender", "Patriar's Seal"),
    ("Birds of Paradise", "Relic of Legends"),
];
// 2026-12-27 (JD): remove the blink plan; the Sword is a proxy (JD's tagged list).
const SWORD_PAIRS: &[(&str, &str)] = &[("Emiel the Blessed", "Sword of Forge and Frontier")];
// 2026-12-28 (JD): Mother of Runes, JD's copy from the old Lurrus deck, for Meltstrider Eulogist.
const MOTHER_PAIRS: &[(&str, &str)] = &[("Meltstrider Eulogist", "Mother of Runes")];
// 2026-12-29 (JD): Karn, Scion of Urza, JD's copy from the Noctis deck, for Mondrak, which goes there.
const KARN_PAIRS: &[(&str, &str)] = &[("Mondrak, Glory Dominus", "Karn, Scion of Urza")];
// 2026-12-29 (JD): Aragorn and Arwen, Wed (JD's copy) for Heroes' Podium (a proxy).
const WED_PAIRS: &[(&str, &str)] = &[("Heroes' Podium", "Aragorn and Arwen, Wed")];
// 2026-12-29 (JD): Mask of Memory (JD's copy) for the Sword (a proxy).
const MASK_PAIRS: &[(&str, &str)] = &[("Sword of Forge and Frontier", "Mask of Memory")];
// 2026-12-31 (JD): four cheap real cards (ordered) for four proxies, applied last.
const CHEAP_PAIRS: &[(&str, &str)] = &[
    ("Temple Garden", "Fortified Village"),
    ("Patriar's Seal", "Puppet Strings"),
    ("Selvala, Heart of the Wilds", "Selvala, Explorer Returned"),
    ("Loran of the Third Path", "She-Hulk, Jade Defender"),
];
// 2026-12-31 (JD, later): two cards JD owns, applied last. Swords to Plowshares comes back (JD's extra copy).
const OMNATH_PAIRS: &[(&str, &str)] =
    &[("Chord of Calling", "Omnath, Locus of Mana"), ("Satyr Wayfinder", "Swords to Plowshares")];
// 2027-01-01 (JD): Sword of Feast and Famine (JD's copy, from the retired Korvold deck) for Mask of Memory, applied last.
const FEAST_PAIRS: &[(&str, &str)] = &[("Mask of Memory", "Sword of Feast and Famine")];
// 2027-01-01 (JD): Kura, the Boundless Sky (JD's copy, from the Garth deck) for Sphere of Safety, applied last.
const KURA_PAIRS: &[(&str, &str)] = &[("Sphere of Safety", "Kura, the Boundless Sky")];
// 2027-01-02 (JD): Temple Garden comes back as JD's copy (ordered) for Evolving Wilds, applied last.
const SHOCK_PAIRS: &[(&str, &str)] = &[("Evolving Wilds", "Temple Garden")];
// Relic of Legends is JD's copy from JD's tagged list of 2026-12-27.
// Flowering of the White Tree since 2026-12-29 (JD is getting it); Thalia and Urza's Ruinous Blast since 2026-12-31 (Getting).
const LEGEND_OWNED: &[&str] = &[
    "Yoshimaru, Ever Faithful",
    "Minas Tirith",
    "Relic of Legends",
    "Flowering of the White Tree",
    "Thalia, Heretic Cathar",
    "Urza's Ruinous Blast",
    // ordered 2026-12-31
    "Shalai, Voice of Plenty",
    // JD's tagged list of 2027-01-01
    "Reki, the History of Kamigawa",
];

// The approved baseline, frozen from 7824f7a8:data/decks.json, not the PR's retired copy or regenerated fixture.
const BASELINE: &str = r#"Aetherflux Reservoir
Akroma's Will
Arcane Signet
Archangel of Thune
Archon of Absolution
Austere Command
Birds of Paradise
Black Panther, Wakandan King
Boseiju, Who Endures
Branching Evolution
Call of the Conclave
Cartographer's Survey
Castle Ardenvale
Cathars' Crusade
Command Tower
Conclave Mentor
Craterhoof Behemoth
Cultivate
Darksteel Mutation
Doubling Season
Eladamri's Call
Elder Gargaroth
Elspeth, Sun's Champion
Elvish Mystic
Emiel the Blessed
Ennis, Debate Moderator
Ephemerate
Evolving Wilds
Exotic Orchard
Fabled Passage
Felidar Retreat
Felidar Sovereign
Flawless Maneuver
Follow the Lumarets
Forest
Forest
Forest
Forest
Forest
Forest
Forest
Forest
Forest
Forest
Forest
Forest
Gavony Township
Generous Gift
Genesis Hydra
Green Sun's Zenith
Guardian Project
Guiding Hydra
Hardbristle Bandit
Heliod, Sun-Crowned
Heroic Intervention
Innkeeper's Talent
Kalonian Hydra
Llanowar Elves
Malevolent Rumble
Mirri, Weatherlight Duelist
Moss Diamond
Path of Ancestry
Path to Exile
Plains
Plains
Plains
Plains
Plains
Plains
Plains
Plains
Plains
Plains
Plains
Plains
Prayer of Binding
Restoration Angel
Rhox Faithmender
Satyr Wayfinder
Serra Angel
Sol Ring
Something Worth Saving
Sphere of Safety
Sunblast Angel
Sunpearl Kirin
Sunpetal Grove
Swords to Plowshares
Sylvan Library
Talisman of Unity
Temple Garden
Thalia, the Survivor
The Doctor, EMH
Tireless Tracker
Topiary Lecturer
Trostani, Selesnya's Voice
Ugin, the Ineffable
Vinelasher Adept
Wall of Omens
Wildwood Scourge
Witch Enchanter // Witch-Blessed Meadow"#;

fn counts<'a>(names: impl IntoIterator<Item = &'a str>) -> BTreeMap<&'a str, usize> {
    let mut out = BTreeMap::new();
    for name in names {
        *out.entry(name).or_default() += 1;
    }
    out
}

fn cache() -> Value {
    serde_json::from_str(&std::fs::read_to_string(data_dir().join("scryfall_cache.json")).unwrap()).unwrap()
}

#[test]
fn retired_seat_preserves_the_original_commander_and_card_multiset() {
    let d = deck("trostani_retired");
    assert_eq!(d.commander, "Trostani, Selesnya's Voice");
    assert_eq!(d.ident.as_deref(), Some("WG"));
    assert_eq!(counts(d.cards.iter().map(String::as_str)), counts(BASELINE.lines()));
}

#[test]
fn live_list_is_exactly_the_approved_pairs_placements_faster_package_commander_change_and_legends() {
    let d = deck("captain_sisay");
    let mut expected = counts(BASELINE.lines());
    for &(out, incoming) in PAIRS {
        assert_eq!(expected.remove(out), Some(1), "approved cut {out}");
        assert_eq!(expected.insert(incoming, 1), None, "new card {incoming}");
    }
    for &(out, incoming) in PLACEMENTS {
        assert_eq!(expected.remove(out), Some(1), "placement cut {out}");
        assert_eq!(expected.insert(incoming, 1), None, "placement card {incoming}");
    }
    for &(out, incoming) in FASTER_PAIRS {
        if out == "Forest" {
            *expected.get_mut(out).unwrap() -= 1;
        } else {
            assert_eq!(expected.remove(out), Some(1), "faster-package cut {out}");
        }
        assert_eq!(expected.insert(incoming, 1), None, "faster-package card {incoming}");
    }
    for &(out, incoming) in MIRRI_PAIRS {
        assert_eq!(expected.remove(out), Some(1), "Mirri-swap cut {out}");
        assert_eq!(expected.insert(incoming, 1), None, "Mirri-swap card {incoming}");
    }
    for &(out, incoming) in ICETILL_PAIRS {
        assert_eq!(expected.remove(out), Some(1), "Icetill cut {out}");
        assert_eq!(expected.insert(incoming, 1), None, "Icetill card {incoming}");
    }
    for &(out, incoming) in BRACKET3_PAIRS {
        assert_eq!(expected.remove(out), Some(1), "Bracket 3 cut {out}");
        assert_eq!(expected.insert(incoming, 1), None, "Bracket 3 card {incoming}");
    }
    for &(out, incoming) in NORN_PAIRS {
        assert_eq!(expected.remove(out), Some(1), "Norn cut {out}");
        assert_eq!(expected.insert(incoming, 1), None, "Norn card {incoming}");
    }
    for &(out, incoming) in SISAY_PAIRS {
        assert_eq!(expected.remove(out), Some(1), "Sisay cut {out}");
        assert_eq!(expected.insert(incoming, 1), None, "Sisay card {incoming}");
    }
    for &(out, incoming) in MANA_PAIRS {
        assert_eq!(expected.remove(out), Some(1), "mana-base cut {out}");
        assert_eq!(expected.insert(incoming, 1), None, "mana-base card {incoming}");
    }
    for &(out, incoming) in CLOSET_PAIRS {
        assert_eq!(expected.remove(out), Some(1), "Closet cut {out}");
        assert_eq!(expected.insert(incoming, 1), None, "Closet card {incoming}");
    }
    for &(out, incoming) in DECEMBER_26_PAIRS.iter().chain(GARDEN_PAIRS) {
        assert_eq!(expected.remove(out), Some(1), "December 26 cut {out}");
        assert_eq!(expected.insert(incoming, 1), None, "December 26 card {incoming}");
    }
    for &(out, incoming) in JITTE_PAIRS {
        assert_eq!(expected.remove(out), Some(1), "Jitte cut {out}");
        assert_eq!(expected.insert(incoming, 1), None, "Jitte card {incoming}");
    }
    for &(out, incoming) in LEGEND_PAIRS {
        if out == "Plains" {
            *expected.get_mut(out).unwrap() -= 1;
        } else {
            assert_eq!(expected.remove(out), Some(1), "legends cut {out}");
        }
        assert_eq!(expected.insert(incoming, 1), None, "legends card {incoming}");
    }
    for &(out, incoming) in SWORD_PAIRS {
        assert_eq!(expected.remove(out), Some(1), "Sword cut {out}");
        assert_eq!(expected.insert(incoming, 1), None, "Sword card {incoming}");
    }
    for &(out, incoming) in MOTHER_PAIRS {
        assert_eq!(expected.remove(out), Some(1), "Mother of Runes cut {out}");
        assert_eq!(expected.insert(incoming, 1), None, "Mother of Runes card {incoming}");
    }
    for &(out, incoming) in KARN_PAIRS {
        assert_eq!(expected.remove(out), Some(1), "Karn cut {out}");
        assert_eq!(expected.insert(incoming, 1), None, "Karn card {incoming}");
    }
    for &(out, incoming) in WED_PAIRS.iter().chain(MASK_PAIRS) {
        assert_eq!(expected.remove(out), Some(1), "2026-12-29 cut {out}");
        assert_eq!(expected.insert(incoming, 1), None, "2026-12-29 card {incoming}");
    }
    for &(out, incoming) in CHEAP_PAIRS {
        assert_eq!(expected.remove(out), Some(1), "2026-12-31 cut {out}");
        assert_eq!(expected.insert(incoming, 1), None, "2026-12-31 card {incoming}");
    }
    for &(out, incoming) in OMNATH_PAIRS {
        assert_eq!(expected.remove(out), Some(1), "Omnath swap cut {out}");
        assert_eq!(expected.insert(incoming, 1), None, "Omnath swap card {incoming}");
    }
    for &(out, incoming) in FEAST_PAIRS {
        assert_eq!(expected.remove(out), Some(1), "Sword of Feast and Famine swap cut {out}");
        assert_eq!(expected.insert(incoming, 1), None, "Sword of Feast and Famine swap card {incoming}");
    }
    for &(out, incoming) in KURA_PAIRS {
        assert_eq!(expected.remove(out), Some(1), "Kura swap cut {out}");
        assert_eq!(expected.insert(incoming, 1), None, "Kura swap card {incoming}");
    }
    for &(out, incoming) in SHOCK_PAIRS {
        assert_eq!(expected.remove(out), Some(1), "shockland swap cut {out}");
        assert_eq!(expected.insert(incoming, 1), None, "shockland swap card {incoming}");
    }
    assert_eq!(counts(d.cards.iter().map(String::as_str)), expected);
    assert_eq!(d.cards.len(), 100);
    // Captain Sisay is the commander; Sword of Feast and Famine (after two other pieces) occupies the former blink-engine slot
    assert_eq!(d.commander, "Captain Sisay");
    assert_eq!(d.cards.iter().filter(|n| n.as_str() == "Emiel the Blessed").count(), 0);
    assert_eq!(d.tiers, ["t3", "t4"]);
}

#[test]
fn incoming_cards_are_legal_in_wg_and_only_basics_repeat() {
    let c = cache();
    for &(_, name) in PAIRS
        .iter()
        .chain(PLACEMENTS)
        .chain(FASTER_PAIRS)
        .chain(MIRRI_PAIRS)
        .chain(BRACKET3_PAIRS)
        .chain(NORN_PAIRS)
        .chain(SISAY_PAIRS)
        .chain(DECEMBER_26_PAIRS)
        .chain(JITTE_PAIRS)
        .chain(LEGEND_PAIRS)
        .chain(SWORD_PAIRS)
        .chain(WED_PAIRS)
        .chain(MASK_PAIRS)
        .chain(CHEAP_PAIRS)
        .chain(FEAST_PAIRS)
        .chain(KURA_PAIRS)
        .chain(SHOCK_PAIRS)
    {
        let r = &c[name.to_lowercase()];
        assert_eq!(r["legalities"]["commander"], "legal", "{name}");
        assert!(
            r["color_identity"].as_array().unwrap().iter().all(|v| matches!(v.as_str(), Some("W" | "G"))),
            "{name}"
        );
    }
    for (name, n) in counts(deck("captain_sisay").cards.iter().map(String::as_str)) {
        assert!(n == 1 || matches!(name, "Forest" | "Plains"), "duplicate {name}");
    }
}

#[test]
fn list_has_exactly_three_game_changers_and_34_lands_plus_one_mdfc() {
    let c = cache();
    let d = deck("captain_sisay");
    let gcs: BTreeSet<_> =
        d.cards.iter().filter(|n| c[n.to_lowercase()]["game_changer"] == true).map(String::as_str).collect();
    assert_eq!(
        gcs,
        // Bracket 3 (2026-12-19): Aura Shards, Enlightened Tutor and Teferi's Protection left the list
        BTreeSet::from(["Natural Order", "Seedborn Muse", "Worldly Tutor"])
    );
    let lands = d
        .cards
        .iter()
        .filter(|n| c[n.to_lowercase()]["type_line"].as_str().unwrap().split(" // ").next().unwrap().contains("Land"))
        .count();
    assert_eq!(lands, 34);
    assert_eq!(d.cards.iter().filter(|n| n.as_str() == "Witch Enchanter // Witch-Blessed Meadow").count(), 1);
}

#[test]
fn every_plan_reference_is_in_the_live_list_and_no_x_creature_is_wished_for() {
    // 2026-12-20: Genesis Hydra and Wildwood Scourge left the list; the check below stays (neither may come back as a target)
    let loaded = plan_data::load("captain_sisay", include_str!("../../../../data/plans/captain_sisay.toml")).unwrap();
    assert!(!loaded.lines.is_empty());
    let d = deck("captain_sisay");
    for name in plan_data::named_cards(&loaded) {
        assert!(d.cards.contains(&name), "plan reference: {name}");
    }
    let text: toml::Value = toml::from_str(include_str!("../../../../data/plans/captain_sisay.toml")).unwrap();
    for kind in ["wish", "prio"] {
        for row in text[kind].as_array().unwrap() {
            for name in row["cards"].as_array().unwrap() {
                assert!(d.cards.iter().any(|n| n == name.as_str().unwrap()), "{kind}: {name}");
            }
        }
    }
    // Both explicit wishes and line pieces feed the derived tutor list.
    for n in loaded
        .plan
        .wish
        .iter()
        .flat_map(|row| &row.cards)
        .chain(loaded.lines.iter().flat_map(|(gs, _)| gs.iter().flatten()))
    {
        assert!(!matches!(n.as_str(), "Genesis Hydra" | "Wildwood Scourge"), "tutor target: {n}");
    }
}

#[test]
fn incoming_ownership_is_provisional_proxy_and_printings_name_only_current_cards() {
    let d = deck("captain_sisay");
    let text = include_str!("../../../../data/ownership.toml");
    let own: toml::Value = toml::from_str(text).unwrap();
    let table = &own["deck"]["captain_sisay"];
    let mut recorded = BTreeMap::new();
    for flag in ["have", "borrow", "proxy", "missing"] {
        for row in table[flag].as_array().unwrap() {
            let name = row.as_str().unwrap_or_else(|| row["card"].as_str().unwrap());
            assert!(d.cards.iter().any(|n| n == name), "stale ownership {name}");
            assert!(recorded.insert(name, flag).is_none(), "duplicate ownership {name}");
        }
    }
    // JD owns Badgermole Cub (2026-12-08, Avatar: The Last Airbender #167), Song of the Dryads and Ultima: `have`. His
    // marks of 2026-12-09 (data/ownership.toml, PR #479) changed ten more incoming cards from proxy to `have`; these
    // eight incoming cards are still proxy
    // (five of the eight, Aura Shards, Enlightened Tutor, Teferi's Protection, Village Bell-Ringer and Dionus, left on 2026-12-19:
    // they have no ownership row now and are skipped here)
    for &(_, n) in PAIRS {
        if BRACKET3_PAIRS.iter().chain(SISAY_PAIRS).chain(LEGEND_PAIRS).chain(OMNATH_PAIRS).any(|&(out, _)| out == n) {
            assert_eq!(recorded.get(n), None, "{n} left the list");
            continue;
        }
        assert_eq!(recorded.get(n), Some(&"have"), "{n}");
    }
    // the Bracket 3 move (2026-12-19): two incoming cards are his copies (from the retired Scion), five are proxies
    for n in ["Delighted Halfling", "Dragonlord Dromoka"] {
        assert_eq!(recorded.get(n), Some(&"have"), "{n}");
    }
    // JD's tagged list of 2026-12-19 (later): Reclamation Sage and Wood Elves are his copies (Getting); his list of 2026-12-31
    // marks these two Getting as well
    for n in ["Privileged Position", "Eternal Witness"] {
        assert_eq!(recorded.get(n), Some(&"have"), "{n}");
    }
    assert_eq!(recorded.get("Reclamation Sage"), Some(&"have"));
    // 2026-12-20: Elesh Norn is JD's copy, moved from Tymna/Esior; Final Showdown (a proxy) has no row now
    assert_eq!(recorded.get("Elesh Norn, Mother of Machines"), Some(&"have"));
    assert_eq!(recorded.get("Final Showdown"), None);
    // 2026-12-20 (Captain Sisay): JD said every incoming card is a proxy (not provisional); Emiel the Blessed stays his copy;
    // the eight cut cards have no row now (five were his copies, no spares file)
    assert_eq!(recorded.get("Captain Sisay"), Some(&"have"));
    for n in ["Elspeth, Storm Slayer", "Three Tree City"] {
        assert_eq!(recorded.get(n), Some(&"proxy"), "{n}");
    }
    // 2026-12-24: Master Chef (a proxy) has no row now
    assert_eq!(recorded.get("Master Chef"), None);
    // 2026-12-26: JD owns Mirri and the two incoming cards now, and the cuts have no row; Captain Sisay is JD's copy
    assert_eq!(recorded.get("Mirri, Weatherlight Duelist"), Some(&"have"));
    for &(out, incoming) in DECEMBER_26_PAIRS {
        if !MOTHER_PAIRS.iter().any(|&(cut, _)| cut == incoming) {
            assert_eq!(recorded.get(incoming), Some(&"have"), "{incoming}");
        }
        assert_eq!(recorded.get(out), None, "{out} left the list");
    }
    assert_eq!(recorded.get("Emiel the Blessed"), None);
    for &(out, incoming) in MOTHER_PAIRS.iter().chain(KARN_PAIRS) {
        assert_eq!(recorded.get(incoming), Some(&"have"), "{incoming}");
        assert_eq!(recorded.get(out), None, "{out} left the list");
    }
    // 2026-12-27: the Jitte is JD's copy; Fyndhorn Elves (a proxy) has no row now
    for &(out, incoming) in JITTE_PAIRS {
        assert_eq!(recorded.get(incoming), Some(&"have"), "{incoming}");
        assert_eq!(recorded.get(out), None, "{out} left the list");
    }
    // 2026-12-27: the legends toolbox. The cuts have no row; three incoming cards are JD's copies, nine were proxies
    // (2026-12-29: one of them, Heroes' Podium, left for Aragorn and Arwen, Wed, checked below)
    for &(out, incoming) in LEGEND_PAIRS {
        let want = if LEGEND_OWNED.contains(&incoming) { "have" } else { "proxy" };
        if !WED_PAIRS.iter().chain(CHEAP_PAIRS).any(|&(o, _)| o == incoming) {
            assert_eq!(recorded.get(incoming), Some(&want), "{incoming}");
        }
        if out != "Plains" {
            assert_eq!(recorded.get(out), None, "{out} left the list");
        }
    }
    assert_eq!(recorded.get("Emiel the Blessed"), None);
    for &(out, incoming) in WED_PAIRS.iter().chain(FEAST_PAIRS).chain(KURA_PAIRS).chain(SHOCK_PAIRS) {
        assert_eq!(recorded.get(incoming), Some(&"have"), "{incoming}");
        assert_eq!(recorded.get(out), None, "{out} left the list");
    }
    // 2027-01-01: Mask of Memory has left again, so neither it nor the Sword it replaced has a row
    for &(out, incoming) in MASK_PAIRS {
        assert_eq!(recorded.get(out), None, "{out} left the list");
        assert_eq!(recorded.get(incoming), None, "{incoming} left the list");
    }
    for &(out, _) in SISAY_PAIRS {
        assert_eq!(recorded.get(out), None, "{out} left the list");
    }
    // 2026-12-31: the four incoming cards are ordered (`have`); the proxies they replace have no row
    // (2027-01-02: Temple Garden is back as JD's copy, checked above)
    for &(out, incoming) in CHEAP_PAIRS {
        assert_eq!(recorded.get(incoming), Some(&"have"), "{incoming}");
        if !SHOCK_PAIRS.iter().any(|&(_, back)| back == out) {
            assert_eq!(recorded.get(out), None, "{out} left the list");
        }
    }
    for &(out, incoming) in OMNATH_PAIRS {
        assert_eq!(recorded.get(incoming), Some(&"have"), "{incoming}");
        assert_eq!(recorded.get(out), None, "{out} left the list");
    }
    // the reshuffle's placements (2026-12-11): the three incoming cards are his copies, and Akroma's Will, the same card
    // in the list, is now his copy too
    for n in ["Path to Exile", "The Mind Stone", "Birthing Pod", "Akroma's Will"] {
        assert_eq!(recorded.get(n), Some(&"have"), "{n}");
    }
    assert!(include_str!("../../../../data/printings/captain_sisay.txt").contains("1 Badgermole Cub (tla) 167"));
    assert!(text.contains("PROVISIONAL: JD has not confirmed ownership of the incoming cards (2026-12-08)"));
    for line in include_str!("../../../../data/printings/captain_sisay.txt")
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        let (_, rest) = line.split_once(' ').unwrap();
        let (name, _) = rest.rsplit_once(" (").unwrap();
        assert!(d.cards.iter().any(|n| n == name), "stale printing {name}");
    }
}

#[test]
fn guide_package_member_totals_match_the_declared_counts() {
    let guide = include_str!("../../../../../decklists/JD/captain_sisay_legends.md");
    let section = guide.split("### The packages").nth(1).unwrap().split("### How the deck wins").next().unwrap();
    let mut total = 0;
    for line in section.lines().filter(|l| l.starts_with("- **")) {
        let (head, rest) = line.split_once(":** ").unwrap();
        let expected: usize = head.split_once('(').unwrap().1.trim_end_matches(')').parse().unwrap();
        // A bullet that opens with one card and then explains it ("Icetill Explorer ({2}{G}{G}, 2/4): ...") lists that card only;
        // the commas inside its parenthesis are not member separators.
        let first = rest.split(". ").next().unwrap();
        let list = first.split_once("): ").map_or(first, |(card, _)| card.split(" (").next().unwrap());
        let members = list.split(", ").count();
        // Commas within full legendary names (Elspeth, Sun's Champion) are not member separators.
        let embedded =
            deck("captain_sisay").cards.iter().filter(|n| n.contains(", ") && list.contains(n.as_str())).count();
        assert_eq!(members - embedded, expected, "{head}");
        total += expected;
    }
    assert_eq!(total, 64);
}

#[test]
fn findings_do_not_count_non_mana_elves_as_mana_creatures() {
    let c = cache();
    let d = deck("captain_sisay");
    // Hardbristle Bandit and Topiary Lecturer left on 2026-12-20; Selvala (an Elf) took a slot
    let mana_names = [
        "Elvish Mystic",
        "Llanowar Elves",
        "Delighted Halfling",
        "Selvala, Explorer Returned",
        "Paradise Druid",
        "Faeburrow Elder",
        "Priest of Titania",
        "Elvish Archdruid",
    ];
    assert!(mana_names.iter().all(|n| d.cards.iter().any(|x| x == n)));
    let elves =
        mana_names.iter().filter(|n| c[n.to_lowercase()]["type_line"].as_str().unwrap().contains("Elf")).count();
    assert_eq!(elves, 6);
    let findings = include_str!("../../../../../documents/audit/captain_sisay/FINDINGS.md");
    assert!(
        !findings.contains("nine mana creatures, eight of them Elves"),
        "FINDINGS claims eight of nine mana creatures are Elves; cache and ramp package show six"
    );
}

#[test]
fn badgermole_cub_is_a_ramp_amplifier_not_a_loop_piece_and_the_elf_count_is_eight() {
    let c = cache();
    let d = deck("captain_sisay");
    assert!(d.cards.iter().any(|n| n == "Badgermole Cub") && !d.cards.iter().any(|n| n == "Quirion Ranger"));
    let elves: Vec<_> = d
        .cards
        .iter()
        .filter(|n| {
            let t = c[n.to_lowercase()]["type_line"].as_str().unwrap();
            t.split(" // ").next().unwrap().contains("Creature") && t.contains("Elf")
        })
        .collect();
    assert_eq!(elves.len(), 8, "{elves:?}");
    let guide = include_str!("../../../../../decklists/JD/captain_sisay_legends.md");
    let bullet = |head: &str| guide.lines().find(|l| l.starts_with(head)).unwrap().to_string();
    let ramp = bullet("- **Ramp (13):**");
    assert!(ramp.contains("Badgermole Cub") && ramp.contains("the deck has eight Elves"));
    let loops = bullet("- **Legendary threats (7):**");
    assert!(!loops.contains("Badgermole Cub"));
    assert!(!guide.contains("Quirion Ranger"));
}

#[test]
fn song_and_ultima_are_removal_and_gargaroth_and_path_are_gone() {
    let d = deck("captain_sisay");
    for n in ["Song of the Dryads", "Ultima"] {
        assert_eq!(d.cards.iter().filter(|x| x.as_str() == n).count(), 1, "{n}");
    }
    // Path to Exile came back on 2026-12-11 (for Swords to Plowshares): it is in the list and the guide again
    assert!(!d.cards.iter().any(|x| x == "Elder Gargaroth"), "Elder Gargaroth left the list");
    assert_eq!(d.cards.iter().filter(|x| x.as_str() == "Path to Exile").count(), 1);
    let guide = include_str!("../../../../../decklists/JD/captain_sisay_legends.md");
    let bullet = |head: &str| guide.lines().find(|l| l.starts_with(head)).unwrap().to_string();
    let removal = bullet("- **Removal (8):**");
    assert!(removal.contains("Song of the Dryads") && removal.contains("Ultima") && removal.contains("Path to Exile"));
    let value = bullet("- **Cards and value (9):**");
    assert!(!value.contains("Elder Gargaroth"));
    assert!(
        guide.contains("**Creatures (33).**")
            && guide.contains("**Sorceries (5).**")
            && guide.contains("**Instants (7).**")
    );
    assert!(guide.contains("**Enchantments (8).**") && guide.contains("**Planeswalkers (3).**"));
    assert!(guide.contains("**Commander (1).** Captain Sisay"));
    assert!(!guide.contains("Elder Gargaroth"));
    // Ultima: a sorcery with no engine effect (below Full: the engine cannot end the turn), so the AI never casts it.
    let cards: Value = serde_json::from_str(&std::fs::read_to_string(data_dir().join("cards.json")).unwrap()).unwrap();
    let rows = cards.as_array().unwrap_or_else(|| cards["cards"].as_array().unwrap());
    let ultima = rows.iter().find(|r| r["name"] == "Ultima").expect("Ultima has a record");
    assert!(ultima["dsl"].is_null() || ultima["dsl"].as_array().is_some_and(Vec::is_empty));
    assert!(ultima["tags"].as_object().is_some_and(|t| t.is_empty()));
    let overrides = include_str!("../../../../data/card_overrides.toml");
    let tail = overrides.split("[\"Ultima\"]").nth(1).expect("Ultima override");
    assert!(tail.lines().take(5).any(|l| l.trim() == "status = \"Unmodeled\""));
}

#[test]
fn guide_does_not_treat_eldrazi_token_mana_as_sweeper_proof() {
    use sim_core::engine::{cast, stack::flush_triggers};
    use sim_core::ids::PlayerId;
    use sim_core::state::Ctx;
    use sim_core::testkit::{card, perm, table};
    let p0 = PlayerId(0);
    let p1 = PlayerId(1);
    let mut g = table(&["captain_sisay", "seph"]);
    perm(&mut g, p0, "Eyeless Watcher");
    flush_triggers(&mut g).unwrap();
    assert_eq!(g.player(p0).perms.iter().filter(|&&m| g.perm(m).token).count(), 2);
    let deluge = card(&g, "Toxic Deluge");
    cast::resolve(&mut g, p1, deluge, &Ctx { x: 1, ..Ctx::default() }, "hand").unwrap();
    flush_triggers(&mut g).unwrap();
    assert_eq!(g.player(p0).perms.iter().filter(|&&m| g.perm(m).token).count(), 0);
    let guide = include_str!("../../../../../decklists/JD/captain_sisay_legends.md");
    assert!(
        !guide.contains("Cultivate and the Eldrazi tokens are the part of the mana a sweeper does not take"),
        "guide line 92 promises token mana survives exile/-X/-X/bounce sweepers; Toxic Deluge X=1 removes both Scions"
    );
}

#[test]
fn cloudshift_preserves_the_actual_live_commander_card_and_flag() {
    use sim_core::ai;
    use sim_core::ids::PlayerId;
    use sim_core::testkit::{card, hand, lands, perm, table};
    let p0 = PlayerId(0);
    let p1 = PlayerId(1);
    let mut g = table(&["captain_sisay", "seph"]);
    let cmd = g.player(p0).cmd;
    // 2026-12-20: the commander is Captain Sisay (Emiel the Blessed is in the 99 now)
    let m = perm(&mut g, p0, "Captain Sisay");
    g.perm_mut(m).is_cmd = true;
    g.player_mut(p0).cmd_in_zone = false;
    assert_eq!(g.perm(m).cd, Some(cmd));
    assert!(g.player(p0).is_commander(g.perm(m).card()));
    lands(&mut g, p0, "Plains", 1, false);
    hand(&mut g, p0, &["Cloudshift"]);
    let swords = card(&g, "Swords to Plowshares");
    assert!(ai::protect_response(&mut g, p0, m, "exile", Some(p1), Some(swords)).unwrap());
    assert!(!g.perm(m).on_bf);
    let returned: Vec<_> = g.player(p0).perms.iter().copied().filter(|&p| g.perm(p).cd == Some(cmd)).collect();
    assert_eq!(returned.len(), 1);
    assert!(g.perm(returned[0]).is_cmd);
    assert_eq!(g.player(p0).cmd, cmd);
}
