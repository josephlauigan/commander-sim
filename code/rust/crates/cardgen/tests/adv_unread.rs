//! Adversarial tests of the unread-text check (`cardgen/src/unread.rs`), by a reviewer who wrote none of it. A test that
//! fails for an open defect is ignored with its reason and states what should happen; the others are attacks that held.
use cardgen::audit::engine_db_from;
use cardgen::cd::Cd;
use cardgen::data::Project;
use cardgen::export::Inputs;
use cardgen::json::{J, Obj};
use cardgen::scryfall::key;
use cardgen::unread::{Baseline, CardText, State, annotate, check, collect, collect_with, open_tests, regenerate};
use sim_core::cards::CardDb;
use sim_core::hooks::{CardImpl, Registry};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;

type Built = BTreeMap<String, Cd>;

fn project() -> Project {
    Project::new(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.."))
}

fn baseline() -> Baseline {
    Baseline::parse(include_str!("fixtures/unread_known.json")).unwrap()
}

fn open() -> BTreeSet<String> {
    open_tests(&project().root).unwrap()
}

fn fixture() -> &'static Vec<CardText> {
    static F: OnceLock<Vec<CardText>> = OnceLock::new();
    F.get_or_init(|| {
        let inp = Inputs::load(&project()).unwrap();
        collect(&inp, &inp.build().cards, false, None).unwrap()
    })
}

fn engine() -> (CardDb, Registry) {
    engine_db_from(&std::fs::read_to_string(project().data("cards.json")).unwrap()).unwrap()
}

/// The check's failures with the engine's registry changed.
fn after_registry(change: impl FnOnce(&CardDb, &mut Registry)) -> Vec<String> {
    let inp = Inputs::load(&project()).unwrap();
    let (db, mut reg) = engine();
    change(&db, &mut reg);
    check(&collect_with(&inp, &inp.build().cards, &db, &reg, false, None).unwrap(), &baseline(), &open())
}

