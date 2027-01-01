//! Third adversarial round on the shared-cause repairs: the lines of `impls/line_check.rs` on boards where they should and
//! should not be offered, partial kills, batches of deaths, returning creatures, type-changing Auras, legal player targets
//! and the look-ahead. A test marked `#[ignore = "adv3: ..., open"]` fails for a real defect.

use sim_core::ai::brain;
use sim_core::control::Answer;
use sim_core::engine::{cast, chars, combat, control, life, stack, turn, zones};
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{PermId, PlayerId};
use sim_core::impls::{combos, rules};
use sim_core::settings::Profile;
use sim_core::state::{Ctx, DataKey, Game, Val};
use sim_core::testkit::parts;
use sim_core::testkit::*;
use std::sync::Arc;

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);
const S: PlayerId = PlayerId(3);
const YW: &str = "yawgmoth-mono-black-aristocrats";
const KIN: &str = "kinnan-bonder-mana-combo";
const JIN: &str = "jin_gitaxias_retired";
const KR: &str = "kraum-tymna-blue-breach-midrange";
const SIS: &str = "sisay-legends-toolbox";

fn loose(mut g: Game) -> Game {
    let mut s = (*g.settings).clone();
    s.profile = Profile::Loose;
    g.settings = Arc::new(s);
    g
}

fn game() -> Game {
    loose(table(&["arzakon_retired", KR]))
}

/// four players, P's hand empty, P's turn
fn four(key: &str) -> Game {
    let mut g = loose(table(&[key, KR, "krenko-mono-red-goblins", "edgar-markov-mardu-vampires"]));
    g.active = Some(P);
    g.player_mut(P).hand.clear();
    g
}

/// P's library: forty Wastes, then `names`, the last one on top
fn lib(g: &mut Game, names: &[&str]) {
    let mut v = vec![card(g, "Wastes"); 40];
    v.extend(names.iter().map(|n| card(g, n)));
    g.player_mut(P).library = v;
}

fn ps(g: &mut Game, names: &[&str]) {
    for n in names {
        let m = perm(g, P, n);
        g.perm_mut(m).sick = false;
    }
}

fn ballista(g: &mut Game, plus: i32) {
    let c = card(g, "Walking Ballista");
    zones::enter(g, P, c, zones::Enter { sick: false, plus, ..Default::default() }).unwrap();
}

fn settle(g: &mut Game) {
    stack::settle_stack(g).unwrap();
    life::check_state(g).unwrap();
}

fn pool(g: &mut Game, p: PlayerId, mana: &str) {
    for c in mana.chars() {
        g.player_mut(p).pool.add(c, 1);
    }
}

fn cast_now(g: &mut Game, p: PlayerId, name: &str, target: Option<PermId>) {
    let c = hand(g, p, &[name])[0];
    let _ = cast::cast_card(g, p, c, "hand", Ctx { target, ..Ctx::default() }).unwrap();
    settle(g);
}

fn named(g: &Game, p: PlayerId, name: &str) -> Vec<PermId> {
    let pl = g.player(p);
    pl.perms.iter().chain(&pl.lands).copied().filter(|&m| g.perm(m).name.contains(name)).collect()
}

/// `by` (Pithing Needle, Phyrexian Revoker) in play for Q, naming `what`
fn naming(g: &mut Game, by: &str, what: &str) {
    let c = card(g, what);
    let x = perm(g, Q, by);
    g.perm_mut(x).data.set(DataKey::Imprint, Val::Card(c));
}

/// f on a thread with room for a deep stack
fn big(f: impl FnOnce() + Send) {
    std::thread::scope(|s| {
        std::thread::Builder::new().stack_size(256 << 20).spawn_scoped(s, f).unwrap().join().unwrap();
    });
}

fn idx(part: &str) -> usize {
    combos::combo_index(part).unwrap_or_else(|| panic!("no line {part}"))
}

/// what the AI is offered of the line `part`: "-" nothing, "W" a win, "L" a line that is no win by itself, else the seats
/// it takes out
fn show(g: &Game, part: &str) -> String {
    let i = idx(part);
    if !combos::ready_to_go(g, P, i) {
        return "-".into();
    }
    let Some(f) = combos::all()[i].takes else { return "L".into() };
    let t = f(g, P);
    if t.full(g, P) { "W".into() } else { t.who.iter().map(|q| q.0.to_string()).collect() }
}

fn go(g: &mut Game, part: &str) {
    big(|| {
        combos::attempt(g, P, idx(part) as i64).unwrap();
        settle(g);
    });
}

fn option(g: &mut Game, label: &str) -> Option<f64> {
    brain::main_options(g, P, false).unwrap().iter().find(|o| o.label.contains(label)).map(|o| o.utility)
}

/// the board called `name` and its line
fn board(name: &str) -> (Game, &'static str) {
    let (_, part, key, f) = *boards().iter().find(|b| b.0 == name).unwrap();
    let mut g = four(key);
    f(&mut g);
    (g, part)
}

fn alive(g: &Game) -> [bool; 3] {
    [Q, R, S].map(|q| g.player(q).alive)
}

