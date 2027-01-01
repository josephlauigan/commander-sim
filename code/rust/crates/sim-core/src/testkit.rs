//! Building game positions for tests and examples: Python's `tests/table.py`.
//!
//! ```ignore
//! let mut g = table(&["kefka", "seph"]);           // two seats, before turn one, the first seat active in main 1
//! let (me, opp) = (PlayerId(0), PlayerId(1));
//! lands(&mut g, me, "Island", 2); hand(&mut g, me, &["Counterspell"]); perm(&mut g, opp, "Grave Titan");
//! ```
//! Games use the heuristic AI and the conservative profile, as the Python tests do.

use crate::cards::CardDb;
use crate::export::{RawDeck, load_decks};
use crate::format::Rules;
use crate::hooks::Registry;
use crate::ids::{CardId, PermId, PlayerId};
use crate::rng::Rng;
use crate::settings::{AiMode, Profile, Settings};
use crate::state::{Game, Player, Step};
use crate::sym::intern;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

pub fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

/// The card database, loaded once per process.
pub fn db() -> Arc<CardDb> {
    static DB: OnceLock<Arc<CardDb>> = OnceLock::new();
    DB.get_or_init(|| Arc::new(CardDb::load(&data_dir().join("cards.json")).unwrap())).clone()
}

