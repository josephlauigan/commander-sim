//! Every registered combo line on a board that holds only what the line needs, then each of those permanents phased out,
//! without abilities, and (a mana source that is no land) named by Phyrexian Revoker: the line must not be offered. A
//! line with no row here fails `every_line_has_a_row`.

use sim_core::engine::{life, stack, zones};
use sim_core::ids::{PermId, PlayerId};
use sim_core::impls::combos;
use sim_core::impls::t6_dack::SEVEN;
use sim_core::settings::Profile;
use sim_core::state::{DataKey, Game, Step, Val};
use sim_core::sym::intern;
use sim_core::tag::Tag;
use sim_core::testkit::*;
use std::sync::Arc;

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);

const YW: &str = "yawgmoth-mono-black-aristocrats";
const KIN: &str = "kinnan-bonder-mana-combo";
const SIMIC: &str = "kinnan-simic-mana-combo";
const JIN: &str = "jin_gitaxias_retired";
const KR: &str = "kraum-tymna-blue-breach-midrange";
const SIS: &str = "sisay-legends-toolbox";
const RT: &str = "rograkh-thrasios-creature-combo";
const CHU: &str = "chulane-bant-value-combo";
const BRAGO: &str = "brago-azorius-blink-control";
const KRENKO: &str = "krenko-mono-red-goblins";
const TEYSA: &str = "teysa-orzhov-aristocrats";
const KORVOLD: &str = "korvold-jund-sacrifice";
const DACK: &str = "dack-fayden-white-stax";
const URD: &str = "scion_dragons_retired";

/// P with an empty hand on P's first main phase against three opponents
fn four(key: &str) -> Game {
    let mut g = table(&[key, KR, "krenko-mono-red-goblins", "edgar-markov-mardu-vampires"]);
    let mut s = (*g.settings).clone();
    s.profile = Profile::Loose;
    g.settings = Arc::new(s);
    g.active = Some(P);
    g.step = Step::Main1;
    g.player_mut(P).hand.clear();
    g
}

/// P's library: forty Wastes, then `names`, the last one on top
fn lib(g: &mut Game, names: &[&str]) {
    let mut v = vec![card(g, "Wastes"); 40];
    v.extend(names.iter().map(|n| card(g, n)));
    g.player_mut(P).library = v;
}

/// permanents that can attack and tap
fn ps(g: &mut Game, names: &[&str]) {
    for n in names {
        let m = perm(g, P, n);
        g.perm_mut(m).sick = false;
    }
}

fn l(g: &mut Game, name: &str, n: usize) {
    lands(g, P, name, n, false);
}

fn h(g: &mut Game, names: &[&str]) {
    hand(g, P, names);
}

fn ballista_out(g: &mut Game, plus: i32) {
    let c = card(g, "Walking Ballista");
    zones::enter(g, P, c, zones::Enter { sick: false, plus, ..Default::default() }).unwrap();
}

fn tokens(g: &mut Game, n: usize) {
    for _ in 0..n {
        token(g, P, 1);
    }
}

/// tokens the pieces made as they entered (a Construct, a Servo, a dungeon's Goblin) are no part of the line
fn drop_tokens(g: &mut Game) {
    let ts: Vec<PermId> = g.player(P).perms.iter().copied().filter(|&m| g.perm(m).token).collect();
    for m in ts {
        zones::die(g, m, "sac").unwrap();
    }
}

/// Godo and Hammer out, Helm back in the library (the first trigger was answered)
fn rebuild(g: &mut Game) {
    ps(g, &["Hammer of Nazahn", "Godo, Bandit Warlord"]);
    let helm = named(g, "Helm of the Host").expect("Godo fetched the Helm");
    zones::die(g, helm, "sac").unwrap();
    let c = g.player(P).gy.iter().copied().find(|&c| &*g.db.get(c).name == "Helm of the Host").unwrap();
    g.player_mut(P).gy.retain(|&x| x != c);
    g.player_mut(P).library.push(c);
}

fn named(g: &Game, name: &str) -> Option<PermId> {
    let pl = g.player(P);
    pl.perms.iter().chain(&pl.lands).copied().find(|&m| g.perm(m).name == name)
}

/// the creatures a Dack flip shows, on top of the library in this order
fn dack_flip(g: &mut Game) {
    // bottom to top: the rest of the seven, then Abdel, Felidar, Preston (flipped first)
    let mut v = vec![card(g, "Plains"); 3];
    v.extend([1, 2, 3, 4, 0, 6, 5].iter().map(|&i| card(g, SEVEN[i])));
    g.player_mut(P).library = v;
    perm(g, P, "Dack Fayden, Helping Hand");
}

