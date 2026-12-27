//! The eighth review's matrix: every removal card against one of each kind of permanent, AI and person, judged by the
//! type words of its Oracle text.

use sim_core::engine::removal;
use sim_core::human::{Target, legal};
use sim_core::ids::{PermId, PlayerId};
use sim_core::state::{DataKey, Game, Val};
use sim_core::tag::Tag;
use sim_core::testkit::*;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

/// (card, what a person must be offered, what may be aimed at): alternatives by `|`, each a list of words by `+`
#[rustfmt::skip]
const CARDS: &[(&str, &str, &str)] = &[
    ("Abrade", "creature|artifact", "creature|artifact"),
    ("Abrupt Decay", "!land+mv<=3", "!land+mv<=3"),
    ("Anguished Unmaking", "!land", "!land"),
    ("Arrest", "creature", "creature"),
    ("Assassin's Trophy", "*", "*"),
    ("Awaken the Inferno", "creature|pw", "creature|pw"),
    ("Baleful Mastery", "creature|pw", "creature|pw"),
    ("Banishing Betrayal", "!land", "!land"),
    ("Banishing Light", "!land", "!land"),
    ("Beast Within", "*", "*"),
    ("Bedevil", "artifact|creature|pw", "artifact|creature|pw"),
    ("Bitter Downfall", "creature", "creature"),
    ("Bitter Triumph", "creature|pw", "creature|pw"),
    ("Blastfire Bolt", "creature", "creature"),
    ("Bloodchief's Thirst", "creature+mv<=2|pw+mv<=2", "creature|pw"),
    ("Bone Shards", "creature|pw", "creature|pw"),
    ("Bound in Silence", "creature", "creature"),
    ("Broken Bond", "artifact|enchantment", "artifact|enchantment"),
    ("Burst Lightning", "creature|pw", "creature|pw"),
    ("Callous Dismissal", "!land", "!land"),
    ("Carnivorous Canopy", "artifact|enchantment|creature+flying", "artifact|enchantment|creature+flying"),
    ("Cast Out", "!land", "!land"),
    ("Chain of Vapor", "!land", "!land"),
    ("Chaos Warp", "*", "*"),
    ("Clear a Path", "creature+defender", "creature+defender"),
    ("Clutch of the Undercity", "*", "*"),
    ("Coerced to Kill", "creature", "creature"),
    ("Consign to Dream", "*", "*"),
    ("Contract Killing", "creature", "creature"),
    ("Crushing Canopy", "creature+flying|enchantment", "creature+flying|enchantment"),
    ("Cryptic Command", "*", "*"),
    ("Cut Down", "creature+sum<=5", "creature+sum<=5"),
    ("Cyclonic Rift", "!land", "!land"),
    ("Damn", "creature", "creature"),
    ("Dark Withering", "creature+!black", "creature+!black"),
    ("Darksteel Mutation", "creature", "creature"),
    ("Deadly Embrace", "creature", "creature"),
    ("Deadly Rollick", "creature", "creature"),
    ("Depressurize", "creature", "creature"),
    ("Despark", "*+mv>=4", "*+mv>=4"),
    ("Destroy Evil", "creature+tgh>=4|enchantment", "creature+tgh>=4|enchantment"),
    ("Detention Sphere", "!land", "!land"),
    ("Disenchant", "artifact|enchantment", "artifact|enchantment"),
    ("Dismantling Wave", "artifact|enchantment", "artifact|enchantment"),
    ("Dismember", "creature", "creature"),
    ("Dispatch", "creature", "creature"),
    ("Eldrazi Confluence", "creature", "creature|!land"),
    ("Emerald Charm", "enchantment", "*"),
    ("Encrust", "artifact|creature", "artifact|creature"),
    ("Erode", "creature|pw", "creature|pw"),
    ("Exorcise", "artifact|enchantment|creature+pow>=4", "artifact|enchantment|creature+pow>=4"),
    ("Extinguish the Light", "creature|pw", "creature|pw"),
    ("Fatal Push", "creature+mv<=2", "creature+mv<=2"),
    ("Fate of the Sun-Cryst", "!land", "!land"),
    ("Fateful Absence", "creature|pw", "creature|pw"),
    ("Fatehold Charm", "creature", "creature"),
    ("Feed the Cycle", "creature|pw", "creature|pw"),
    ("Feed the Swarm", "creature|enchantment", "creature|enchantment"),
    ("Fell the Profane // Fell Mire", "creature|pw", "creature|pw"),
    ("Fiery Confluence", "artifact", "artifact"),
    ("Fissure Vent", "artifact|land+!basic", "artifact|land+!basic"),
    ("Flame of Anor", "artifact", "artifact|creature"),
    ("Foolish Fate", "creature", "creature"),
    ("Forge Devil", "creature", "creature"),
    ("Gandalf's Sanction", "creature", "creature"),
    ("Generous Gift", "*", "*"),
    ("Get Lost", "creature|enchantment|pw", "creature|enchantment|pw"),
    ("Glorious Decay", "artifact|creature+flying", "artifact|creature+flying"),
    ("Go for the Throat", "creature+!artifact", "creature+!artifact"),
    ("Grapple with Death", "artifact|creature", "artifact|creature"),
    ("Grasp of Fate", "!land", "!land"),
    ("Gut Shot", "creature|pw", "creature|pw"),
    ("Harsh Annotation", "creature", "creature"),
    ("Heartless Act", "creature", "creature"),
    ("Heated Argument", "creature", "creature"),
    ("Hero's Downfall", "creature|pw", "creature|pw"),
    ("Icefall", "artifact|land", "artifact|land"),
    ("Ichor Slick", "creature", "creature"),
    ("Impractical Joke", "creature|pw", "creature|pw"),
    ("Imprisoned in the Moon", "creature|land|pw", "creature|land|pw"),
    ("Infinite Coursework", "creature", "creature"),
    ("Infernal Grasp", "creature", "creature"),
    ("Into the Flood Maw", "creature", "creature|!land"),
    ("Into the Roil", "!land", "!land"),
    ("Invoke the Divine", "artifact|enchantment", "artifact|enchantment"),
    ("Journey to Nowhere", "creature", "creature"),
    ("Kasmina's Transmutation", "creature", "creature"),
    ("Kenrith's Transformation", "creature", "creature"),
    ("Kolaghan's Command", "creature|pw|artifact", "creature|pw|artifact"),
    ("Kor Sanctifiers", "artifact|enchantment", "artifact|enchantment"),
    ("Kozilek's Command", "", "creature"),
    ("Krosan Grip", "artifact|enchantment", "artifact|enchantment"),
    ("Lagrella, the Magpie", "creature", "creature"),
    ("Lash of the Balrog", "creature", "creature"),
    ("Last Gasp", "creature", "creature"),
    ("Lava Axe", "pw", "pw"),
    ("Lay Down Arms", "", "creature"),
    ("Lethal Scheme", "creature|pw", "creature|pw"),
    ("Lightning Bolt", "creature|pw", "creature|pw"),
    ("Lightning Helix", "creature|pw", "creature|pw"),
    ("Lightning Strike", "creature|pw", "creature|pw"),
    ("Luminous Bonds", "creature", "creature"),
    ("Make Your Move", "artifact|enchantment|creature+pow>=4", "artifact|enchantment|creature+pow>=4"),
    ("Man-o'-War", "creature", "creature"),
    ("March of Otherworldly Light", "", "artifact|creature|enchantment"),
    ("Mardu Charm", "creature", "creature"),
    ("Massive Raid", "creature|pw", "creature|pw"),
    ("Methods of the Mighty", "artifact|creature+tapped", "artifact|creature+tapped"),
    ("Misery Charm", "creature+cleric", "creature+cleric"),
    ("Mortify", "creature|enchantment", "creature|enchantment"),
    ("Multiply by Zero", "creature", "creature"),
    ("Murder", "creature", "creature"),
    ("Nature's Claim", "artifact|enchantment", "artifact|enchantment"),
    ("Nekrataal", "creature+!artifact+!black", "creature+!artifact+!black"),
    ("Noxious Gearhulk", "creature", "creature"),
    ("Oblivion Ring", "!land", "!land"),
    ("Orcish Cannonade", "creature|pw", "creature|pw"),
    ("Overkill", "creature", "creature"),
    ("Path to Exile", "creature", "creature"),
    ("Pillage", "artifact|land", "artifact|land"),
    ("Plummet", "creature+flying", "creature+flying"),
    ("Pongify", "creature", "creature"),
    ("Prayer of Binding", "!land", "!land"),
    ("Prison Sentence", "creature", "creature"),
    ("Prophesied End", "creature", "creature"),
    ("Putrefy", "artifact|creature", "artifact|creature"),
    ("Pyroblast", "*+blue", "*+blue"),
    ("Pyrokinesis", "creature", "creature"),
    ("Rakdos Charm", "artifact", "artifact"),
    ("Rapid Hybridization", "creature", "creature"),
    ("Reality Shift", "creature", "creature"),
    ("Red Elemental Blast", "*+blue", "*+blue"),
    ("Reiterating Bolt", "creature|pw", "creature|pw"),
    ("Reprobation", "creature", "creature"),
    ("Return to Dust", "artifact|enchantment", "artifact|enchantment"),
    ("Rift Bolt", "creature|pw", "creature|pw"),
    ("Rip Apart", "creature|pw|artifact|enchantment", "creature|pw|artifact|enchantment"),
    ("Rite of Oblivion", "!land", "!land"),
    ("Scorching Dragonfire", "creature|pw", "creature|pw"),
    ("Secure the Scene", "!land", "!land"),
    ("Sephiroth's Intervention", "creature", "creature"),
    ("Shriekmaw", "creature+!artifact+!black", "creature+!artifact+!black"),
    ("Silence the Echo", "creature|pw", "creature|pw"),
    ("Sink into Stupor // Soporific Springs", "!land", "!land"),
    ("Skyclave Apparition", "!land+!token+mv<=4", "!land+!token+mv<=4"),
    ("Slaughter Pact", "creature+!black", "creature+!black"),
    ("Snap", "creature", "creature"),
    ("Snapback", "creature", "creature"),
    ("Snuff Out", "creature+!black", "creature+!black"),
    ("Song of the Dryads", "*", "*"),
    ("Soul Partition", "!land", "!land"),
    ("Stand Up for Yourself", "creature+pow>=3", "creature+pow>=3"),
    ("Stir Up Trouble", "creature", "creature"),
    ("Stroke of Midnight", "!land", "!land"),
    ("Sudden Setback", "!land", "!land"),
    ("Suplex", "creature|artifact", "creature|artifact"),
    ("Surgical Precision", "creature+tgh>=4", "creature+tgh>=4"),
    ("Swords to Plowshares", "creature", "creature"),
    ("Terminate", "creature", "creature"),
    ("Terror", "creature+!artifact+!black", "creature+!artifact+!black"),
    ("The End", "creature|pw", "creature|pw"),
    ("Together as One", "creature|pw", "creature|pw"),
    ("Tome Blast", "creature|pw", "creature|pw"),
    ("Twisted Fates", "!land", "!land"),
    ("Ugin's Binding", "!land", "!land"),
    ("Unfriendly Fire", "creature|pw", "creature|pw"),
    ("Unsubtle Mockery", "creature", "creature"),
    ("Unsummon", "creature", "creature"),
    ("Untimely Malfunction", "artifact", "artifact|creature"),
    ("Utter End", "!land", "!land"),
    ("Valorous Stance", "creature+tgh>=4", "creature"),
    ("Vandalblast", "artifact", "artifact"),
    ("Vanish from Sight", "!land", "!land"),
    ("Vanquish the Weak", "creature+pow<=3", "creature+pow<=3"),
    ("Venser, Shaper Savant", "*", "*"),
    ("Vibrant Outburst", "creature|pw", "creature|pw"),
    ("Vindicate", "*", "*"),
    ("Violent Echoes", "creature|pw", "creature|pw"),
    ("Void Snare", "!land", "!land"),
    ("Wander Off", "creature", "creature"),
    ("Wear // Tear", "artifact|enchantment", "artifact|enchantment"),
    ("Whoosh!", "!land", "!land"),
    ("Windgrace's Judgment", "!land", "!land"),
    ("Withering Torment", "creature|enchantment", "creature|enchantment"),
    ("Wrath of the Bloodmane", "creature|pw", "creature|pw"),
    ("You Find Some Prisoners", "artifact", "artifact"),
    ("Your Fate Ends Here", "creature+mv>=3|pw+mv>=3", "creature+mv>=3|pw+mv>=3"),
];