/// Decks that used to be registered (garland, omnath, godo, sephfs, retired pool decks) and now exist only for
/// tests of their engine and card code: the real commanders and colour identity, a library of basic lands (omnath,
/// godo and sephfs: their real lists). The deck AI keys on the seat key alone, so these seats still run the key-gated code.
fn retired_decks() -> Vec<RawDeck> {
    let lib = |cmds: &[&str], basics: &[&str]| -> Vec<String> {
        cmds.iter()
            .map(|c| c.to_string())
            .chain((0..100 - cmds.len()).map(|i| basics[i % basics.len()].to_string()))
            .collect()
    };
    let mk = |key: &str, name: &str, c1: &str, c2: Option<&str>, ident: &str, basics: &[&str]| RawDeck {
        tier: Some("retired".into()),
        key: key.into(),
        name: name.into(),
        commander: c1.into(),
        commander2: c2.map(String::from),
        ident: Some(ident.into()),
        tiers: vec![],
        format: None,
        cards: lib(&[c1, c2.unwrap_or("")][..if c2.is_some() { 2 } else { 1 }], basics),
    };
    vec![
        mk("garland", "Garland", "Garland, Royal Kidnapper", None, "UB", &["Island", "Swamp"]),
        // pool decks retired 2026-10-25 (decklists/pool/retired/): their card tests still seat them
        mk("heliod-mono-white-stax", "Heliod", "Heliod, Sun-Crowned", None, "W", &["Plains"]),
        mk("winota-boros-humans-cheat", "Winota", "Winota, Joiner of Forces", None, "RW", &["Mountain", "Plains"]),
        mk(
            "ur-dragon-five-color-dragons",
            "The Ur-Dragon",
            "The Ur-Dragon",
            None,
            "WUBRG",
            &["Plains", "Island", "Swamp", "Mountain", "Forest"],
        ),
        // JD's decks retired 2026-10-25 (became The Ur-Dragon): their card and Tier 6 tests still seat them with
        // their real lists (decklists/pool/retired/, read here), and the deck AI and the Tier 6 plan still key on
        // these keys
        listed(
            "omnath",
            "Omnath",
            "Omnath, Locus of Rage",
            "RG",
            include_str!("../../../../../decklists/pool/retired/omnath-landfall.md"),
        ),
        listed(
            "godo",
            "Godo",
            "Godo, Bandit Warlord",
            "R",
            include_str!("../../../../../decklists/pool/retired/godo-cedh-equipment.md"),
        ),
        // retired 2026-10-27 (its cards went to Seph/Atraxa and Sheoldred): its card tests still seat it with its real
        // list, and the deck AI still keys on "sephfs"
        listed(
            "sephfs",
            "Sephiroth FS",
            "Sephiroth, Fabled SOLDIER // Sephiroth, One-Winged Angel",
            "B",
            include_str!("../../../../../decklists/pool/retired/sephiroth-fs-wipe-steal.md"),
        ),
        // --- thanos: JD's Scion deck, retired 2026-10-30 (Thanos took its seat): the tests of Scion's card code
        // (t6_scion.rs, t6_combos_scion.rs) still seat it with its real list, and that code still keys on "scion_retired"
        listed(
            "scion_retired",
            "Scion",
            "Scion of the Ur-Dragon",
            "WUBRG",
            include_str!("../../../../../decklists/pool/retired/scion-ur-dragon-turbo.md"),
        ),
        // JD's Karn and Ur-Dragon decks, retired 2026-11-05 (their cards went to the new Thanos deck and the binder): the
        // tests of their card code still seat them with their real lists (decklists/pool/retired/); no deck AI or plan
        // keys on these keys any more (the Ur-Dragon list's `scion` entry was dropped 2026-12-19, see `scion_dragons_retired`)
        listed(
            "karn",
            "Karn",
            "Karn, Legacy Reforged",
            "",
            include_str!("../../../../../decklists/pool/retired/karn-colorless-artifacts.md"),
        ),
        // Avery's Alela and Galadriel decks, no longer tracked from 2026-11-06 (JD): the tests of their card code still
        // seat them with their real lists (decklists/pool/retired/); no deck AI or plan keys on these keys any more
        listed(
            "alela",
            "Alela",
            "Alela, Artful Provocateur",
            "WUB",
            include_str!("../../../../../decklists/pool/retired/alela-esper-faeries.md"),
        ),
        listed(
            "galadriel",
            "Galadriel",
            "Galadriel, Light of Valinor",
            "WUG",
            include_str!("../../../../../decklists/pool/retired/galadriel-bant-rebels.md"),
        ),
        // JD's Kefka and Sauron decks, retired 2026-11-06 (merged into Aragorn, the Uniter): the tests of their card
        // code still seat them with their real lists (decklists/pool/retired/); no deck AI or plan keys on them any more
        listed(
            "kefka",
            "Kefka",
            "Kefka, Court Mage // Kefka, Ruler of Ruin",
            "UBR",
            include_str!("../../../../../decklists/pool/retired/kefka-grixis-discard.md"),
        ),
        listed(
            "sauron",
            "Sauron",
            "Sauron, the Dark Lord",
            "UBR",
            include_str!("../../../../../decklists/pool/retired/sauron-grixis-amass.md"),
        ),
        // Retired 2026-11-15: card-code tests still seat this deck with its real list.
        listed(
            "aragorn",
            "Aragorn",
            "Aragorn, the Uniter",
            "WURG",
            include_str!("../../../../../decklists/pool/retired/aragorn-uniter.md"),
        ),
        // JD's Tymna/Thrasios Doomsday deck, retired 2026-11-14 (Yoshimaru/Tymna took its seat) and out of the simulator
        // 2026-11-21: the tests of its card code (impls/doomsday.rs, tymna_*.rs) still seat it with its real list, two
        // commanders included, and the Tier 6 plan (data/plans/thrasios.toml) still keys on "thrasios"
        RawDeck {
            commander2: Some("Thrasios, Triton Hero".into()),
            ..listed(
                "thrasios",
                "Tymna/Thrasios",
                "Tymna the Weaver",
                "WUBG",
                include_str!("../../../../../decklists/pool/retired/tymna-thrasios-doomsday.md"),
            )
        },
        // JD's Cloud, Midgar Mercenary deck, retired 2026-11-21 (its Equipment package moved to the Yoshimaru/Tymna deck)
        // and out of the simulator the same day: the tests of its card code (impls/cloud.rs, bulk_white.rs) still seat it
        // with its real list, and the deck AI keys on "cloud" (its plan file, data/plans/cloud.toml, stays with `retired = true`)
        listed(
            "cloud",
            "Cloud",
            "Cloud, Midgar Mercenary",
            "W",
            include_str!("../../../../../decklists/pool/retired/cloud-midgar-equipment.md"),
        ),
        // JD's Y'shtola, Night's Blessed Esper drain deck, retired 2026-11-24 (its cards went to the Karn, Gilded Guardian
        // deck) and out of the simulator the same day: the tests of its card code (impls/yshtola.rs, doomsday.rs and the
        // drain cards) still seat it with its real list, and the deck AI keys on "yshtola" (its plan file,
        // data/plans/yshtola.toml, stays with `retired = true`)
        listed(
            "yshtola",
            "Y'shtola",
            "Y'shtola, Night's Blessed",
            "WUB",
            include_str!("../../../../../decklists/pool/retired/yshtola-esper-drain.md"),
        ),
        // JD's Yoshimaru/Tymna blink deck, retired 2026-11-24 (its blink package went to the Karn, Gilded Guardian deck) and
        // out of the simulator the same day: the tests of its card code (impls/tymna_*.rs, bulk_white.rs, cloud.rs) still seat
        // it with its real list, two commanders included, and the deck AI keys on "yoshimaru" (its plan file,
        // data/plans/yoshimaru.toml, stays with `retired = true`)
        RawDeck {
            commander2: Some("Tymna the Weaver".into()),
            ..listed(
                "yoshimaru",
                "Yoshimaru/Tymna",
                "Yoshimaru, Ever Faithful",
                "WB",
                include_str!("../../../../../decklists/pool/retired/yoshimaru-tymna-blink.md"),
            )
        },
        // JD's Trostani, Selesnya's Voice counters list, retired 2026-12-08 (the deck became the Emiel the Blessed tokens
        // deck, key `emiel`) and out of the simulator the same day: the tests of its card code (impls/trostani_*.rs,
        // guiding_hydra.rs, the cut cards) still seat it with its real list. No deck AI or plan keys on this key
        listed(
            "trostani_retired",
            "Trostani",
            "Trostani, Selesnya's Voice",
            "WG",
            include_str!("../../../../../decklists/pool/retired/trostani-counters.md"),
        ),
        // JD's Sheoldred, Gix and Karn, Gilded Guardian decks, retired 2026-12-11 (their cards went to the Ulamog, Mikaeus
        // and Thraximundar decks, and to the decks that took their physical cards) and out of the simulator the same day:
        // the card-code and deck-AI tests still seat them with their real lists, in decks.json order (a seat's library is
        // shuffled from list order), and the deck AI keys on "sheoldred" and "karn_gilded" (their plan files,
        // data/plans/{sheoldred,gix,karn_gilded}.toml, stay with `retired = true`)
        listed(
            "sheoldred",
            "Sheoldred",
            "Sheoldred, the Apocalypse",
            "B",
            include_str!("../../../../../decklists/pool/retired/sheoldred_drain.md"),
        ),
        listed(
            "gix",
            "Gix",
            "Gix, Yawgmoth Praetor",
            "B",
            include_str!("../../../../../decklists/pool/retired/gix_discard.md"),
        ),
        listed(
            "karn_gilded",
            "Karn, Gilded Guardian",
            "Karn, Gilded Guardian",
            "WUBRG",
            include_str!("../../../../../decklists/pool/retired/karn_gilded_artifacts.md"),
        ),
        // Replaced 2026-12-09 by the Tymna/Esior Replenish list: card-code tests and the plan
        // data/plans/tymna_thrasios_retired.toml seat the old artifact-combo list here.
        RawDeck {
            commander2: Some("Thrasios, Triton Hero".into()),
            ..listed(
                "tymna_thrasios_retired",
                "Tymna/Thrasios",
                "Tymna the Weaver",
                "WUBG",
                include_str!("../../../../../decklists/pool/retired/tymna-thrasios-artifact-combo.md"),
            )
        },
        // Reworked 2026-12-17: preserve the original lists for card-code regression tests.
        listed(
            "emet_selch_retired",
            "Emet-Selch",
            "Emet-Selch of the Third Seat",
            "UB",
            include_str!("../../../../../decklists/pool/retired/emet_selch_spells_retired.md"),
        ),
        listed(
            "noctis_retired",
            "Noctis",
            "Noctis, Prince of Lucis",
            "WUB",
            include_str!("../../../../../decklists/pool/retired/noctis_edicts_retired.md"),
        ),
        // JD's Scion of the Ur-Dragon Dragons list, retired 2026-12-19 (the Zirda, the Dawnwaker deck replaced it): the tests
        // of its card code and Garth line still seat it with its real list (key `scion` until then; `t45_urdragon_combos::
        // scion_seat` keys on `scion_dragons_retired`, and its plan file data/plans/scion_dragons_retired.toml stays with
        // `retired = true`). The old Ur-Dragon list (`decklists/pool/retired/ur-dragon-dragon-copies.md`) was a never-seated
        // `scion` entry here, shadowed by the live deck, and is dropped with the key.
        listed(
            "scion_dragons_retired",
            "Scion",
            "Scion of the Ur-Dragon",
            "WUBRG",
            include_str!("../../../../../decklists/pool/retired/scion_dragons_retired.md"),
        ),
        // JD's Jin-Gitaxias, Progress Tyrant deck (key `jin_gitaxias` until then), broken up 2026-12-27 with no replacement:
        // the tests of its card code still seat it with its real list, and its plan file
        // data/plans/jin_gitaxias_retired.toml stays with `retired = true`
        listed(
            "jin_gitaxias_retired",
            "Jin-Gitaxias",
            "Jin-Gitaxias, Progress Tyrant",
            "U",
            include_str!("../../../../../decklists/pool/retired/jin_gitaxias_retired.md"),
        ),
        // 2026-12-28: JD merged the Mikaeus deck into Lurrus (key `lurrus`: the Mikaeus combo plan with Lurrus as commander).
        // The tests of their card code still seat both old lists.
        listed(
            "mikaeus_retired",
            "Mikaeus",
            "Mikaeus, the Unhallowed",
            "B",
            include_str!("../../../../../decklists/pool/retired/mikaeus_retired.md"),
        ),
        listed(
            "lurrus_edicts_retired",
            "Lurrus",
            "Lurrus of the Dream-Den",
            "WB",
            include_str!("../../../../../decklists/pool/retired/lurrus_edicts_retired.md"),
        ),
        // 2026-12-30: JD broke up the Loot, the Pathfinder and Arzakon decks (keys `loot` and `arzakon` until then); their
        // cards went to the Korvold and Vren decks. The tests of their card code still seat both old lists.
        listed(
            "loot_retired",
            "Loot",
            "Loot, the Pathfinder",
            "URG",
            include_str!("../../../../../decklists/pool/retired/loot_retired.md"),
        ),
        listed(
            "arzakon_retired",
            "Arzakon",
            "Arzakon",
            "WUBRG",
            include_str!("../../../../../decklists/pool/retired/arzakon_retired.md"),
        ),
        // --- ghave: JD's Seph/Atraxa deck, retired 2026-10-30 (Ghave took its seat): the tests of its card code
        // (the loops in impls::mine, the reanimation spells, Sephiroth's cards) still seat it with its real list
        listed(
            "seph",
            "Sephiroth",
            "Atraxa, Grand Unifier",
            "WUBG",
            include_str!("../../../../../decklists/pool/retired/sephiroth-phyrexian-reanimator.md"),
        ),
    ]
}