/// a permanent the line does not need in the way it is cut, and why
/// (the permanent, the cuts the line survives, why)
struct Keep(&'static str, &'static [Cut], #[allow(dead_code)] &'static str);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Cut {
    Phased,
    Stripped,
    Named,
}

pub(crate) struct Row {
    /// part of the line's name
    pub(crate) line: &'static str,
    pub(crate) deck: &'static str,
    build: fn(&mut Game),
    keep: &'static [Keep],
}

fn row(line: &'static str, deck: &'static str, build: fn(&mut Game)) -> Row {
    Row { line, deck, build, keep: &[] }
}

impl Row {
    fn keeping(mut self, keep: &'static [Keep]) -> Row {
        self.keep = keep;
        self
    }
}

pub(crate) fn rows() -> Vec<Row> {
    vec![
        row("Kiki-Jiki", KRENKO, |g| ps(g, &["Kiki-Jiki, Mirror Breaker", "Zealous Conscripts"])),
        row("Isochron Scepter", JIN, |g| {
            let s = perm(g, P, "Isochron Scepter");
            let c = take(g, P, "Dramatic Reversal");
            g.player_mut(P).exile.push(c);
            g.perm_mut(s).data.set(DataKey::Imprint, Val::Card(c));
            ps(g, &["Sol Ring", "Mind Stone"]);
            h(g, &["Walking Ballista"]);
        }),
        row("Power Artifact", JIN, |g| {
            ps(g, &["Rings of Brighthearth", "Basalt Monolith"]);
            l(g, "Island", 2);
            h(g, &["Walking Ballista"]);
        }),
        row("Power Artifact", JIN, |g| {
            ps(g, &["Rings of Brighthearth", "Basalt Monolith", "Urza, Lord High Artificer"]);
            drop_tokens(g);
            l(g, "Island", 1);
            lib(g, &["Thassa's Oracle"]);
        }),
        row("Kinnan + Basalt Monolith", SIMIC, |g| {
            ps(g, &["Kinnan, Bonder Prodigy", "Basalt Monolith"]);
            h(g, &["Walking Ballista"]);
        }),
        row("Kinnan + Freed", KIN, |g| {
            ps(g, &["Kinnan, Bonder Prodigy", "Birds of Paradise", "Freed from the Real"]);
            h(g, &["Walking Ballista"]);
        }),
        row("Aluren + Chulane", CHU, |g| {
            ps(g, &["Aluren", "Chulane, Teller of Tales"]);
            lib(g, &["Thassa's Oracle"]);
            h(g, &["Shrieking Drake"]);
        }),
        row("Sanguine Bond + Exq", YW, |g| {
            ps(g, &["Sanguine Bond", "Exquisite Blood", "Goblin Bombardment"]);
            tokens(g, 1);
        }),
        row("Thassa's Oracle + Demonic", KR, |g| {
            l(g, "Underground Sea", 3);
            h(g, &["Thassa's Oracle", "Demonic Consultation"]);
        }),
        row("Helm of the Host + Combat Celebrant", KRENKO, |g| {
            ps(g, &["Helm of the Host", "Combat Celebrant"]);
            let (hm, c) = (named(g, "Helm of the Host").unwrap(), named(g, "Combat Celebrant").unwrap());
            g.perm_mut(hm).attached = Some(c);
        }),
        row("Gravecrawler + Phyrexian Altar + a Zombie", YW, |g| {
            ps(g, &["Gravecrawler", "Phyrexian Altar", "Butcher Ghoul", "Blood Artist"]);
        })
        .keeping(&[Keep("Butcher Ghoul", &[Cut::Stripped], "it is here for its creature type, which stays")]),
        row("Yawgmoth +", YW, |g| {
            ps(g, &["Yawgmoth, Thran Physician", "Butcher Ghoul", "Young Wolf", "Zulaport Cutthroat"]);
            let c = card(g, "Swamp");
            g.player_mut(P).library = vec![c; 90];
        }),
        row("Krenko + Thornbite", KRENKO, |g| {
            ps(g, &["Krenko, Mob Boss", "Thornbite Staff", "Skirk Prospector"]);
            let (k, s) = (named(g, "Krenko, Mob Boss").unwrap(), named(g, "Thornbite Staff").unwrap());
            g.perm_mut(s).attached = Some(k);
        }),
        row("Karn, the Great Creator +", JIN, |g| ps(g, &["Karn, the Great Creator", "Mycosynth Lattice"])),
        row("Heliod, Sun-Crowned + Walking", "zur-esper-enchantment-control", |g| {
            ps(g, &["Heliod, Sun-Crowned"]);
            ballista_out(g, 2);
            l(g, "Plains", 2);
        }),
        row("(Hammer of Nazahn out)", "godo", |g| {
            ps(g, &["Hammer of Nazahn"]);
            l(g, "Mountain", 6);
        }),
        row("(Brass Squire attaches)", "godo", |g| {
            ps(g, &["Brass Squire"]);
            l(g, "Mountain", 6);
        }),
        row("(Magnetic Theft attaches)", "godo", |g| {
            h(g, &["Magnetic Theft"]);
            l(g, "Mountain", 7);
        }),
        row("(equip {5})", "godo", |g| l(g, "Mountain", 11)),
        row("Peter Parker's Camera copies", "godo", |g| {
            ps(g, &["Peter Parker's Camera"]);
            l(g, "Mountain", 8);
        }),
        row("then a copy spell on Godo", "godo", |g| {
            h(g, &["Twinflame"]);
            l(g, "Mountain", 8);
        }),
        row("then Cursed Mirror / Sculpting Steel", "godo", |g| {
            h(g, &["Cursed Mirror"]);
            l(g, "Mountain", 9);
        }),
        row("then Jaxis copies", "godo", |g| {
            ps(g, &["Jaxis, the Troublemaker"]);
            l(g, "Mountain", 7);
        }),
        row("Dualcaster", "godo", |g| {
            tokens(g, 1);
            h(g, &["Twinflame", "Dualcaster Mage"]);
            l(g, "Mountain", 5);
        }),
        row("Radiant Solar (flicker spell)", DACK, |g| {
            ps(g, &["Felidar Guardian", "Radiant Solar", "Preston, the Vanisher"]);
            drop_tokens(g);
            l(g, "Plains", 1);
            h(g, &["Cloudshift"]);
        }),
        row("Radiant Solar (loop running)", DACK, |g| {
            ps(g, &["Felidar Guardian", "Radiant Solar", "Preston, the Vanisher"]);
            drop_tokens(g);
            let stamp = (g.round as f64) * 8.0;
            g.player_mut(P).grudge.insert(intern("preston_cap_round"), stamp);
            g.player_mut(P).grudge.insert(intern("preston_cap_n"), 31.0);
        }),
        row("Dack Fayden: the first flip", DACK, |g| {
            l(g, "Plains", 2);
            dack_flip(g);
        })
        .keeping(&[
            Keep("Plains", &[Cut::Phased], "this pile needs no mana"),
            Keep("Abdel Adrian, Gorion's Ward", &[Cut::Phased, Cut::Stripped], "made by the flip, not a piece"),
            Keep("Felidar Guardian", &[Cut::Phased, Cut::Stripped], "made by the flip, not a piece"),
            Keep("Werefox Bodyguard", &[Cut::Phased, Cut::Stripped], "made by the flip, not a piece"),
            Keep("Token", &[Cut::Phased], "made by the flip, not a piece"),
        ]),
        row("(DDR)", SIS, |g| {
            ps(g, &["Ioreth of the Healing House", "Marvin, Murderous Mimic", "Selvala, Heart of the Wilds"]);
            l(g, "Mount Doom", 1);
        })
        .keeping(&[Keep("Mount Doom", &[Cut::Phased], "tapped, the loop untaps it")]),
        row("(Flash Unicorn)", SIS, |g| {
            ps(g, &["Derevi, Empyrial Tactician", "Emiel the Blessed"]);
            tokens(g, 2);
            l(g, "Gaea's Cradle", 1);
            l(g, "Mount Doom", 1);
        })
        .keeping(&[Keep("Mount Doom", &[Cut::Phased], "tapped, the loop untaps it")]),
        row("Oboro Breezecaller + Gaea's Cradle + Talon", RT, |g| {
            ps(g, &["Thrasios, Triton Hero", "Oboro Breezecaller"]);
            tokens(g, 4);
            l(g, "Gaea's Cradle", 1);
            l(g, "Island", 1);
            h(g, &["Talon Gates of Madara"]);
            lib(g, &["Finale of Devastation"]);
        })
        .keeping(&[Keep("Island", &[Cut::Phased], "tapped is enough: it is bounced and played again")]),
        row("Eternal Witness + Snap + Gaea's Cradle", RT, |g| {
            l(g, "Gaea's Cradle", 1);
            l(g, "Tropical Island", 1);
            tokens(g, 5);
            h(g, &["Eternal Witness", "Snap", "Finale of Devastation"]);
        }),
        row("Badgermole Cub + clone + Oboro", RT, |g| {
            ps(g, &["Badgermole Cub", "Oboro Breezecaller"]);
            l(g, "Gaea's Cradle", 1);
            l(g, "Island", 1);
            h(g, &["Mockingbird", "Finale of Devastation"]);
        }),
        row("Badgermole Cub + clone + Eternal Witness", RT, |g| {
            ps(g, &["Badgermole Cub"]);
            l(g, "Island", 2);
            l(g, "Forest", 1);
            h(g, &["Mockingbird", "Eternal Witness", "Snap", "Finale of Devastation"]);
        }),
        row("+ Thrasios (draw", KIN, |g| {
            ps(g, &["Kinnan, Bonder Prodigy", "Basalt Monolith", "Thrasios, Triton Hero"]);
            h(g, &["Finale of Devastation"]);
            l(g, "Forest", 2);
        }),
        // (the Mirage Mirror shortcut is switched off: never offered)
        row("Mirage Mirror", KIN, |g| {
            ps(g, &["Kinnan, Bonder Prodigy", "Basalt Monolith", "Mirage Mirror"]);
            l(g, "Forest", 3);
        }),
        row("Brain Freeze (Thassa", KR, |g| {
            l(g, "Mountain", 1);
            l(g, "Island", 1);
            h(g, &["Underworld Breach", "Lion's Eye Diamond", "Brain Freeze", "Mystic Remora", "Silence", "Gamble"]);
            h(g, &["Thassa's Oracle"]);
        }),
        row("Brain Freeze (at the table)", KR, |g| {
            l(g, "Mountain", 1);
            l(g, "Island", 1);
            h(g, &["Underworld Breach", "Lion's Eye Diamond", "Brain Freeze", "Mystic Remora", "Silence", "Gamble"]);
        }),
        row("Ad Nauseam into", KR, |g| {
            l(g, "Underground Sea", 8);
            h(g, &["Ad Nauseam", "Thassa's Oracle"]);
            lib(g, &["Demonic Consultation", "Tainted Pact", "Sol Ring", "Sol Ring"]);
            let c = card(g, "Demonic Consultation");
            for _ in 0..12 {
                g.player_mut(P).library.push(c);
            }
        }),
        row("Hullbreaker Horror + Kinnan", KIN, |g| {
            ps(g, &["Hullbreaker Horror", "Kinnan, Bonder Prodigy", "Sol Ring"]);
            lib(g, &[]);
            h(g, &["Mana Vault", "Walking Ballista"]);
        }),
        row("Goblin Welder + Goblin Engineer", "godo", |g| {
            ps(g, &["Goblin Welder"]);
            let rock = perm(g, P, "Sol Ring");
            g.perm_mut(rock).tapped = true;
            h(g, &["Goblin Engineer"]);
            l(g, "Mountain", 8);
        })
        .keeping(&[Keep("Sol Ring", &[Cut::Stripped, Cut::Named], "it is given up to the Welder, tapped")]),
        row("Godo already out, Hammer out: Cursed Mirror", "godo", |g| {
            rebuild(g);
            h(g, &["Cursed Mirror"]);
            l(g, "Mountain", 3);
        }),
        row("Godo already out, Hammer out: Jaxis", "godo", |g| {
            rebuild(g);
            h(g, &["Jaxis, the Troublemaker"]);
            l(g, "Mountain", 3);
        }),
        row("Godo already out, Hammer out: a token copy", "godo", |g| {
            rebuild(g);
            h(g, &["Twinflame"]);
            l(g, "Mountain", 2);
        }),
        row("a copied Kinnan", "godo", |g| {
            ps(g, &["Basalt Monolith"]);
            perm(g, Q, "Kinnan, Bonder Prodigy");
            h(g, &["Heat Shimmer"]);
            l(g, "Mountain", 2);
        }),
        row("Umbral Mantle + a big mana Elf", "marwyn-mono-green-elves", |g| {
            ps(g, &["Umbral Mantle", "Priest of Titania", "Ezuri, Renegade Leader"]);
            for _ in 0..2 {
                zones::make_tokens(g, P, zones::Tokens { types: vec!["elf"], sick: false, ..zones::Tokens::new(1, 1) })
                    .unwrap();
            }
            let (m, d) = (named(g, "Umbral Mantle").unwrap(), named(g, "Priest of Titania").unwrap());
            g.perm_mut(m).attached = Some(d);
        }),
        row("Krenko + Umbral Mantle / Staff", KRENKO, |g| {
            ps(g, &["Krenko, Mob Boss", "Umbral Mantle", "Ashnod's Altar", "Goblin Bombardment"]);
            l(g, "Mountain", 3);
        }),
        row("Bolas's Citadel", "prosper-rakdos-exile-treasure", |g| {
            ps(g, &["Bolas's Citadel", "Sensei's Divining Top", "Aetherflux Reservoir"]);
            lib(g, &[]);
        }),
        row("Intruder Alarm +", CHU, |g| {
            ps(g, &["Intruder Alarm", "Chulane, Teller of Tales", "Birds of Paradise", "Llanowar Elves"]);
            lib(g, &["Thassa's Oracle"]);
            h(g, &["Shrieking Drake"]);
        }),
        row("Aluren + Cloudstone", CHU, |g| {
            lib(g, &["Thassa's Oracle"]);
            ps(g, &["Aluren", "Cloudstone Curio", "Chulane, Teller of Tales", "Coiling Oracle"]);
            h(g, &["Llanowar Elves"]);
        }),
        row("+ Bloom Tender", SIMIC, |g| {
            ps(g, &["Freed from the Real", "Bloom Tender"]);
            h(g, &["Walking Ballista"]);
        }),
        row("Nyxbloom Ancient", KIN, |g| {
            ps(g, &["Freed from the Real", "Nyxbloom Ancient", "Birds of Paradise"]);
            h(g, &["Walking Ballista"]);
        }),
        row("Badgermole Cub + a blue", KIN, |g| {
            ps(g, &["Pemmin's Aura", "Badgermole Cub", "Birds of Paradise"]);
            h(g, &["Walking Ballista"]);
        }),
        row("Rionya", KRENKO, |g| ps(g, &["Rionya, Fire Dancer", "Combat Celebrant"])),
        row("Heliod, Sun-Crowned + Triskelion", "zur-esper-enchantment-control", |g| {
            ps(g, &["Heliod, Sun-Crowned"]);
            let c = card(g, "Triskelion");
            zones::enter(g, P, c, zones::Enter { sick: false, plus: 3, ..Default::default() }).unwrap();
            l(g, "Plains", 2);
        }),
        row("Forensic Gadgeteer", "urza-mono-blue-artifacts", |g| {
            ps(g, &["Basalt Monolith", "Forensic Gadgeteer"]);
            h(g, &["Walking Ballista"]);
        }),
        row("Hullbreaker Horror + Urza", "urza-mono-blue-artifacts", |g| {
            ps(g, &["Hullbreaker Horror", "Urza, Lord High Artificer"]);
            drop_tokens(g);
            h(g, &["Lotus Petal", "Ornithopter", "Walking Ballista"]);
        }),
        row("Reassembling Skeleton / Gravecrawler +", YW, |g| {
            ps(g, &["Reassembling Skeleton", "Pitiless Plunderer", "Phyrexian Altar", "Blood Artist"]);
        }),
        row("Vito /", YW, |g| {
            ps(g, &["Vito, Thorn of the Dusk Rose", "Bloodthirsty Conqueror", "Goblin Bombardment"]);
            tokens(g, 1);
        }),
        row("Dark Depths", "lord-windgrace-jund-lands", |g| {
            l(g, "Dark Depths", 1);
            l(g, "Thespian's Stage", 1);
            l(g, "Swamp", 2);
        })
        .keeping(&[Keep("Dark Depths", &[Cut::Phased], "tapped is enough: the Stage copies it")]),
        row("Peregrine Drake + Deadeye", BRAGO, |g| {
            ps(g, &["Deadeye Navigator", "Peregrine Drake", "Agent of Treachery"]);
            l(g, "Island", 3);
        })
        .keeping(&[Keep("Island", &[Cut::Phased], "tapped, the Drake untaps it")]),
        row("Peregrine Drake + Archaeomancer", BRAGO, |g| {
            ps(g, &["Archaeomancer", "Peregrine Drake", "Agent of Treachery"]);
            l(g, "Island", 5);
            h(g, &["Ghostly Flicker"]);
        })
        .keeping(&[Keep("Island", &[Cut::Phased], "tapped, the Drake untaps it")]),
        row("Wrathful Red Dragon", URD, |g| {
            ps(g, &["Wrathful Red Dragon"]);
            h(g, &["Blasphemous Act"]);
            l(g, "Mountain", 8);
            for q in 1..g.players.len() {
                g.player_mut(PlayerId(q as u8)).life = 13;
            }
        }),
        row("Chatterfang", KORVOLD, |g| {
            ps(
                g,
                &[
                    "Chatterfang, Squirrel General",
                    "Pitiless Plunderer",
                    "Phyrexian Altar",
                    "Blood Artist",
                    "Llanowar Elves",
                ],
            );
        })
        .keeping(&[Keep(
            "Llanowar Elves",
            &[Cut::Stripped, Cut::Named],
            "it is only a creature to sacrifice",
        )]),
        row("Staff of Domination + an Elf", "marwyn-mono-green-elves", |g| {
            ps(g, &["Staff of Domination", "Priest of Titania"]);
            for _ in 0..4 {
                zones::make_tokens(g, P, zones::Tokens { types: vec!["elf"], sick: false, ..zones::Tokens::new(1, 1) })
                    .unwrap();
            }
            h(g, &["Ezuri, Renegade Leader"]);
        }),
        row("Nim Deathmantle", KORVOLD, |g| {
            ps(g, &["Nim Deathmantle", "Ashnod's Altar", "Marionette Apprentice"]);
            drop_tokens(g);
            l(g, "Swamp", 2);
        }),
        row("Displacer Kitten", BRAGO, |g| {
            ps(g, &["Displacer Kitten", "Archaeomancer", "Peregrine Drake", "Agent of Treachery"]);
            l(g, "Plains", 3);
            h(g, &["Momentary Blink"]);
        })
        .keeping(&[Keep("Plains", &[Cut::Phased], "tapped, the Drake untaps it")]),
        row("Teysa Karlov", TEYSA, |g| {
            ps(g, &["Teysa Karlov", "Pitiless Plunderer", "Reassembling Skeleton", "Viscera Seer", "Blood Artist"]);
        }),
        row("Phyrexian Altar + Reassembling", TEYSA, |g| {
            ps(g, &["Phyrexian Altar", "Reassembling Skeleton", "Sifter of Skulls", "Zulaport Cutthroat"]);
        }),
        row("Scion as Prismari", "scion_retired", |g| {
            ps(g, &["Scion of the Ur-Dragon"]);
            l(g, "Badlands", 6);
            h(g, &["Underworld Breach", "Manamorphose", "Brain Freeze"]);
        }),
        row("Mikaeus + Trisk", YW, |g| ps(g, &["Mikaeus, the Unhallowed", "Triskelion"])),
        row("Recurring Nightmare", YW, |g| {
            ps(g, &["Recurring Nightmare", "Priest of Gix", "Pawn of Ulamog", "Ashnod's Altar"]);
            drop_tokens(g);
            let c = card(g, "Gray Merchant of Asphodel");
            g.player_mut(P).gy.push(c);
        }),
        row("Astral Dragon + Cursed Mirror", URD, |g| {
            ps(g, &["Cursed Mirror"]);
            h(g, &["Astral Dragon"]);
            l(g, "Mountain", 5);
            l(g, "Island", 2);
        })
        .keeping(&[Keep("Cursed Mirror", &[Cut::Stripped, Cut::Named], "the Dragon copies it as a card")]),
        row("Miirym + Astral", URD, |g| {
            ps(g, &["Doubling Season", "Miirym, Sentinel Wyrm"]);
            h(g, &["Astral Dragon"]);
            l(g, "Mountain", 6);
            l(g, "Island", 2);
        }),
        row("Garth One-Eye", URD, |g| {
            ps(g, &["Garth One-Eye", "Doubling Season"]);
            let sd = take(g, P, "Spark Double");
            zones::enter(g, P, sd, zones::Enter { plus: 1, sick: false, ..Default::default() }).unwrap();
            h(g, &["Twinflame"]);
            l(g, "Mountain", 6);
            l(g, "Forest", 1);
        }),
        row("Doomsday + Thassa", "thrasios", |g| {
            l(g, "Island", 2);
            // (Doomsday has resolved: the library is its pile)
            *g.player_mut(P).stats.entry("doomsday").or_default() += 1;
            for q in 1..g.players.len() {
                g.player_mut(PlayerId(q as u8)).hand.clear();
            }
            h(g, &["Thassa's Oracle"]);
            let lib = [card(g, "Island"), card(g, "Island")];
            g.player_mut(P).library = lib.to_vec();
        }),
        row("Doctor Doom + Demonic", "arzakon_retired", |g| {
            ps(g, &["Doctor Doom, Unrivaled"]);
            l(g, "Swamp", 1);
            h(g, &["Demonic Consultation"]);
        }),
        row("Doctor Doom + Necro", "arzakon_retired", |g| {
            ps(g, &["Doctor Doom, Unrivaled", "Necropotence"]);
            l(g, "Swamp", 3);
        }),
    ]
}

