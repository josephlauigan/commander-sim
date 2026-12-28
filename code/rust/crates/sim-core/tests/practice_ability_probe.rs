//! Practice-mode ability probe (2026-11-04): every card in the owned decks (`data/decks.json` "mine") whose Oracle text
//! has a non-mana activated ability is put onto the battlefield for a seat played by a person (untapped, not summoning
//! sick, with lands of every colour) and must list at least one ability the person can use (`human::abilities_of`,
//! or for a land `abilities::land_abilities` and `alt::land_alts`). A card that lists nothing is one the person can't
//! activate in practice mode (Garth One-Eye was the first found: its option hook returns nothing for a person).
//!
//! The Oracle text is read from `data/scryfall_cache.json`. Mana abilities ("Add ..."), Equip (its own path) and
//! abilities used from the hand or graveyard (channel, cycling, unearth ...) are left out. Each seat is probed in its
//! first and second main phase and on an opponent's turn, and a card passes if any of them lists something.

use serde_json::Value;
use sim_core::human::script::ScriptHuman;
use sim_core::human::{abilities, alt, human};
use sim_core::ids::PlayerId;
use sim_core::state::{Game, Step};
use sim_core::testkit::*;
use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn json(file: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(data_dir().join(file)).unwrap()).unwrap()
}