/// a retired deck with its real list: the `## Import list` block of its deck file (`N Name` lines)
fn listed(key: &str, name: &str, commander: &str, ident: &str, file: &str) -> RawDeck {
    let block = file.split("## Import list").nth(1).and_then(|s| s.split("```").nth(1)).expect("an import list");
    let cards = block
        .trim()
        .lines()
        .flat_map(|l| {
            let (n, c) = l.split_once(' ').expect("an `N Name` line");
            std::iter::repeat_n(c.trim().to_string(), n.parse().expect("a count"))
        })
        .collect();
    RawDeck {
        tier: Some("retired".into()),
        key: key.into(),
        name: name.into(),
        commander: commander.into(),
        commander2: None,
        ident: Some(ident.into()),
        tiers: vec![],
        format: None,
        cards,
    }
}

/// Every deck in decks.json (yours, then the pools), then the retired test decks, loaded once.
pub fn decks() -> &'static [RawDeck] {
    static D: OnceLock<Vec<RawDeck>> = OnceLock::new();
    D.get_or_init(|| {
        let f = load_decks(&data_dir().join("decks.json")).unwrap();
        f.mine.into_iter().chain(f.pool).chain(retired_decks()).collect()
    })
}

pub fn deck(key: &str) -> &'static RawDeck {
    decks().iter().find(|d| d.key == key).unwrap_or_else(|| panic!("no deck {key:?}"))
}