/// lines that are never offered on their board, and why
const OFF: [&str; 3] = ["Mirage Mirror", "Karn, the Great Creator +", "Doctor Doom + Necro"];

fn index(line: &str) -> usize {
    combos::combo_index(line).unwrap_or_else(|| panic!("no line {line}"))
}

fn offered(g: &Game, i: usize) -> bool {
    combos::ready_to_go(g, P, i)
}

pub(crate) fn build(r: &Row) -> Game {
    let mut g = four(r.deck);
    (r.build)(&mut g);
    g
}

fn mine(g: &Game) -> Vec<PermId> {
    let pl = g.player(P);
    pl.perms.iter().chain(pl.lands.iter().filter(|l| !pl.perms.contains(l))).copied().collect()
}

#[test]
fn every_line_has_a_row() {
    let have: Vec<usize> = rows().iter().map(|r| index(r.line)).collect();
    let missing: Vec<&str> =
        combos::all().iter().enumerate().filter(|(i, _)| !have.contains(i)).map(|(_, c)| c.name).collect();
    assert!(missing.is_empty(), "lines with no row in this table: {missing:#?}");
}

#[test]
fn each_board_offers_its_line() {
    let bad: Vec<String> = rows()
        .iter()
        .filter(|r| !OFF.contains(&r.line) && !offered(&build(r), index(r.line)))
        .map(|r| format!("{} ({})", r.line, r.deck))
        .collect();
    assert!(bad.is_empty(), "boards that do not offer their line: {bad:#?}");
}

