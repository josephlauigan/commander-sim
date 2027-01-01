//! The things the README tells you to do, done on a scratch copy of the repository's data and deck lists: add a card by
//! hand, add an override, change a deck, audit. Nothing here touches the network (`--offline` paths only) or the real
//! files.

use cardgen::data::Project;
use cardgen::export::{Inputs, export};
use cardgen::json::{self, J};
use cardgen::update_deck::{Options, run};
use std::path::{Path, PathBuf};

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let t = to.join(e.file_name());
        if e.path().is_dir() {
            copy_dir(&e.path(), &t);
        } else {
            std::fs::copy(e.path(), &t).unwrap();
        }
    }
}

/// a scratch repository: data/, decklists/ and tests/fixtures/
fn scratch(name: &str) -> Project {
    let real = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&root);
    copy_dir(&real.join("data"), &root.join("data"));
    copy_dir(&sim_core::layout::decklists(&real), &root.join("decklists"));
    copy_dir(&real.join("tests/fixtures"), &root.join("tests/fixtures"));
    Project::new(root)
}

fn card<'a>(cards: &'a J, name: &str) -> &'a J {
    cards
        .get("cards")
        .unwrap()
        .as_arr()
        .unwrap()
        .iter()
        .find(|c| c.s_or("name") == name)
        .unwrap_or_else(|| panic!("no card {name}"))
}

fn append(p: &Project, file: &str, text: &str) {
    let path = p.data(file);
    let mut s = std::fs::read_to_string(&path).unwrap();
    s.push_str(text);
    std::fs::write(path, s).unwrap();
}

#[test]
fn a_hand_tagged_card_appears_in_cards_json() {
    let p = scratch("hand_card");
    append(&p, "carddb.txt", "Test Widget|A|2U|rock=2:C sac\n");
    let e = export(&Inputs::load(&p).unwrap()).unwrap();
    let cards = json::parse(&e.cards_json).unwrap();
    let c = card(&cards, "Test Widget");
    assert_eq!(c.s("source"), Some("manual"));
    assert_eq!(c.get("generic"), Some(&J::Int(2)));
    assert_eq!(c.s("pips"), Some("U"));
    assert_eq!(c.get("tags").unwrap().s("rock"), Some("2:C"));
    assert_eq!(c.get("tags").unwrap().get("sac"), Some(&J::Bool(true)));
}

#[test]
fn an_override_replaces_a_cards_abilities_and_adds_hints() {
    let p = scratch("override");
    // Cancel is built from its Oracle text (Lightning Bolt would be hand-tagged)
    let before = json::parse(&export(&Inputs::load(&p).unwrap()).unwrap().cards_json).unwrap();
    assert_eq!(card(&before, "Cancel").s("source"), Some("scryfall+dsl"));
    append(
        &p,
        "card_overrides.toml",
        "\n[\"Cancel\"]\ntags = \"burn\"\ndsl = [{type = \"spell\", effects = [{do = \"damage\", n = 2, to = {sel = \"any_target\"}}]}]\nstatus = \"Full\"\nnote = \"test\"\n",
    );
    let after = json::parse(&export(&Inputs::load(&p).unwrap()).unwrap().cards_json).unwrap();
    let c = card(&after, "Cancel");
    assert_eq!(c.s("source"), Some("pool"));
    let tags = c.get("tags").unwrap();
    assert_eq!(tags.get("burn"), Some(&J::Bool(true)));
    assert_eq!(tags.s("rem"), Some("dmg2")); // hint from the ability
    assert_eq!(tags.get("face"), Some(&J::Bool(true)));
    assert_eq!(c.get("dsl").unwrap().as_arr().unwrap().len(), 1);
}

#[test]
fn a_card_without_scryfall_data_is_an_error_offline() {
    let p = scratch("missing");
    let path = p.root.join("decklists/pool/t1-high-b2-low-b3");
    let f = std::fs::read_dir(&path).unwrap().next().unwrap().unwrap().path();
    let text = std::fs::read_to_string(&f).unwrap().replacen("```\n", "```\n1 Zzz Not A Card\n", 1);
    std::fs::write(&f, text).unwrap();
    let inp = Inputs::load(&p).unwrap();
    assert_eq!(inp.uncached(), vec!["Zzz Not A Card".to_string()]);
    let err = export(&inp).err().expect("an error");
    assert!(err.contains("Zzz Not A Card"), "{err}");
}