/// The card code (impls/), built once.
pub fn registry() -> Arc<Registry> {
    static R: OnceLock<Arc<Registry>> = OnceLock::new();
    R.get_or_init(|| Arc::new(crate::impls::registry(&db()).unwrap())).clone()
}

/// A player for deck `key` in seat `i`, its library shuffled from the seat's own stream.
pub fn seat(db: &CardDb, i: usize, key: &str, seed: u64) -> Player {
    let d = deck(key);
    let ids: Arc<[CardId]> = d.cards.iter().map(|n| db.id(n).unwrap()).collect();
    let cmd = db.id(&d.commander).unwrap();
    let mut p = Player::new(PlayerId(i as u8), intern(&d.key), intern(&d.name), ident(db, d), cmd, ids);
    p.set_partner(d.commander2.as_ref().map(|n| db.id(n).unwrap()));
    Rng::named(&format!("lib:{seed}:{key}")).shuffle(&mut p.library);
    p
}

/// a deck's colour identity: decks.json's, else its commander's
pub fn ident(db: &CardDb, d: &RawDeck) -> crate::cards::Colors {
    match &d.ident {
        Some(s) => crate::cards::Colors::from_letters(s),
        None => db.id(&d.commander).and_then(|c| db.get(c).identity).unwrap_or_default(),
    }
}

