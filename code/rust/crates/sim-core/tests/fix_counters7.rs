//! The fifth review of the counterspell, redirect and priority-stop set: the general causes.
mod play_common;

use play_common::*;
use sim_core::engine::zones::Tokens;
use sim_core::engine::{cast, mana, stack, turn, values, zones};
use sim_core::hooks::CardUse;
use sim_core::ids::PermId;
use sim_core::state::{CastLock, Ctx, DataKey, LockEnd, LockKind, Step, Val};
use std::sync::Arc;

fn game() -> Game {
    let mut g = table(&["tymna_esior", "seph", "loot_retired"]);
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

// ------------------------------------------------------------------ read as it resolves, named as it is put on the stack

/// a person who, the first time they get priority, casts the first card in their hand, choosing what holds `want`
fn responder(g: &mut Game, p: PlayerId, want: &'static str) -> Arc<ScriptHuman> {
    let mut done = false;
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" || r.kind == "respond" {
            let first = !std::mem::replace(&mut done, true);
            Answer::Action(if first { json!({"do":"cast","card":0}) } else { json!({"do":"pass"}) })
        } else if r.choices.is_empty() {
            Answer::Yes
        } else {
            Answer::Pick(r.choices.iter().position(|c| c.contains(want)).unwrap_or(0))
        }
    }));
    g.humans.add(p, h.clone());
    h
}

fn swords(g: &mut Game, want: &'static str) -> Arc<ScriptHuman> {
    hand(g, P0, &["Swords to Plowshares"]);
    pool(g, P0, &[('W', 1)]);
    responder(g, P0, want)
}

/// the AI at seat p uses the loyalty ability whose option label ends with `delta`
fn use_walker(g: &mut Game, p: PlayerId, m: PermId, delta: &str) {
    let f = g.registry.get(g.perm(m).card()).copied().unwrap().options.unwrap();
    let o = f(g, m, p, Some(false)).unwrap().into_iter().find(|o| o.label.ends_with(delta)).expect("offered");
    assert!(sim_core::ai::act::perform(g, p, &o.act.unwrap()).unwrap());
    stack::settle_stack(g).unwrap();
}

#[test]
fn oracle_reads_devotion_and_library_as_the_trigger_resolves() {
    let mut g = game();
    let island = take(&mut g, P1, "Island");
    g.player_mut(P1).library = vec![island; 2];
    let h = swords(&mut g, "Thassa's Oracle");
    let c = take(&mut g, P1, "Thassa's Oracle");
    zones::enter(&mut g, P1, c, Default::default()).unwrap();
    assert!(g.player(P1).exile.contains(&c), "{:?}", h.asked());
    assert!(!g.over, "devotion 0 is less than two cards: no win");
}

#[test]
fn karn_legacy_counts_as_the_trigger_resolves() {
    let mut g = game();
    perm(&mut g, P1, "Karn, Legacy Reforged");
    zones::make_tokens(&mut g, P1, Tokens { types: vec!["artifact"], ..Tokens::new(1, 1) }).unwrap();
    swords(&mut g, "Karn");
    turn::upkeep(&mut g, P1).unwrap();
    assert_eq!(g.player(P1).perms.len(), 1, "Karn was exiled in response");
    let c = take(&mut g, P1, "Mind Stone");
    assert!(
        sim_core::testkit::parts::can_pay_spell(&g, P1, c, 1, "", false)
            && !sim_core::testkit::parts::can_pay_spell(&g, P1, c, 2, "", false)
    );
}

#[test]
fn a_walkers_target_is_named_before_the_responses() {
    let mut g = game();
    let u = perm(&mut g, P1, "Ugin, the Ineffable");
    g.perm_mut(u).loyalty = Some(4);
    let big = perm(&mut g, P0, "Lathliss, Dragon Queen");
    let second = perm(&mut g, P0, "Archangel of Thune");
    swords(&mut g, "Lathliss");
    use_walker(&mut g, P1, u, "-3");
    assert!(!g.perm(big).on_bf);
    assert!(g.perm(second).on_bf, "Ugin's one target left: he may not turn to another");
}