fn names_it(failures: &[String], name: &str) -> bool {
    failures.iter().any(|f| f.starts_with(&format!("{name} |")))
}

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let out = Command::new("mktemp").args(["-d", "/tmp/adv-unread.XXXXXXXX"]).output().unwrap();
        assert!(out.status.success());
        Self(PathBuf::from(String::from_utf8(out.stdout).unwrap().trim()))
    }
    fn write(&self, name: &str, text: &str) {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    /// what the check reads as open in a witness file holding `text`
    fn open(&self, text: &str) -> BTreeSet<String> {
        self.write("rust/crates/sim-core/tests/card_text_fixture.rs", text);
        open_tests(&self.0).unwrap()
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

// ================================================================== a fault leaves the baseline without a decision
#[test]
#[ignore = "advt: a faulty card that leaves its deck and comes back is no longer faulty, open"]
fn a_fault_survives_a_swap_out_and_back() {
    // Mondrak's doubling is not implemented at all (four audit lines, no witness), and only captain_sisay plays it
    let name = "Mondrak, Glory Dominus";
    let base = baseline();
    assert_eq!((base.cards[name].state, base.cards[name].why.len()), (State::Faulty, 4));
    let inp = Inputs::load(&project()).unwrap();
    let built = inp.build().cards;
    let mut cards = collect(&inp, &built, false, None).unwrap();
    let i = cards.iter().position(|c| c.name == name).unwrap();
    let mondrak = cards.remove(i);
    let swapped_out = regenerate(&cards, &base, &open()); // the documented command after the swap
    assert!(check(&cards, &swapped_out, &open()).is_empty(), "the swap itself is settled");
    cards.insert(i, mondrak);
    let back = regenerate(&cards, &swapped_out, &open()); // and after the swap back
    assert!(check(&cards, &back, &open()).is_empty(), "nothing asks for a review");
    let state = back.cards.get(name).map(|r| (r.state, r.why.len()));
    assert_eq!(state, Some((State::Faulty, 4)), "the known fault is gone from the baseline");
}

#[test]
#[ignore = "advt: renaming a witness and regenerating drops the fault it stood for, open"]
fn a_fault_survives_a_renamed_witness() {
    let mut now = open();
    let mut lost = vec![];
    let base = baseline();
    for (name, r) in &base.cards {
        if r.state == State::Faulty && r.why.iter().all(|w| w.starts_with("witness ")) {
            for w in &r.why {
                let w = w.strip_prefix("witness ").unwrap();
                assert!(now.remove(w));
                now.insert(format!("{w}_renamed")); // still ignored, still failing
            }
            lost.push(name.clone());
        }
    }
    assert_eq!(lost.len(), 12, "cards whose only reason is a witness: {lost:?}");
    let new = regenerate(fixture(), &base, &now);
    lost.retain(|n| new.cards.get(n).is_none_or(|r| r.state != State::Faulty));
    assert!(lost.is_empty(), "no longer faulty, though no test was repaired: {lost:?}");
}

#[test]
fn a_faulty_or_unread_card_never_becomes_read() {
    // whatever happens to digests, decks and witnesses, regenerating gives "read" only where it was, unchanged
    let base = baseline();
    for (now, cards) in [(open(), fixture().len()), (BTreeSet::new(), fixture().len()), (open(), 900)] {
        let mut old = baseline();
        for r in old.cards.values_mut().step_by(2) {
            r.digest.tags.push('x');
        }
        let new = regenerate(&fixture()[..cards], &old, &now);
        for (n, r) in &new.cards {
            if r.state == State::Read {
                assert_eq!(base.cards[n].state, State::Read, "{n}");
                assert_eq!(old.cards[n].digest, r.digest, "{n}");
            }
        }
    }
}

// ================================================================== what the digest leaves out
#[test]
#[ignore = "advt: a loyalty ability removed or repriced and an Aura's changed bonus leave the digest alone, open"]
fn a_changed_walker_or_aura_table_fails() {
    // data in the registry, not a function body: what the printed abilities and bonuses are compared with
    let (db, reg) = engine();
    let mut silent = vec![];
    let failures = after_registry(|db, reg| {
        for c in fixture() {
            let Some(old) = reg.get(db.id(&c.name).unwrap()).copied() else { continue };
            let imp = reg.card(db, &c.name).unwrap();
            if let Some(w) = old.walker.filter(|w| w.len() > 1) {
                imp.walker = Some(&w[..w.len() - 1]); // the last ability is gone
            }
            if let Some(a) = old.aura {
                imp.aura = Some(Box::leak(Box::new(sim_core::impls::common::AuraSpec { pow: a.pow + 10, ..*a })));
            }
        }
    });
    let mut n = 0;
    for c in fixture() {
        let Some(imp) = reg.get(db.id(&c.name).unwrap()) else { continue };
        if imp.aura.is_some() || imp.walker.is_some_and(|w| w.len() > 1) {
            n += 1;
            if !names_it(&failures, &c.name) {
                silent.push(&c.name);
            }
        }
    }
    assert!(silent.is_empty(), "{} of {n} changed cards pass: {silent:?}", silent.len());
}

#[test]
#[ignore = "advt: how a hook runs (at once, on the stack, with a target) is not in the digest, open"]
fn a_changed_trigger_flag_fails() {
    // the same functions, but run at once where they waited on the stack for responses, or the other way round
    let (db, reg) = engine();
    let flags = |i: &CardImpl| {
        i.at_once
            | i.enter_trigger
            | i.enter_queues
            | i.enter_setup
            | i.late
            | i.first
            | i.checks_on_trigger
            | i.push_choice
    };
    let flagged: Vec<&str> = fixture()
        .iter()
        .map(|c| c.name.as_str())
        .filter(|n| reg.get(db.id(n).unwrap()).is_some_and(|i| flags(i) != 0))
        .collect();
    assert!(flagged.contains(&"Thassa's Oracle"));
    let failures = after_registry(|db, reg| {
        for n in &flagged {
            let imp = reg.card(db, n).unwrap();
            (imp.at_once, imp.enter_trigger, imp.enter_queues, imp.enter_setup) = (0, 0, 0, 0);
            (imp.late, imp.first, imp.checks_on_trigger, imp.push_choice) = (0, 0, 0, 0);
        }
    });
    let silent = flagged.iter().filter(|n| !names_it(&failures, n)).count();
    assert_eq!(silent, 0, "of {} cards whose triggers now run another way", flagged.len());
}

#[test]
#[ignore = "advt: a guarded card's new unread clause is not named by the failure or kept in the baseline, open"]
fn a_new_unread_clause_on_a_guarded_card_is_named() {
    // the compiler reads nothing of the new line, and says so for a card without a digest
    let clause = "Skip your next turn";
    let mut inp = Inputs::load(&project()).unwrap();
    for name in ["Near-Death Experience", "Emerald Medallion"] {
        let mut rec = inp.cache.get(name).unwrap().clone();
        let J::Obj(o) = &mut rec else { unreachable!() };
        let text = format!("{}\n{clause}.", o.get("oracle_text").and_then(J::as_str).unwrap());
        o.set("oracle_text", text);
        inp.cache.insert(key(name), rec);
    }
    let cards = collect(&inp, &inp.build().cards, false, None).unwrap();
    let failures = check(&cards, &baseline(), &open());
    let new = regenerate(&cards, &baseline(), &open());
    let named = |n: &str| {
        (
            failures.iter().any(|f| f.starts_with(n) && f.contains(clause)),
            new.strings.get(n).is_some_and(|s| s.iter().any(|s| s.contains(clause))),
        )
    };
    assert_eq!(named("Emerald Medallion"), (true, true), "control: the compiler alone: {failures:?}");
    assert_eq!(named("Near-Death Experience"), (true, true), "(in the message, in the baseline): {failures:?}");
}

// ================================================================== which witnesses are open
#[test]
fn ordinary_ignored_tests_are_open_and_repaired_ones_are_not() {
    let s = Scratch::new();
    let one = BTreeSet::from(["witness".to_string()]);
    assert_eq!(s.open("#[test]\n#[ignore = \"open \\\"x\\\"\"]\nfn witness() {}"), one);
    assert_eq!(s.open("#[ignore]\n#[test]\nfn witness() {}"), one);
    assert_eq!(s.open("open!(\n    witness,\n    \"open\",\n    run()\n);"), one);
    assert!(s.open("#[test]\nfn witness() {}").is_empty());
}

#[test]
#[ignore = "advt: ignored tests written in other legal ways are taken for repaired, open"]
fn every_way_to_ignore_a_test_is_open() {
    let s = Scratch::new();
    let missed: Vec<_> = [
        ("a reason over two lines", "#[test]\n#[ignore = \"card-text: a long reason, \\\n    open\"]\nfn witness() {}"),
        ("a comment after the attribute", "#[test]\n#[ignore = \"open\"] // F5\nfn witness() {}"),
        ("a doc comment after the attribute", "#[test]\n#[ignore = \"open\"]\n/// CR 603.2\nfn witness() {}"),
        ("an attribute over two lines", "#[test]\n#[ignore =\n    \"open\"\n]\nfn witness() {}"),
        ("cfg_attr", "#[test]\n#[cfg_attr(all(), ignore = \"open\")]\nfn witness() {}"),
    ]
    .into_iter()
    .filter(|(_, text)| !s.open(text).contains("witness"))
    .map(|(what, _)| what)
    .collect();
    assert!(missed.is_empty(), "{missed:?}");
}

#[test]
#[ignore = "advt: a comment or another file's test of the same name keeps a repaired witness open, open"]
fn a_repaired_witness_is_not_kept_open_by_other_text() {
    let s = Scratch::new();
    let repaired = "#[test]\nfn witness() {}\n";
    assert!(s.open(repaired).is_empty());
    let commented = s.open(&format!("{repaired}// open!(witness, \"card-text: the old reason, open\", run());\n"));
    s.write("rust/crates/sim-core/tests/card_text_other.rs", "#[test]\n#[ignore]\nfn witness() {}\n");
    let twin = s.open(repaired);
    assert!(commented.is_empty() && twin.is_empty(), "comment: {commented:?}; same name elsewhere: {twin:?}");
}

// ================================================================== the command
#[test]
#[ignore = "advt: the report prints a stale \"read\" for a card that changed since, open"]
fn the_report_does_not_call_a_changed_card_read() {
    let base = baseline();
    let name = "Counterspell";
    assert_eq!(base.cards[name].state, State::Read);
    let inp = Inputs::load(&project()).unwrap();
    let mut built = inp.build().cards;
    assert!(mutants(&built[name]).into_iter().any(|(k, cd)| {
        let hit = k == "clause" || k == "tag";
        if hit {
            built.insert(name.into(), cd);
        }
        hit
    }));
    let mut cards = collect(&inp, &built, false, None).unwrap();
    assert!(names_it(&check(&cards, &base, &open()), name));
    annotate(&mut cards, &base);
    assert_ne!(cards.iter().find(|c| c.name == name).unwrap().review, State::Read, "nobody read this version");
}

#[test]
fn the_baseline_is_stable_and_export_changes_nothing() {
    let a = regenerate(fixture(), &baseline(), &open()).render();
    assert_eq!(a, include_str!("fixtures/unread_known.json"));
    assert_eq!(a, regenerate(fixture(), &Baseline::parse(&a).unwrap(), &open()).render());
    let s = Scratch::new();
    let out = Command::new(env!("CARGO_BIN_EXE_cardgen"))
        .arg("--root")
        .arg(project().root)
        .args(["export", "--offline", "--out"])
        .arg(&s.0)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    for f in ["cards.json", "decks.json"] {
        assert_eq!(std::fs::read(s.0.join(f)).unwrap(), std::fs::read(project().data(f)).unwrap(), "{f}");
    }
}

#[test]
#[ignore = "advt: two branches that review neighbouring cards conflict in the baseline, open"]
fn reviews_of_neighbouring_cards_merge() {
    let base = baseline();
    let (a, b) = ("Night's Whisper", "Nim Deathmantle"); // two lines that touch
    let s = Scratch::new();
    s.write("base", &base.render());
    for (file, name) in [("left", a), ("right", b)] {
        let mut mine = baseline();
        mine.cards.get_mut(name).unwrap().why.push("another reason".into());
        s.write(file, &mine.render());
    }
    let out = Command::new("git")
        .args(["merge-file", "-p"])
        .args(["left", "base", "right"].map(|f| s.0.join(f)))
        .output()
        .unwrap();
    let merged = Baseline::parse(&String::from_utf8(out.stdout).unwrap());
    assert!(merged.is_ok(), "{:?}", merged.err());
}

// ================================================================== which cards have a digest
#[test]
fn every_card_with_code_an_override_or_hand_tags_has_a_digest() {
    let inp = Inputs::load(&project()).unwrap();
    let built = inp.build().cards;
    let (db, reg) = engine();
    let mut n = 0;
    for c in fixture() {
        let d = db.by_name(&c.name).unwrap();
        let slots = reg.get(d.id).map(|r| {
            let mut s = r.slots();
            s.retain(|s| *s != "land_etb" || !sim_core::impls::t6_lands::is_default_land_etb(r));
            s
        });
        let overridden = inp.overrides.iter().any(|(n, e)| *n == c.name && e.is_override());
        let hand = built[&c.name].source == "manual" || built[&c.name].pool_override;
        if slots.is_some_and(|s| !s.is_empty()) || overridden || hand || d.named.is_some() || d.repl.is_some() {
            assert!(c.by_digest, "{} runs from code, hand tags or an override and has no digest", c.name);
            n += 1;
        }
    }
    assert!(n > 1100, "{n}");
}

// ================================================================== mutations
fn mutate(v: &mut J, kind: &str, k: &mut usize) -> bool {
    // the k-th place of that kind in the compiled ability
    let hit = |k: &mut usize| {
        *k = k.wrapping_sub(1);
        *k == usize::MAX
    };
    match v {
        J::Obj(o) => {
            for i in 0..o.0.len() {
                let is_filter = o.0[i].0 == "filter";
                match &mut o.0[i].1 {
                    J::Int(n) if kind == "number" => {
                        if hit(k) {
                            *n += 1;
                            return true;
                        }
                    }
                    J::Obj(f) if kind == "filter word" && is_filter => {
                        for j in 0..f.0.len() {
                            if hit(k) {
                                f.0.remove(j);
                                return true;
                            }
                        }
                    }
                    inner => {
                        if mutate(inner, kind, k) {
                            return true;
                        }
                    }
                }
            }
            false
        }
        J::Arr(a) => a.iter_mut().any(|v| mutate(v, kind, k)),
        _ => false,
    }
}

/// Every single loss a card's record can suffer: a compiled clause, a tag, a tag's or ability's number, a filter word, a
/// keyword.
fn mutants(cd: &Cd) -> Vec<(&'static str, Cd)> {
    let mut out = vec![];
    let dsl = cd.dsl.clone().unwrap_or_default();
    for i in 0..dsl.len() {
        let mut m = cd.clone();
        m.dsl.as_mut().unwrap().remove(i);
        out.push(("clause", m));
        for kind in ["number", "filter word"] {
            for k in 0.. {
                let mut j = J::Obj(dsl[i].clone());
                if !mutate(&mut j, kind, &mut { k }) {
                    break;
                }
                let J::Obj(o) = j else { unreachable!() };
                let mut m = cd.clone();
                m.dsl.as_mut().unwrap()[i] = o;
                out.push((kind, m));
            }
        }
    }
    // ("bomb" is also the field `cd.bomb`, which stays: the digest and the engine read the same either way)
    for i in (0..cd.tags.0.len()).filter(|&i| cd.tags.0[i].0 != "bomb") {
        let mut m = cd.clone();
        m.tags.0.remove(i);
        out.push(("tag", m));
        if let J::Str(s) = &cd.tags.0[i].1 {
            if let Ok(n) = s.parse::<i64>() {
                let mut m = cd.clone();
                m.tags.0[i].1 = J::Str((n + 1).to_string());
                out.push(("number", m));
            }
        }
    }
    for kw in &cd.kws {
        let mut m = cd.clone();
        m.kws.remove(kw);
        out.push(("keyword", m));
    }
    out
}

/// The card's code with its i-th filled slot emptied.
fn without_slot(imp: &CardImpl, i: usize) -> Option<(&'static str, CardImpl)> {
    let slot = *imp.slots().get(i)?;
    let mut out = *imp;
    macro_rules! clear { ($($s:ident)*) => { match slot { $(stringify!($s) => out.$s = None,)* _ => return None } } }
    clear!(etb enter_copy leaves dies self_dies self_exiled upkeep end_step main1 main2 draw landfall cast attack
        attack_counts combat_damage options alt_cost cost can_cast cast_counter attack_tax attack_cap grant_kw
        prevent_damage no_lifegain enters_tapped player_hexproof lose_life gain_life sba min_cost mana_lock
        no_creature_mana no_artifact_mana nonland_mana_bonus treasure_bonus land_mana land_colorless extra_mana
        mana_tapped steal_draw trigger_copies search_limit uncounterable no_graveyard resolve gy_options hand_options
        extra_lands lands_from_gy lands_from_top blocks sacrifice land_play token_created discard discard_batch land_gy
        hand_defend land_defend land_options land_upkeep gy_dies gy_landfall gy_upkeep hand_cast hand_opp_cast
        hand_blocks hand_attack ninjutsu defend skip_draw creature_to_gy copycast combat_start each_combat cards_to_gy
        monarch exiled_from_bf loyalty_extra self_cast as_enters self_regen on_tap_land on_tap_perm dyn_mana_land
        dyn_mana_perm land_etb land_enters land_cols crew tokens_enter rebound self_pt prio spell_imp pval gy_hate
        blood_moon proliferate_extra saga self_cost cast_x auto_x aura walker);
    Some((slot, out))
}

/// kind -> group -> (mutants, unseen, names of the cards with an unseen one)
type Rates = BTreeMap<String, BTreeMap<&'static str, (usize, usize, BTreeSet<String>)>>;

fn tally(rates: &mut Rates, kind: &str, c: &CardText, seen: bool) {
    for group in ["owned", "cEDH", "other pool"].into_iter().filter(|g| c.groups.contains(*g)) {
        let by = if c.by_digest { "digest" } else { "compiler" };
        let r = rates.entry(format!("{kind} | {by}")).or_default().entry(group).or_default();
        r.0 += 1;
        if !seen {
            r.1 += 1;
            r.2.insert(c.name.clone());
        }
    }
}

/// Every mutation of every card of every deck, one per card and round: a card's failures do not depend on another's.
fn census() -> Rates {
    let mut rates = Rates::new();
    let (base, open) = (baseline(), open());
    let inp = Inputs::load(&project()).unwrap();
    let built = inp.build().cards;
    let (db, reg) = engine();
    let failing = |inp: &Inputs, built: &Built, reg: &Registry| -> BTreeSet<String> {
        let cards = collect_with(inp, built, &db, reg, false, None).unwrap();
        check(&cards, &base, &open).iter().map(|f| f.split(" | ").next().unwrap().to_string()).collect()
    };
    let all: BTreeMap<&str, Vec<(&'static str, Cd)>> =
        fixture().iter().map(|c| (c.name.as_str(), mutants(&built[&c.name]))).collect();
    for round in 0..all.values().map(Vec::len).max().unwrap() {
        let mut b = built.clone();
        for (n, ms) in &all {
            if let Some((_, cd)) = ms.get(round) {
                b.insert(n.to_string(), cd.clone());
            }
        }
        let failed = failing(&inp, &b, &reg);
        for c in fixture() {
            if let Some((kind, _)) = all[c.name.as_str()].get(round) {
                tally(&mut rates, kind, c, failed.contains(&c.name));
            }
        }
    }
    for round in 0.. {
        let mut r = engine().1;
        let mut hit = BTreeSet::new();
        for c in fixture() {
            let imp = reg.get(db.id(&c.name).unwrap());
            if let Some((slot, m)) = imp.and_then(|i| without_slot(i, round)) {
                if slot != "land_etb" || !sim_core::impls::t6_lands::is_default_land_etb(imp.unwrap()) {
                    *r.card(&db, &c.name).unwrap() = m;
                }
                hit.insert((&c.name, slot));
            }
        }
        if hit.is_empty() {
            break;
        }
        let failed = failing(&inp, &built, &r);
        for c in fixture() {
            if let Some((_, slot)) = hit.iter().find(|h| *h.0 == c.name) {
                if *slot != "land_etb" || c.digest.hooks.contains("land_etb") {
                    tally(&mut rates, "hook", c, failed.contains(&c.name));
                }
            }
        }
    }
    // Scryfall's text changes, and the card is built again from it
    for (kind, change) in [
        ("text: a line added", (|t| Some(format!("{t}\nYou gain 1 life."))) as fn(&str) -> Option<String>),
        ("text: the last line gone", |t| t.rsplit_once('\n').map(|(a, _)| a.to_string())),
        ("text: a number changed", |t| {
            let i = t.find(|c: char| ('1'..='8').contains(&c))?;
            let n = t.as_bytes()[i] - b'0' + 1;
            Some(format!("{}{n}{}", &t[..i], &t[i + 1..]))
        }),
        ("text: \"you control\" gone", |t| t.contains(" you control").then(|| t.replacen(" you control", "", 1))),
        ("text: \"may\" gone", |t| t.contains(" may ").then(|| t.replacen(" may ", " ", 1))),
        ("text: \"another\" to \"a\"", |t| t.contains("another ").then(|| t.replacen("another ", "a ", 1))),
    ] {
        let mut inp = Inputs::load(&project()).unwrap();
        let mut hit = BTreeSet::new();
        for c in fixture() {
            let mut rec = inp.cache.get(&c.name).unwrap().clone();
            let J::Obj(o) = &mut rec else { unreachable!() };
            let front: &mut Obj = match o.0.iter_mut().find(|(k, _)| k == "card_faces") {
                Some((_, J::Arr(f))) if !f.is_empty() => match &mut f[0] {
                    J::Obj(o) => o,
                    _ => unreachable!(),
                },
                _ => o,
            };
            let Some(text) = front.get("oracle_text").and_then(J::as_str).and_then(change) else { continue };
            front.set("oracle_text", text);
            inp.cache.insert(key(&c.name), rec);
            hit.insert(c.name.clone());
        }
        let b = inp.build().cards;
        let failed = failing(&inp, &b, &reg);
        for c in fixture().iter().filter(|c| hit.contains(&c.name)) {
            tally(&mut rates, kind, c, failed.contains(&c.name));
        }
    }
    rates
}

#[test]
fn no_mutation_of_a_guarded_card_passes() {
    let rates = census();
    for (kind, groups) in &rates {
        for (group, (n, unseen, names)) in groups {
            let some: Vec<_> = names.iter().take(6).collect();
            eprintln!("MUTATION {kind} | {group}: {unseen} of {n} unseen; {some:?}");
        }
    }
    let bad: Vec<_> = rates.iter().filter(|(k, g)| k.ends_with("digest") && g.values().any(|r| r.1 > 0)).collect();
    assert!(bad.is_empty(), "{bad:?}");
}