/// (permanent, its words as printed: types, colour, flying, defender, token; power, toughness, mana value)
const TARGETS: &[(&str, &str, i32, i32, i32)] = &[
    ("Llanowar Elves", "creature", 1, 1, 1),
    ("Serra Angel", "creature flying", 4, 4, 5),
    ("Vampire Nighthawk", "creature black flying", 2, 3, 3),
    ("Wall of Omens", "creature defender", 0, 4, 2),
    ("Wurmcoil Engine", "artifact creature", 6, 6, 6),
    ("Courser of Kruphix", "enchantment creature", 2, 4, 3),
    ("thopter", "artifact creature token", 2, 2, 0),
    ("token", "creature token", 3, 3, 0),
    ("Sol Ring", "artifact", 0, 0, 1),
    ("Rhystic Study", "enchantment blue", 0, 0, 3),
    ("Ajani, Sleeper Agent", "pw", 0, 0, 4),
    ("Swamp", "land basic", 0, 0, 0),
    ("Breeding Pool", "land", 0, 0, 0),
    ("Seat of the Synod", "artifact land", 0, 0, 0),
    ("Dryad Arbor", "land creature", 1, 1, 0),
    ("Mutavault", "land creature", 2, 2, 0),
    ("Island", "land basic", 0, 0, 0),
    ("Urza's Saga", "enchantment land", 0, 0, 0),
    ("Darksteel Citadel", "artifact land", 0, 0, 0),
    ("Darksteel Colossus", "artifact creature", 11, 11, 11),
    ("Phyrexian Obliterator", "creature black", 5, 5, 4),
    ("Teysa Karlov", "creature black", 2, 4, 4),
    ("Sun Titan", "creature", 6, 6, 6),
    ("Thrasios, Triton Hero", "creature blue", 1, 3, 2),
    ("Kraum, Ludevic's Opus", "creature blue flying", 4, 4, 5),
    ("Skullclamp", "artifact", 0, 0, 1),
    ("Light of Promise", "enchantment", 0, 0, 3),
    ("Bitterblossom", "enchantment black", 0, 0, 2),
    ("Teferi, Time Raveler", "pw blue", 0, 0, 3),
];