#[test]
fn an_ais_enter_triggers_name_their_target_on_the_stack() {
    let mut bad = vec![];
    for name in ["Solitude", "Restoration Angel", "Felidar Guardian", "Kyodai, Soul of Kamigawa", "Phyrexian Delver"] {
        let mut g = game();
        perm(&mut g, P1, "Sol Ring");
        perm(&mut g, P1, "Wall of Omens");
        perm(&mut g, P0, "Grave Titan");
        let fodder = take(&mut g, P1, "Grave Titan");
        g.player_mut(P1).gy.push(fodder);
        hand(&mut g, P0, &["Swords to Plowshares"]);
        pool(&mut g, P0, &[('W', 1)]);
        seat(&mut g, P0, vec![pass(), pass(), pass(), pass()]);
        g.probe_audit = Some(Default::default());
        let c = take(&mut g, P1, name);
        zones::enter(&mut g, P1, c, Default::default()).unwrap();
        stack::settle_stack(&mut g).unwrap();
        let a = g.probe_audit.take().unwrap();
        if a.choose_passes == 0 || !a.late_choice.is_empty() {
            bad.push(format!("{name}: {} chosen at push, late: {:?}", a.choose_passes, a.late_choice));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

// ------------------------------------------------------------------ the choices a person makes

/// put p's own spell on the stack
fn on_stack(g: &mut Game, p: PlayerId, name: &str, ctx: Ctx) -> u32 {
    let c = take(g, p, name);
    let it = stack::spell_item(g, p, c, ctx, 3.0);
    stack::push_item(g, it)
}

/// use the ability of p's permanent m whose label holds `word`; false when it isn't listed
fn use_ability(g: &mut Game, p: PlayerId, m: PermId, word: &str) -> bool {
    let list = sim_core::human::abilities::permanent_abilities(g, p, m);
    let Some(a) = list.into_iter().find(|a| a.label.contains(word)) else { return false };
    assert_eq!((a.act)(g, p, m).unwrap(), None);
    true
}

#[test]
fn a_person_copies_their_spell_with_kitsa_and_stella_lee() {
    for copier in ["Kitsa, Otterball Elite", "Stella Lee, Wild Card"] {
        let mut g = game();
        g.active = Some(P0);
        let m = perm(&mut g, P0, copier);
        g.perm_mut(m).eot_pt = (2, 0);
        seat(&mut g, P0, vec![]);
        pool(&mut g, P0, &[('C', 2)]);
        assert!(!use_ability(&mut g, P0, m, "copy target"), "{copier}: nothing to copy");
        let cards = g.player(P0).hand.len();
        on_stack(&mut g, P0, "Night's Whisper", Default::default());
        if copier.starts_with("Stella") {
            assert!(!use_ability(&mut g, P0, m, "copy target"), "fewer than three spells");
            let c = take(&mut g, P0, "Dark Ritual");
            g.player_mut(P0).turn_casts = Some((g.turn_stamp(), vec![c; 3]));
        }
        assert!(sim_core::human::abilities::copier_ready(&g, P0), "{copier}");
        assert!(use_ability(&mut g, P0, m, "copy target"), "{copier}");
        stack::settle_stack(&mut g).unwrap();
        assert!(g.perm(m).tapped);
        assert_eq!(g.player(P0).hand.len() - cards, 4, "{copier}: the spell and its copy each draw 2");
    }
}

#[test]
fn a_person_turns_a_spell_to_spellskite() {
    let mut g = game();
    let titan = perm(&mut g, P0, "Grave Titan");
    let skite = perm(&mut g, P0, "Spellskite");
    seat(&mut g, P0, vec![pick(0), pick(0)]);
    pool(&mut g, P0, &[('U', 1)]);
    let id = on_stack(&mut g, P1, "Swords to Plowshares", Ctx { target: Some(titan), ..Default::default() });
    assert!(use_ability(&mut g, P0, skite, "Spellskite"));
    let aim = g.stack.iter().find(|x| x.id == id).map(|x| x.ctx.target);
    assert_eq!(aim, Some(Some(skite)));
}

#[test]
fn a_person_picks_the_land_of_a_typecycling_search() {
    for (card, land) in [("Angel of the Ruins", "Plains"), ("Canyon Crawler", "Swamp")] {
        let other = if land == "Plains" { "Godless Shrine" } else { "Blood Crypt" };
        let mut g = game();
        g.active = Some(P0);
        let cards = [land, other].map(|n| take(&mut g, P0, n));
        g.player_mut(P0).library = cards.to_vec();
        let c = hand(&mut g, P0, &[card])[0];
        pool(&mut g, P0, &[('C', 2)]);
        seat(&mut g, P0, vec![by_text("Godless"), by_text("Blood")]);
        if land == "Swamp" {
            seat(&mut g, P0, vec![by_text("Blood")]);
        }
        let f = g.registry.get(c).unwrap().hand_options.unwrap();
        let o = f(&mut g, c, P0, Some(false)).unwrap().pop().expect("offered to a person at any time");
        assert!(sim_core::ai::act::perform(&mut g, P0, &o.act.unwrap()).unwrap());
        assert_eq!(g.player(P0).hand, vec![cards[1]], "{card}: the chosen land");
    }
}

#[test]
fn a_person_chooses_the_creature_flare_of_fortitude_sacrifices() {
    let mut g = game();
    g.active = Some(P0);
    let keep = perm(&mut g, P0, "Wall of Omens");
    let give = perm(&mut g, P0, "Archangel of Thune");
    g.player_mut(P0).hand.clear();
    let c = hand(&mut g, P0, &["Flare of Fortitude"])[0];
    assert_eq!(sim_core::impls::t45_winota::flare_sacrifices(&g, P0), vec![keep, give]);
    let h = seat(&mut g, P0, vec![by_text("Archangel")]);
    let why = sim_core::human::human::apply(&mut g, P0, &json!({"do":"cast","card":0,"zone":"hand"})).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(give).on_bf && g.perm(keep).on_bf, "{why:?} {:?}", h.asked());
    assert!(g.player(P0).gy.contains(&c) && g.player(P0).life_locked);
}

/// an ability-language trigger's target is chosen as it goes on the stack: with that target gone in response it does
/// nothing, and the person is not asked for another (CR 603.3d, 608.2b)
#[test]
fn a_persons_compiled_enter_trigger_keeps_the_target_it_named() {
    let mut g = game();
    g.active = Some(P0);
    let titan = perm(&mut g, P1, "Grave Titan");
    let other = perm(&mut g, P1, "Llanowar Elves");
    hand(&mut g, P1, &["Swords to Plowshares"]);
    pool(&mut g, P1, &[('W', 1)]);
    let answers = responder(&mut g, P1, "Grave Titan");
    // names Grave Titan where it is offered; passes any priority
    let mine = Arc::new(ScriptHuman::from_fn(|r| {
        if r.kind == "priority" || r.kind == "respond" {
            return Answer::Action(json!({"do": "pass"}));
        }
        Answer::Pick(r.choices.iter().position(|x| x.contains("Grave Titan")).unwrap_or(0))
    }));
    g.humans.add(P0, mine.clone());
    let c = take(&mut g, P0, "Ravenous Chupacabra");
    zones::enter(&mut g, P0, c, Default::default()).unwrap();
    stack::flush_triggers(&mut g).unwrap();
    assert!(!g.perm(titan).on_bf, "exiled in response: {:?}", answers.asked());
    assert!(g.perm(other).on_bf, "the trigger does not pick another target: {:?}", mine.asked());
}

#[test]
fn a_person_returns_any_card_with_eternal_witness() {
    let mut g = game();
    g.active = Some(P0);
    let cards = ["Grave Titan", "Counterspell"].map(|n| take(&mut g, P0, n));
    g.player_mut(P0).gy.extend(cards);
    let h = seat(&mut g, P0, vec![by_text("Grave Titan")]);
    let c = take(&mut g, P0, "Eternal Witness");
    zones::enter(&mut g, P0, c, Default::default()).unwrap();
    stack::flush_triggers(&mut g).unwrap();
    assert!(g.player(P0).hand.contains(&cards[0]), "{:?}", h.asked());
    assert!(g.player(P0).gy.contains(&cards[1]));
}

#[test]
fn a_person_chooses_the_player_exhibition_tidecaller_mills() {
    let mut g = game();
    g.active = Some(P0);
    perm(&mut g, P0, "Exhibition Tidecaller");
    let c = hand(&mut g, P0, &["Night's Whisper"])[0];
    pool(&mut g, P0, &[('B', 2)]);
    let h = seat(&mut g, P0, vec![pick(0)]);
    let (mine, theirs) = (g.player(P0).library.len(), g.player(P1).library.len());
    cast::cast_card(&mut g, P0, c, "hand", Default::default()).unwrap();
    assert_eq!(mine - g.player(P0).library.len(), 5, "three milled and two drawn: {:?}", h.asked());
    assert_eq!(g.player(P1).library.len(), theirs);
}

/// a person who casts the first card in their hand at the first priority whose prompt holds `when`, choosing what holds
/// `want`
fn responds_to(g: &mut Game, p: PlayerId, when: &'static str, want: &'static str) -> Arc<ScriptHuman> {
    let mut done = false;
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" || r.kind == "respond" {
            let now = !done && r.prompt.contains(when);
            done |= now;
            Answer::Action(if now { json!({"do":"cast","card":0}) } else { json!({"do":"pass"}) })
        } else if r.choices.is_empty() {
            Answer::Yes
        } else {
            Answer::Pick(r.choices.iter().position(|c| c.contains(want)).unwrap_or(0))
        }
    }));
    g.humans.add(p, h.clone());
    h
}