#[test]
fn a_line_needs_each_piece_there_with_its_abilities_and_its_mana() {
    let mut bad = vec![];
    for (row, r) in rows().into_iter().enumerate() {
        let i = index(r.line);
        let base = build(&r);
        if !offered(&base, i) {
            continue;
        }
        let n = mine(&base).len();
        for k in 0..n {
            for cut in [Cut::Phased, Cut::Stripped, Cut::Named] {
                let mut g = build(&r);
                let m = mine(&g)[k];
                let name = g.perm(m).name.to_string();
                let cd = g.perm(m).cd;
                let is_land = g.player(P).lands.contains(&m);
                match cut {
                    // (the engine holds a phased-out land tapped: `zones::teferis_protection`)
                    Cut::Phased if is_land => g.perm_mut(m).tapped = true,
                    Cut::Phased => g.perm_mut(m).phased = true,
                    // a basic land keeps its mana; a token may have no abilities to lose
                    Cut::Stripped if is_land || cd.is_none() => continue,
                    Cut::Stripped => g.perm_mut(m).neutered = true,
                    Cut::Named => {
                        let source = !is_land
                            && cd.is_some_and(|c| {
                                let t = &g.db.get(c).tags;
                                t.str(Tag::Rock).is_some() || t.str(Tag::Dork).is_some()
                            });
                        if !source {
                            continue;
                        }
                        let named = perm(&mut g, Q, "Phyrexian Revoker");
                        g.perm_mut(named).data.set(DataKey::Imprint, Val::Card(cd.unwrap()));
                    }
                }
                if r.keep.iter().any(|x| x.0 == name && x.1.contains(&cut)) {
                    continue;
                }
                if offered(&g, i) {
                    bad.push(format!("row {row} {} | {name} {cut:?}", r.line));
                }
            }
        }
    }
    bad.sort();
    bad.dedup();
    assert!(bad.is_empty(), "still offered ({}): {bad:#?}", bad.len());
}