/// the Oracle text of a card (every face), reminder text removed
fn oracle(cache: &Value, name: &str) -> Option<String> {
    let e = cache.get(name.to_lowercase())?;
    let mut t = e["oracle_text"].as_str().unwrap_or("").to_string();
    if let Some(fs) = e["card_faces"].as_array() {
        for f in fs {
            t.push('\n');
            t.push_str(f["oracle_text"].as_str().unwrap_or(""));
        }
    }
    let mut out = String::new();
    let mut depth = 0;
    for ch in t.chars() {
        match ch {
            '(' => depth += 1,
            ')' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    Some(out)
}

/// the Oracle lines that are activated abilities used on the battlefield, other than mana abilities and Equip
fn activated(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter_map(|l| {
            let (cost, effect) = l.split_once(':')?;
            // "Channel — {1}{G}, Discard this card": the cost is after an ability word's dash
            let cost = cost.rsplit('—').next().unwrap_or(cost).trim();
            let effect = effect.trim();
            let loyalty = cost.starts_with(['+', '−', '-', '0']) && cost.len() <= 4;
            let costy = cost.contains('{')
                || ["Sacrifice", "Exile", "Pay", "Remove", "Discard", "Tap", "Return"]
                    .iter()
                    .any(|w| cost.starts_with(w));
            if !(loyalty || costy) {
                return None;
            }
            let lc = cost.to_lowercase();
            let le = effect.to_lowercase();
            if cost.starts_with("Equip")
                || le.starts_with("add ")
                || le.contains(", add ")
                || le.contains("add one mana") // Faeburrow Elder: a mana ability too
                || le.contains("only your opponents may activate") // Knight of the Holy Nimbus
                || l.starts_with("Grandeur") // Page, Loose Leaf: needs a second copy, never in a singleton deck
                || lc.contains("discard this card")
                || lc.contains("from your graveyard")
                || lc.contains("from your hand")
                || lc.contains("exile this card")
            {
                return None;
            }
            Some(l.to_string())
        })
        .collect()
}

/// what a person at seat 0 is offered on the card now, or why the probe couldn't set it up
fn offered(key: &str, name: &str, land: bool, active: PlayerId, step: Step) -> Result<usize, String> {
    let r = catch_unwind(AssertUnwindSafe(|| -> usize {
        let mut g: Game = table(&[key, "seph"]);
        for b in ["Plains", "Island", "Swamp", "Mountain", "Forest"] {
            lands(&mut g, P0, b, 3, false);
        }
        let m = if land {
            lands(&mut g, P0, name, 1, false)[0]
        } else if name == "Tergrid, God of Fright // Tergrid's Lantern" {
            perm(&mut g, P0, "Tergrid's Lantern") // the back face is the permanent with the ability
        } else if name == "Aclazotz, Deepest Betrayal // Temple of the Dead" {
            // the back face is a land: the Temple of the Dead, with a player holding one card or fewer
            g.player_mut(P1).hand.truncate(1);
            let l = lands(&mut g, P0, name, 1, false)[0];
            g.perm_mut(l).data.set(sim_core::state::DataKey::LandFace, sim_core::state::Val::Bool(true));
            l
        } else {
            perm(&mut g, P0, name)
        };
        if key == "captain_sisay" {
            // the deck's activations that a person pays from their pool: Level 2 {G}, populate (Sterling Grove {1} for the decks that play it)
            // {1}{G}{W} (which also needs a creature token to copy)
            for c in ['W', 'G', 'C'] {
                g.player_mut(P0).pool.add(c, 1);
            }
            token(&mut g, P0, 1);
        }
        if key == "tymna_esior" {
            // Triskaidekaphile's {3}{U}: draw a card, which a person pays from their pool
            for (c, n) in [('U', 1), ('C', 3)] {
                g.player_mut(P0).pool.add(c, n);
            }
        }
        if name == "Wishclaw Talisman" {
            // Its {1} activation is paid from a person's floating pool, not the fixture's untapped lands.
            g.player_mut(P0).pool.add('C', 1);
        }
        // the person sits down after the card entered: its enter prompts (Stoneforge Mystic, Inferno Titan) are not the probe's
        g.humans.add(P0, Arc::new(ScriptHuman::new(vec![])));
        g.active = Some(active);
        g.step = step;
        if !g.player(P0).perms.contains(&m) && !g.player(P0).lands.contains(&m) {
            return usize::MAX; // left the battlefield on entering (a sacrifice-on-enter card): not probed
        }
        let mut n = human::abilities_of(&mut g, P0, m).map(|v| v.len()).unwrap_or(0);
        if g.player(P0).lands.contains(&m) {
            n += abilities::land_abilities(&g, P0, m).len();
            n += alt::land_alts(&mut g, P0, m).map(|v| v.len()).unwrap_or(0);
        }
        n
    }));
    r.map_err(|e| {
        e.downcast_ref::<String>()
            .cloned()
            .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
            .unwrap_or_default()
    })
}

#[test]
fn every_activated_ability_of_the_owned_decks_is_offered_to_a_person() {
    let cache = json("scryfall_cache.json");
    let decks = json("decks.json");
    let db = db();
    let mut gaps: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut errors: Vec<String> = vec![];
    let mut probed = 0;
    for d in decks["mine"].as_array().unwrap() {
        let key = d["key"].as_str().unwrap();
        let mut names: Vec<String> =
            d["cards"].as_array().unwrap().iter().filter_map(|c| c.as_str().map(String::from)).collect();
        names.sort();
        names.dedup();
        for name in names {
            let Some(text) = oracle(&cache, &name) else { continue };
            let lines = activated(&text);
            if lines.is_empty() {
                continue;
            }
            let Some(c) = db.id(&name) else {
                errors.push(format!("{key}: {name}: not in cards.json"));
                continue;
            };
            let land = db.get(c).land;
            probed += 1;
            let mut best = 0usize;
            let mut err = None;
            for (active, step) in [(P0, Step::Main1), (P0, Step::Main2), (P1, Step::Main1)] {
                std::panic::set_hook(Box::new(|_| {}));
                let r = offered(key, &name, land, active, step);
                let _ = std::panic::take_hook();
                match r {
                    Ok(n) => best = best.max(n),
                    Err(e) => err = Some(e),
                }
            }
            if best == 0 {
                match err {
                    Some(e) => errors.push(format!("{key}: {name}: probe panicked: {e}")),
                    None => {
                        gaps.entry(key.to_string()).or_default().push(format!("{name}  |  {}", lines.join("  /  ")))
                    }
                }
            }
        }
    }
    eprintln!("probed {probed} cards with activated abilities");
    for (k, v) in &gaps {
        eprintln!("== {k}: {} card(s) with nothing to activate", v.len());
        for x in v {
            eprintln!("   {x}");
        }
    }
    for e in &errors {
        eprintln!("!! {e}");
    }
    assert!(errors.is_empty(), "{} probe error(s): see above", errors.len());
    check(&gaps);
}

/// gaps found on 2026-11-04 and not yet fixed: the person
/// cannot activate these in practice mode (or only when the AI's own conditions say so). Fixing one means taking it
/// off this list; a new gap fails the test.
const TO_FIX: &[&str] = &[
    "lurrus: Cartel Aristocrat", // proposed, not accepted (JD, 2026-12-17: pending): no person activation in the driven state; cause not investigated.
    "lurrus: Chrome Companion", // found 2026-12-18 (JD put it in the Lurrus list): Partial: the {2},{T} graveyard-to-library activation has no card code (the ability its Partial note names), so a person is offered nothing; open for JD (not accepted).
    "lurrus: Volrath the Fallen", // found 2026-12-24 (JD put it in the Lurrus list): Partial, body only: the {1}{B}, discard-a-creature-card +X/+X ability is not modelled, so a person is offered nothing to activate; open for JD (not accepted).
    "tymna_esior: Elspeth Tirel", // found 2026-12-14 (JD put it in the Tymna/Esior list): Full-auto (compiled from Oracle text): its loyalty abilities (+2 gain life per creature, -2 three Soldiers) are not offered to a person in the driven state; cause not investigated, open for JD (not accepted).
    "tymna_esior: Stiltzkin, Moogle Merchant", // found 2026-12-18 (JD put it in the Tymna/Esior list): Approximate from regex tags, no card code: the {2},{T} donate-and-draw activation is not offered to a person; open for JD (not accepted).
    "tymna_esior: Sakashima the Impostor", // found 2026-12-20 (JD put it in the Tymna/Esior list): Partial, body only: the {2}{U}{U} return-to-hand activation is unparsed, so a person is offered nothing to activate; open for JD (not accepted).
    "noctis: Cryogen Relic", // found 2026-12-13 (JD put it in the Noctis list): Full for the AI ({1}{U}, sacrifice: a stun counter on an opponent's tapped creature at the end of their turn, or the card draw with two or fewer in hand), but a person is offered no activation in the driven state; cause not investigated, open for JD (not accepted).
    "arzakon: Emergence Zone", // found 2026-12-14 (JD put it in the Garth list): Full for the AI (it sacrifices it at an opponent's end step holding a creature spell, t6_lands.rs), but a person is offered no activation in the driven state; cause not investigated, open for JD (not accepted).
    "captain_sisay: Elspeth, Storm Slayer", // found 2026-12-20 (JD put it in the Captain Sisay list): Partial: her loyalty abilities (+1 Soldier token, 0 counters and flying, -3 destroy) are not offered to a person in the driven state; cause not investigated, proposed, not accepted (open for JD).
    "captain_sisay: Mondrak, Glory Dominus", // found 2026-12-20 (JD put it in the Captain Sisay list): Partial: the {1}{W/P}{W/P}, sacrifice two other artifacts and/or creatures indestructible-counter ability is not offered to a person in the driven state; cause not investigated, proposed, not accepted (open for JD).
    "captain_sisay: Three Tree City", // found 2026-12-20 (JD put it in the Captain Sisay list): Approximate: the {2}, {T} chosen-type mana ability is not offered to a person in the driven state; cause not investigated, proposed, not accepted (open for JD).
    "mikaeus: The Soul Stone", // Its harness options explicitly exclude a human seat (common::soul_stone); person activation is pending, not accepted; the ledger has no row for this probe entry (PT-unprobed covers only the trigger-probe row).
    "noctis: Bösium Strip", // Unmodeled: no graveyard-casting activation; added to the list on 2026-12-12, open for JD (not accepted).
    "lurrus: Varragoth, Bloodsky Sire", // Partial, body only: Boast is unmodelled; the probe also does not attack; ticket PA-varragoth (documents/engine-limits.md, open).
    "tymna_esior: Attunement", // Unmodeled: the bounce/draw/discard activation has no person path, open for JD (not accepted).
    "tymna_esior: Parallax Wave", // Unmodeled: fading and the exile/return abilities are absent, open for JD (not accepted).
    "molecule_man: Helm of Possession", // Unmodeled: the sacrifice/control activation has no person path, open for JD (not accepted).
    "molecule_man: Phyrexian Portal", // Unmodeled: the opponent's piles and search activation are absent; CM-portal (documents/engine-limits.md, accepted by JD 2026-12-12).
    "molecule_man: Kozilek, the Great Distortion", // [deferred] found 2026-12-11 (JD put it in the Ulamog list): Partial: the discard-to-counter ability is unparsed, so a person is offered no activation; open for JD (not accepted).
    "molecule_man: Sensei's Divining Top", // [deferred] found 2026-12-11 (JD put it in the Ulamog list): no person activation in the driven state, as for the Karn Reforged copy below: the rearrange and the {T} draw are the AI's automatic path; open for JD (not accepted).
    "molecule_man: Scroll Rack", // [deferred] found 2026-12-14 (JD put it in the Ulamog list): no person activation in the driven state: the hand-for-top swap is the AI's automatic upkeep path; ticket PA-rack (documents/engine-limits.md, open), now also on the Ulamog deck; open for JD (not accepted).
    "molecule_man: Ugin's Labyrinth", // [deferred] found 2026-12-20 (JD put it in the Molecule Man list; found 2026-12-11 in the Karn Reforged list): Partial: its imprint and {T}: return-the-exiled-card ability are unparsed (land utility ignored), so a person is offered no activation; open for JD (not accepted).
    "molecule_man: Hall of Echoes", // found 2026-12-20 (JD put it in the Molecule Man list; engine4-practice in the Karn Reforged list): no person activation in the driven state.
    "molecule_man: Mutavault", // found 2026-12-20 (JD put it in the Molecule Man list): lands::manland_options retains AI attack/just-played guards; no unrestricted person path.
    "molecule_man: Dark Depths", // found 2026-12-20 (JD put it in the Molecule Man list): no person activation in the driven state: the {3} ice-counter removal is the AI's hand-written path (impls/t12_windgrace.rs), so a person is offered nothing to make Marit Lage with here yet.
    "molecule_man: Thespian's Stage", // found 2026-12-20 (JD put it in the Molecule Man list): no person activation in the driven state: the {2}, {T} copy of Dark Depths is the AI's hand-written path (impls/t12_windgrace.rs), so a person is offered nothing to copy with here yet.
    "tymna_esior: Hall of Heliod's Generosity", // found 2026-12-09 (JD put it in the Tymna/Esior list): no person activation in the driven state; cause not investigated, open for JD (not accepted).
    "tymna_esior: City of Shadows", // found 2026-12-21 (JD put it in the Tymna/Esior list, the steal-and-exile package): Partial: the {T}, exile-a-creature storage-counter ability is not offered to a person in the driven state (the land taps for {C}); cause not investigated, open for JD (not accepted).
    "mikaeus: Sorin, Imperious Bloodlord", // engine4-practice: no person activation in the driven state.
    "loot: Sarkhan, Dragonsoul",    // engine4-walkers: no person activation in the driven state.
    "loot: Belbe's Portal", // found 2026-12-19 (JD put it in the Zirda list): Unmodeled: the {3}, {T} put-onto-the-battlefield ability is unparsed, so a person is offered nothing to activate; open for JD (not accepted).
    "loot: Fable of the Mirror-Breaker // Reflection of Kiki-Jiki", // found 2026-12-19 (JD put it in the Zirda list): the Reflection's {1}, {T} copy ability is not offered to a person in the driven state (no nonlegendary copy target); cause not investigated, open for JD (not accepted).
    "loot: Purphoros, Bronze-Blooded", // found 2026-12-19 (JD put it in the Zirda list): Partial: the {2}{R} put-onto-the-battlefield ability is unparsed, so a person is offered nothing to activate; open for JD (not accepted).
    "arzakon: Zirda, the Dawnwaker", // found 2026-12-27 (JD put it in the Arzakon list): Partial, body only: the {1}, {T} can't-block ability is unparsed, so a person is offered nothing to activate; open for JD (not accepted).
    "captain_sisay: Heroes' Podium", // found 2026-12-27 (JD put it in the Captain Sisay list): Unmodeled: the {X}, {T} look-at-the-top ability is unparsed, so a person is offered nothing to activate; open for JD (not accepted).
    "captain_sisay: Patriar's Seal", // found 2026-12-27 (JD put it in the Captain Sisay list): the {1}, {T} untap is the AI's hand-written path (impls/t45_krenko.rs), so a person is offered nothing to activate; open for JD (not accepted).
    "captain_sisay: Shalai, Voice of Plenty", // found 2026-12-27 (JD put it in the Captain Sisay list): no person activation in the driven state: the {4}{G}{G} counter ability is the AI's hand-written path (impls/legends.rs); open for JD (not accepted).
    "captain_sisay: Thousand-Year Elixir", // found 2026-12-27 (JD put it in the Captain Sisay list): the {1}, {T} untap is the AI's hand-written path (impls/t45_krenko.rs), so a person is offered nothing to activate; open for JD (not accepted).
    "loot: Deadeye Navigator", // found 2026-12-27 (JD put it in the Loot list): the soulbound {1}{U} blink is the AI's hand-written path (impls/t2.rs), so a person is offered nothing to activate; open for JD (not accepted).
    "loot: Haven of the Spirit Dragon", // found 2026-12-27 (JD put it in the Loot list): no person activation in the driven state: the {2}, {T}, sacrifice return is the AI's hand-written path (impls/t45_urdragon.rs); open for JD (not accepted).
    "loot: Thassa, Deep-Dwelling", // found 2026-12-27 (JD put it in the Loot list): the {3}{U} tap ability is unparsed, so a person is offered nothing to activate; open for JD (not accepted).
];

/// listed by the probe but not a gap, each with why
const FALSE_ALARMS: &[(&str, &str)] = &[
    // Not a clean false alarm: this probe cannot see hand-zone abilities, so the wrong-zone reason below is true, but it
    // hides a real gap. A person's only path to the {4} hand ability is `gates_options` (impls/t6_lands.rs), which offers
    // it only under the AI's own conditions (own turn, main phase, land drop already spent, an opposing creature worth
    // >= 3), while Oracle allows it at any time, at instant speed. That is a gap in the TO_FIX sense above (cannot
    // activate in practice mode, or only when the AI's own conditions say so); it is kept here only because this probe
    // reports the card for the wrong-zone reason. Pending for JD, not accepted (review of 15d329d1, finding 1).
    (
        "tymna_esior: Talon Gates of Madara",
        "the {4} ability is used from the hand; this probe puts the land onto the battlefield, where only its mana abilities remain",
    ),
    (
        "captain_sisay: The Mind Stone",
        "harnessing costs {5}{W}: the probe's table does not give that much mana, so nothing is offered in its state",
    ),
    (
        "mikaeus: Reassembling Skeleton",
        "the ability works only from the graveyard and the probe puts the card on the battlefield; a person is offered it there (pinned by `reassembling_skeleton_in_the_graveyard_is_offered_to_a_person` below)",
    ),
    (
        "molecule_man: Metalworker",
        "a mana ability: its Add follows a reveal, so the probe's text filter misses it; the engine taps it as a mana source (impls/t6_mana.rs dyn_mana_perm), not a menu ability",
    ),
];

/// the gaps found against the two lists: a gap on neither list is new (fails), a TO_FIX entry no longer found is
/// fixed and must come off the list (fails), and a FALSE_ALARMS entry no longer found must come off too (fails)
fn check(found: &BTreeMap<String, Vec<String>>) {
    let found: std::collections::BTreeSet<String> = found
        .iter()
        .flat_map(|(k, v)| v.iter().map(move |x| format!("{k}: {}", x.split("  |  ").next().unwrap_or(x))))
        .collect();
    let listed = |s: &str| TO_FIX.contains(&s) || FALSE_ALARMS.iter().any(|(n, _)| *n == s);
    let new: Vec<&String> = found.iter().filter(|s| !listed(s)).collect();
    let fixed: Vec<&str> =
        TO_FIX.iter().chain(FALSE_ALARMS.iter().map(|(n, _)| n)).copied().filter(|s| !found.contains(*s)).collect();
    for s in &new {
        eprintln!("NEW GAP: {s}");
    }
    for s in &fixed {
        eprintln!("NO LONGER FOUND (take it off the list): {s}");
    }
    eprintln!("{} found: {} to fix, {} false alarms", found.len(), TO_FIX.len(), FALSE_ALARMS.len());
    assert!(
        new.is_empty() && fixed.is_empty(),
        "{} new gap(s), {} list entr(ies) to remove: see above",
        new.len(),
        fixed.len()
    );
}

/// the Skeleton's only ability works from the graveyard, which the probe above does not drive: a person is offered it there
#[test]
fn reassembling_skeleton_in_the_graveyard_is_offered_to_a_person() {
    let mut g: Game = table(&["gix", "seph"]);
    let sk = card(&g, "Reassembling Skeleton");
    g.player_mut(P0).gy.push(sk);
    g.humans.add(P0, Arc::new(ScriptHuman::new(vec![])));
    g.active = Some(P0);
    g.step = Step::Main1;
    g.player_mut(P0).pool.add('B', 1);
    g.player_mut(P0).pool.add('C', 1);
    let alts = alt::gy_alts(&mut g, P0, sk).unwrap();
    let labels: Vec<String> = alts.into_iter().map(|a| a.0).collect();
    assert_eq!(labels, vec!["{1}{B}: return it to the battlefield tapped".to_string()]);
}