type Board = (&'static str, &'static str, &'static str, fn(&mut Game));

/// a board for a line: (name, part of the line's name, deck, pieces)
fn boards() -> Vec<Board> {
    vec![
        ("kitten", "Displacer Kitten +", "brago-azorius-blink-control", |g| {
            ps(g, &["Displacer Kitten", "Archaeomancer", "Peregrine Drake", "Agent of Treachery"]);
            lands(g, P, "Plains", 3, false);
            hand(g, P, &["Momentary Blink"]);
        }),
        ("flicker", "Peregrine Drake + Archaeomancer", "brago-azorius-blink-control", |g| {
            ps(g, &["Archaeomancer", "Peregrine Drake", "Agent of Treachery"]);
            lands(g, P, "Island", 5, false);
            hand(g, P, &["Ghostly Flicker"]);
        }),
        ("deadeye", "Peregrine Drake + Deadeye", "brago-azorius-blink-control", |g| {
            ps(g, &["Deadeye Navigator", "Peregrine Drake", "Agent of Treachery"]);
            lands(g, P, "Island", 5, false);
        }),
        ("teysa", "Teysa Karlov", "teysa-orzhov-aristocrats", |g| {
            ps(g, &["Teysa Karlov", "Pitiless Plunderer", "Reassembling Skeleton", "Viscera Seer", "Blood Artist"]);
        }),
        ("altar-spawner", "Phyrexian Altar + Reassembling", "teysa-orzhov-aristocrats", |g| {
            ps(g, &["Phyrexian Altar", "Reassembling Skeleton", "Sifter of Skulls", "Zulaport Cutthroat"]);
        }),
        ("kiki", "Kiki-Jiki", "krenko-mono-red-goblins", |g| {
            ps(g, &["Kiki-Jiki, Mirror Breaker", "Zealous Conscripts"]);
        }),
        ("scepter", "Isochron Scepter", JIN, |g| {
            let s = perm(g, P, "Isochron Scepter");
            let c = take(g, P, "Dramatic Reversal");
            g.player_mut(P).exile.push(c);
            g.perm_mut(s).data.set(DataKey::Imprint, Val::Card(c));
            ps(g, &["Sol Ring", "Mind Stone", "Thought Vessel"]);
            lands(g, P, "Island", 2, false);
            hand(g, P, &["Walking Ballista"]);
        }),
        ("rings", "Power Artifact", JIN, |g| {
            ps(g, &["Rings of Brighthearth", "Basalt Monolith"]);
            lands(g, P, "Island", 5, false);
            hand(g, P, &["Walking Ballista"]);
        }),
        ("rings-stroke", "Power Artifact", JIN, |g| {
            ps(g, &["Rings of Brighthearth", "Basalt Monolith"]);
            lands(g, P, "Island", 7, false);
            lib(g, &["Walking Ballista"]);
            hand(g, P, &["Stroke of Genius"]);
        }),
        ("rings-staff", "Power Artifact", JIN, |g| {
            ps(g, &["Rings of Brighthearth", "Basalt Monolith", "Staff of Domination"]);
            lands(g, P, "Island", 7, false);
            lib(g, &["Walking Ballista"]);
        }),
        ("rings-urza", "Power Artifact", JIN, |g| {
            ps(g, &["Rings of Brighthearth", "Basalt Monolith", "Urza, Lord High Artificer"]);
            lands(g, P, "Island", 7, false);
            // (a Ballista the {5} finds is cast with X = 0: the pinger it can use is the Reservoir)
            lib(g, &["Mind Stone"; 20]);
            let r = card(g, "Aetherflux Reservoir");
            g.player_mut(P).library.push(r);
        }),
        ("kinnan-basalt", "Kinnan + Basalt Monolith", "kinnan-simic-mana-combo", |g| {
            ps(g, &["Kinnan, Bonder Prodigy", "Basalt Monolith"]);
            lands(g, P, "Island", 1, false);
            lands(g, P, "Forest", 1, false);
            hand(g, P, &["Walking Ballista"]);
        }),
        ("kinnan-aura", "Kinnan + Freed", KIN, |g| {
            ps(g, &["Kinnan, Bonder Prodigy", "Birds of Paradise", "Freed from the Real"]);
            hand(g, P, &["Walking Ballista"]);
        }),
        ("aluren", "Aluren + Chulane", "chulane-bant-value-combo", |g| {
            ps(g, &["Aluren", "Chulane, Teller of Tales"]);
            lands(g, P, "Island", 1, false);
            hand(g, P, &["Shrieking Drake"]);
        }),
        ("bond", "Sanguine Bond + Exq", YW, |g| {
            ps(g, &["Sanguine Bond", "Exquisite Blood", "Goblin Bombardment"]);
            token(g, P, 1);
        }),
        ("vito", "Vito /", YW, |g| {
            ps(g, &["Vito, Thorn of the Dusk Rose", "Bloodthirsty Conqueror", "Goblin Bombardment"]);
            token(g, P, 1);
        }),
        ("blight", "Vito /", YW, |g| {
            ps(g, &["Marauding Blight-Priest", "Bloodthirsty Conqueror", "Viscera Seer", "Zulaport Cutthroat"]);
            token(g, P, 1);
        }),
        ("oracle", "Thassa's Oracle + Demonic", KR, |g| {
            lands(g, P, "Underground Sea", 3, false);
            hand(g, P, &["Thassa's Oracle", "Demonic Consultation"]);
        }),
        ("gravecrawler", "Gravecrawler + Phyrexian", YW, |g| {
            ps(g, &["Gravecrawler", "Phyrexian Altar", "Butcher Ghoul", "Blood Artist"]);
        }),
        ("yawg", "Yawgmoth +", YW, |g| {
            ps(g, &["Yawgmoth, Thran Physician", "Butcher Ghoul", "Young Wolf", "Zulaport Cutthroat"]);
            lib(g, &[]);
            let c = card(g, "Swamp");
            g.player_mut(P).library = vec![c; 90];
        }),
        ("yawg-mik", "Yawgmoth +", YW, |g| {
            ps(
                g,
                &[
                    "Yawgmoth, Thran Physician",
                    "Mikaeus, the Unhallowed",
                    "Llanowar Elves",
                    "Llanowar Elves",
                    "Zulaport Cutthroat",
                ],
            );
            let c = card(g, "Swamp");
            g.player_mut(P).library = vec![c; 90];
        }),
        ("krenko-staff", "Krenko + Thornbite", "krenko-mono-red-goblins", |g| {
            ps(g, &["Krenko, Mob Boss", "Thornbite Staff", "Skirk Prospector"]);
            let k = g.player(P).perms[0];
            let s = g.player(P).perms[1];
            g.perm_mut(s).attached = Some(k);
        }),
        ("heliod", "Heliod, Sun-Crowned + Walking", "zur-esper-enchantment-control", |g| {
            ps(g, &["Heliod, Sun-Crowned"]);
            ballista(g, 2);
            lands(g, P, "Plains", 2, false);
        }),
        ("heliod-hand", "Heliod, Sun-Crowned + Walking", "zur-esper-enchantment-control", |g| {
            ps(g, &["Heliod, Sun-Crowned"]);
            hand(g, P, &["Walking Ballista"]);
            lands(g, P, "Plains", 6, false);
        }),
        ("trisk", "Mikaeus + Trisk", YW, |g| {
            ps(g, &["Mikaeus, the Unhallowed", "Triskelion"]);
        }),
        ("nightmare", "Recurring Nightmare", YW, |g| {
            ps(g, &["Recurring Nightmare", "Priest of Gix", "Pawn of Ulamog", "Ashnod's Altar", "Blood Artist"]);
            let c = card(g, "Gray Merchant of Asphodel");
            g.player_mut(P).gy.push(c);
            lands(g, P, "Swamp", 6, false);
            token(g, P, 1);
        }),
        ("chatter", "Chatterfang", "korvold-jund-sacrifice", |g| {
            ps(g, &["Chatterfang, Squirrel General", "Pitiless Plunderer", "Phyrexian Altar", "Blood Artist"]);
            token(g, P, 1);
        }),
        ("nim", "Nim Deathmantle", "korvold-jund-sacrifice", |g| {
            ps(g, &["Nim Deathmantle", "Ashnod's Altar", "Marionette Apprentice"]);
            lands(g, P, "Swamp", 6, false);
        }),
        ("staff-elf", "Staff of Domination + an Elf", "marwyn-mono-green-elves", |g| {
            ps(g, &["Staff of Domination", "Priest of Titania"]);
            for _ in 0..5 {
                zones::make_tokens(g, P, zones::Tokens { types: vec!["elf"], sick: false, ..zones::Tokens::new(1, 1) })
                    .unwrap();
            }
            hand(g, P, &["Ezuri, Renegade Leader"]);
            lands(g, P, "Forest", 3, false);
        }),
        ("alarm", "Intruder Alarm +", "chulane-bant-value-combo", |g| {
            ps(g, &["Intruder Alarm", "Chulane, Teller of Tales", "Birds of Paradise", "Llanowar Elves"]);
            hand(g, P, &["Shrieking Drake"]);
        }),
        ("curio", "Aluren + Cloudstone", "chulane-bant-value-combo", |g| {
            ps(g, &["Aluren", "Cloudstone Curio", "Chulane, Teller of Tales", "Coiling Oracle"]);
            hand(g, P, &["Llanowar Elves"]);
        }),
        ("tender", "+ Bloom Tender", "kinnan-simic-mana-combo", |g| {
            ps(g, &["Freed from the Real", "Bloom Tender"]);
            hand(g, P, &["Walking Ballista"]);
        }),
        ("krenko-mantle", "Krenko + Umbral", "krenko-mono-red-goblins", |g| {
            ps(g, &["Krenko, Mob Boss", "Umbral Mantle", "Ashnod's Altar", "Goblin Bombardment"]);
            lands(g, P, "Mountain", 5, false);
        }),
        ("citadel", "Bolas's Citadel", "prosper-rakdos-exile-treasure", |g| {
            ps(g, &["Bolas's Citadel", "Sensei's Divining Top", "Aetherflux Reservoir"]);
            lib(g, &[]);
        }),
        ("gadgeteer", "Forensic Gadgeteer", "urza-mono-blue-artifacts", |g| {
            ps(g, &["Basalt Monolith", "Forensic Gadgeteer"]);
            hand(g, P, &["Walking Ballista"]);
        }),
        ("horror-urza", "Hullbreaker Horror + Urza", "urza-mono-blue-artifacts", |g| {
            ps(g, &["Hullbreaker Horror", "Urza, Lord High Artificer", "Ornithopter"]);
            hand(g, P, &["Lotus Petal", "Walking Ballista"]);
        }),
        ("horror-kinnan", "Hullbreaker Horror + Kinnan", KIN, |g| {
            ps(g, &["Hullbreaker Horror", "Kinnan, Bonder Prodigy", "Sol Ring", "Birds of Paradise"]);
            lib(g, &[]);
            lands(g, P, "Island", 2, false);
            hand(g, P, &["Mana Vault", "Walking Ballista"]);
        }),
        ("plunderer", "Reassembling Skeleton / Gravecrawler", YW, |g| {
            ps(g, &["Reassembling Skeleton", "Pitiless Plunderer", "Phyrexian Altar", "Blood Artist"]);
        }),
        ("rionya", "Rionya", "krenko-mono-red-goblins", |g| {
            ps(g, &["Rionya, Fire Dancer", "Combat Celebrant"]);
        }),
        ("breach-table", "Brain Freeze (at the table)", KR, |g| {
            lands(g, P, "Mountain", 1, false);
            lands(g, P, "Island", 1, false);
            hand(
                g,
                P,
                &["Underworld Breach", "Lion's Eye Diamond", "Brain Freeze", "Mystic Remora", "Silence", "Gamble"],
            );
        }),
        ("breach-oracle", "Brain Freeze (Thassa", KR, |g| {
            lands(g, P, "Mountain", 1, false);
            lands(g, P, "Island", 1, false);
            hand(
                g,
                P,
                &[
                    "Underworld Breach",
                    "Lion's Eye Diamond",
                    "Brain Freeze",
                    "Mystic Remora",
                    "Silence",
                    "Gamble",
                    "Thassa's Oracle",
                ],
            );
        }),
        ("adnaus", "Ad Nauseam into", KR, |g| {
            lands(g, P, "Underground Sea", 9, false);
            hand(g, P, &["Ad Nauseam", "Thassa's Oracle"]);
            lib(g, &["Demonic Consultation", "Tainted Pact", "Sol Ring", "Sol Ring"]);
            let c = card(g, "Demonic Consultation");
            for _ in 0..12 {
                g.player_mut(P).library.push(c);
            }
        }),
        ("thrasios", "+ Thrasios (draw", KIN, |g| {
            ps(g, &["Kinnan, Bonder Prodigy", "Basalt Monolith", "Thrasios, Triton Hero", "Birds of Paradise"]);
            hand(g, P, &["Finale of Devastation"]);
            lands(g, P, "Forest", 2, false);
        }),
        ("godo-hammer", "(Hammer of Nazahn out)", "godo", |g| {
            ps(g, &["Hammer of Nazahn"]);
            lands(g, P, "Mountain", 6, false);
        }),
        ("godo-equip", "(equip {5})", "godo", |g| {
            lands(g, P, "Mountain", 11, false);
        }),
        ("godo-jaxis", "then Jaxis copies", "godo", |g| {
            ps(g, &["Jaxis, the Troublemaker"]);
            lands(g, P, "Mountain", 7, false);
        }),
        ("dualcaster", "Dualcaster", "godo", |g| {
            token(g, P, 1);
            hand(g, P, &["Twinflame", "Dualcaster Mage"]);
            lands(g, P, "Mountain", 5, false);
        }),
        ("dack", "Radiant Solar (flicker", "dack-fayden-white-stax", |g| {
            ps(g, &["Felidar Guardian", "Radiant Solar", "Preston, the Vanisher"]);
            lands(g, P, "Plains", 2, false);
            hand(g, P, &["Cloudshift"]);
        }),
        ("ddr", "(DDR)", SIS, |g| {
            ps(g, &["Ioreth of the Healing House", "Marvin, Murderous Mimic", "Selvala, Heart of the Wilds"]);
            lands(g, P, "Mount Doom", 1, false);
        }),
        ("witness", "Eternal Witness + Snap", "rograkh-thrasios-creature-combo", |g| {
            lands(g, P, "Gaea's Cradle", 1, false);
            lands(g, P, "Tropical Island", 1, false);
            for _ in 0..5 {
                token(g, P, 1);
            }
            hand(g, P, &["Eternal Witness", "Snap", "Finale of Devastation"]);
        }),
        ("doomsday-necro", "Doctor Doom + Necro", "arzakon_retired", |g| {
            ps(g, &["Doctor Doom, Unrivaled", "Necropotence"]);
            lands(g, P, "Swamp", 3, false);
        }),
        ("doom-consult", "Doctor Doom + Demonic", "arzakon_retired", |g| {
            ps(g, &["Doctor Doom, Unrivaled"]);
            lands(g, P, "Swamp", 3, false);
            hand(g, P, &["Demonic Consultation"]);
        }),
        ("karn", "Karn, the Great Creator +", JIN, |g| {
            ps(g, &["Karn, the Great Creator", "Mycosynth Lattice"]);
        }),
    ]
}

/// Agent of Treachery blinked without end takes the table's permanents, not the players: no win
const VALUE_LINES: [&str; 3] = ["kitten", "flicker", "deadeye"];

/// the boards left out below: Doctor Doom with Necropotence needs more than these pieces, and the Karn lock is no win
const NO_LINE: [&str; 2] = ["doomsday-necro", "karn"];

// ================================================================== clean boards
/// every line on a clean board against three opponents is offered as a win and wins (most of the boards hold only
/// cards of one list of decks.json)
#[test]
fn clean_boards_are_offered_and_win() {
    let mut bad = vec![];
    for (name, part, _, _) in boards() {
        if NO_LINE.contains(&name) || ["thrasios", "breach-table"].contains(&name) {
            continue;
        }
        let (mut g, _) = board(name);
        let was = show(&g, part);
        let u = option(&mut g, &format!("combo: {}", combos::all()[idx(part)].name));
        go(&mut g, part);
        if VALUE_LINES.contains(&name) {
            assert_eq!(was, "L", "{name}");
            assert_eq!(g.winner, None, "{name}");
            assert_eq!(alive(&g), [true; 3], "{name}");
            assert!(u.is_some_and(|u| u > 8.0 && u < 14.0), "{name}: {u:?}");
            continue;
        }
        if was != "W" || g.winner != Some(P) {
            bad.push(format!("{name}: {was}, winner {:?}, alive {:?}", g.winner, alive(&g)));
        }
        if u.is_none_or(|u| u < 13.0) && !combos_for_main(name) {
            bad.push(format!("{name}: utility {u:?}"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// JD's own decks play their lines from their own code: `combo_options` offers them none
fn combos_for_main(name: &str) -> bool {
    boards().iter().find(|b| b.0 == name).is_some_and(|b| !b.2.contains('-'))
}

// ================================================================== boards that stop a line
/// each stop in play for Q, line by line: the lines it stops, and the ones that spare Q alone
#[test]
fn hate_stops_the_lines_it_should() {
    let stop: [(&str, &[&str]); 13] = [
        (
            "Hushbringer",
            &[
                "kitten",
                "flicker",
                "deadeye",
                "teysa",
                "kiki",
                "blight",
                "oracle",
                "yawg",
                "trisk",
                "alarm",
                "curio",
                "breach-oracle",
                "godo-equip",
                "godo-hammer",
                "dualcaster",
                "dack",
                "witness",
                "chatter",
                "nim",
            ],
        ),
        (
            "Rest in Peace",
            &[
                "kitten",
                "flicker",
                "teysa",
                "altar-spawner",
                "blight",
                "gravecrawler",
                "yawg",
                "yawg-mik",
                "krenko-staff",
                "trisk",
                "nightmare",
                "chatter",
                "nim",
                "plunderer",
                "breach-table",
                "breach-oracle",
                "witness",
            ],
        ),
        (
            "Rule of Law",
            &[
                "kitten",
                "flicker",
                "scepter",
                "oracle",
                "gravecrawler",
                "nightmare",
                "alarm",
                "curio",
                "citadel",
                "horror-urza",
                "horror-kinnan",
                "breach-table",
                "breach-oracle",
                "adnaus",
                "dualcaster",
                "witness",
                "rings-stroke",
            ],
        ),
        (
            "Drannith Magistrate",
            &[
                "rings-urza",
                "scepter",
                "gravecrawler",
                "citadel",
                "breach-table",
                "breach-oracle",
                "godo-equip",
                "godo-hammer",
                "godo-jaxis",
            ],
        ),
        (
            "Collector Ouphe",
            &[
                "altar-spawner",
                "scepter",
                "rings",
                "kinnan-basalt",
                "gravecrawler",
                "heliod",
                "heliod-hand",
                "trisk",
                "nightmare",
                "chatter",
                "nim",
                "staff-elf",
                "krenko-mantle",
                "citadel",
                "gadgeteer",
                "horror-urza",
                "breach-table",
                "godo-equip",
                "ddr",
            ],
        ),
        (
            "Karn, the Great Creator",
            &[
                "altar-spawner",
                "scepter",
                "rings",
                "kinnan-basalt",
                "gravecrawler",
                "heliod",
                "trisk",
                "staff-elf",
                "citadel",
                "gadgeteer",
                "horror-urza",
                "breach-table",
                "godo-equip",
            ],
        ),
        (
            "Cursed Totem",
            &[
                "deadeye",
                "teysa",
                "kiki",
                "yawg",
                "krenko-staff",
                "heliod",
                "trisk",
                "krenko-mantle",
                "ddr",
                "alarm",
                "kinnan-aura",
                "tender",
                "godo-jaxis",
                "doom-consult",
                "horror-kinnan",
            ],
        ),
        ("Solemnity", &["scepter", "rings", "kinnan-basalt", "heliod", "trisk", "tender", "gadgeteer", "horror-urza"]),
        ("Boromir, Warden of the Tower", &["scepter", "rings-urza", "curio", "citadel", "horror-urza", "breach-table"]),
        ("Void Mirror", &["scepter", "rings-urza", "curio", "citadel", "horror-urza", "breach-table"]),
        ("Opposition Agent", &["godo-equip", "godo-hammer", "godo-jaxis"]),
        ("Erebos, God of the Dead", &["bond", "vito", "blight", "yawg", "heliod", "citadel"]),
        ("Notion Thief", &["rings-stroke", "rings-staff"]),
    ];
    let mut bad = vec![];
    for (hate, lines) in stop {
        for name in lines {
            let (mut g, part) = board(name);
            perm(&mut g, Q, hate);
            if show(&g, part) != "-" {
                bad.push(format!("{name} under {hate}: {}", show(&g, part)));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn a_safe_opponent_is_spared_and_the_other_two_are_taken() {
    // (the Oracle and Doctor Doom win the game: no opponent may say P can't)
    let outright = ["oracle", "breach-oracle", "doom-consult"];
    let mut bad = vec![];
    for (name, part, _, _) in boards() {
        if NO_LINE.contains(&name) || ["adnaus", "thrasios"].contains(&name) {
            continue;
        }
        for safe in ["Platinum Angel", "locked life"] {
            let (mut g, _) = board(name);
            if safe == "locked life" {
                g.player_mut(Q).life_locked = true
            } else {
                _ = perm(&mut g, Q, safe)
            }
            let want = match (outright.contains(&name), safe) {
                // (Agent of Treachery takes permanents, whatever the players can lose)
                _ if VALUE_LINES.contains(&name) => "L",
                // (the drain loop would run for ever on the protected player: a draw, never started)
                (_, "Platinum Angel") if name == "bond" => "-",
                // (the draw loops find Thassa's Oracle, which wins whatever Q's life total is)
                (_, "locked life") if ["aluren", "alarm", "curio"].contains(&name) => "W",
                (true, "Platinum Angel") => "-",
                (true, _) => "W",
                _ => "23",
            };
            if show(&g, part) != want {
                bad.push(format!("{name}, {safe}: {}", show(&g, part)));
            }
        }
    }
    // (an emptied library is no life total: Brain Freeze still decks a locked player)
    bad.retain(|b| !b.starts_with("breach-table, locked"));
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn targeted_payoffs_spare_a_hexproof_opponent() {
    for name in [
        "teysa",
        "scepter",
        "rings",
        "kinnan-basalt",
        "bond",
        "vito",
        "gravecrawler",
        "krenko-staff",
        "heliod",
        "trisk",
        "chatter",
        "krenko-mantle",
        "citadel",
        "gadgeteer",
        "plunderer",
        "breach-table",
    ] {
        let (mut g, part) = board(name);
        perm(&mut g, Q, "Shalai, Voice of Plenty");
        assert_eq!(show(&g, part), "23", "{name}");
    }
    // each opponent loses life, or an attack: hexproof does not help
    for name in ["blight", "yawg", "altar-spawner", "kiki", "dack", "rionya"] {
        let (mut g, part) = board(name);
        perm(&mut g, Q, "Shalai, Voice of Plenty");
        assert_eq!(show(&g, part), "W", "{name}");
    }
}

/// the board is one mana short, the mana is of the wrong colour, or a piece that taps is tapped or summoning sick
#[test]
fn short_boards_are_not_offered() {
    let mut bad = vec![];
    // the line needs every one of its lands
    let short = ["oracle", "godo-equip", "godo-hammer", "dualcaster", "breach-oracle"];
    for name in short {
        let (mut g, part) = board(name);
        for l in g.player(P).lands.clone().into_iter().take(1) {
            g.perm_mut(l).tapped = true;
        }
        if show(&g, part) != "-" {
            bad.push(format!("{name}: one mana short"));
        }
    }
    for (name, land) in [("oracle", "Swamp"), ("dualcaster", "Swamp"), ("dack", "Swamp"), ("witness", "Swamp")] {
        let (mut g, part) = board(name);
        let n = g.player(P).lands.len();
        g.player_mut(P).lands.clear();
        lands(&mut g, P, land, n, false);
        if show(&g, part) != "-" {
            bad.push(format!("{name}: only {land}s"));
        }
    }
    let taps = [
        ("kiki", "Kiki-Jiki", false),
        ("staff-elf", "Priest of Titania", true),
        ("tender", "Bloom Tender", true),
        ("krenko-staff", "Krenko", true),
        ("krenko-mantle", "Krenko", true),
        ("godo-jaxis", "Jaxis", true),
        ("ddr", "Ioreth", true),
        ("doom-consult", "Doctor Doom", true),
        ("scepter", "Isochron Scepter", false),
    ];
    for (name, piece, sick) in taps {
        let (mut g, part) = board(name);
        let m = named(&g, P, piece)[0];
        if sick {
            g.perm_mut(m).sick = true;
        } else {
            g.perm_mut(m).tapped = true;
        }
        if show(&g, part) != "-" {
            bad.push(format!("{name}: {piece} sick {sick}"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// a phased piece is not there
#[test]
fn phased_pieces_are_missing() {
    let mut bad = vec![];
    for (name, pieces) in PIECES {
        for piece in pieces {
            let (mut g, part) = board(name);
            let m = named(&g, P, piece)[0];
            g.perm_mut(m).phased = true;
            if show(&g, part) != "-" {
                bad.push(format!("{name}: {piece}"));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// pieces that are artifacts or creatures and whose ability the line uses while they stay on the battlefield
const PIECES: [(&str, &[&str]); 24] = [
    ("kitten", &["Displacer Kitten"]),
    ("rings", &["Rings of Brighthearth"]),
    ("scepter", &["Sol Ring"]),
    ("kinnan-basalt", &["Kinnan", "Basalt Monolith"]),
    ("kinnan-aura", &["Kinnan", "Birds of Paradise"]),
    ("gravecrawler", &["Phyrexian Altar", "Butcher Ghoul"]),
    ("yawg-mik", &["Mikaeus"]),
    ("krenko-staff", &["Thornbite Staff", "Skirk Prospector"]),
    ("chatter", &["Chatterfang", "Pitiless Plunderer", "Phyrexian Altar"]),
    ("nim", &["Nim Deathmantle", "Ashnod's Altar"]),
    ("staff-elf", &["Priest of Titania"]),
    ("alarm", &["Chulane", "Birds of Paradise"]),
    ("curio", &["Cloudstone Curio", "Chulane"]),
    ("tender", &["Bloom Tender"]),
    ("krenko-mantle", &["Ashnod's Altar"]),
    ("citadel", &["Bolas's Citadel"]),
    ("gadgeteer", &["Forensic Gadgeteer"]),
    ("horror-urza", &["Hullbreaker Horror", "Urza"]),
    ("horror-kinnan", &["Hullbreaker Horror"]),
    ("plunderer", &["Pitiless Plunderer", "Phyrexian Altar"]),
    ("rionya", &["Rionya"]),
    ("godo-hammer", &["Hammer of Nazahn"]),
    ("dack", &["Radiant Solar", "Preston"]),
    ("ddr", &["Selvala"]),
];

/// Oko's Elk (or Kenrith's Transformation) has no abilities: a line that needs the piece's ability is off
#[test]
fn pieces_without_abilities_are_missing() {
    let mut bad = vec![];
    for (name, pieces) in PIECES {
        for piece in pieces {
            let (mut g, part) = board(name);
            let m = named(&g, P, piece)[0];
            rules::transform_away(&mut g, m, "elk").unwrap();
            if show(&g, part) != "-" {
                bad.push(format!("{name}: {piece}"));
            }
        }
    }
    assert!(bad.is_empty(), "{} of the pieces: {bad:#?}", bad.len());
}

/// the same with the AI's own turn: Kenrith's Transformation on Kinnan, and the game is won all the same
#[test]
fn an_elk_kinnan_does_not_win() {
    let (mut g, part) = board("kinnan-basalt");
    let k = named(&g, P, "Kinnan")[0];
    cast_now(&mut g, Q, "Kenrith's Transformation", Some(k));
    assert!(g.perm(k).neutered);
    if show(&g, part) != "-" {
        go(&mut g, part);
    }
    assert_eq!(g.winner, None);
}

/// the pieces that do have their check: an Elk stops the line
#[test]
fn elks_stop_the_lines_that_ask() {
    for (name, piece) in [
        ("teysa", "Teysa"),
        ("teysa", "Pitiless"),
        ("teysa", "Blood Artist"),
        ("teysa", "Viscera"),
        ("altar-spawner", "Phyrexian Altar"),
        ("altar-spawner", "Sifter"),
        ("kiki", "Kiki-Jiki"),
        ("rings", "Basalt"),
        ("rings-urza", "Urza"),
        ("yawg", "Yawgmoth"),
        ("yawg", "Zulaport"),
        ("heliod", "Heliod"),
        ("heliod", "Walking"),
        ("trisk", "Mikaeus"),
        ("trisk", "Triskelion"),
        ("staff-elf", "Staff"),
        ("krenko-mantle", "Krenko"),
        ("citadel", "Aetherflux"),
        ("citadel", "Sensei"),
        ("vito", "Vito"),
        ("vito", "Conqueror"),
        ("ddr", "Ioreth"),
    ] {
        let (mut g, part) = board(name);
        let m = named(&g, P, piece)[0];
        rules::transform_away(&mut g, m, "elk").unwrap();
        assert_eq!(show(&g, part), "-", "{name}: {piece}");
    }
}

/// Yawgmoth's loop needs two creatures that come back; one of them is an Elk, or phased out
#[test]
fn yawgmoth_needs_two_creatures_that_come_back() {
    let mut bad = vec![];
    for how in ["phased", "elk"] {
        let (mut g, part) = board("yawg");
        let w = named(&g, P, "Young Wolf")[0];
        if how == "phased" {
            g.perm_mut(w).phased = true
        } else {
            cast_now(&mut g, Q, "Kenrith's Transformation", Some(w))
        }
        let was = show(&g, part);
        if was != "-" {
            go(&mut g, part);
            bad.push(format!("{how}: {was}, winner {:?}", g.winner));
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// Phyrexian Revoker has no mana-ability exception: a named Altar makes no mana (a Pithing Needle leaves it)
#[test]
fn revoker_stops_a_named_mana_source() {
    let mut bad = vec![];
    for (name, source) in [
        ("altar-spawner", "Phyrexian Altar"),
        ("gravecrawler", "Phyrexian Altar"),
        ("chatter", "Phyrexian Altar"),
        ("plunderer", "Phyrexian Altar"),
        ("nim", "Ashnod's Altar"),
        ("krenko-mantle", "Ashnod's Altar"),
        ("krenko-staff", "Skirk Prospector"),
        ("scepter", "Sol Ring"),
        ("tender", "Bloom Tender"),
        ("staff-elf", "Priest of Titania"),
        ("kinnan-aura", "Birds of Paradise"),
        ("ddr", "Selvala, Heart of the Wilds"),
    ] {
        let (mut g, part) = board(name);
        naming(&mut g, "Pithing Needle", source);
        assert_eq!(show(&g, part), "W", "{name}: a Needle leaves mana abilities");
        let (mut g, part) = board(name);
        naming(&mut g, "Phyrexian Revoker", source);
        if show(&g, part) != "-" {
            bad.push(name);
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// Kinnan + Hullbreaker Horror: the rocks must make mana
#[test]
fn horror_line_needs_rocks_that_make_mana() {
    let mut bad = vec![];
    for stop in ["Collector Ouphe", "Karn, the Great Creator"] {
        let (mut g, part) = board("horror-kinnan");
        perm(&mut g, Q, stop);
        if show(&g, part) != "-" {
            go(&mut g, part);
            bad.push((stop, g.winner));
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// its win is Walking Ballista's damage: a hexproof opponent, a prevention shield, Solemnity and a Needle count
#[test]
fn horror_line_wins_only_through_its_ballista() {
    let mut bad = vec![];
    for (stop, want) in
        [("Shalai, Voice of Plenty", "23"), ("Solitary Confinement", "23"), ("Solemnity", "-"), ("Pithing Needle", "-")]
    {
        let (mut g, part) = board("horror-kinnan");
        if stop == "Pithing Needle" {
            naming(&mut g, stop, "Walking Ballista")
        } else {
            _ = perm(&mut g, Q, stop)
        }
        if show(&g, part) != want {
            bad.push(format!("{stop}: {} instead of {want}", show(&g, part)));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// Ad Nauseam digs for the Oracle line: with that line off, it is fifteen life for nothing
#[test]
fn ad_nauseam_asks_whether_the_line_it_finds_can_win() {
    let mut bad = vec![];
    for stop in ["Hushbringer", "Platinum Angel", "Elesh Norn, Mother of Machines"] {
        let (mut g, part) = board("adnaus");
        perm(&mut g, Q, stop);
        let was = show(&g, part);
        if was != "-" {
            go(&mut g, part);
            bad.push(format!("{stop}: {was}, winner {:?}, life {}", g.winner, g.player(P).life));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// Bolas's Citadel with Sensei's Divining Top on top of the library, and a Needle on it
#[test]
fn citadel_line_needs_a_top_that_works() {
    let mut g = four("prosper-rakdos-exile-treasure");
    ps(&mut g, &["Bolas's Citadel", "Aetherflux Reservoir"]);
    lib(&mut g, &["Sensei's Divining Top"]);
    assert_eq!(show(&g, "Bolas's Citadel"), "W", "control");
    naming(&mut g, "Pithing Needle", "Sensei's Divining Top");
    assert_eq!(show(&g, "Bolas's Citadel"), "-");
}

/// Consultation first, then the Oracle: both at a time a sorcery could be cast, so Teferi, Time Raveler stops nothing
#[test]
fn oracle_line_goes_under_teferi_time_raveler() {
    let (mut g, part) = board("oracle");
    perm(&mut g, Q, "Teferi, Time Raveler");
    assert_eq!(show(&g, part), "W");
    go(&mut g, part);
    assert_eq!(g.winner, Some(P));
}

/// Aven Mindcensor: Godo's search sees the top four cards, and Helm is at the bottom
#[test]
fn godo_lines_count_aven_mindcensor() {
    let mut bad = vec![];
    for name in ["godo-equip", "godo-hammer"] {
        let (mut g, part) = board(name);
        let mut l = vec![card(&g, "Helm of the Host"), card(&g, "Hammer of Nazahn")];
        l.extend(vec![card(&g, "Mountain"); 40]);
        g.player_mut(P).library = l;
        assert_eq!(show(&g, part), "W", "control");
        perm(&mut g, Q, "Aven Mindcensor");
        if show(&g, part) != "-" {
            go(&mut g, part);
            bad.push((name, g.winner));
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// Urza's {5}: a Chalice on one counters the one-drops on the way, not the Reservoir and not the loop
#[test]
fn urza_sink_goes_past_a_card_a_chalice_counters() {
    for x in [3, 1] {
        let (mut g, part) = board("rings-urza");
        lib(&mut g, &["Aetherflux Reservoir", "Walking Ballista", "Mind Stone", "Sol Ring"]);
        let sol = card(&g, "Sol Ring");
        g.player_mut(P).library.insert(0, sol);
        // (the Reservoir's gains pay the activations: a Ballista found on the way has X = 0 and helps nothing)
        let stone = card(&g, "Mind Stone");
        g.player_mut(P).library.extend([stone; 20]);
        let c = perm(&mut g, Q, "Chalice of the Void");
        g.perm_mut(c).data.set(DataKey::Charge, Val::Int(x));
        assert_eq!(show(&g, part), "W", "Chalice on {x}");
    }
}

/// Aluren casts the bouncer for nothing: the line needs no land
#[test]
fn aluren_line_needs_no_mana() {
    let (mut g, part) = board("aluren");
    let l = g.player(P).lands[0];
    g.perm_mut(l).tapped = true;
    assert_eq!(show(&g, part), "W");
}

/// Containment Priest: a creature that enters and wasn't cast is exiled, so no flicker loop
#[test]
fn containment_priest_stops_the_flicker_line() {
    let (mut g, part) = board("flicker");
    perm(&mut g, Q, "Containment Priest");
    assert_eq!(show(&g, part), "-");
}

// ================================================================== partial kills
/// Sanguine Bond and Exquisite Blood are mandatory: with the other two dead and one who can't lose, the loop never ends
/// and the game is a draw (CR 104.4b, 732.4). It is no partial kill
#[test]
fn an_endless_drain_loop_is_a_draw() {
    let mut bad = vec![];
    for stop in ["Platinum Angel", "Herald of Eternal Dawn", "Phyrexian Unlife"] {
        let (mut g, part) = board("bond");
        perm(&mut g, Q, stop);
        if show(&g, part) != "-" {
            go(&mut g, part);
            if !g.over {
                bad.push(format!("{stop}: the game goes on, alive {:?}, P at {}", alive(&g), g.player(P).life));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// the loop stops by itself when the last opponent can't be targeted or can't lose life
#[test]
fn a_drain_loop_that_stops_takes_the_other_two() {
    for stop in ["Shalai, Voice of Plenty", "locked"] {
        let (mut g, part) = board("bond");
        if stop == "locked" {
            g.player_mut(Q).life_locked = true
        } else {
            _ = perm(&mut g, Q, stop)
        }
        go(&mut g, part);
        assert_eq!(alive(&g), [true, false, false], "{stop}");
        assert!(g.player(P).alive && !g.over && g.trig_queue.is_empty() && g.resolving == 0, "{stop}");
    }
}

/// the Bond line's partial kill, where the loop stops by itself: it takes the two it says, is worth less than a win,
/// and leaves nothing behind
#[test]
fn a_partial_drain_is_worth_less_than_a_win() {
    for stop in ["Shalai, Voice of Plenty", "Solitary Confinement"] {
        let (mut g, part) = board("bond");
        perm(&mut g, Q, stop);
        assert_eq!(show(&g, part), "23", "{stop}");
        assert!(option(&mut g, "combo:").is_some_and(|u| u <= 12.0), "{stop}");
        go(&mut g, part);
        assert_eq!(alive(&g), [true, false, false], "{stop}");
        assert!(g.player(P).alive && !g.over && g.player(P).life > 0, "{stop}");
        assert!(g.trig_queue.is_empty() && g.resolving == 0 && g.cur_batch.is_none() && g.batch_left.is_empty());
    }
}

/// every partial kill takes who it says, leaves P alive with a clean game, and is worth less than a win
#[test]
fn partial_kills_take_who_they_say() {
    let mut bad = vec![];
    for (name, part, _, _) in boards() {
        if NO_LINE.contains(&name)
            // (not partial kills: the Agent lines take permanents, and Sanguine Bond's mandatory loop would be a draw,
            // see `an_endless_drain_loop_is_a_draw`)
            || VALUE_LINES.contains(&name) || name == "bond"
            || ["adnaus", "thrasios", "oracle", "breach-oracle", "breach-table", "doom-consult"].contains(&name)
        {
            continue;
        }
        let (mut g, _) = board(name);
        perm(&mut g, Q, "Platinum Angel");
        if let Some(u) = option(&mut g, "combo:")
            && u > 12.0
        {
            bad.push(format!("{name}: utility {u}"));
        }
        go(&mut g, part);
        if alive(&g) != [true, false, false] || !g.player(P).alive || g.over || g.player(P).life <= 0 {
            bad.push(format!("{name}: alive {:?}, P at {}, over {}", alive(&g), g.player(P).life, g.over));
        }
        if !g.trig_queue.is_empty() || g.resolving != 0 || g.cur_batch.is_some() || !g.batch_left.is_empty() {
            bad.push(format!("{name}: triggers or a batch left"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// Teferi's Protection in a target's hand: they live, the others die, whoever holds it
#[test]
fn teferis_protection_in_hand_saves_its_holder() {
    for name in ["kinnan-basalt", "gravecrawler", "rings"] {
        let (mut g, part) = board(name);
        lands(&mut g, R, "Plains", 3, false);
        hand(&mut g, R, &["Teferi's Protection"]);
        go(&mut g, part);
        assert_eq!(alive(&g), [false, true, false], "{name}");
        assert!(g.player(R).life_locked && g.winner.is_none(), "{name}");
    }
    // an alternate win does not ask a life total
    let (mut g, part) = board("oracle");
    lands(&mut g, R, "Plains", 3, false);
    hand(&mut g, R, &["Teferi's Protection"]);
    go(&mut g, part);
    assert_eq!(g.winner, Some(P));
}

/// the drain loop runs through the engine and never asks: the player it kills can cast the Protection before they die
#[test]
fn teferis_protection_answers_the_drain_loop() {
    let (mut g, part) = board("bond");
    lands(&mut g, R, "Plains", 3, false);
    hand(&mut g, R, &["Teferi's Protection"]);
    go(&mut g, part);
    assert_eq!(alive(&g), [false, true, false]);
}

/// Brain Freeze at a table of three: the loop is offered as a win, runs out of cards to exile and kills nobody. Thassa's
/// Oracle milled on the way would win, and copies aimed at P's own library would pay for the rounds left
#[test]
fn the_brain_freeze_line_finishes_a_full_table() {
    let (mut g, part) = board("breach-table");
    assert_eq!(show(&g, part), "W");
    go(&mut g, part);
    assert_eq!(g.winner, Some(P), "alive {:?}", alive(&g));
}

/// a partial kill does not spend the copy spell that wins next turn: Dualcaster Mage's line under a Crawlspace, with the
/// Godo line paid for once P untaps
#[test]
fn a_partial_kill_does_not_spend_a_step_lines_win() {
    let mut g = four("godo");
    token(&mut g, P, 1);
    hand(&mut g, P, &["Twinflame", "Dualcaster Mage"]);
    lands(&mut g, P, "Mountain", 5, false);
    lands(&mut g, P, "Mountain", 4, true);
    perm(&mut g, Q, "Crawlspace");
    assert_eq!(show(&g, "Dualcaster"), "23");
    let mut next = g.clone();
    for m in next.player(P).lands.clone() {
        next.perm_mut(m).tapped = false;
    }
    assert_eq!(show(&next, "a copy spell on Godo"), "W", "next turn's win");
    assert_eq!(option(&mut g, "combo: Dualcaster"), None);
}

/// `main_options` with partial kills on offer looks ahead in a copy: the game and its random stream stay
#[test]
fn the_look_ahead_leaves_the_game_alone() {
    for name in ["dualcaster", "bond", "gravecrawler", "oracle", "witness"] {
        let (mut g, _) = board(name);
        perm(&mut g, Q, "Platinum Angel");
        let before = g.clone();
        option(&mut g, "combo:");
        assert_eq!(g.rng.clone().next_u64(), before.rng.clone().next_u64(), "{name}");
        for q in [P, Q, R, S] {
            let (a, b) = (g.player(q), before.player(q));
            assert_eq!((&a.hand, &a.library, &a.gy, a.life), (&b.hand, &b.library, &b.gy, b.life), "{name}");
            assert_eq!(a.perms.len(), b.perms.len(), "{name}");
            for (&m, &n) in a.perms.iter().chain(&a.lands).zip(b.perms.iter().chain(&b.lands)) {
                assert_eq!((g.perm(m).tapped, g.perm(m).sick), (before.perm(n).tapped, before.perm(n).sick), "{name}");
            }
        }
    }
}

/// the AI's options and their look-ahead ask no person at the table anything; a person is taken out like anybody else
#[test]
fn people_are_not_asked_by_the_look_ahead_and_lose_like_the_ai() {
    // (the Bond loop is mandatory: with a Platinum Angel it never ends, so there Q is behind Shalai's hexproof, and it
    // stops by itself once the other two are dead)
    for (name, stop) in [
        ("blight", "Platinum Angel"),
        ("bond", "Shalai, Voice of Plenty"),
        ("gravecrawler", "Platinum Angel"),
        ("witness", "Platinum Angel"),
        ("dualcaster", "Platinum Angel"),
        ("rings", "Platinum Angel"),
    ] {
        let (mut g, part) = board(name);
        perm(&mut g, Q, stop);
        for q in [Q, R] {
            let h = ScriptHuman::from_fn(|r| panic!("asked: {}", r.prompt));
            g.humans.add(q, Arc::new(h));
        }
        option(&mut g, "combo:");
        for q in [Q, R] {
            let h = ScriptHuman::from_fn(|r| match r.kind {
                "priority" => Answer::Action(serde_json::json!({"do":"pass"})),
                _ if r.choices.is_empty() => Answer::Yes,
                _ => Answer::Pick(0),
            });
            g.humans.add(q, Arc::new(h));
        }
        go(&mut g, part);
        assert_eq!(alive(&g), [true, false, false], "{name}");
        assert!(g.player(P).alive && !g.over, "{name}");
    }
}

/// Finale of Devastation with X = 10 or more gives the creature it finds, and the summoning-sick ones, haste: Kinnan,
/// Thrasios and the creature it fetches are three attackers for three open opponents
#[test]
fn thrasios_line_counts_the_attackers_finale_hastes() {
    let (mut g, part) = board("thrasios");
    lib(&mut g, &["Hullbreaker Horror"]);
    assert_eq!(show(&g, part), "W");
    for m in g.player(P).perms.clone() {
        g.perm_mut(m).sick = true;
    }
    assert_eq!(show(&g, part), "W");
}

// ================================================================== deaths at the same time
fn drained_by(g: &mut Game, how: &str) -> i32 {
    let l = g.player(Q).life;
    if how == "wipe" {
        pool(g, Q, "BBBB");
        cast_now(g, Q, "Damnation", None);
    } else {
        for m in g.player(P).perms.clone() {
            g.perm_mut(m).eot_pt.1 = -20;
        }
    }
    settle(g);
    l - g.player(Q).life
}

/// each creature of the batch is seen once by each Artist that dies with it
#[test]
fn a_batch_counts_each_death_once() {
    for how in ["wipe", "sba"] {
        for (names, want) in [
            (vec!["Blood Artist", "Llanowar Elves", "Llanowar Elves"], 3),
            (vec!["Blood Artist", "Zulaport Cutthroat", "Llanowar Elves"], 6),
            (vec!["Blood Artist", "Blood Artist"], 4),
            (vec!["Blood Artist", "Young Wolf"], 2),
        ] {
            let mut g = game();
            for n in &names {
                perm(&mut g, P, n);
            }
            assert_eq!(drained_by(&mut g, how), want, "{how} {names:?}");
            assert!(g.cur_batch.is_none() && g.batch_left.is_empty());
        }
    }
}

/// a Blood Artist that comes back with undying in the middle of a wipe is a new object: the old one saw the deaths
#[test]
fn an_undying_artist_counts_a_wipe_once() {
    let mut bad = vec![];
    for how in ["wipe", "sba"] {
        for (names, want) in [
            (vec!["Mikaeus, the Unhallowed", "Blood Artist", "Llanowar Elves"], 3),
            (vec!["Blood Artist", "Mikaeus, the Unhallowed", "Llanowar Elves", "Llanowar Elves"], 4),
        ] {
            let mut g = game();
            for n in &names {
                perm(&mut g, P, n);
            }
            let n = drained_by(&mut g, how);
            if n != want {
                bad.push(format!("{how} {names:?}: {n} instead of {want}"));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

fn fight(first: &str) -> i32 {
    let mut g = game();
    let (a, e) = (perm(&mut g, P, "Blood Artist"), perm(&mut g, P, "Llanowar Elves"));
    let (x, y) = (perm(&mut g, Q, first), perm(&mut g, Q, "Grave Titan"));
    for m in [x, y] {
        g.perm_mut(m).sick = false;
    }
    g.active = Some(Q);
    let l = g.player(Q).life;
    combat::resolve_blocks(&mut g, Q, vec![x, y], P, vec![(x, a), (y, e)], &mut 0).unwrap();
    settle(&mut g);
    assert!(!g.perm(a).on_bf && !g.perm(e).on_bf);
    l - g.player(Q).life
}

/// first-strike damage is a step of its own: the Artist it kills is gone when the regular damage kills the Elves
#[test]
fn first_strike_deaths_come_before_regular_ones() {
    assert_eq!(fight("Grave Titan"), 2, "control: one step");
    assert_eq!((fight("Drana, Liberator of Malakir"), fight("Mirran Crusader")), (1, 1));
}

// ================================================================== creatures that come back
#[test]
fn undying_and_persist_read_the_counters() {
    let mut g = game();
    let f = perm(&mut g, P, "Kitchen Finks");
    zones::die(&mut g, f, "sac").unwrap();
    settle(&mut g);
    let f = named(&g, P, "Kitchen Finks")[0];
    assert_eq!(g.perm(f).plus, -1);
    // a +1/+1 counter takes the -1/-1 counter with it: persist works again
    g.perm_mut(f).plus += 1;
    zones::die(&mut g, f, "sac").unwrap();
    settle(&mut g);
    let f = named(&g, P, "Kitchen Finks")[0];
    zones::die(&mut g, f, "sac").unwrap();
    settle(&mut g);
    assert!(named(&g, P, "Kitchen Finks").is_empty(), "with its -1/-1 counter it stays dead");
    // undying, under Rest in Peace: exiled, not dead
    let w = perm(&mut g, P, "Young Wolf");
    perm(&mut g, Q, "Rest in Peace");
    zones::die(&mut g, w, "sac").unwrap();
    settle(&mut g);
    assert!(named(&g, P, "Young Wolf").is_empty());
}

#[test]
fn a_stolen_undying_creature_returns_to_its_owner() {
    let mut g = game();
    let w = perm(&mut g, Q, "Young Wolf");
    assert!(control::gain_control(&mut g, P, w, control::Duration::Permanent));
    assert_eq!(g.perm(w).owner, P);
    zones::die(&mut g, w, "sac").unwrap();
    settle(&mut g);
    assert!(named(&g, P, "Young Wolf").is_empty());
    let back = named(&g, Q, "Young Wolf");
    assert_eq!((back.len(), g.perm(back[0]).plus), (1, 1));
}

#[test]
fn an_elk_with_undying_stays_dead() {
    let mut g = game();
    let w = perm(&mut g, P, "Young Wolf");
    cast_now(&mut g, Q, "Kenrith's Transformation", Some(w));
    zones::die(&mut g, w, "sac").unwrap();
    settle(&mut g);
    assert!(named(&g, P, "Young Wolf").is_empty());
}

/// Mikaeus gives undying to a token too: it dies, and a token that left stays gone (CR 111.8)
#[test]
fn a_token_with_undying_does_not_return() {
    let mut g = game();
    perm(&mut g, P, "Mikaeus, the Unhallowed");
    let t = token(&mut g, P, 1);
    let n = g.player(P).perms.len();
    zones::die(&mut g, t, "sac").unwrap();
    settle(&mut g);
    assert_eq!(g.player(P).perms.len(), n - 1);
}

// ================================================================== type-changing Auras
/// the Aura leaves after the creature changed hands or phased, or a permanent +1/+1 counter arrived
#[test]
fn a_type_aura_gives_back_after_control_phasing_and_counters() {
    for how in ["control", "phase", "counter"] {
        let mut g = game();
        let m = perm(&mut g, P, "Drannith Magistrate");
        cast_now(&mut g, Q, "Kenrith's Transformation", Some(m));
        match how {
            "control" => _ = control::gain_control(&mut g, Q, m, control::Duration::Permanent),
            "phase" => {
                g.perm_mut(m).phased = true;
                g.perm_mut(m).phased = false;
            }
            _ => g.perm_mut(m).plus += 2,
        }
        let a = named(&g, Q, "Kenrith's Transformation")[0];
        zones::die(&mut g, a, "destroy").unwrap();
        settle(&mut g);
        assert!(chars::is_human_creature(&g, m) && !g.perm(m).neutered, "{how}");
        assert_eq!((g.perm(m).pow, g.perm(m).tgh), (1, 3), "{how}");
        assert_eq!(g.perm(m).plus, if how == "counter" { 2 } else { 0 }, "{how}");
    }
}

/// a clone of an Elk is the printed creature, and Oko's Elk stays one when an Aura put on it later leaves
#[test]
fn elks_copies_and_oko() {
    let mut g = game();
    let m = perm(&mut g, Q, "Young Wolf");
    cast_now(&mut g, Q, "Kenrith's Transformation", Some(m));
    let i = perm(&mut g, P, "Phantasmal Image");
    assert!(!g.perm(i).neutered && !chars::has_subtype(&g, i, "elk"));
    let d = perm(&mut g, P, "Drannith Magistrate");
    rules::transform_away(&mut g, d, "elk").unwrap();
    cast_now(&mut g, Q, "Darksteel Mutation", Some(d));
    let a = named(&g, Q, "Darksteel Mutation")[0];
    zones::die(&mut g, a, "destroy").unwrap();
    settle(&mut g);
    assert!(g.perm(d).neutered && chars::has_subtype(&g, d, "elk") && !chars::is_human_creature(&g, d));
    assert_eq!((g.perm(d).pow, g.perm(d).tgh), (3, 3));
}

// ================================================================== who may be a target
/// "each opponent" is no target: a hexproof opponent is hit
#[test]
fn each_opponent_effects_reach_a_hexproof_player() {
    for (name, n) in [("Zulaport Cutthroat", 1), ("Elas il-Kor, Sadistic Pilgrim", 1), ("Cruel Celebrant", 1)] {
        let mut g = four("arzakon_retired");
        perm(&mut g, P, name);
        let t = token(&mut g, P, 1);
        perm(&mut g, Q, "Shalai, Voice of Plenty");
        let l = [Q, R, S].map(|q| g.player(q).life);
        zones::die(&mut g, t, "sac").unwrap();
        settle(&mut g);
        assert_eq!([Q, R, S].map(|q| g.player(q).life), l.map(|x| x - n), "{name}");
    }
    let mut g = four("arzakon_retired");
    perm(&mut g, Q, "Shalai, Voice of Plenty");
    let n = [Q, R, S].map(|q| g.player(q).hand.len());
    perm(&mut g, P, "Burglar Rat");
    settle(&mut g);
    assert_eq!([Q, R, S].map(|q| g.player(q).hand.len()), n.map(|x| x.saturating_sub(1)));
}

/// Blood Artist's "target player" is mandatory: with every opponent hexproof it is its own controller
#[test]
fn a_mandatory_target_falls_on_its_controller() {
    let mut g = game();
    perm(&mut g, P, "Blood Artist");
    perm(&mut g, Q, "Shalai, Voice of Plenty");
    let t = token(&mut g, P, 1);
    let l = (g.player(P).life, g.player(Q).life);
    zones::die(&mut g, t, "sac").unwrap();
    settle(&mut g);
    assert_eq!((g.player(P).life, g.player(Q).life), l);
}

/// "target opponent loses 1 life and you gain 1 life" with nobody to target does nothing
#[test]
fn salvagers_without_a_target_does_nothing() {
    let mut bad = vec![];
    for name in ["Susurian Voidborn", "Al Bhed Salvagers"] {
        let mut g = game();
        perm(&mut g, P, name);
        perm(&mut g, Q, "Shalai, Voice of Plenty");
        let t = token(&mut g, P, 1);
        let l = (g.player(P).life, g.player(Q).life);
        zones::die(&mut g, t, "sac").unwrap();
        settle(&mut g);
        if (g.player(P).life, g.player(Q).life) != l {
            bad.push(name);
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

// ================================================================== the record of spent mana
/// Lavinia counters a spell cast for nothing and lets a paid one through, in either order
#[test]
fn lavinia_reads_each_spells_own_mana() {
    let mut g = game();
    perm(&mut g, Q, "Lavinia, Azorius Renegade");
    lands(&mut g, P, "Island", 4, false);
    let cast_now = |g: &mut Game, p: PlayerId, name: &str, _: Option<PermId>| {
        let c = hand(g, p, &[name])[0];
        let (n, pips) = parts::cost_of(g, p, c);
        assert!(parts::pay_spell(g, p, c, n, &pips, false).unwrap(), "{name} is paid for");
        let _ = cast::cast_card(g, p, c, "hand", Ctx::default()).unwrap();
        settle(g);
    };
    cast_now(&mut g, P, "Ornithopter", None);
    assert!(named(&g, P, "Ornithopter").is_empty(), "free: countered");
    cast_now(&mut g, P, "Mind Stone", None);
    assert_eq!(named(&g, P, "Mind Stone").len(), 1, "paid: resolves");
    cast_now(&mut g, P, "Ornithopter", None);
    assert!(named(&g, P, "Ornithopter").is_empty(), "free again");
    cast_now(&mut g, P, "Thought Vessel", None);
    assert_eq!(named(&g, P, "Thought Vessel").len(), 1);
}

// ================================================================== whole turns
/// the AI takes a clean cEDH win in its own turn
#[test]
fn the_ai_wins_its_turn_from_cedh_boards() {
    let mut bad = vec![];
    for name in [
        "oracle",
        "breach-oracle",
        "ddr",
        "dack",
        "witness",
        "kinnan-basalt",
        "tender",
        "citadel",
        "heliod",
        "gravecrawler",
        "krenko-staff",
        "flicker",
        "gadgeteer",
    ] {
        let (mut g, _) = board(name);
        big(|| turn::take_turn(&mut g, P).unwrap());
        if (VALUE_LINES.contains(&name) && (g.winner.is_some() || alive(&g) != [true; 3]))
            || (!VALUE_LINES.contains(&name) && g.winner != Some(P))
        {
            bad.push(format!("{name}: {:?}", alive(&g)));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