/// Containment Priest on an opponent's side: whatever a line still says it takes, playing it takes
#[test]
fn under_containment_priest_a_line_takes_what_it_says() {
    let (mut bad, mut played) = (vec![], 0);
    for (row, r) in rows().into_iter().enumerate() {
        let i = index(r.line);
        let mut g = build(&r);
        perm(&mut g, Q, "Containment Priest");
        let Some(takes) = combos::all()[i].takes.filter(|_| offered(&g, i)).map(|f| f(&g, P)) else { continue };
        // (a random loop wins only at its odds: `fix_shared6`)
        if takes.who.is_empty() || takes.chance.is_some() {
            continue;
        }
        played += 1;
        std::thread::scope(|s| {
            std::thread::Builder::new()
                .stack_size(256 << 20)
                .spawn_scoped(s, || {
                    combos::attempt(&mut g, P, i as i64).unwrap();
                    stack::settle_stack(&mut g).unwrap();
                    life::check_state(&mut g).unwrap();
                })
                .unwrap()
                .join()
                .unwrap();
        });
        let left: Vec<u8> = takes.who.iter().filter(|&&q| g.player(q).alive).map(|q| q.0).collect();
        if !left.is_empty() || !g.player(P).alive {
            bad.push(format!("row {row} {} ({}): still alive {left:?}, P {}", r.line, r.deck, g.player(P).alive));
        }
    }
    assert!(played > 10, "{played}");
    assert!(bad.is_empty(), "{} of {played}: {bad:#?}", bad.len());
}