#[test]
fn tyvars_untap_is_one_ability_with_its_creature_named_on_activation() {
    let mut g = game();
    let t = perm(&mut g, P1, "Tyvar, Jubilant Brawler");
    g.perm_mut(t).loyalty = Some(3);
    let big = perm(&mut g, P1, "Lathliss, Dragon Queen");
    let second = perm(&mut g, P1, "Archangel of Thune");
    g.perm_mut(big).tapped = true;
    g.perm_mut(second).tapped = true;
    hand(&mut g, P0, &["Swords to Plowshares"]);
    pool(&mut g, P0, &[('W', 1)]);
    let h = responder(&mut g, P0, "Lathliss");
    use_walker(&mut g, P1, t, "+1");
    assert!(!g.perm(big).on_bf, "{:?}", h.asked());
    assert!(g.perm(second).tapped, "the creature it named is gone: no other is untapped");
}

#[test]
fn a_person_names_the_creature_tyvar_untaps() {
    let mut g = game();
    let t = perm(&mut g, P0, "Tyvar, Jubilant Brawler");
    g.perm_mut(t).loyalty = Some(3);
    let big = perm(&mut g, P0, "Lathliss, Dragon Queen");
    let second = perm(&mut g, P0, "Archangel of Thune");
    g.perm_mut(big).tapped = true;
    g.perm_mut(second).tapped = true;
    g.active = Some(P0);
    let h = responder(&mut g, P0, "Archangel");
    use_walker(&mut g, P0, t, "+1");
    assert!(g.perm(big).tapped && !g.perm(second).tapped, "{:?}", h.asked());
}

