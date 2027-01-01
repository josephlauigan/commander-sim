//! Round 8 of the card choices: what the eighth review found (tests/adv_fix_choices9.rs) closed by general causes.
//! Oracle source: code/data/scryfall_cache.json.

use sim_core::control::{Answer, Request};
use sim_core::engine::cast::{self, CastOutcome};
use sim_core::engine::{mana, zones};
use sim_core::human::human;
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::impls::combos;
use sim_core::state::{Ctx, Game, StackItem, StackKind, Step};
use sim_core::testkit::*;
use std::sync::Arc;

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const SISAY: &str = "sisay-legends-toolbox";
const KRAUM: &str = "kraum-tymna-blue-breach-midrange";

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

/// what P has that a cost can take: (permanents, lands, cards in hand, Treasures, untapped permanents, life)
fn has(g: &Game) -> (usize, usize, usize, u32, usize, i32) {
    let p = g.player(P);
    let up = p.perms.iter().filter(|&&m| !g.perm(m).tapped).count();
    (p.perms.len(), p.lands.len(), p.hand.len(), p.treasures, up, p.life)
}

/// the card cast from P's hand by a path that pays nothing but the mana (here none): a free cast, a card's own cast
fn bare_cast(g: &mut Game, name: &str) -> (CastOutcome, CardId) {
    let c = hand(g, P, &[name])[0];
    (cast::cast_outcome(g, P, c, sim_core::sym::intern("hand"), Ctx::default()).unwrap(), c)
}

/// every card of the decks with a mandatory additional cost, with what it can take and the deck that plays it
const COSTS: [(&str, &str, &str); 20] = [
    ("Culling the Weak", "Memnite", KRAUM),
    ("Infernal Plunge", "Memnite", KRAUM),
    ("Village Rites", "Memnite", "teysa-orzhov-aristocrats"),
    ("Corrupted Conviction", "Memnite", "teysa-orzhov-aristocrats"),
    ("Ritual of the Machine", "Memnite", "lurrus"),
    ("Diabolic Intent", "Memnite", "mikaeus_retired"),
    ("Lash of the Balrog", "Memnite", "mikaeus_retired"),
    ("Eldritch Evolution", "Llanowar Elves", "captain_sisay"),
    ("Natural Order", "Llanowar Elves", "captain_sisay"),
    ("Deadly Dispute", "Sol Ring", "teysa-orzhov-aristocrats"),
    ("Tinker", "Sol Ring", "arzakon_retired"),
    ("Rite of Oblivion", "Sol Ring", "teysa-orzhov-aristocrats"),
    ("Bone Shards", "Memnite", "mikaeus_retired"),
    ("Deprive", "Island", "tatyova-simic-landfall"),
    ("Harrow", "Forest", "lord-windgrace-jund-lands"),
    ("New Blood", "Vampire Nighthawk", "edgar-markov-mardu-vampires"),
    ("Champions of the Perfect", "Llanowar Elves", "lathril-golgari-elves"),
    ("Unexpected Windfall", "Mountain card", "loot_retired"),
    ("Big Score", "Mountain card", "loot_retired"),
    ("Louisoix's Sacrifice", "Captain Sisay", "rograkh-thrasios-creature-combo"),
];

fn give(g: &mut Game, what: &str) {
    match what {
        "Island" | "Forest" => {
            lands(g, P, what, 1, true);
        }
        "Mountain card" => {
            hand(g, P, &["Mountain"]);
        }
        _ => {
            ready_perm(g, P, what);
        }
    }
}