/// A game with these decks seated in this order: hands empty, the first seat active in its first main phase.
pub fn table(keys: &[&str]) -> Game {
    table_with(keys, 1, 40)
}

pub fn table_with(keys: &[&str], seed: u64, life: i32) -> Game {
    let mut g = table_in(keys, seed, Rules::COMMANDER);
    for p in &mut g.players {
        p.life = life; // the life total only; `start_life` stays the rules'
    }
    g
}

/// `table` under these format rules: every seat starts at `rules.life` with `start_life` the same
pub fn table_in(keys: &[&str], seed: u64, rules: Rules) -> Game {
    let db = db();
    let players = keys.iter().enumerate().map(|(i, k)| seat(&db, i, k, seed)).collect();
    let mut settings = Settings::new(Profile::Conservative, AiMode::Adaptive, 1.0);
    settings.rules = rules;
    let mut g = Game::new(db, registry(), Arc::new(settings), players, Rng::named(&format!("play:{seed}")));
    for p in &mut g.players {
        p.turns = 1;
    }
    g.round = 1;
    g.turn_round = 1;
    g.active = Some(PlayerId(0));
    g.step = Step::Main1;
    g
}

/// set the AI's table profile of a test game (`format::TableAi`: a Cali table is `learned_eval` off, `go_rules` all, `duel`)
pub fn set_table(g: &mut Game, table: crate::format::TableAi) {
    let mut s = (*g.settings).clone();
    s.table = table;
    g.settings = Arc::new(s);
}

