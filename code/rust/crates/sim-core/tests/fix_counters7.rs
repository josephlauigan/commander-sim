//! The fifth review of the counterspell, redirect and priority-stop set: the general causes.
mod play_common;

use play_common::*;
use sim_core::engine::{cast, values};
use sim_core::hooks::CardUse;
use sim_core::state::{CastLock, DataKey, LockEnd, LockKind, Step, Val};

fn game() -> Game {
    let mut g = table(&["tymna_esior", "seph", "zirda"]);
    g.active = Some(P1);
    g.step = Step::Main1;
    g
}

// ------------------------------------------------------------------ what a use of a card needs x the locks

const USES: [(Option<CardUse>, &str); 11] = [
    (None, "hand"),
    (None, "gy"),
    (None, "lib"),
    (None, "cmd"),
    (Some(CardUse::Suspend), "hand"),
    (Some(CardUse::Ability), "hand"),
    (Some(CardUse::SorceryAbility), "gy"),
    (Some(CardUse::Foretell), "hand"),
    (Some(CardUse::Plot), "hand"),
    (Some(CardUse::Land), "hand"),
    (None, "mgy"),
];

/// the rows of USES each lock stops
const CASTS: [usize; 6] = [0, 1, 2, 3, 4, 10];
const LOCKS: [(&str, &[usize]); 11] = [
    ("none", &[]),
    ("Teferi, Time Raveler", &CASTS),
    ("Grand Abolisher", &CASTS),
    ("Silence", &CASTS),
    ("Drannith Magistrate", &[1, 2, 3, 10]),
    ("Rule of Law", &CASTS),
    ("Lavinia, Azorius Renegade", &CASTS),
    ("Abeyance", &[0, 1, 2, 3, 4, 5, 6, 10]),
    ("Pithing Needle", &[5, 6]),
    ("split second", &[0, 1, 2, 3, 4, 5, 6, 10]),
    ("Conqueror's Flail", &CASTS),
];