/// a cast that reaches `cast_card` with nothing paid pays the additional cost there (CR 601.2b, 118.9d)
#[test]
fn every_cast_path_pays_the_additional_cost() {
    let mut bad = vec![];
    for (name, what, deck) in COSTS {
        let mut g = board(deck);
        give(&mut g, what);
        // it needs its target too (CR 601.2c): a creature to take, a spell to counter
        match name {
            "Ritual of the Machine" => {
                ready_perm(&mut g, Q, "Serra Angel");
            }
            "Deprive" | "Louisoix's Sacrifice" => spell_item(&mut g, Q, "Sol Ring"),
            _ => {}
        }
        let before = has(&g);
        let (out, _) = bare_cast(&mut g, name);
        let p = g.player(P);
        let took = match what {
            "Vampire Nighthawk" => has(&g).4 < before.4,
            "Mountain card" => !p.hand.iter().any(|&c| &*g.db.get(c).name == "Mountain"),
            "Island" => !p.lands.iter().any(|&l| g.perm(l).name == "Island"),
            "Forest" => !p.lands.iter().any(|&l| g.perm(l).tapped && g.perm(l).name == "Forest"),
            _ => !p.perms.iter().any(|&m| g.perm(m).name == what),
        };
        if !out.was_cast() || !took {
            bad.push(format!("{name}: {out:?}, {what} taken: {took}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// with nothing to give, the spell is neither offered nor payable nor cast (CR 601.2h)
#[test]
fn a_spell_whose_additional_cost_cannot_be_paid_is_not_cast() {
    let mut bad = vec![];
    for (name, _, deck) in COSTS {
        // "or pay {n}" is payable with mana
        if ["Lash of the Balrog", "Louisoix's Sacrifice"].contains(&name) {
            continue;
        }
        let mut g = board(deck);
        for k in 0..6 {
            lands(&mut g, P, "Command Tower", 1, k > 8);
        }
        if ["Deprive", "Harrow"].contains(&name) {
            g.player_mut(P).lands.clear();
        }
        let c = hand(&mut g, P, &[name])[0];
        let cost = mana::cost_of(&g, P, c);
        let (castable, payable) = (cast::castable(&g, P, c, "hand"), mana::can_pay_spell(&g, P, c, &cost, false));
        let out = cast::cast_card(&mut g, P, c, "hand", Ctx::default()).unwrap();
        if castable || payable || out {
            bad.push(format!("{name}: castable {castable}, payable {payable}, {out:?}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// the mana leaves what the cost takes: the only artifact is a Treasure, so it does not pay Tinker's {2}{U}
#[test]
fn the_mana_leaves_what_the_additional_cost_takes() {
    for islands in [2, 3] {
        let mut g = board("arzakon_retired");
        lands(&mut g, P, "Island", islands, false);
        g.player_mut(P).treasures = 1;
        let c = hand(&mut g, P, &["Tinker"])[0];
        let cost = mana::cost_of(&g, P, c);
        let paid = mana::pay_spell(&mut g, P, c, &cost, false).unwrap().ok();
        assert_eq!((paid, g.player(P).treasures), (islands == 3, 1), "{islands} Islands");
    }
    // a Scion that convokes nothing: its one mana or the sacrifice, not both
    for swamps in [0, 1] {
        let mut g = board("mikaeus_retired");
        lands(&mut g, P, "Swamp", swamps, false);
        scion(&mut g);
        let c = hand(&mut g, P, &["Village Rites"])[0];
        let cost = mana::cost_of(&g, P, c);
        assert_eq!(mana::can_pay_spell(&g, P, c, &cost, false), swamps == 1, "{swamps} Swamps");
    }
}

fn spell_item(g: &mut Game, p: PlayerId, name: &str) {
    let c = take(g, p, name);
    g.stack.push(StackItem {
        id: 1,
        controller: p,
        card: Some(c),
        ctx: Ctx::default(),
        zone: "hand",
        imp: 8.0,
        aff: vec![],
        generic: false,
        kind: StackKind::Spell,
        name: name.into(),
        passed: vec![],
        countered: false,
        countered_by: None,
    });
}

/// "As an additional cost to cast this spell, sacrifice a legendary creature or pay {2}.": the person chooses, their
/// commander included, and with the creature given only {U} is paid
#[test]
fn a_person_chooses_what_louisoixs_sacrifice_takes() {
    for sacrifice in [true, false] {
        let mut g = board("rograkh-thrasios-creature-combo");
        ready_perm(&mut g, P, "Thrasios, Triton Hero");
        let asked =
            person(&mut g, move |r| r.prompt.contains("or pay {2}").then_some(Answer::Pick(usize::from(!sacrifice))));
        g.player_mut(P).pool.add('U', if sacrifice { 1 } else { 3 });
        g.active = Some(Q);
        let s = hand(&mut g, P, &["Louisoix's Sacrifice"])[0];
        spell_item(&mut g, Q, "Sol Ring");
        assert_eq!(human::cast_counterspell(&mut g, P, s).unwrap(), None, "sacrifice {sacrifice}");
        assert!(asked.asked().iter().any(|r| r.prompt.contains("or pay {2}")));
        let legend = g.player(P).perms.iter().any(|&m| g.perm(m).name == "Thrasios, Triton Hero");
        assert_eq!((legend, g.player(P).pool.total()), (!sacrifice, 0), "sacrifice {sacrifice}");
    }
}

/// a person who casts a spell with a cost by a free cast chooses what it takes
#[test]
fn a_person_chooses_the_land_harrow_sacrifices() {
    let mut g = board("lord-windgrace-jund-lands");
    lands(&mut g, P, "Forest", 1, false);
    lands(&mut g, P, "Mountain", 1, false);
    let h = person(&mut g, |r| {
        r.prompt
            .contains("sacrifice which land")
            .then(|| Answer::Pick(r.choices.iter().position(|c| c.contains("Mountain")).unwrap()))
    });
    let c = hand(&mut g, P, &["Harrow"])[0];
    g.player_mut(P).pool.add('G', 3);
    assert_eq!(human::cast(&mut g, P, c, "hand").unwrap(), None);
    assert!(h.asked().iter().any(|r| r.prompt.contains("sacrifice which land")));
    assert!(g.player(P).gy.iter().any(|&x| &*g.db.get(x).name == "Mountain"));
}

// ------------------------------------------------------------------ what one pass of a loop leaves
fn is_ready(g: &Game, line: &str) -> bool {
    combos::ready_to_go(g, P, combos::combo_index(line).unwrap())
}

/// a tax is paid from all a pass leaves: two death-mana makers together, a bounce land or an Aura on a land under the
/// flicker loop
#[test]
fn a_loop_pays_a_tax_from_all_a_pass_leaves() {
    let gravecrawler = |makers: &[&str], spheres: usize| {
        let mut g = board("teysa-orzhov-aristocrats");
        for n in ["Gravecrawler", "Phyrexian Altar", "Butcher Ghoul", "Blood Artist"].iter().chain(makers) {
            ready_perm(&mut g, P, n);
        }
        for _ in 0..spheres {
            perm(&mut g, Q, "Sphere of Resistance");
        }
        is_ready(&g, "Gravecrawler + Phyrexian Altar")
    };
    assert!(gravecrawler(&["Sifter of Skulls"], 1), "the Scion");
    assert!(gravecrawler(&["Pawn of Ulamog", "Pitiless Plunderer"], 2), "a Spawn and two Treasures");
    assert!(!gravecrawler(&["Pawn of Ulamog"], 2), "one Spawn pays one");
    assert!(!gravecrawler(&[], 1));
    let flicker = |aura: bool| {
        let mut g = board("brago-azorius-blink-control");
        for n in ["Peregrine Drake", "Archaeomancer", "Agent of Treachery"] {
            ready_perm(&mut g, P, n);
        }
        lands(&mut g, P, "Island", 4, false);
        if aura {
            let l = g.player(P).lands[0];
            let a = perm(&mut g, P, "Wild Growth");
            g.perm_mut(a).attached = Some(l);
        }
        hand(&mut g, P, &["Ghostly Flicker"]);
        perm(&mut g, Q, "Sphere of Resistance");
        is_ready(&g, "Peregrine Drake + Archaeomancer + Ghostly Flicker")
    };
    assert!(flicker(true), "Wild Growth makes the fifth mana");
    assert!(!flicker(false));
}

// ------------------------------------------------------------------ token colours
/// the colour letters a card's text gives the creature tokens it creates (None: it creates none with a stated colour)
fn text_colours(text: &str) -> Option<std::collections::BTreeSet<char>> {
    let mut out = None;
    for clause in text.split(['.', '\n']) {
        let Some(at) = clause.find("creature token") else { continue };
        let before = &clause[..at];
        // the words between the power/toughness and "creature token", and after "that are"
        let Some(slash) = before.rfind('/') else { continue };
        let after = clause.split_once("tokens that are ").map_or("", |x| x.1.split(" at ").next().unwrap());
        let words: Vec<&str> = before[slash..].split([' ', ',']).chain(after.split([' ', ','])).collect();
        let set: std::collections::BTreeSet<char> =
            [("white", 'W'), ("blue", 'U'), ("black", 'B'), ("red", 'R'), ("green", 'G')]
                .iter()
                .filter(|(w, _)| words.contains(w))
                .map(|x| x.1)
                .collect();
        if !set.is_empty() || words.contains(&"colorless") {
            out.get_or_insert_with(std::collections::BTreeSet::new).extend(set);
        }
    }
    out
}

fn json(name: &str) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(data_dir().join(name)).unwrap()).unwrap()
}

/// every token maker that comes from card data states the colours the card says: the tag makers (`tokc`) and the
/// compiled effects (`color`)
#[test]
fn every_token_in_the_card_data_has_its_printed_colours() {
    let cards = json("cards.json");
    let cards = cards.as_array().or_else(|| cards["cards"].as_array()).unwrap().clone();
    let cache = json("scryfall_cache.json");
    let mut bad = vec![];
    let mut seen = 0;
    fn effects<'a>(v: &'a serde_json::Value, out: &mut Vec<&'a serde_json::Value>) {
        match v {
            serde_json::Value::Object(o) => {
                if matches!(o.get("do").and_then(|d| d.as_str()), Some("token" | "opp_token")) {
                    out.push(v);
                }
                o.values().for_each(|x| effects(x, out));
            }
            serde_json::Value::Array(a) => a.iter().for_each(|x| effects(x, out)),
            _ => {}
        }
    }
    // the card's own code makes the tokens (`spelltok`, `rtok`, Trostani's Summoner) or makes none (Worldsoul's Rage)
    const TAGS: [&str; 7] = ["tok", "tokx", "mktok", "tokatk", "tokup", "titan", "rabble"];
    const OWN_CODE: [&str; 1] = ["Worldsoul's Rage"];
    for c in &cards {
        let name = c["name"].as_str().unwrap();
        let v = &cache[name.to_lowercase().as_str()];
        let text = match v["oracle_text"].as_str() {
            Some(t) => t.to_string(),
            None => v["card_faces"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|f| f["oracle_text"].as_str())
                .collect::<Vec<_>>()
                .join("\n"),
        };
        let Some(want) = text_colours(&text) else { continue };
        let tags = c["tags"].as_object();
        let mut made = vec![];
        effects(&c["dsl"], &mut made);
        if made.is_empty() && tags.is_some_and(|t| TAGS.iter().any(|k| t.contains_key(*k))) && !OWN_CODE.contains(&name)
        {
            seen += 1;
            let got: Option<std::collections::BTreeSet<char>> = tags
                .and_then(|t| t.get("tokc"))
                .and_then(|x| x.as_str())
                .map(|s| s.chars().filter(|&c| c != 'C').collect());
            if got.as_ref() != Some(&want) {
                bad.push(format!("{name}: tag {got:?}, text {want:?}"));
            }
        }
        let got: std::collections::BTreeSet<char> =
            made.iter().filter_map(|e| e["color"].as_str()).flat_map(str::chars).collect();
        if !made.is_empty() {
            seen += 1;
            if made.iter().any(|e| e["color"].is_null()) || got != want {
                bad.push(format!("{name}: compiled {got:?} (some not stated?), text {want:?}"));
            }
        }
    }
    assert!(seen > 80, "only {seen} makers read");
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// every token maker in the source states a colour: a new one with none would make the deck's default colour
#[test]
fn every_token_maker_in_the_code_states_its_colour() {
    fn files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                files(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }
    let mut all = vec![];
    files(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut all);
    let (mut bad, mut seen) = (vec![], 0);
    for f in all {
        let text = std::fs::read_to_string(&f).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        for (i, l) in lines.iter().enumerate() {
            let t = l.trim_start();
            let makes = l.contains("Tokens::new(") || l.contains("= Tokens {") || l.contains(", Tokens {");
            if !makes || t.starts_with("//") || l.contains("Call::") || l.contains("Event::") {
                continue;
            }
            seen += 1;
            // the statement, and for a spec built in steps the lines around it
            let (from, to) = (i.saturating_sub(6), (i + 16).min(lines.len()));
            if !lines[from..to].iter().any(|x| x.contains("color")) {
                bad.push(format!("{}:{}: {t}", f.display(), i + 1));
            }
        }
    }
    assert!(seen > 80, "only {seen} makers found");
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Ioreth + Marvin + a legend that taps for mana + Mount Doom: the line is started only when it can finish
#[test]
fn the_ioreth_marvin_line_is_started_only_when_it_can_finish() {
    let i = combos::combo_index("(DDR)").unwrap();
    let mut bad: std::collections::BTreeMap<String, usize> = Default::default();
    let mut started = 0;
    const WHERE: [&str; 3] = ["battlefield", "hand", "library"];
    for ioreth in WHERE {
        for marvin in WHERE {
            for doom in WHERE {
                for source in [
                    "selvala-battlefield",
                    "selvala-hand",
                    "selvala-library",
                    "vitality",
                    "vitality-hand",
                    "relic",
                    "none",
                ] {
                    for (sisay, shang, lands_n) in [
                        (true, true, 9),
                        (true, false, 9),
                        (true, true, 0),
                        (false, true, 9),
                        (true, true, 4),
                        (true, false, 4),
                    ] {
                        let mut g = table_with(&["sisay-legends-toolbox", KRAUM], 1, 40);
                        for p in &mut g.players {
                            p.hand.clear();
                        }
                        g.active = Some(P);
                        g.step = Step::Main1;
                        let put = |g: &mut Game, name: &str, at: &str| match at {
                            "battlefield" => {
                                if name == "Mount Doom" {
                                    lands(g, P, name, 1, false);
                                } else {
                                    ready_perm(g, P, name);
                                }
                            }
                            "hand" => {
                                hand(g, P, &[name]);
                            }
                            _ => {
                                let c = take(g, P, name);
                                g.player_mut(P).library.push(c);
                            }
                        };
                        put(&mut g, "Ioreth of the Healing House", ioreth);
                        put(&mut g, "Marvin, Murderous Mimic", marvin);
                        put(&mut g, "Mount Doom", doom);
                        match source {
                            "selvala-battlefield" => put(&mut g, "Selvala, Heart of the Wilds", "battlefield"),
                            "selvala-hand" => put(&mut g, "Selvala, Heart of the Wilds", "hand"),
                            "selvala-library" => put(&mut g, "Selvala, Heart of the Wilds", "library"),
                            "vitality" => {
                                ready_perm(&mut g, P, "Enduring Vitality");
                            }
                            "vitality-hand" => put(&mut g, "Enduring Vitality", "hand"),
                            "relic" => {
                                ready_perm(&mut g, P, "Relic of Legends");
                            }
                            _ => {}
                        }
                        if sisay {
                            ready_perm(&mut g, P, "Sisay, Weatherlight Captain");
                        }
                        if shang {
                            ready_perm(&mut g, P, "Shang-Chi, Master of Kung Fu");
                        }
                        for l in [
                            "Tropical Island",
                            "Savannah",
                            "Scrubland",
                            "Badlands",
                            "Taiga",
                            "Tundra",
                            "Bayou",
                            "Plateau",
                            "Volcanic Island",
                        ]
                        .into_iter()
                        .take(lands_n)
                        {
                            lands(&mut g, P, l, 1, false);
                        }
                        if !combos::ready(&g, P, i) {
                            continue;
                        }
                        started += 1;
                        g.log = Some(vec![]);
                        combos::attempt(&mut g, P, i as i64).unwrap();
                        if g.winner != Some(P) {
                            let log = g.log.clone().unwrap_or_default();
                            let last = log.iter().rev().take(4).rev().cloned().collect::<Vec<_>>().join(" | ");
                            let k = format!(
                                "sisay={sisay} shang={shang} lands={lands_n} source={source} ioreth={ioreth} marvin={marvin} doom={doom}: {last}"
                            );
                            *bad.entry(k).or_default() += 1;
                        }
                    }
                }
            }
        }
    }
    assert!(started > 100, "the sweep starts the line: {started}");
    assert!(
        bad.is_empty(),
        "{} of {started} starts did not finish:\n{}",
        bad.len(),
        bad.keys().take(60).cloned().collect::<Vec<_>>().join("\n")
    );
}

/// a person's convoke spell (Chord of Calling): the person picks the creatures that pay, and the pool pays the rest
#[test]
fn a_person_convokes_chord_of_calling() {
    let mut g = board(SISAY);
    let creatures: Vec<PermId> = ["Llanowar Elves", "Elvish Mystic"].iter().map(|n| ready_perm(&mut g, P, n)).collect();
    let c = hand(&mut g, P, &["Chord of Calling"])[0];
    let asked = Arc::new(std::sync::Mutex::new(vec![]));
    let a = asked.clone();
    person(&mut g, move |r| {
        a.lock().unwrap().push((r.kind.to_string(), r.prompt.to_string(), r.choices.len()));
        None
    });
    // {X}{G}{G}{G} with X = 0: one {G} in the pool, the two Elves pay the other two
    g.player_mut(P).pool.add('G', 1);
    human::cast(&mut g, P, c, "hand").unwrap();
    let asked = asked.lock().unwrap().clone();
    assert!(g.player(P).gy.contains(&c), "{asked:?}");
    assert!(creatures.iter().all(|&m| g.perm(m).tapped), "{asked:?}");
}

/// a line that hangs on chance is priced, not tried: each of its spells at its place. Under Damping Sphere the Diamond,
/// cast after Breach, costs {1}
#[test]
fn a_priced_line_pays_each_spell_at_its_place() {
    const BREACH: &str = "Underworld Breach + Lion's Eye Diamond + Brain Freeze (at the table)";
    for (sphere, islands, ready) in [(false, 1, true), (true, 1, false), (true, 2, true)] {
        let mut g = board(KRAUM);
        lands(&mut g, P, "Volcanic Island", 1, false);
        lands(&mut g, P, "Island", islands, false);
        hand(&mut g, P, &["Underworld Breach", "Lion's Eye Diamond", "Brain Freeze"]);
        for _ in 0..6 {
            let c = card(&g, "Island");
            g.player_mut(P).gy.push(c);
        }
        if sphere {
            ready_perm(&mut g, Q, "Damping Sphere");
        }
        assert_eq!(is_ready(&g, BREACH), ready, "sphere {sphere}, {islands} Islands");
    }
}

/// Atzal, Cave of Eternity: {3}{B}{G}, {T}, from the other sources
#[test]
fn atzal_is_offered_at_its_printed_price() {
    for (swamps, offered) in [(4, false), (5, true)] {
        let mut g = board("captain_sisay");
        let c = card(&g, "Journey to Eternity // Atzal, Cave of Eternity");
        let l = g.add_land(P, c, false);
        g.perm_mut(l).data.set(sim_core::state::DataKey::LandFace, sim_core::state::Val::Bool(true));
        lands(&mut g, P, "Bayou", swamps, false);
        let t = card(&g, "Sun Titan");
        g.player_mut(P).gy.push(t);
        let o = sim_core::ai::brain::main_options(&mut g, P, false).unwrap();
        let o = o.into_iter().find(|o| o.label.starts_with("Atzal"));
        assert_eq!(o.is_some(), offered, "{swamps} Bayous");
        if let Some(o) = o {
            assert!(sim_core::ai::act::perform(&mut g, P, o.act.as_ref().unwrap()).unwrap());
            assert!(!g.player(P).gy.contains(&t));
        }
    }
}

/// Deadly Dispute cannot be paid for by what it sacrifices: a Treasure spent for its mana is no longer there
#[test]
fn deadly_dispute_is_not_paid_for_with_what_it_sacrifices() {
    for (swamps, treasures, casts) in [(1, 1, false), (2, 1, true), (1, 2, true), (2, 0, false)] {
        let mut g = board("teysa-orzhov-aristocrats");
        lands(&mut g, P, "Swamp", swamps, false);
        g.player_mut(P).treasures = treasures;
        let c = hand(&mut g, P, &["Deadly Dispute"])[0];
        let o = sim_core::ai::brain::main_options(&mut g, P, false).unwrap();
        let o = o.into_iter().find(|o| o.label.contains("Deadly Dispute"));
        assert_eq!(o.is_some(), casts, "{swamps}+{treasures}");
        if let Some(o) = o {
            assert!(sim_core::ai::act::perform(&mut g, P, o.act.as_ref().unwrap()).unwrap(), "{swamps}+{treasures}");
            assert!(!g.player(P).hand.contains(&c));
            // one Treasure from the Dispute; of those held, one is sacrificed and the mana the Swamps lack is spent
            assert_eq!(g.player(P).treasures, treasures + swamps as u32 - 2, "{swamps}+{treasures}");
        }
    }
}

/// the permission for a taken card ends when it goes back, unless an exiled card of its name still says "mana of any
/// type"
#[test]
fn a_taken_cards_permission_ends() {
    for long in [false, true] {
        let mut g = board(KRAUM);
        let c = card(&g, "Lightning Bolt");
        let pl = g.player_mut(P);
        pl.agent_ids.push(c);
        pl.any_type_ids.push(c);
        pl.impulse.push(c);
        pl.hand.push(c);
        pl.stolen.insert(c, Q);
        if long {
            pl.impulse_long.push((c, 1000));
        }
        sim_core::engine::turn::end_step(&mut g, P).unwrap();
        let pl = g.player(P);
        assert!(!pl.agent_ids.contains(&c) && !pl.hand.contains(&c), "long {long}");
        assert_eq!(pl.any_type_ids.contains(&c), long, "long {long}");
        assert!(g.player(Q).exile.contains(&c), "long {long}");
    }
}

/// Lash of the Balrog: a creature or {4}, by the AI and by a person
#[test]
fn lash_of_the_balrog_takes_a_creature_or_four_mana() {
    for human in [false, true] {
        for (swamps, creature, casts) in [(4, false, false), (5, false, true), (1, true, true)] {
            let at = format!("human {human}, {swamps} Swamps, creature {creature}");
            let mut g = board("mikaeus_retired");
            lands(&mut g, P, "Swamp", swamps, false);
            let fodder = creature.then(|| ready_perm(&mut g, P, "Memnite"));
            let t = ready_perm(&mut g, Q, "Grave Titan");
            let c = hand(&mut g, P, &["Lash of the Balrog"])[0];
            let done = if human {
                // (aimed at the Titan, not at the person's own creature)
                person(&mut g, |r| r.choices.iter().position(|x| x.starts_with("Grave Titan")).map(Answer::Pick));
                g.player_mut(P).pool.add('B', swamps as u32);
                human::cast(&mut g, P, c, "hand").unwrap().is_none()
            } else {
                sim_core::ai::brain::cast_removal(&mut g, P, c, &[t], 0, None).unwrap()
            };
            let spent = g.player(P).hand.iter().all(|&x| x != c);
            assert_eq!(done && spent, casts, "{at}");
            assert_eq!(g.perm(t).on_bf, !casts, "{at}");
            assert_eq!(fodder.is_some_and(|m| !g.perm(m).on_bf), casts && creature, "{at}");
        }
    }
}

/// a face-down creature is colourless: it convokes for {1} only (CR 708.2a)
#[test]
fn a_face_down_creature_convokes_as_colourless() {
    let mut g = board("captain_sisay");
    let c = card(&g, "Greenbelt Radical");
    let m = sim_core::impls::galadriel::enter_face_down(&mut g, P, c).unwrap();
    g.perm_mut(m).sick = false;
    assert!(sim_core::engine::values::colors_of(&g, m).is_empty());
    assert!(mana::can_pay(&g, P, 1, "", true));
    assert!(!mana::can_pay(&g, P, 0, "G", true));
    sim_core::impls::galadriel::turn_face_up(&mut g, P, m);
    assert!(mana::can_pay(&g, P, 0, "G", true));
}

/// Corpse Dance cast with flashback and its buyback paid is exiled, not returned: flashback says where it goes (CR
/// 702.34a)
#[test]
fn a_flashback_with_buyback_is_exiled() {
    for flashback in [true, false] {
        let mut g = board("arzakon_retired");
        lands(&mut g, P, "Swamp", 5, false);
        let t = card(&g, "Grave Titan");
        g.player_mut(P).gy.push(t);
        let c = card(&g, "Corpse Dance");
        if flashback {
            g.player_mut(P).gy.push(c);
            g.player_mut(P).fb_grant = Some((g.turn_stamp(), vec![c]));
        } else {
            g.player_mut(P).hand.push(c);
        }
        let h = person(&mut g, |r| r.prompt.contains("buyback").then_some(Answer::Pick(1)));
        g.player_mut(P).pool.add('B', 5);
        let said = human::cast(&mut g, P, c, if flashback { "gy" } else { "hand" }).unwrap();
        assert_eq!(said, None, "{:?}", h.asked());
        assert_eq!(g.player(P).pool.total(), 0, "{flashback}: {:?}", h.asked());
        let pl = g.player(P);
        let at = (pl.exile.contains(&c), pl.hand.contains(&c), pl.gy.contains(&c));
        assert_eq!(at, (flashback, !flashback, false), "flashback {flashback}");
    }
}

/// Arzakon's two lines beside p's own cost reducers, on boards of 3-5 Swamps and 2-7 Plains: a line that starts wins at
/// the next upkeep
#[test]
fn arzakons_lines_beside_own_reducers_are_paid_to_their_end() {
    const BESIDE: [&[&str]; 3] = [&["Jet Medallion"], &["Pearl Medallion"], &["Jet Medallion", "Pearl Medallion"]];
    let mut bad = vec![];
    for doomsday in [true, false] {
        for beside in BESIDE {
            let mut started = 0;
            for (swamps, plains) in (3..=5).flat_map(|s| (2..=7).map(move |w| (s, w))) {
                let mut g = table(&["arzakon_retired", "krenko-mono-red-goblins"]);
                g.active = Some(P);
                g.step = Step::Main1;
                for q in [P, Q] {
                    g.player_mut(q).hand.clear();
                }
                for n in ["Near-Death Experience", "Necropotence"].iter().chain(beside) {
                    ready_perm(&mut g, P, n);
                }
                lands(&mut g, P, "Swamp", swamps, false);
                lands(&mut g, P, "Plains", plains, false);
                let tp = card(&g, "Teferi's Protection");
                if doomsday {
                    if !g.player(P).library.contains(&tp) {
                        g.player_mut(P).library.insert(0, tp);
                    }
                    hand(&mut g, P, &["Doomsday"]);
                    let o = sim_core::ai::brain::main_options(&mut g, P, false).unwrap();
                    let Some(o) = o.into_iter().find(|o| o.label.starts_with("Doomsday (")) else { continue };
                    sim_core::ai::act::perform(&mut g, P, o.act.as_ref().unwrap()).unwrap();
                } else {
                    g.player_mut(P).library.retain(|&c| c != tp);
                    hand(&mut g, P, &["Teferi's Protection"]);
                }
                sim_core::engine::turn::end_step(&mut g, P).unwrap();
                let paid = g.player(P).life == 1;
                if paid {
                    sim_core::engine::turn::step_start(&mut g, P).unwrap();
                    started += 1;
                }
                if doomsday && !(paid && g.winner == Some(P)) {
                    bad.push(format!("Doomsday beside {beside:?} on {swamps}+{plains}: cast and not finished"));
                }
            }
            if started == 0 {
                bad.push(format!("{doomsday} beside {beside:?}: never started"));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// an animated land has no colour: as a creature it convokes for {1} only (every animation the engine models is
/// colourless)
#[test]
fn an_animated_land_convokes_as_colourless() {
    let mut g = board("captain_sisay");
    let l = lands(&mut g, P, "Forest", 1, false)[0];
    let m = sim_core::impls::lands::animate(&mut g, P, l, 3, 3, &[], false);
    g.perm_mut(m).sick = true; // no tap ability: this assertion isolates the colourless body’s convoke.
    assert!(sim_core::engine::values::colors_of(&g, m).is_empty());
    assert!(mana::can_pay(&g, P, 1, "", true));
    assert!(!mana::can_pay(&g, P, 0, "G", true));
}

/// the AI with no {2} to spare gives Louisoix's Sacrifice its commander, the only legendary creature it has
#[test]
fn the_ai_sacrifices_its_commander_to_louisoixs_sacrifice_when_nothing_else_pays() {
    for commander in [true, false] {
        let mut g = board("rograkh-thrasios-creature-combo");
        lands(&mut g, P, "Island", 1, false);
        let m = commander.then(|| {
            let m = ready_perm(&mut g, P, "Rograkh, Son of Rohgahh");
            g.perm_mut(m).is_cmd = true;
            m
        });
        hand(&mut g, P, &["Louisoix's Sacrifice"]);
        g.stack.push(StackItem {
            id: 7,
            controller: Q,
            card: None,
            ctx: Ctx::default(),
            zone: "hand",
            imp: 9.0,
            aff: vec![],
            generic: false,
            kind: StackKind::Ability,
            name: "an ability".into(),
            passed: vec![],
            countered: false,
            countered_by: None,
        });
        let answered = sim_core::impls::t6_counters::louisoix_answer(&mut g, P, 7).unwrap();
        assert_eq!(answered, commander);
        assert_eq!(m.is_some_and(|m| !g.perm(m).on_bf), commander);
    }
}

/// the first rock's trigger returns the Damping Sphere (any nonland permanent), so the loop behind Hullbreaker Horror
/// runs untaxed: f7a4caf21 went for it, and won
#[test]
fn hullbreaker_returns_the_damping_sphere_and_loops() {
    const LINE: &str = "Hullbreaker Horror + Kinnan + two rocks cast between each other";
    for sphere in [false, true] {
        let mut g = board("kinnan-simic-mana-combo");
        lands(&mut g, P, "Island", 3, false);
        lands(&mut g, P, "Forest", 2, false);
        ready_perm(&mut g, P, "Kinnan, Bonder Prodigy");
        ready_perm(&mut g, P, "Hullbreaker Horror");
        ready_perm(&mut g, P, "Sol Ring");
        hand(&mut g, P, &["Talisman of Curiosity"]);
        if sphere {
            ready_perm(&mut g, Q, "Damping Sphere");
        }
        assert!(is_ready(&g, LINE), "sphere {sphere}");
    }
}