/// Sorin's second +1: the sacrifice is made as the ability resolves; the trigger it makes names its target as it is put
/// on the stack, and does nothing (no life either) if that target is gone
#[test]
fn sorins_reflexive_trigger_names_its_target_before_the_responses() {
    let mut g = game();
    let s = perm(&mut g, P1, "Sorin, Imperious Bloodlord");
    g.perm_mut(s).loyalty = Some(4);
    zones::make_tokens(&mut g, P1, Tokens { types: vec!["vampire"], ..Tokens::new(1, 1) }).unwrap();
    let big = perm(&mut g, P0, "Grim Hireling");
    let second = perm(&mut g, P0, "Blood Artist");
    hand(&mut g, P0, &["Swords to Plowshares"]);
    pool(&mut g, P0, &[('W', 1)]);
    let h = responds_to(&mut g, P0, "3 damage", "Grim Hireling");
    let life = (g.player(P0).life, g.player(P1).life);
    let f = g.registry.get(g.perm(s).card()).copied().unwrap().options.unwrap();
    let mut os = f(&mut g, s, P1, Some(false)).unwrap().into_iter().filter(|o| o.label.ends_with("+1"));
    let o = os.nth(1).expect("the sacrifice is offered");
    assert!(sim_core::ai::act::perform(&mut g, P1, &o.act.unwrap()).unwrap());
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(big).on_bf, "{:?}", h.asked());
    assert!(g.perm(second).on_bf, "the trigger may not turn to another creature");
    assert_eq!(g.player(P1).life, life.1, "every target gone: no life either");
}