/// switch a test game's AI (the heuristic alone, or with the look-ahead)
pub fn set_ai(g: &mut Game, ai: AiMode) {
    let mut s = (*g.settings).clone();
    s.ai = ai;
    g.settings = Arc::new(s);
}

/// seat the card `name` as p's commander, in the command zone with no tax: for a test that needs a commander other than
/// its deck's (a deck's record names the commander it was last registered with)
pub fn set_commander(g: &mut Game, p: PlayerId, name: &str) {
    let c = card(g, name);
    let pl = g.player_mut(p);
    pl.library.retain(|&x| x != c);
    pl.cmd = c;
    pl.cmd_in_zone = true;
    pl.tax = 0;
}

/// The card out of p's library (its definition if the deck doesn't run it): Python's `take`.
pub fn take(g: &mut Game, p: PlayerId, name: &str) -> CardId {
    let c = g.db.id(name).unwrap_or_else(|| panic!("{name:?} isn't in data/cards.json"));
    let lib = &mut g.player_mut(p).library;
    if let Some(i) = lib.iter().position(|&x| x == c) {
        lib.remove(i);
    }
    c
}

pub fn hand(g: &mut Game, p: PlayerId, names: &[&str]) -> Vec<CardId> {
    let cs: Vec<CardId> = names.iter().map(|n| take(g, p, n)).collect();
    g.player_mut(p).hand.extend(&cs);
    cs
}

/// n copies of a land on p's battlefield (no landfall, as in the Python)
pub fn lands(g: &mut Game, p: PlayerId, name: &str, n: usize, tapped: bool) -> Vec<PermId> {
    (0..n)
        .map(|_| {
            let c = take(g, p, name);
            let l = g.add_land(p, c, tapped);
            g.perm_mut(l).data.remove(crate::state::DataKey::Entered); // there since before this turn
            l
        })
        .collect()
}

/// a permanent put onto the battlefield (its enter effects happen), not summoning sick: Python's `perm`
pub fn perm(g: &mut Game, p: PlayerId, name: &str) -> crate::ids::PermId {
    let c = take(g, p, name);
    crate::engine::zones::enter(g, p, c, crate::engine::zones::Enter { sick: false, ..Default::default() }).unwrap()
}

/// a vanilla creature token, not summoning sick: Python's `token`
pub fn token(g: &mut Game, p: PlayerId, power: i32) -> crate::ids::PermId {
    let color = Some(crate::cards::Colors::NONE);
    let spec = crate::engine::zones::Tokens { sick: false, color, ..crate::engine::zones::Tokens::new(1, power) };
    crate::engine::zones::make_tokens(g, p, spec).unwrap()[0]
}

/// a card's id by name
pub fn card(g: &Game, name: &str) -> CardId {
    g.db.id(name).unwrap_or_else(|| panic!("{name:?} isn't in data/cards.json"))
}

/// a seat for deck `key` (Python's `poolmode.seat_spec`)
pub fn seat_spec(key: &str) -> crate::engine::turn::Seat {
    let db = db();
    let d = deck(key);
    crate::engine::turn::Seat {
        key: intern(&d.key),
        name: intern(&d.name),
        commander: db.id(&d.commander).unwrap(),
        commander2: d.commander2.as_ref().map(|n| db.id(n).unwrap()),
        ident: ident(&db, d),
        cards: d.cards.iter().map(|n| db.id(n).unwrap()).collect(),
    }
}

/// a whole game with these decks seated in this order, from seed: setup, mulligans and up to 20 rounds (the
/// heuristic AI alone)
pub fn play(keys: &[&str], seed: u64, trace: bool) -> Game {
    play_with(keys, seed, trace, AiMode::Adaptive)
}

/// a whole game as `play`, with this AI
pub fn play_with(keys: &[&str], seed: u64, trace: bool, ai: AiMode) -> Game {
    play_in(keys, seed, trace, ai, Rules::COMMANDER)
}

/// `play_with` under these format rules
pub fn play_in(keys: &[&str], seed: u64, trace: bool, ai: AiMode, rules: Rules) -> Game {
    play_at(keys, seed, trace, ai, rules, crate::format::TableAi::COMMANDER)
}