#[test]
fn updating_a_deck_rewrites_its_file_and_the_guard_fixture() {
    let p = scratch("update");
    let inp = Inputs::load(&p).unwrap();
    let deck = inp.my.iter().find(|d| d.key == "garth").unwrap().clone();
    let path = cardgen::decks::deck_path(&p, &deck);
    let mut list = cardgen::decks::load(&path).unwrap();
    let out = list.iter().position(|c| c == "Arcane Signet").unwrap();
    list[out] = "Prismatic Lens".to_string();
    let text = list.join("\n");
    // dry run: reports, writes nothing
    let before = std::fs::read_to_string(&path).unwrap();
    let o = run(&p, "garth", &text, &Options { dry: true, log: None, offline: true }).unwrap();
    assert!(o.ok);
    assert!(o.text.contains("1 out, 1 in"), "{}", o.text);
    assert!(o.text.contains("out: Arcane Signet") && o.text.contains("in:  Prismatic Lens"), "{}", o.text);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
    // for real, with a log line
    let o = run(&p, "garth", &text, &Options { dry: false, log: Some("Test.".into()), offline: true }).unwrap();
    assert!(o.ok, "{}", o.text);
    let after = std::fs::read_to_string(&path).unwrap();
    assert!(after.contains("1 Prismatic Lens\n") && !after.contains("1 Arcane Signet\n"));
    // the log line goes to the changelog, under the deck's title, not into the deck file
    assert!(!after.contains("Out: Arcane Signet. In: Prismatic Lens. Test."));
    let log = std::fs::read_to_string(p.decklists().join("CHANGELOG.md")).unwrap();
    let title = before.lines().find_map(|l| l.strip_prefix("# ")).unwrap();
    let section =
        log.split(&format!("## {title}\n")).nth(1).expect("the deck's section").split("\n## ").next().unwrap();
    let changes = section.split("### Changes\n\n").nth(1).expect("a Changes list");
    assert!(
        changes.starts_with("- **")
            && changes.lines().next().unwrap().ends_with("Out: Arcane Signet. In: Prismatic Lens. Test."),
        "{section}"
    );
    let new_list = cardgen::decks::load(&path).unwrap();
    assert_eq!(new_list.len(), 100);
    let fixture = std::fs::read_to_string(p.root.join("tests/fixtures/my_decks_parsed.json")).unwrap();
    assert!(fixture.contains("\"Prismatic Lens\""));
    // a bad list stops before any file is touched
    let o = run(&p, "garth", &format!("{text}\n1 Prismatic Lens"), &Options { dry: false, log: None, offline: true })
        .unwrap();
    assert!(!o.ok);
    assert!(
        o.text.contains("101 cards, expected 100") && o.text.contains("not singleton: Prismatic Lens"),
        "{}",
        o.text
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), after);
}

#[test]
fn the_audit_runs_on_the_scratch_data() {
    let p = scratch("audit");
    let inp = Inputs::load(&p).unwrap();
    let built = inp.build();
    let au = cardgen::audit::Audit::new(&inp, &built.cards).unwrap();
    let rows = cardgen::audit::audit_pool(&au, &inp.pool);
    assert_eq!(rows.len(), 36);
    assert_eq!(au.card_status("Island", false).0, "Full");
    let (s, _) = au.card_status("Sol Ring", true);
    assert_eq!(s, "Full");
    let s = cardgen::audit::summary(&rows);
    assert!(s.starts_with("deck "), "{s}");
    assert!(s.contains("all decks (card-slots, unique per deck): Full "));
    let hooks = cardgen::audit::hooks_report(&inp, &built.cards, false).unwrap();
    assert!(hooks.starts_with("Rust card code vs the Python hooks"), "{hooks}");
}