#[test]
fn every_use_of_a_card_asks_every_lock() {
    let mut bad = vec![];
    for (lock, stopped) in LOCKS {
        for human in [false, true] {
            let mut g = game();
            let c = take(&mut g, P0, "Counterspell");
            g.player_mut(P0).hand.push(c);
            if human {
                seat(&mut g, P0, vec![]);
            }
            match lock {
                "none" => {}
                "Silence" | "Abeyance" => {
                    let kind = if lock == "Silence" { LockKind::AllSpells } else { LockKind::InstSorcAbilities };
                    let end = LockEnd::Turn(g.turn_stamp());
                    g.player_mut(P0).cast_locks.push(CastLock { kind, end });
                    g.locks_used = true;
                }
                "Pithing Needle" => {
                    let m = perm(&mut g, P1, lock);
                    g.perm_mut(m).data.set(DataKey::Imprint, Val::Card(c));
                }
                "split second" => {
                    let grip = take(&mut g, P1, "Krosan Grip");
                    let it = sim_core::engine::stack::spell_item(&mut g, P1, grip, Default::default(), 3.0);
                    sim_core::engine::stack::push_item(&mut g, it);
                    g.locks_used = true;
                }
                "Conqueror's Flail" => {
                    let m = perm(&mut g, P1, "Grave Titan");
                    let flail = perm(&mut g, P1, lock);
                    g.perm_mut(flail).attached = Some(m);
                }
                _ => {
                    perm(&mut g, P1, lock);
                    g.player_mut(P0).turn_casts = Some((g.turn_stamp(), vec![c]));
                }
            }
            for (k, (how, zone)) in USES.into_iter().enumerate() {
                let allowed = cast::use_allowed(&g, P0, c, zone, how);
                if allowed == stopped.contains(&k) {
                    bad.push(format!("{lock} / {how:?} from {zone} / person {human}: allowed {allowed}"));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// a land ability is not a spell: Conqueror's Flail leaves it, and a cast it stops never happens by any path
#[test]
fn a_cast_lock_stops_the_engines_own_cast() {
    let mut g = game();
    let m = perm(&mut g, P1, "Grave Titan");
    let flail = perm(&mut g, P1, "Conqueror's Flail");
    g.perm_mut(flail).attached = Some(m);
    let c = hand(&mut g, P0, &["Sol Ring"])[0];
    assert!(!cast::cast_card(&mut g, P0, c, "hand", Default::default()).unwrap());
    assert!(g.player(P0).hand.contains(&c));
}

// ------------------------------------------------------------------ one count of artifacts, one read of types

#[test]
fn every_reader_counts_the_same_artifacts() {
    let mut g = game();
    let torque = lands(&mut g, P0, "Island", 1, false)[0];
    g.perm_mut(torque).data.set(DataKey::Artifact, Val::Bool(true));
    lands(&mut g, P0, "Treasure Vault", 1, false);
    perm(&mut g, P0, "Sol Ring");
    let down = perm(&mut g, P0, "Sol Ring");
    g.perm_mut(down).data.set(DataKey::Facedown, Val::Bool(true));
    g.player_mut(P0).treasures = 1;
    g.player_mut(P0).foods = 1;
    g.player_mut(P0).clues = 1;
    g.player_mut(P0).bloods = 1;
    g.player_mut(P0).incubator = 3; // one Incubator token with three counters
    assert_eq!(values::artifact_count(&g, P0), 8);
    assert_eq!(sim_core::impls::karn::artifacts(&g, P0), 8);
    assert_eq!(sim_core::impls::mycosynth_golem::artifacts(&g, P0), 8);
    // Dockside counts opponents' artifacts and enchantments: the face-down card is neither
    assert_eq!(sim_core::impls::dockside::opposing_artifacts_and_enchantments(&g, P1), 8);
    let emry = take(&mut g, P0, "Emry, Lurker of the Loch");
    assert_eq!(sim_core::impls::alela::emry_cost(&g, P0, emry), -8);
}

/// Every read of a permanent's types goes through `values::ptypes` / `is_creature`: a card's printed types miss an
/// artifact token, Liquimetal Torque's mark, a copy's added type and a face-down permanent. A read of a permanent's card
/// that is one of these lines needs a reason in `EXCEPTIONS`
#[test]
fn no_permanent_is_typed_by_its_printed_card() {
    /// (file, a fragment of the line, why the printed card is what is meant)
    const EXCEPTIONS: &[(&str, &str, &str)] = &[(
        "impls/mycosynth_golem.rs",
        "d.creature && d.types.has(Types::ARTIFACT)",
        "Mycosynth Golem's grant reads the spell being cast, a card; the permanent named is the Golem's owner",
    )];
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = vec![root.clone()];
    let mut bad = vec![];
    let mut used = std::collections::HashSet::new();
    while let Some(path) = files.pop() {
        if path.is_dir() {
            files.extend(std::fs::read_dir(&path).unwrap().map(|e| e.unwrap().path()));
            continue;
        }
        let name = path.strip_prefix(&root).unwrap().to_string_lossy().to_string();
        let text = std::fs::read_to_string(&path).unwrap();
        for (i, line) in permanent_type_reads(&text) {
            match EXCEPTIONS.iter().position(|e| e.0 == name && line.contains(e.1)) {
                Some(k) => {
                    used.insert(k);
                }
                None => bad.push(format!("{name}:{}: {}", i + 1, line.trim())),
            }
        }
    }
    assert!(bad.is_empty(), "read values::ptypes instead:\n{}", bad.join("\n"));
    assert_eq!(used.len(), EXCEPTIONS.len(), "an exception no line needs any more");
}

/// the lines that read `.types.has(..)` of a card taken from a permanent: in the same expression (`g.perm(m)..` /
/// `x.cd..` a few lines up), or through a `let` of that card or of its types
fn permanent_type_reads(text: &str) -> Vec<(usize, String)> {
    let lines: Vec<&str> = text.lines().collect();
    let of_perm = |s: &str| {
        [".perm(", "x.cd", "y.cd", "px.cd", "perm.cd", "pm.cd", "p.cd"].iter().any(|w| s.contains(w))
            || s.contains(".card())")
    };
    let mut bound: Vec<String> = vec![]; // names bound to a permanent's card or its types, in this function
    let mut out = vec![];
    for (i, line) in lines.iter().enumerate() {
        let code = line.split("//").next().unwrap();
        let head = code.trim_start();
        if ["fn ", "pub fn ", "pub(crate) fn ", "pub(super) fn "].iter().any(|w| head.starts_with(w)) {
            bound.clear();
        }
        if let Some(rest) = head.strip_prefix("let ") {
            let rest = rest.strip_prefix("Some(").unwrap_or(rest);
            let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            bound.retain(|b| *b != name);
            if of_perm(code) && (code.contains("db.get(") || code.contains("def(g")) {
                bound.push(name);
            }
        }
        if !code.contains("types.has(") && !code.contains("types.map") {
            continue;
        }
        // the expression so far: back to the last statement or block boundary
        let mut from = i;
        while from > 0 && i - from < 6 {
            let prev = lines[from - 1].trim_end();
            if prev.ends_with(';') || prev.ends_with('{') || prev.ends_with('}') {
                break;
            }
            from -= 1;
        }
        let expr = lines[from..=i].join(" ");
        let via = bound
            .iter()
            .any(|b| code.contains(&format!("{b}.types.has(")) || code.contains(&format!("({b}).types.has(")));
        if via || (of_perm(&expr) && !expr.contains("ptypes(")) {
            out.push((i, line.to_string()));
        }
    }
    out
}

/// Boseiju's channel costs {1} less for each legendary creature: with none the AI needs {1}{G}
#[test]
fn boseiju_costs_two_without_a_legendary_creature() {
    for legend in [false, true] {
        let mut g = game();
        perm(&mut g, P0, "Rhystic Study");
        if legend {
            perm(&mut g, P1, "Thalia, Guardian of Thraben");
        }
        let c = hand(&mut g, P1, &["Boseiju, Who Endures"])[0];
        lands(&mut g, P1, "Forest", 1, false);
        let f = g.registry.get(c).unwrap().hand_options.unwrap();
        assert_eq!(!f(&mut g, c, P1, Some(false)).unwrap().is_empty(), legend);
    }
}