/// `play_in` with the AI's table profile too (a Cali table: `Rules` 30 life, no first draw, and its `TableAi`)
pub fn play_at(keys: &[&str], seed: u64, trace: bool, ai: AiMode, rules: Rules, table: crate::format::TableAi) -> Game {
    let seats: Vec<_> = keys.iter().map(|k| seat_spec(k)).collect();
    let mut settings = Settings::new(Profile::Loose, ai, 1.0);
    settings.rules = rules;
    settings.table = table;
    let settings = Arc::new(settings);
    let mut g = crate::engine::turn::setup_game(db(), registry(), settings, seed, &seats, trace);
    crate::engine::turn::run_rounds(&mut g, 20);
    g
}

/// `play_with` (adaptive AI, Commander rules, no trace) with the trigger-probe audit on: the game, whose
/// `probe_audit` holds what every probe of a pending hook changed (`stack::ProbeAudit`)
pub fn play_audited(keys: &[&str], seed: u64) -> Game {
    let seats: Vec<_> = keys.iter().map(|k| seat_spec(k)).collect();
    let mut settings = Settings::new(Profile::Loose, AiMode::Adaptive, 1.0);
    settings.rules = Rules::COMMANDER;
    settings.table = crate::format::TableAi::COMMANDER;
    let mut g = crate::engine::turn::setup_game(db(), registry(), Arc::new(settings), seed, &seats, false);
    g.probe_audit = Some(Default::default());
    crate::engine::turn::run_rounds(&mut g, 20);
    g
}

/// the decks of a tier ('t1' ... 't5'), in file order
pub fn tier(t: &str) -> Vec<&'static str> {
    decks().iter().filter(|d| d.tier.as_deref() == Some(t)).map(|d| &*d.key).collect()
}

/// Costs as `(generic, pips)` for tests that state one or read its two parts: the engine's own functions take and
/// return `engine::cost::Cost`, which card code cannot make or split (the census in `tests/fix_choices7.rs`)
pub mod parts {
    use crate::engine::cost::Cost;
    use crate::engine::mana;
    use crate::flow::Res;
    use crate::ids::{CardId, PlayerId};
    use crate::state::Game;

    type Pair = (u32, String);