#[test]
fn a_pool_deck_with_two_commanders_carries_both() {
    let real = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let t6 = sim_core::layout::decklists(&real).join("pool/t6-cedh");
    let d = cardgen::decks::load_pool_deck(&t6.join("kraum-tymna-blue-breach-midrange.md")).unwrap();
    assert_eq!(d.tier, "t6");
    assert_eq!(d.commander, "Kraum, Ludevic's Opus");
    assert_eq!(d.commander2.as_deref(), Some("Tymna the Weaver"));
    // a single commander, and a double-faced one, stay whole
    let d = cardgen::decks::load_pool_deck(&t6.join("sisay-legends-toolbox.md")).unwrap();
    assert_eq!((d.commander.as_str(), d.commander2), ("Sisay, Weatherlight Captain", None));
    // the exported decks.json lists both for the pair, and the seat's colours are their union
    let decks: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(real.join("data/decks.json")).unwrap()).unwrap();
    let k = decks["pool"].as_array().unwrap().iter().find(|x| x["key"] == "kraum-tymna-blue-breach-midrange").unwrap();
    assert_eq!(k["commander2"], "Tymna the Weaver");
    assert_eq!(k["ident"], "WUBR");
}

#[test]
fn audit_never_overwrites_a_decklist() {
    let p = scratch("audit_md");
    let doc = std::fs::read_dir(p.root.join("decklists/JD"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|f| f.extension().is_some_and(|x| x == "md"))
        .expect("a deck doc in the scratch data");
    let before = std::fs::read_to_string(&doc).unwrap();
    let run = |extra: &[&str]| {
        std::process::Command::new(env!("CARGO_BIN_EXE_cardgen"))
            .arg("--root")
            .arg(&p.root)
            .arg("audit")
            .args(extra)
            .output()
            .unwrap()
    };
    let out = run(&["--md", doc.to_str().unwrap()]);
    assert!(!out.status.success(), "the decklist path must be refused");
    assert_eq!(std::fs::read_to_string(&doc).unwrap(), before, "the deck doc is untouched");
    // a plain file that is not an audit table is refused too; a new file or an old table is written
    let other = p.root.join("notes.md");
    std::fs::write(&other, "# my notes\n").unwrap();
    assert!(!run(&["--md", other.to_str().unwrap()]).status.success());
    let table = p.root.join("table.md");
    assert!(run(&["--md", table.to_str().unwrap()]).status.success());
    assert!(std::fs::read_to_string(&table).unwrap().starts_with("| Tier | Deck |"));
    assert!(run(&["--md", table.to_str().unwrap()]).status.success(), "an old table can be rewritten");
    // --deck and --mine print to stdout and touch no file
    let key = "garth";
    assert!(run(&["--deck", key]).status.success());
    assert!(run(&["--mine"]).status.success());
    assert_eq!(std::fs::read_to_string(&doc).unwrap(), before);
}

/// the cards of one of your decks, as `cardgen deck` takes them
fn list_of(p: &Project, key: &str) -> (PathBuf, Vec<String>) {
    let inp = Inputs::load(p).unwrap();
    let d = inp.my.iter().find(|d| d.key == key).unwrap().clone();
    let path = cardgen::decks::deck_path(p, &d);
    let cards = cardgen::decks::load(&path).unwrap();
    (path, cards)
}

/// The deck-wide waiver (`ignore_bans`) is a supported feature that none of JD's decks uses since 2026-12-08, and no deck of JD's
/// names a card under `allow_banned` since 2027-01-01. The tests that need a deck with it add it to the scratch copy of `my_decks.toml` and
/// swap Mana Crypt and Tinker into the Tymna list; this returns that list.
fn tymna_with_waiver(p: &Project) -> Vec<String> {
    let toml = std::fs::read_to_string(p.data("my_decks.toml")).unwrap();
    std::fs::write(p.data("my_decks.toml"), toml.replace("[tymna_esior]\n", "[tymna_esior]\nignore_bans = true\n"))
        .unwrap();
    let (_, mut cards) = list_of(p, "tymna_esior");
    for (out, new) in [("Arcane Signet", "Mana Crypt"), ("Talisman of Hierarchy", "Tinker")] {
        let i = cards.iter().position(|c| c == out).unwrap();
        cards[i] = new.into();
    }
    cards
}

/// `allow_banned` is a supported feature that none of JD's decks uses since 2027-01-01 (Garth dropped Mana Crypt and Yawgmoth's
/// Bargain). The tests that need a deck with it give the scratch Garth deck the waiver and put the two cards into its scratch list;
/// this returns that list's path and cards.
fn garth_with_waiver(p: &Project) -> (PathBuf, Vec<String>) {
    let toml = std::fs::read_to_string(p.data("my_decks.toml")).unwrap();
    let waived = toml.replace("[garth]\n", "[garth]\nallow_banned = [\"Mana Crypt\", \"Yawgmoth's Bargain\"]\n");
    assert_ne!(waived, toml);
    std::fs::write(p.data("my_decks.toml"), waived).unwrap();
    let (path, _) = list_of(p, "garth");
    let mut guide = std::fs::read_to_string(&path).unwrap();
    for (out, new) in [("Delighted Halfling", "Mana Crypt"), ("Rhystic Study", "Yawgmoth's Bargain")] {
        let line = format!("\n1 {out}\n");
        assert!(guide.contains(&line), "{out}");
        guide = guide.replace(&line, &format!("\n1 {new}\n"));
    }
    std::fs::write(&path, guide).unwrap();
    list_of(p, "garth")
}

fn dry(p: &Project, which: &str, cards: &[String]) -> cardgen::update_deck::Outcome {
    run(p, which, &cards.join("\n"), &Options { dry: true, log: None, offline: true }).unwrap()
}

#[test]
fn cardgen_deck_checks_a_deck_under_its_own_format() {
    let p = scratch("deck_format");
    // The W/U/B partner deck, given a deck-wide ban waiver (no deck of JD's has one now), plays Commander with it.
    let cards = tymna_with_waiver(&p);
    let (path, _) = list_of(&p, "tymna_esior");
    for c in ["Mana Crypt", "Tinker"] {
        assert!(cards.iter().any(|x| x == c), "{c}");
    }
    let o = dry(&p, "tymna_esior", &cards);
    assert!(o.ok, "{}", o.text);
    // the same deck named by its file path takes the same format
    let o = dry(&p, path.to_str().unwrap(), &cards);
    assert!(o.ok, "a path to a deck of yours takes its format: {}", o.text);
    // Explicitly switch the scratch deck to Cali with no waiver to exercise the format's ban list.
    let toml = std::fs::read_to_string(p.data("my_decks.toml")).unwrap();
    std::fs::write(
        p.data("my_decks.toml"),
        toml.replace("ignore_bans = true", "format = \"cali\"\nignore_bans = false"),
    )
    .unwrap();
    // a card on the Cali list is refused for it: the Tabernacle in for Tinker
    let mut bad = cards.clone();
    let i = bad.iter().position(|c| c == "Tinker").unwrap();
    bad[i] = "The Tabernacle at Pendrell Vale".into();
    let o = dry(&p, "tymna_esior", &bad);
    assert!(!o.ok);
    assert!(o.text.contains("banned in Cali Commander: The Tabernacle at Pendrell Vale"), "{}", o.text);
    // under Commander the same list fails on exactly the three
    let toml = std::fs::read_to_string(p.data("my_decks.toml")).unwrap();
    std::fs::write(p.data("my_decks.toml"), toml.replace("format = \"cali\"\n", "")).unwrap();
    let o = dry(&p, "tymna_esior", &cards);
    assert!(!o.ok);
    assert!(o.text.contains("banned in Commander: Mana Crypt, Tinker"), "{}", o.text);
}

#[test]
fn a_commander_deck_with_mana_crypt_swapped_in_is_refused() {
    let p = scratch("deck_commander_ban");
    // no deck of JD's is waived for Mana Crypt; the plain Commander deck here is the Tymna one
    let (_, mut cards) = list_of(&p, "tymna_esior");
    let o = dry(&p, "tymna_esior", &cards);
    assert!(o.ok, "{}", o.text);
    let i = cards.iter().position(|c| c == "Sol Ring").expect("Sol Ring in the list");
    cards[i] = "Mana Crypt".into();
    let o = dry(&p, "tymna_esior", &cards);
    assert!(!o.ok);
    assert!(o.text.contains("banned in Commander: Mana Crypt"), "{}", o.text);
}

#[test]
fn validate_covers_each_of_your_decks_under_its_own_format() {
    let real = Project::new(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.."));
    let cache = cardgen::scryfall::Cache::load(&real.data("scryfall_cache.json")).unwrap();
    let report = cardgen::decks::validate_all(&real, &cache).unwrap();
    for (d, probs, _) in &report {
        assert!(probs.is_empty(), "{} {}: {probs:?}", d.tier, d.key);
    }
    let mut mine: Vec<(&str, &str)> =
        report.iter().filter(|(d, ..)| d.tier == "mine").map(|(d, ..)| (d.key.as_str(), d.format.as_str())).collect();
    mine.sort();
    assert_eq!(
        mine,
        [
            ("captain_sisay", "commander"),
            ("garth", "commander"),
            ("lurrus", "commander"),
            ("molecule_man", "commander"),
            ("noctis", "commander"),
            ("tymna_esior", "commander"),
            ("vren", "commander")
        ]
    );
}

#[test]
fn a_typo_or_an_unknown_format_in_my_decks_is_an_error() {
    let p = scratch("my_decks_format");
    let toml = std::fs::read_to_string(p.data("my_decks.toml"))
        .unwrap()
        .replace("[tymna_esior]\n", "[tymna_esior]\nignore_bans = true\n");
    std::fs::write(p.data("my_decks.toml"), toml.replace("ignore_bans = true", "fromat = \"cali\"")).unwrap();
    let e = cardgen::data::load_my_decks(&p).unwrap_err();
    assert!(e.contains("[tymna_esior]") && e.contains("unknown key \"fromat\""), "{e}");
    std::fs::write(p.data("my_decks.toml"), toml.replace("ignore_bans = true", "format = \"calli\"")).unwrap();
    let e = cardgen::data::load_my_decks(&p).unwrap_err();
    assert!(e.contains("[tymna_esior]") && e.contains("unknown format \"calli\""), "{e}");
    std::fs::write(p.data("my_decks.toml"), &toml).unwrap();
    let decks = cardgen::data::load_my_decks(&p).unwrap();
    let fmt: Vec<(&str, &str)> = decks.iter().map(|d| (d.key.as_str(), d.format.as_str())).collect();
    assert!(fmt.contains(&("tymna_esior", "commander")) && fmt.contains(&("garth", "commander")), "{fmt:?}");
}

#[test]
fn export_writes_the_formats_and_owned_decks_default_to_commander() {
    let p = scratch("export_formats");
    let e = export(&Inputs::load(&p).unwrap()).unwrap();
    let doc = json::parse(&e.decks_json).unwrap();
    let fmts = doc.get("formats").and_then(|f| f.as_obj()).expect("a formats object");
    assert_eq!(fmts.keys().collect::<Vec<_>>(), ["commander", "cali"]);
    let cali = fmts.get("cali").unwrap();
    assert_eq!(cali.s("name"), Some("Cali Commander"));
    assert_eq!(cali.s("bans"), Some("list"));
    assert_eq!(cali.get("banned").unwrap().as_arr().unwrap().len(), 18);
    assert!(fmts.get("commander").unwrap().get("banned").is_none());
    for m in doc.get("mine").unwrap().as_arr().unwrap() {
        let key = m.s_or("key");
        assert_eq!(m.s("format"), None, "{key}");
    }
    assert!(doc.get("pool").unwrap().as_arr().unwrap().iter().all(|d| d.get("format").is_none()));
}

#[test]
fn rule_zero_waivers_apply_to_validation_and_updates_but_not_structure_or_colours() {
    let p = scratch("ban_waivers");
    let cache = cardgen::scryfall::Cache::load(&p.data("scryfall_cache.json")).unwrap();
    let (ur_path, ur_cards) = garth_with_waiver(&p);
    let tt_cards = tymna_with_waiver(&p);
    let (tt_path, _) = list_of(&p, "tymna_esior");
    for (key, path, cards) in [("garth", ur_path, ur_cards), ("tymna_esior", tt_path, tt_cards.clone())] {
        assert!(dry(&p, key, &cards).ok);
        assert!(dry(&p, path.to_str().unwrap(), &cards).ok);
    }
    let report = cardgen::decks::validate_all(&p, &cache).unwrap();
    assert!(report.iter().all(|(_, probs, _)| probs.is_empty()));
    let original = std::fs::read_to_string(p.data("my_decks.toml")).unwrap();
    let strict = original
        .replace("allow_banned = [\"Mana Crypt\", \"Yawgmoth's Bargain\"]\n", "")
        .replace("ignore_bans = true\n", "");
    std::fs::write(p.data("my_decks.toml"), strict).unwrap();
    for (key, expected) in
        [("garth", "banned in Commander: Mana Crypt, Yawgmoth's Bargain")]
    {
        let (_, cards) = list_of(&p, key);
        let result = dry(&p, key, &cards);
        assert!(!result.ok && result.text.contains(expected), "{}", result.text);
        let report = cardgen::decks::validate_all(&p, &cache).unwrap();
        assert_eq!(report.iter().find(|(d, ..)| d.key == key).unwrap().1, [expected]);
    }
    // the deck-wide waiver of the scratch Tymna deck is gone too: its Mana Crypt and Tinker are refused, by `cardgen deck` and by validate
    let result = dry(&p, "tymna_esior", &tt_cards);
    assert!(!result.ok && result.text.contains("banned in Commander: Mana Crypt, Tinker"), "{}", result.text);
    let (tt_path, _) = list_of(&p, "tymna_esior");
    let block: Vec<String> = tt_cards.iter().map(|c| format!("1 {c}")).collect();
    std::fs::write(&tt_path, format!("## Import list\n\n```\n{}\n```\n", block.join("\n"))).unwrap();
    let report = cardgen::decks::validate_all(&p, &cache).unwrap();
    let tt = report.iter().find(|(d, ..)| d.key == "tymna_esior").unwrap();
    assert!(tt.1.iter().any(|x| x == "banned in Commander: Mana Crypt, Tinker"), "{:?}", tt.1);
    std::fs::write(p.data("my_decks.toml"), original).unwrap();
    let mut bad = tt_cards;
    let i = bad.iter().position(|c| c == "Counterspell").unwrap();
    bad[i] = "Lightning Bolt".into();
    let result = dry(&p, "tymna_esior", &bad);
    assert!(!result.ok && result.text.contains("outside colour identity"), "{}", result.text);
    bad[i] = "Sol Ring".into();
    let result = dry(&p, "tymna_esior", &bad);
    assert!(!result.ok && result.text.contains("Sol Ring"), "{}", result.text);
    bad.pop();
    let result = dry(&p, "tymna_esior", &bad);
    assert!(!result.ok && result.text.contains("99 cards, expected 100"), "{}", result.text);
}

#[test]
fn validate_fails_when_an_allow_banned_name_is_not_in_the_deck() {
    let p = scratch("ban_waiver_stray");
    let cache = cardgen::scryfall::Cache::load(&p.data("scryfall_cache.json")).unwrap();
    garth_with_waiver(&p);
    let original = std::fs::read_to_string(p.data("my_decks.toml")).unwrap();
    let typo = original.replace(
        "allow_banned = [\"Mana Crypt\", \"Yawgmoth's Bargain\"]",
        "allow_banned = [\"Mana Cryp\", \"Yawgmoth's Bargain\"]",
    );
    assert_ne!(typo, original);
    std::fs::write(p.data("my_decks.toml"), typo).unwrap();
    let report = cardgen::decks::validate_all(&p, &cache).unwrap();
    let ur = report.iter().find(|(d, ..)| d.key == "garth").unwrap();
    assert!(ur.1.contains(&"allow_banned names a card that is not in the deck: Mana Cryp".to_string()), "{:?}", ur.1);
    // the stray name waives nothing: the real Mana Crypt is now banned too
    assert!(ur.1.iter().any(|x| x == "banned in Commander: Mana Crypt"), "{:?}", ur.1);
}

#[test]
fn ban_waiver_fields_reject_wrong_types() {
    let p = scratch("ban_waiver_types");
    garth_with_waiver(&p);
    let original = std::fs::read_to_string(p.data("my_decks.toml"))
        .unwrap()
        .replace("[tymna_esior]\n", "[tymna_esior]\nignore_bans = true\n");
    for (from, to) in [
        ("ignore_bans = true", "ignore_bans = \"true\""),
        (
            "allow_banned = [\"Mana Crypt\", \"Yawgmoth's Bargain\"]",
            "allow_banned = true",
        ),
        (
            "allow_banned = [\"Mana Crypt\", \"Yawgmoth's Bargain\"]",
            "allow_banned = [1]",
        ),
        (
            "allow_banned = [\"Mana Crypt\", \"Yawgmoth's Bargain\"]",
            "allow_banned = [\"\"]",
        ),
    ] {
        let edited = original.replace(from, to);
        assert_ne!(edited, original, "waiver fixture must contain {from}");
        std::fs::write(p.data("my_decks.toml"), edited).unwrap();
        assert!(cardgen::data::load_my_decks(&p).is_err(), "{to}");
    }
}