fn board() -> (Game, Vec<PermId>) {
    let mut g = table(&["sheoldred", "seph", "sauron"]);
    for p in &mut g.players {
        p.hand.clear();
        p.perms.clear();
        p.lands.clear();
    }
    let ms = TARGETS
        .iter()
        .map(|&(name, words, pow, tgh, _)| match name {
            "thopter" => {
                let t = token(&mut g, P1, pow);
                g.perm_mut(t).data.set(DataKey::Artifact, Val::Bool(true));
                t
            }
            "token" => token(&mut g, P1, pow),
            "Mutavault" => {
                let l = lands(&mut g, P1, name, 1, false)[0];
                g.perm_mut(l).data.set(DataKey::Anim, Val::Bool(true));
                (g.perm_mut(l).pow, g.perm_mut(l).tgh) = (pow, tgh);
                g.land_creatures = true;
                l
            }
            _ if words.split(' ').any(|w| w == "land") => lands(&mut g, P1, name, 1, false)[0],
            _ => perm(&mut g, P1, name),
        })
        .collect();
    g.active = Some(P0);
    (g, ms)
}

fn fits(expr: &str, t: &(&str, &str, i32, i32, i32)) -> bool {
    let &(_, words, pow, tgh, mv) = t;
    let has = |w: &str| words.split(' ').any(|x| x == w);
    let n = |s: &str| s.parse::<i32>().unwrap();
    !expr.is_empty()
        && expr.split('|').any(|alt| {
            alt.split('+').all(|a| match a {
                "*" => true,
                _ if a.starts_with('!') => !has(&a[1..]),
                _ if a.starts_with("pow>=") => pow >= n(&a[5..]),
                _ if a.starts_with("pow<=") => pow <= n(&a[5..]),
                _ if a.starts_with("tgh>=") => tgh >= n(&a[5..]),
                _ if a.starts_with("mv<=") => mv <= n(&a[4..]),
                _ if a.starts_with("mv>=") => mv >= n(&a[4..]),
                _ if a.starts_with("sum<=") => pow + tgh <= n(&a[5..]),
                _ => has(a),
            })
        })
}