    fn of(c: Cost) -> Pair {
        c.parts()
    }
    pub fn cost_of(g: &Game, p: PlayerId, c: CardId) -> Pair {
        of(mana::cost_of(g, p, c))
    }
    pub fn cost_of_x(g: &Game, p: PlayerId, c: CardId, x: i32) -> Pair {
        of(mana::cost_of_x(g, p, c, x))
    }
    pub fn cost_of_with(g: &Game, p: PlayerId, c: CardId, x: i32, pips: &str) -> Pair {
        of(mana::cost_of_with(g, p, c, x, pips))
    }
    pub fn cost_of_alt(g: &Game, p: PlayerId, c: CardId, generic: u32, pips: &str) -> Pair {
        of(mana::cost_of_alt(g, p, c, generic, pips))
    }
    pub fn cost_of_mode(g: &Game, p: PlayerId, c: CardId, generic: u32, pips: &str) -> Pair {
        of(mana::cost_of_mode(g, p, c, generic, pips))
    }
    pub fn cost_of_free(g: &Game, p: PlayerId, c: CardId) -> Pair {
        of(mana::cost_of_free(g, p, c))
    }
    pub fn base_cost(g: &Game, p: PlayerId, c: CardId) -> Pair {
        of(crate::human::legal::base_cost(g, p, c))
    }
    pub fn gy_mode(g: &Game, p: PlayerId, c: CardId) -> Option<(crate::human::legal::GyKind, u32, String)> {
        crate::human::legal::gy_mode(g, p, c).map(|(kind, cost)| {
            let (generic, pips) = of(cost);
            (kind, generic, pips)
        })
    }
    pub fn gycast_price(g: &Game, p: PlayerId, c: CardId, x: i32) -> Pair {
        of(crate::engine::gycast::price(g, p, c, x))
    }
    pub fn flashback_price(g: &Game, p: PlayerId, c: CardId) -> Option<Pair> {
        crate::engine::gycast::flashback_price(g, p, c).map(of)
    }
    pub fn madness_priced(g: &Game, p: PlayerId, c: CardId) -> Option<Pair> {
        crate::impls::madness::priced(g, p, c).map(of)
    }
    /// a card held out of every zone, cast as one exiled from `owner` is (a cascade, a discover): put in that exile and
    /// cast from there; not cast, it is taken back
    pub fn cast_held(
        g: &mut Game,
        p: PlayerId,
        c: CardId,
        owner: PlayerId,
        ctx: crate::state::Ctx,
    ) -> Res<crate::engine::cast::CastOutcome> {
        g.player_mut(owner).exile.push(c);
        let ctx = crate::state::Ctx { owner: (owner != p).then_some(owner), ..ctx };
        let r = crate::engine::cast::cast_outcome(g, p, c, crate::sym::intern("exile"), ctx)?;
        if !r.was_cast() {
            g.player_mut(owner).exile.take(c);
        }
        Ok(r)
    }
    pub fn can_pay_spell(g: &Game, p: PlayerId, c: CardId, gn: u32, pips: &str, convoke: bool) -> bool {
        mana::can_pay_spell(g, p, c, &Cost::stated(gn, pips), convoke)
    }
    pub fn pay_spell(g: &mut Game, p: PlayerId, c: CardId, gn: u32, pips: &str, convoke: bool) -> Res<bool> {
        Ok(mana::pay_spell(g, p, c, &Cost::stated(gn, pips), convoke)?.ok())
    }
    pub fn pay(g: &mut Game, p: PlayerId, gn: u32, pips: &str, convoke: bool) -> Res<bool> {
        Ok(mana::pay(g, p, gn, pips, convoke)?.ok())
    }
    pub fn use_alt(g: &Game, p: PlayerId, c: CardId, spell: Option<CardId>, gn: u32, pips: &str) -> bool {
        crate::engine::altcost::use_alt(g, p, c, spell, &Cost::stated(gn, pips))
    }
    pub fn card_cost_problem(g: &Game, p: PlayerId, c: CardId, gn: u32, pips: &str) -> Option<String> {
        crate::human::mana::card_cost_problem(g, p, c, &Cost::stated(gn, pips))
    }
    pub fn pay_card_from_pool(g: &mut Game, p: PlayerId, c: CardId, gn: u32, pips: &str) -> Option<String> {
        crate::human::mana::pay_card_from_pool(g, p, c, &Cost::stated(gn, pips))
    }
    pub fn can_tap_to_pay_for(g: &Game, p: PlayerId, c: CardId, gn: u32, pips: &str) -> bool {
        crate::human::mana::can_tap_to_pay_for(g, p, c, &Cost::stated(gn, pips))
    }
    pub fn madness_cast(g: &mut Game, p: PlayerId, c: CardId, gn: u32, pips: &str) -> Res<bool> {
        crate::human::gix::madness_cast(g, p, c, &Cost::stated(gn, pips))
    }
    fn ways(list: Vec<mana::SymbolPayment>) -> Vec<(i32, String)> {
        list.into_iter().map(|w| (w.life, of(w.cost).1)).collect()
    }
    pub fn payment_ways(g: &Game, p: PlayerId, c: CardId, gn: u32, pips: &str, besides: i32) -> Vec<(i32, String)> {
        ways(crate::human::legal::payment_ways(g, p, c, &Cost::stated(gn, pips), besides))
    }
    pub fn phyrexian_ways(g: &Game, p: PlayerId, c: CardId, gn: u32, pips: &str) -> Vec<(i32, String)> {
        ways(crate::human::legal::phyrexian_ways(g, p, c, &Cost::stated(gn, pips)))
    }
}