/// Every line on every row's board with two, three and four seats, against each protection on the second seat (and on
/// life totals and libraries no line was written for): whoever a line says it takes is out after playing it. A line
/// offered at odds is `fix_shared6`'s.
#[test]
fn every_line_takes_what_it_says_against_protections() {
    let on = [
        "",
        "Solitary Confinement",
        "Platinum Angel",
        "Shalai, Voice of Plenty",
        "Solemnity",
        "Lich's Mastery",
        "Sigarda, Host of Herons",
        "Collector Ouphe",
        "Authority of the Consuls",
        "Glen Elendra Archmage",
        "Rest in Peace",
        "Blind Obedience",
        "600-card library",
        "500 life",
    ];
    let others = [KR, "krenko-mono-red-goblins", "edgar-markov-mardu-vampires"];
    let (mut bad, mut played) = (vec![], 0);
    for seats in 2..=4usize {
        for what in on {
            for (row, r) in rows().into_iter().enumerate() {
                let i = index(r.line);
                let mut keys = vec![r.deck];
                keys.extend(&others[..seats - 1]);
                let mut g = table(&keys);
                let mut s = (*g.settings).clone();
                s.profile = Profile::Loose;
                g.settings = Arc::new(s);
                g.active = Some(P);
                g.step = Step::Main1;
                g.player_mut(P).hand.clear();
                (r.build)(&mut g);
                match what {
                    "" => {}
                    "600-card library" => {
                        let c = card(&g, "Wastes");
                        for q in 1..seats {
                            g.player_mut(PlayerId(q as u8)).library = vec![c; 600];
                        }
                    }
                    "500 life" => (1..seats).for_each(|q| g.player_mut(PlayerId(q as u8)).life = 500),
                    name => {
                        perm(&mut g, Q, name);
                    }
                }
                let Some(takes) = combos::all()[i].takes.filter(|_| offered(&g, i)).map(|f| f(&g, P)) else { continue };
                if takes.who.is_empty() || takes.chance.is_some() {
                    continue;
                }
                played += 1;
                std::thread::scope(|s| {
                    std::thread::Builder::new()
                        .stack_size(256 << 20)
                        .spawn_scoped(s, || {
                            combos::attempt(&mut g, P, i as i64).unwrap();
                            stack::settle_stack(&mut g).unwrap();
                            life::check_state(&mut g).unwrap();
                        })
                        .unwrap()
                        .join()
                        .unwrap();
                });
                let left: Vec<u8> = takes.who.iter().filter(|&&q| g.player(q).alive).map(|q| q.0).collect();
                if !left.is_empty() || !g.player(P).alive {
                    bad.push(format!(
                        "row {row} {} ({}) seats {seats} against [{what}]: says {:?}, still alive {left:?}, P {}",
                        r.line,
                        r.deck,
                        takes.who.iter().map(|q| q.0).collect::<Vec<_>>(),
                        g.player(P).alive
                    ));
                }
            }
        }
    }
    assert!(played > 500, "{played}");
    assert!(bad.is_empty(), "{} of {played}: {bad:#?}", bad.len());
}