#[test]
fn every_removal_card_takes_what_its_type_words_say() {
    let (g, ms) = board();
    let mut bad: Vec<String> = vec![];
    let cards: Vec<String> = g.db.iter().filter(|d| d.tags.has(Tag::Rem)).map(|d| d.name.to_string()).collect();
    for name in &cards {
        let Some(&(_, must, may)) = CARDS.iter().find(|x| x.0 == name) else {
            bad.push(format!("{name}: a removal card with no row here"));
            continue;
        };
        let c = card(&g, name);
        let d = g.db.get(c);
        let kind = d.tags.str(Tag::Rem).unwrap();
        let tgt = d.tags.str(Tag::Tgt).unwrap_or("c");
        let ai = removal::legal_targets(&g, P0, kind, tgt, d.tags.has(Tag::Mv4), Some(c));
        let person = legal::spell_targets(&g, P0, c);
        for (t, &m) in TARGETS.iter().zip(&ms) {
            let (ok, needed) = (fits(may, t), fits(must, t));
            if ai.contains(&m) && !ok {
                bad.push(format!("{name}: the AI aims at {}", t.0));
            }
            let Some(person) = &person else { continue };
            let takes = person.contains(&Target::Perm(m));
            if takes && !ok {
                bad.push(format!("{name}: a person may aim at {}", t.0));
            }
            if needed && !takes {
                bad.push(format!("{name}: a person may not aim at {}", t.0));
            }
        }
    }
    // "nonbasic land" alone, without the compiled card's own filter behind it
    for (&(name, words, ..), &m) in TARGETS.iter().zip(&ms) {
        let has = |w: &str| words.split(' ').any(|x| x == w);
        let takes = removal::takes(&g, "nbl", m, sim_core::engine::values::ptypes(&g, m));
        if takes != (has("land") && !has("basic")) {
            bad.push(format!("nonbasic land: {name} is read wrong"));
        }
    }
    for (name, ..) in CARDS {
        if !cards.iter().any(|c| c == name) {
            bad.push(format!("{name}: a row for a card that is no removal"));
        }
    }
    assert!(bad.is_empty(), "{} wrong:\n{}", bad.len(), bad.join("\n"));
}