/// p's precombat-main Saga hook for m
fn saga_main1(g: &mut Game, m: PermId) {
    let p = g.perm(m).owner;
    let f = g.registry.get(g.perm(m).card()).unwrap().main1.unwrap();
    f(g, m, p).unwrap();
    stack::settle_stack(g).unwrap();
}

#[test]
fn the_eldest_reborn_names_its_card_before_the_responses() {
    let mut g = game();
    let s = perm(&mut g, P1, "The Eldest Reborn");
    saga_main1(&mut g, s);
    for (p, name) in [(P0, "Lathliss, Dragon Queen"), (P1, "Grim Hireling")] {
        let c = take(&mut g, p, name);
        g.player_mut(p).gy.push(c);
    }
    hand(&mut g, P0, &["Noxious Revival"]);
    pool(&mut g, P0, &[('G', 1)]);
    let h = responds_to(&mut g, P0, "reanimate", "Lathliss");
    saga_main1(&mut g, s);
    assert!(perms_named(&g, P1, "Lathliss, Dragon Queen").is_empty(), "{:?}", h.asked());
    assert!(perms_named(&g, P1, "Grim Hireling").is_empty(), "the card it named is gone: no other comes back");
}

#[test]
fn a_reanimated_card_of_an_opponent_stays_theirs() {
    let mut g = game();
    let s = perm(&mut g, P1, "The Eldest Reborn");
    saga_main1(&mut g, s);
    let c = take(&mut g, P0, "Lathliss, Dragon Queen");
    g.player_mut(P0).gy.push(c);
    saga_main1(&mut g, s);
    let m = perms_named(&g, P1, "Lathliss, Dragon Queen");
    assert_eq!(m.len(), 1);
    zones::die(&mut g, m[0], sim_core::sym::intern("destroy")).unwrap();
    assert!(g.player(P0).gy.contains(&c) && !g.player(P1).gy.contains(&c), "it goes to its owner's graveyard");
}

#[test]
fn bahamuts_chapter_names_its_permanent_before_the_responses() {
    let mut g = game();
    let big = perm(&mut g, P0, "Lathliss, Dragon Queen");
    let second = perm(&mut g, P0, "Archangel of Thune");
    swords(&mut g, "Lathliss");
    perm(&mut g, P1, "Summon: Bahamut");
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(big).on_bf);
    assert!(g.perm(second).on_bf, "the target it named is gone: nothing else is destroyed");
}

#[test]
fn a_person_is_offered_only_nonland_permanents_by_bahamut() {
    let mut g = game();
    g.active = Some(P0);
    perm(&mut g, P1, "Lathliss, Dragon Queen");
    lands(&mut g, P1, "Island", 1, false);
    let h = responder(&mut g, P0, "Lathliss");
    perm(&mut g, P0, "Summon: Bahamut");
    stack::settle_stack(&mut g).unwrap();
    let asked = h.asked();
    let q = asked.iter().find(|r| r.prompt.contains("Bahamut") && !r.choices.is_empty()).expect("asked");
    assert!(q.choices.iter().all(|c| !c.contains("Island")), "{:?}", q.choices);
    assert!(perms_named(&g, P1, "Lathliss, Dragon Queen").is_empty());
}

#[test]
fn a_saga_counts_one_lore_counter_a_turn_with_a_person_at_the_table() {
    let mut g = game();
    responder(&mut g, P0, "none");
    let s = perm(&mut g, P1, "The Eldest Reborn");
    stack::settle_stack(&mut g).unwrap();
    turn::continue_turn(&mut g, P1, Step::Start).unwrap();
    assert_eq!(g.perm(s).data.int(DataKey::Lore), 2);
}