/// Where creatures (Authority of the Consuls) or artifacts too (Blind Obedience) enter tapped, a line that needs what it
/// makes or recasts to attack or tap that turn is not offered; with Godo already out and able to attack, the rebuild
/// lines still are
#[test]
fn no_line_counts_on_what_would_enter_tapped() {
    const CREATURES: [&str; 6] =
        ["Kiki-Jiki", "Dualcaster", "Garth One-Eye", "Astral Dragon + Cursed", "Goblin Welder", "a copied Kinnan"];
    const ARTIFACTS: [&str; 3] = ["Hullbreaker Horror + Kinnan", "Hullbreaker Horror + Urza", "Bolas's Citadel"];
    let mut bad = vec![];
    for (hoser, artifacts) in [("Authority of the Consuls", false), ("Blind Obedience", true)] {
        for (row, r) in rows().into_iter().enumerate() {
            let i = index(r.line);
            let mut g = build(&r);
            if OFF.contains(&r.line) || !offered(&g, i) {
                continue;
            }
            perm(&mut g, Q, hoser);
            let name = combos::all()[i].name;
            let godo = name.starts_with("Godo") && !name.starts_with("Godo already out");
            let stopped = godo
                || CREATURES.iter().any(|n| name.contains(n))
                || artifacts && ARTIFACTS.iter().any(|n| name.contains(n));
            if offered(&g, i) == stopped {
                bad.push(format!("row {row} {} under {hoser}: offered {}", r.line, !stopped));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
