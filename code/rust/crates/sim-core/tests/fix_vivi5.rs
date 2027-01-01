//! Vivi review 4, D1 and D2 as one property: every caller of `cast_card` in `cast_site_census.rs` is driven (the card
//! it casts taken from where that caller finds it) and the cast is taken, refused (a cast that would kill its caster),
//! forbidden (Silence, Drannith Magistrate) and countered to the graveyard, exile, the library and the hand. Each time:
//! every card of the game is in exactly one zone, a countered card is where its counter sends it, nothing is cast
//! through a lock, the AI does not die of its own cast, and a cast that is not made costs no mana and no life.
//!
//! Two callers have no row, because nothing offers them: `sheoldred.rs warp_go` (Perigee Beckoner has no
//! `hand_options` hook, so `human/alt.rs`'s forced warp for it is never reached) and `t6_dack.rs stalker_warp`
//! (`WARP_RECAST_SUPPORTED` is false).

use sim_core::ai::{act, brain, guards};
use sim_core::control::{Answer, Human, Request};
use sim_core::engine::pool::Kind;
use sim_core::engine::{cast, combat, life, stack, turn, zones};
use sim_core::hooks::{Action, Opt};
use sim_core::ids::{CardId, PlayerId};
use sim_core::state::{Ctx, DataKey, Game, Step, Val};
use sim_core::testkit::*;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);

struct Answers(CardId, AtomicBool);
impl Human for Answers {
    fn ask(&self, g: &Game, seat: PlayerId, r: Request) -> Answer {
        if r.kind == "priority" {
            let held = g.player(seat).hand.iter().position(|&x| x == self.0);
            let now = r.prompt.contains(" casts ") && r.data["stack"].as_array().is_some_and(|s| !s.is_empty());
            if let Some(i) = held.filter(|_| now && !self.1.swap(true, Ordering::SeqCst)) {
                return Answer::Action(serde_json::json!({"do": "cast", "card": i}));
            }
            return Answer::Action(serde_json::json!({"do": "pass"}));
        }
        if r.choices.is_empty() {
            return Answer::Yes;
        }
        if r.prompt.starts_with("Gix: X") {
            return Answer::Pick(1);
        }
        Answer::Pick(0)
    }
    fn tell(&self, _: PlayerId, _: &'static str, _: &str) {}
}

fn homes() -> std::collections::HashMap<String, String> {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../data/decks.json")).unwrap();
    let d: serde_json::Value = serde_json::from_str(&text).unwrap();
    let mut out = std::collections::HashMap::new();
    for group in ["mine", "pool"] {
        for e in d[group].as_array().unwrap() {
            let key = e["key"].as_str().unwrap().to_string();
            for c in e["cards"].as_array().unwrap().iter().chain(std::iter::once(&e["commander"])) {
                if let Some(n) = c.as_str() {
                    out.entry(n.to_string()).or_insert_with(|| key.clone());
                }
            }
        }
    }
    out
}

fn pool_home(card: &str) -> String {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../data/decks.json")).unwrap();
    let d: serde_json::Value = serde_json::from_str(&text).unwrap();
    let has = |e: &&serde_json::Value| e["cards"].as_array().unwrap().iter().any(|c| c.as_str() == Some(card));
    d["pool"].as_array().unwrap().iter().find(has).map_or("cloud".into(), |e| e["key"].as_str().unwrap().to_string())
}

const LIB: &[&str] = &[
    "Divination",
    "Serra Angel",
    "Lightning Bolt",
    "Island",
    "Sol Ring",
    "Swamp",
    "Murder",
    "Brainstorm",
    "Forest",
    "Grave Titan",
    "Mountain",
    "Plains",
    "Demonic Tutor",
    "Dark Ritual",
    "Ponder",
];
const GY: &[&str] = &[
    "Lightning Bolt",
    "Divination",
    "Counterspell",
    "Grave Titan",
    "Island",
    "Demonic Tutor",
    "Ponder",
    "Dark Ritual",
];

fn base(key: &str) -> Game {
    let mut g = table(&[key, "cloud", "cloud"]);
    g.active = Some(P);
    g.step = Step::Main1;
    g.round = 6;
    for q in [P, Q, R] {
        let pl = g.player_mut(q);
        pl.hand.clear();
        pl.library.clear();
        pl.life = 40;
        let (a, b) = (pl.cmd, pl.cmd2);
        pl.set_cmd_zone(a, false);
        if let Some(b) = b {
            pl.set_cmd_zone(b, false);
        }
    }
    for q in [P, Q, R] {
        for n in LIB.iter().chain(LIB).chain(LIB) {
            if let Some(c) = g.db.id(n) {
                g.player_mut(q).library.push(c);
            }
        }
        for n in GY {
            if let Some(c) = g.db.id(n) {
                g.player_mut(q).gy.push(c);
            }
        }
    }
    for l in ["Plains", "Island", "Swamp", "Mountain", "Forest", "Wastes"] {
        lands(&mut g, P, l, 5, false);
    }
    for l in ["Island", "Swamp"] {
        lands(&mut g, Q, l, 3, false);
    }
    for n in ["Serra Angel", "Llanowar Elves", "Sol Ring", "Mind Stone", "Solemn Simulacrum"] {
        let m = perm(&mut g, P, n);
        g.perm_mut(m).sick = false;
    }
    for n in ["Grave Titan", "Thalia, Guardian of Thraben", "Sol Ring", "Rhystic Study", "Jace, the Mind Sculptor"] {
        perm(&mut g, Q, n);
    }
    token(&mut g, Q, 2);
    token(&mut g, R, 3);
    for n in ["Island", "Swamp"] {
        let c = g.db.id(n).unwrap();
        g.player_mut(P).hand.push(c);
        g.player_mut(Q).hand.push(c);
    }
    life::check_state(&mut g).unwrap();
    g.log = Some(vec![]);
    g
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Cond {
    Free,
    Counter(&'static str),
    Silence,
    Drannith,
    Fatal,
}

const CONDS: [Cond; 9] = [
    Cond::Free,
    Cond::Counter("Counterspell"),
    Cond::Counter("Force of Negation"),
    Cond::Counter("Dissipate"),
    Cond::Counter("Memory Lapse"),
    Cond::Counter("Bilbo's Gambit"),
    Cond::Silence,
    Cond::Drannith,
    Cond::Fatal,
];

fn apply(g: &mut Game, cond: Cond) {
    match cond {
        Cond::Free => {}
        Cond::Counter(k) => {
            let c = card(g, k);
            g.player_mut(Q).hand.push(c);
            g.player_mut(Q).mana.add(Kind::U, 9);
            g.player_mut(Q).mana.add(Kind::W, 3);
            g.humans.add(Q, Arc::new(Answers(c, AtomicBool::new(false))));
        }
        Cond::Silence => {
            let c = card(g, "Silence");
            cast::resolve(g, Q, c, &Ctx::default(), "hand").unwrap();
        }
        Cond::Drannith => {
            perm(g, Q, "Drannith Magistrate");
        }
        Cond::Fatal => {
            perm(g, Q, "Painful Quandary");
            perm(g, Q, "Sheoldred, the Apocalypse");
            g.player_mut(P).life = 3;
        }
    }
}

fn give(g: &mut Game, name: &str) -> CardId {
    let c = card(g, name);
    g.player_mut(P).hand.push(c);
    c
}

fn bin(g: &mut Game, name: &str) -> CardId {
    let c = card(g, name);
    g.player_mut(P).gy.push(c);
    c
}

fn out(g: &mut Game, name: &str) {
    let m = perm(g, P, name);
    g.perm_mut(m).sick = false;
}

fn enter(g: &mut Game, name: &str) {
    let c = card(g, name);
    zones::enter(g, P, c, zones::Enter { sick: false, was_cast: true, ..Default::default() }).unwrap();
}

/// the options p has that involve card c
fn options(g: &mut Game, c: CardId, find: &str) -> Vec<Opt> {
    let name = g.db.get(c).name.to_string();
    let front = name.split(" // ").next().unwrap().split(", ").next().unwrap().to_string();
    let mut out: Vec<Opt> = vec![];
    let reg = g.registry.clone();
    let perms: Vec<_> = g.player(P).perms.iter().chain(&g.player(P).lands).copied().collect();
    for post in [Some(false), Some(true), None] {
        if let Some(i) = reg.get(c) {
            if g.player(P).hand.contains(&c)
                && let Some(f) = i.hand_options
                && let Ok(v) = f(g, c, P, post)
            {
                out.extend(v);
            }
            if g.player(P).gy.contains(&c)
                && let Some(f) = i.gy_options
                && let Ok(v) = f(g, c, P, post)
            {
                out.extend(v);
            }
        }
        for &m in &perms {
            let Some(cd) = g.perm(m).cd else { continue };
            if let Some(f) = reg.get(cd).and_then(|i| i.land_options)
                && let Ok(v) = f(g, m, P, post)
            {
                out.extend(v);
            }
            if let Some(f) = reg.get(cd).and_then(|i| i.options)
                && let Ok(v) = f(g, m, P, post)
            {
                out.extend(v);
            }
        }
        if let Ok(v) = sim_core::impls::generic_paths::exile_options(g, P, post) {
            out.extend(v);
        }
    }
    for post in [false, true] {
        let Ok(v) = brain::main_options(g, P, post) else { continue };
        out.extend(v);
    }
    let mut seen = vec![];
    out.retain(|o| {
        let about = if !find.is_empty() {
            o.label.to_lowercase().contains(find)
        } else {
            o.label.contains(&front)
                || match &o.act {
                    Some(
                        Action::Cast { card, .. }
                        | Action::Removal { card, .. }
                        | Action::Wipe { card, .. }
                        | Action::Face { card, .. }
                        | Action::Crackle { card, .. },
                    ) => *card == c,
                    Some(Action::Plan { arg, .. } | Action::Ability { arg, .. }) => (arg & 0xffff) == i64::from(c.0),
                    _ => false,
                }
        };
        let k = format!("{:?}", o.act);
        o.act.is_some() && about && !seen.contains(&k) && {
            seen.push(k.clone());
            true
        }
    });
    out
}

/// how a row is driven once its setup has run
#[derive(Clone, Copy)]
enum How {
    /// every play main_options or a card's hooks offer that names the card
    Plays,
    /// the permanent enters (its own triggers), then two turns' steps and combats
    Turns,
    /// the card resolves, with this X
    Resolve(i32),
    /// a public entry point is called with the card (for a person when `true`)
    Call(fn(&mut Game, CardId) -> sim_core::flow::Res, bool),
}

struct Row {
    /// the options to perform, by label ("" : those naming the card)
    find: &'static str,
    callers: &'static str,
    card: &'static str,
    deck: &'static str,
    how: How,
    setup: fn(&mut Game) -> CardId,
}

macro_rules! row {
    ($callers:expr, $card:expr, $how:expr, $setup:expr) => {
        Row { find: "", callers: $callers, card: $card, deck: "", how: $how, setup: $setup }
    };
}
macro_rules! hand {
    ($callers:expr, $card:expr) => {
        row!($callers, $card, How::Plays, |g| give(g, $card))
    };
}
macro_rules! gy {
    ($callers:expr, $card:expr) => {
        row!($callers, $card, How::Plays, |g| bin(g, $card))
    };
}

fn rows() -> Vec<Row> {
    use How::*;
    vec![
        hand!("crackle", "Crackle with Power"),
        row!("face", "Lightning Strike", Plays, |g| {
            g.player_mut(Q).life = 3;
            give(g, "Lightning Strike")
        }),
        row!("plain_cast", "Grisly Salvage", Plays, |g| {
            out(g, "Meren of Clan Nel Toth");
            give(g, "Grisly Salvage")
        }),
        Row {
            deck: "yshtola",
            ..row!("ai_cast_gyp", "Torment of Hailfire", Plays, |g| {
                let c = bin(g, "Torment of Hailfire");
                let will = card(g, "Yawgmoth's Will");
                cast::resolve(g, P, will, &Ctx::default(), "hand").unwrap();
                g.player_mut(Q).life = 8;
                g.player_mut(R).life = 8;
                for q in [Q, R] {
                    for m in g.player(q).perms.clone() {
                        zones::leave(g, m).unwrap();
                    }
                    g.player_mut(q).hand.clear();
                }
                g.player_mut(P).turns = 12;
                c
            })
        },
        row!("warp_go", "Starbreach Whale", Plays, |g| {
            only(g, &[("Island", 2), ("Wastes", 1)]);
            give(g, "Starbreach Whale")
        }),
        row!("voidborn_warp", "Susurian Voidborn", Plays, |g| {
            only(g, &[("Swamp", 1)]);
            give(g, "Susurian Voidborn")
        }),
        row!("ardent_warp", "Weftstalker Ardent", Plays, |g| {
            out(g, "Prosper, Tome-Bound");
            give(g, "Weftstalker Ardent")
        }),
        row!("haliya_warp", "Haliya, Guided by Light", Plays, |g| {
            only(g, &[("Plains", 1)]);
            give(g, "Ornithopter");
            give(g, "Ornithopter");
            give(g, "Haliya, Guided by Light")
        }),
        row!("sephara_go", "Sephara, Sky's Blade", Plays, |g| {
            only(g, &[("Plains", 1)]);
            for _ in 0..4 {
                out(g, "Serra Angel");
            }
            give(g, "Sephara, Sky's Blade")
        }),
        row!("footsteps_go", "Beanstalk Giant // Fertile Footsteps", Plays, |g| {
            only(g, &[("Forest", 4)]); // (Thalia: the adventure costs one more)
            let basic = card(g, "Forest");
            g.player_mut(P).library.insert(0, basic);
            give(g, "Beanstalk Giant // Fertile Footsteps")
        }),
        row!("spider_go", "Spider-Man, Brooklyn Visionary", Plays, |g| {
            only(g, &[("Forest", 3)]);
            let m = perm(g, P, "Llanowar Elves");
            g.perm_mut(m).tapped = true;
            give(g, "Spider-Man, Brooklyn Visionary")
        }),
        row!("breach_line line_led", "Lion's Eye Diamond", Plays, |g| {
            out(g, "Underworld Breach");
            give(g, "Brain Freeze");
            give(g, "Lion's Eye Diamond")
        }),
        row!("fate_go", "Fate of the Sun-Cryst", Plays, |g| {
            for m in g.player(Q).perms.clone() {
                g.perm_mut(m).tapped = true;
            }
            give(g, "Fate of the Sun-Cryst")
        }),
        row!("thief_go", "Notion Thief", Plays, |g| {
            g.active = Some(Q);
            give(g, "Notion Thief")
        }),
        row!("warped_from_exile", "Susurian Voidborn", Plays, |g| {
            let lands = g.player(P).lands.clone();
            only(g, &[("Swamp", 1)]);
            let c = give(g, "Susurian Voidborn");
            let o = options(g, c, "warp");
            let Some(o) = o.first() else { return c };
            act::perform(g, P, o.act.as_ref().unwrap()).unwrap();
            turn::end_step(g, P).unwrap();
            g.round += 1;
            for l in lands {
                g.perm_mut(l).tapped = false;
            }
            c
        }),
        row!("breach_escape", "Lightning Bolt", Plays, |g| {
            out(g, "Underworld Breach");
            bin(g, "Lightning Bolt")
        }),
        Row {
            find: "rhetoric",
            ..row!("rhetoric_go", "Lightning Strike", Plays, |g| {
                out(g, "Cunning Rhetoric");
                // {2}{R} here: the opponent's Thalia taxes it (CR 601.2f)
                only(g, &[("Island", 3)]);
                let c = give(g, "Lightning Strike");
                g.player_mut(P).impulse_long.push((c, 100_000));
                c
            })
        },
        Row {
            find: "flickering ward",
            ..row!("ward_go", "Flickering Ward", Plays, |g| {
                out(g, "Light-Paws, Emperor's Voice");
                let a = card(g, "Ethereal Armor");
                g.player_mut(P).library.push(a);
                out(g, "Flickering Ward");
                card(g, "Flickering Ward")
            })
        },
        row!("emblem_retrace_go", "Lightning Bolt", Plays, |g| {
            g.player_mut(P).emblems.push("wrenn6");
            bin(g, "Lightning Bolt")
        }),
        row!("photo_go", "Flash Photography", Plays, |g| {
            g.active = Some(Q);
            out(g, "Grave Titan");
            give(g, "Flash Photography")
        }),
        row!(
            "tibalt_after",
            "Divination",
            Call(
                |g, c| {
                    sim_core::impls::t6_counters::tibalt_after(g, Q, P, c)?;
                    Ok(())
                },
                false,
            ),
            |g| card(g, "Divination")
        ),
        row!("invert_go", "Invert // Invent", Plays, |g| {
            perm(g, Q, "Ornithopter");
            give(g, "Invert // Invent")
        }),
        row!("oath_played", "Warrior's Oath", Plays, |g| {
            g.player_mut(Q).life = 3;
            g.player_mut(R).life = 3;
            g.player_mut(Q).hand.clear(); // (its play-outs deal the opponents random hands of the size they hold)
            give(g, "Warrior's Oath")
        }),
        row!(
            "embrace_person",
            "Demonic Embrace",
            Call(
                |g, c| {
                    sim_core::human::cards::embrace_person(g, P, i64::from(c.0))?;
                    Ok(())
                },
                true,
            ),
            |g| bin(g, "Demonic Embrace")
        ),
        row!(
            "madness_cast",
            "Ichor Slick",
            Call(
                |g, c| {
                    sim_core::testkit::parts::madness_cast(g, P, c, 0, "B")?;
                    Ok(())
                },
                true,
            ),
            |g| {
                let c = card(g, "Ichor Slick");
                g.player_mut(P).exile.push(c);
                c
            }
        ),
        row!(
            "cast_inner",
            "Lightning Strike",
            Call(
                |g, c| {
                    sim_core::human::human::cast(g, P, c, "hand")?;
                    Ok(())
                },
                true,
            ),
            |g| give(g, "Lightning Strike")
        ),
        row!(
            "gix",
            "Gix, Yawgmoth Praetor",
            Call(
                |g, _| {
                    let m =
                        g.player(P).perms.iter().copied().find(|&m| g.perm(m).name == "Gix, Yawgmoth Praetor").unwrap();
                    let a = sim_core::human::gaps_c::abilities(g, P, m, "Gix, Yawgmoth Praetor").unwrap();
                    (a[0].act)(g, P, m)?;
                    Ok(())
                },
                true,
            ),
            |g| {
                out(g, "Gix, Yawgmoth Praetor");
                card(g, "Gix, Yawgmoth Praetor")
            }
        ),
        Row {
            deck: "garland",
            ..row!("unsummon_go", "Unsummon", Plays, |g| {
                g.active = Some(Q);
                g.monarch = Some(P);
                out(g, "Garland, Royal Kidnapper");
                for _ in 0..3 {
                    out(g, "Grave Titan");
                }
                for _ in 0..3 {
                    perm(g, Q, "Grave Titan");
                }
                g.monarch = Some(R);
                g.garland_list.clear();
                give(g, "Unsummon")
            })
        },
        Row {
            deck: "scion_retired",
            find: "scion",
            ..row!("escape", "Brain Freeze", Plays, |g| {
                out(g, "Underworld Breach");
                out(g, "Prismari, the Inspiration");
                bin(g, "Manamorphose");
                for n in ["Ponder", "Ponder", "Ponder", "Ponder", "Ponder", "Ponder"] {
                    bin(g, n);
                }
                bin(g, "Brain Freeze")
            })
        },
        Row {
            deck: "brago-azorius-blink-control",
            find: "agent",
            ..row!("get_agent", "Agent of Treachery", Plays, |g| {
                for n in ["Displacer Kitten", "Archaeomancer", "Peregrine Drake"] {
                    out(g, n);
                }
                give(g, "Ghostly Flicker");
                give(g, "Agent of Treachery")
            })
        },
        row!(
            "dualcaster_flash",
            "Dualcaster Mage",
            Call(
                |g, c| {
                    // (the person picks the spell to copy as the enters trigger resolves, so one is on the stack. No test
                    // body resolves it: one that can't be countered, and whose copy does nothing to p)
                    let spell = card(g, "Abrupt Decay");
                    let it = stack::spell_item(g, Q, spell, Ctx::default(), 3.0);
                    g.stack.push(it);
                    g.player_mut(P).mana.add(Kind::R, 3);
                    sim_core::human::urdragon::dualcaster_flash(g, P, c)?;
                    Ok(())
                },
                true,
            ),
            |g| give(g, "Dualcaster Mage")
        ),
        row!(
            "cast_with",
            "Mystic Confluence",
            Call(
                |g, c| {
                    g.player_mut(P).mana.add(Kind::U, 9);
                    sim_core::human::confluence::cast_plain(g, P, c)?;
                    Ok(())
                },
                true,
            ),
            |g| give(g, "Mystic Confluence")
        ),
        hand!("cast_removal", "Abrade"),
        hand!("cast_wipe", "All Is Dust"),
        row!("do_cast_with cascade", "Abdel Adrian, Gorion's Ward", Plays, |g| {
            out(g, "Jodah, the Unifier");
            let t = card(g, "Thalia, Guardian of Thraben");
            g.player_mut(P).library.push(t);
            give(g, "Abdel Adrian, Gorion's Ward")
        }),
        hand!("dispute", "Deadly Dispute"),
        hand!("reanimate", "Animate Dead"),
        row!("flashback_grant", "Flashback", Resolve(0), |g| card(g, "Flashback")),
        row!("resolve_inner", "Rishkar's Expertise", Resolve(0), |g| card(g, "Rishkar's Expertise")),
        gy!("ai_cast", "Rona, Sheoldred's Faithful"),
        hand!("malice_go", "Spite // Malice"),
        hand!("cast_paid", "Phantom Interference"),
        hand!("west_go", "West Coast Expansion"),
        hand!("cornucopia_cast", "Astral Cornucopia"),
        hand!("adventure_go", "Brazen Borrower // Petty Theft"),
        row!("cast_copy_at", "Garth One-Eye", Plays, |g| {
            out(g, "Garth One-Eye");
            card(g, "Garth One-Eye")
        }),
        hand!("will_go", "Yawgmoth's Will"),
        hand!("hypothesis_go", "Wild Hypothesis"),
        hand!("disintegrate_go", "Disintegrate"),
        gy!("embrace_go", "Demonic Embrace"),
        hand!("grab_go", "Grab the Prize"),
        hand!("omens_go", "Arcane Omens"),
        hand!("splatter_cast", "Splatter Technique"),
        hand!("stargaze_go", "Stargaze"),
        gy!("twinned_go", "Twinned Vision"),
        hand!("cascade", "Annoyed Altisaur"),
        row!("discover", "Caparocti Sunborn", Turns, |g| card(g, "Caparocti Sunborn")),
        hand!("madness resolve", "Ichor Slick"),
        row!("citadel_cast", "Abdel Adrian, Gorion's Ward", Plays, |g| {
            out(g, "Bolas's Citadel");
            let c = card(g, "Abdel Adrian, Gorion's Ward");
            g.player_mut(P).library.push(c);
            c
        }),
        row!("muldrotha_go", "Muldrotha, the Gravetide", Plays, |g| {
            out(g, "Muldrotha, the Gravetide");
            card(g, "Muldrotha, the Gravetide")
        }),
        row!("triad_upkeep", "Triple Triad", Turns, |g| card(g, "Triple Triad")),
        row!("witch", "Scarlet Witch, Chaotic Avenger", Turns, |g| card(g, "Scarlet Witch, Chaotic Avenger")),
        hand!("cast_mode", "Golgari Charm"),
        row!("conduit_go", "Conduit of Worlds", Plays, |g| {
            out(g, "Conduit of Worlds");
            bin(g, "Grave Titan")
        }),
        row!("gix_go", "Gix, Yawgmoth Praetor", Plays, |g| {
            out(g, "Gix, Yawgmoth Praetor");
            card(g, "Gix, Yawgmoth Praetor")
        }),
        hand!("insight_go", "Hunter's Insight"),
        hand!("mardu_go", "Mardu Charm"),
        row!("protege_cascade", "Sakashima's Protege", Turns, |g| card(g, "Sakashima's Protege")),
        row!("snoop_go", "Krenko, Mob Boss", Plays, |g| {
            out(g, "Conspicuous Snoop");
            let c = card(g, "Krenko, Mob Boss");
            g.player_mut(P).library.push(c);
            c
        }),
        // (bargain is chosen and paid as it is cast, CR 702.166a, so it is cast rather than only resolved)
        hand!("beseech", "Beseech the Mirror"),
        hand!("experiment_go free_cast", "Epic Experiment"),
        hand!("mastery_go", "Mizzix's Mastery"),
        hand!("promise_go", "Finale of Promise"),
        hand!("revelation_go", "Finale of Revelation"),
        hand!("swine_go", "Curse of the Swine"),
        Row {
            deck: "@pool",
            ..row!("pay_and_cast", "Buried Alive", Plays, |g| {
                give(g, "Reanimate");
                give(g, "Buried Alive")
            })
        },
        row!("retrace_go", "Six", Plays, |g| {
            out(g, "Six");
            card(g, "Six")
        }),
        hand!("edict_go", "Blasphemous Edict"),
        hand!("flare_go", "Flare of Malice"),
        hand!("kick_go", "Galadhrim Brigade"),
        row!("chandra_plus", "Chandra, Torch of Defiance", Plays, |g| {
            out(g, "Chandra, Torch of Defiance");
            card(g, "Chandra, Torch of Defiance")
        }),
        row!("shinobi", "Fallen Shinobi", Turns, |g| card(g, "Fallen Shinobi")),
        hand!("damn_go", "Damn"),
        hand!("intervention_go", "Heliod's Intervention"),
        row!("etali_attack", "Etali, Primal Storm", Turns, |g| card(g, "Etali, Primal Storm")),
        gy!("ignite_resolve", "Ignite the Future"),
        row!("cube_attack", "Cosmic Cube", Turns, |g| card(g, "Cosmic Cube")),
        hand!("agadeem_go", "Agadeem's Awakening // Agadeem, the Undercrypt"),
        row!("urza_top", "Urza, Lord High Artificer", Plays, |g| {
            out(g, "Urza, Lord High Artificer");
            card(g, "Urza, Lord High Artificer")
        }),
        hand!("mockingbird_go", "Mockingbird"),
        hand!("smash_go", "Shatterskull Smashing // Shatterskull, the Hammer Pass"),
        hand!("comet_go", "Comet Storm"),
        hand!("twilight_go", "White Sun's Twilight"),
        hand!("blaze_go", "Virtue of Courage // Embereth Blaze"),
        hand!("invent_go invert_go", "Invert // Invent"),
        hand!("twisted_go", "Twisted Image"),
        hand!("x_drain_go", "Debt to the Deathless"),
        // ------------------------------------------------ callers that need a board of their own
        row!("emry_go", "Sol Ring", Plays, |g| {
            out(g, "Emry, Lurker of the Loch");
            bin(g, "Sol Ring")
        }),
        hand!("warp_go", "Starbreach Whale"),
        hand!("warp_go", "Starwinder"),
        row!("west_resolve", "West Coast Expansion", Resolve(6), |g| {
            give(g, "Scarlet Spider, Kaine");
            card(g, "West Coast Expansion")
        }),
        hand!("fate_go", "Fate of the Sun-Cryst"),
        row!("genesis_go", "Planar Genesis", Plays, |g| {
            g.active = Some(Q);
            give(g, "Planar Genesis")
        }),
        hand!("unsummon_go", "Unsummon"),
        hand!("voidborn_warp", "Susurian Voidborn"),
        Row {
            deck: "noctis",
            ..row!("unmarked_go", "Unmarked Grave", Plays, |g| {
                give(g, "Liliana the Repentant");
                let w = card(g, "Wastes");
                g.player_mut(P).library.splice(0..0, std::iter::repeat_n(w, 30));
                give(g, "Unmarked Grave")
            })
        },
        Row {
            deck: "sheoldred",
            ..row!("pact_plan", "Damnable Pact", Plays, |g| {
                g.player_mut(Q).life = 8;
                give(g, "Damnable Pact")
            })
        },
        hand!("sephara_go", "Sephara, Sky's Blade"),
        hand!("footsteps_go", "Beanstalk Giant // Fertile Footsteps"),
        hand!("haliya_warp", "Haliya, Guided by Light"),
        hand!("ardent_warp", "Weftstalker Ardent"),
        Row {
            deck: "@pool",
            ..row!("entomb_go", "Entomb", Plays, |g| {
                give(g, "Reanimate");
                give(g, "Entomb")
            })
        },
        hand!("photo_go", "Flash Photography"),
        Row {
            deck: "yshtola",
            ..row!("torment_go", "Torment of Hailfire", Plays, |g| {
                lands(g, P, "Swamp", 6, false);
                g.player_mut(Q).life = 6;
                give(g, "Torment of Hailfire")
            })
        },
        row!("cave_go", "Cave-In", Plays, |g| {
            for q in [Q, R] {
                for n in ["Llanowar Elves", "Birds of Paradise", "Ornithopter", "Elvish Mystic", "Bloom Tender"] {
                    if g.db.id(n).is_some() {
                        perm(g, q, n);
                    }
                }
                token(g, q, 2);
                token(g, q, 2);
            }
            let mine: Vec<_> = g.player(P).perms.iter().copied().filter(|&m| g.is_creature(m)).collect();
            for m in mine {
                zones::leave(g, m).unwrap();
            }
            give(g, "Cave-In")
        }),
        row!("ride_go", "Wild Ride", Plays, |g| {
            let m = perm(g, P, "Grave Titan");
            g.perm_mut(m).sick = true;
            give(g, "Wild Ride")
        }),
        row!("harmonize_go", "Wild Ride", Plays, |g| {
            let m = perm(g, P, "Grave Titan");
            g.perm_mut(m).sick = true;
            bin(g, "Wild Ride")
        }),
        hand!("thief_go", "Notion Thief"),
        row!("lifestream_cast_foretold", "Lifestream's Blessing", Plays, |g| later(
            g,
            "Lifestream's Blessing",
            "foretell "
        )),
        row!("plot_free", "Freestrider Commando", Plays, |g| later(g, "Freestrider Commando", "plot ")),
        row!("plot_free", "Lock and Load", Plays, |g| {
            let c = later(g, "Lock and Load", "plot ");
            let bolt = card(g, "Lightning Bolt");
            let now = g.turn_stamp();
            g.player_mut(P).turn_casts = Some((now, vec![bolt, bolt]));
            c
        }),
        hand!("spider_go", "Spider-Man, Brooklyn Visionary"),
        row!("radical_go", "Radical Idea", Plays, |g| {
            give(g, "Grave Titan");
            give(g, "Serra Angel");
            bin(g, "Radical Idea")
        }),
        row!("mayhem_go", "Scarlet Spider, Kaine", Plays, |g| {
            let c = give(g, "Scarlet Spider, Kaine");
            zones::discard_cards(g, P, &[c]).unwrap();
            c
        }),
        row!("demon_go", "Demon of Fate's Design", Plays, |g| {
            out(g, "Demon of Fate's Design");
            give(g, "Rhystic Study")
        }),
        row!("sunforger_go", "Sunforger", Plays, |g| {
            enter(g, "Sunforger");
            let c = card(g, "Sunforger");
            let m = g.player(P).perms.iter().copied().find(|&m| g.perm(m).cd == Some(c)).unwrap();
            let angel = g.player(P).perms.iter().copied().find(|&m| g.perm(m).name == "Serra Angel").unwrap();
            g.perm_mut(m).attached = Some(angel);
            for n in ["Swords to Plowshares", "Lightning Helix"] {
                if let Some(x) = g.db.id(n) {
                    g.player_mut(P).library.push(x);
                }
            }
            c
        }),
        row!("scepter_go", "Isochron Scepter", Plays, |g| {
            give(g, "Brainstorm");
            give(g, "Counterspell");
            give(g, "Swords to Plowshares");
            enter(g, "Isochron Scepter");
            card(g, "Isochron Scepter")
        }),
        row!("rivaz_go", "Rivaz of the Claw", Plays, |g| {
            out(g, "Rivaz of the Claw");
            bin(g, "Shivan Dragon")
        }),
        row!("silas_cast", "Silas Renn, Seeker Adept", Plays, |g| {
            let c = bin(g, "The One Ring");
            out(g, "Silas Renn, Seeker Adept");
            for q in [Q, R] {
                for m in g.player(q).perms.clone() {
                    zones::leave(g, m).unwrap();
                }
            }
            combat::combat(g, P).unwrap();
            g.step = Step::Main2;
            c
        }),
        row!("rabble_play", "Rabble Rousing", Turns, |g| {
            for _ in 0..12 {
                token(g, P, 2);
            }
            card(g, "Rabble Rousing")
        }),
        row!("miracle_go", "Reforge the Soul", Plays, |g| {
            let c = card(g, "Reforge the Soul");
            g.player_mut(P).library.push(c);
            zones::draw(g, P, 1, false).unwrap();
            c
        }),
        row!("mastery_go", "Temporal Mastery", Plays, |g| {
            let c = card(g, "Temporal Mastery");
            g.player_mut(P).library.push(c);
            zones::draw(g, P, 1, false).unwrap();
            c
        }),
        row!("suspend_upkeep", "Rousing Refrain", Turns, |g| {
            let c = card(g, "Rousing Refrain");
            g.player_mut(P).exile.push(c);
            g.player_mut(P).suspended.push((c, 1));
            c
        }),
        row!("valg_go", "Valgavoth, Terror Eater", Plays, |g| {
            enter(g, "Valgavoth, Terror Eater");
            let m = g.player(Q).perms.iter().copied().find(|&m| g.perm(m).name == "Grave Titan").unwrap();
            zones::die(g, m, sim_core::sym::intern("destroy")).unwrap();
            card(g, "Grave Titan")
        }),
    ]
}

/// p foretells or plots the card now; it is p's next turn
fn later(g: &mut Game, name: &str, way: &str) -> CardId {
    let c = give(g, name);
    let o = options(g, c, "");
    let o = o.iter().find(|o| o.label.starts_with(way)).expect("the way to set the card aside");
    assert!(act::perform(g, P, o.act.as_ref().unwrap()).unwrap());
    g.round += 1;
    g.player_mut(P).turns += 1;
    for &l in &g.player(P).lands.clone() {
        g.perm_mut(l).tapped = false;
    }
    c
}

/// only these lands of p's are untapped
fn only(g: &mut Game, keep: &[(&str, usize)]) {
    let lands = g.player(P).lands.clone();
    for &l in lands.iter().chain(&g.player(P).perms.clone()) {
        g.perm_mut(l).tapped = true;
    }
    for &(name, n) in keep {
        for &l in lands.iter().filter(|&&l| g.perm(l).name == name).collect::<Vec<_>>().into_iter().take(n) {
            g.perm_mut(l).tapped = false;
        }
    }
}

/// where each card now is
fn places(g: &Game, c: CardId) -> Vec<&'static str> {
    let mut v = vec![];
    for q in &g.players {
        v.extend(q.hand.iter().filter(|&&x| x == c).map(|_| "hand"));
        v.extend(q.gy.iter().filter(|&&x| x == c).map(|_| "gy"));
        v.extend(q.exile.iter().filter(|&&x| x == c).map(|_| "exile"));
        v.extend(q.library.iter().filter(|&&x| x == c).map(|_| "library"));
        v.extend(q.cmds_in_zone().filter(|&x| x == c).map(|_| "command"));
        v.extend(
            q.perms
                .iter()
                .chain(&q.lands)
                .filter(|&&m| !g.perm(m).token && g.perm(m).cd.is_some() && g.perm(m).real_card() == c)
                .map(|_| "bf"),
        );
    }
    v
}

fn cards_in(v: &Val, out: &mut Vec<CardId>) {
    match v {
        Val::Card(c) => out.push(*c),
        Val::List(xs) => xs.iter().for_each(|x| cards_in(x, out)),
        _ => {}
    }
}

/// every physical card of the game, counted. A split card's or adventure's half is that card; a commander in the
/// command zone is counted once
fn census(g: &Game) -> BTreeMap<String, i32> {
    let mut all = vec![];
    for q in &g.players {
        all.extend(q.library.iter().chain(&q.hand).chain(&q.gy).chain(&q.exile).copied());
        all.extend(q.cmds_in_zone());
        all.extend(q.suspended.iter().map(|x| x.0).filter(|c| !q.exile.contains(c)));
        for &m in q.perms.iter().chain(&q.lands) {
            let x = g.perm(m);
            if !x.token && x.cd.is_some() {
                all.push(x.real_card());
            }
            for k in [DataKey::Hidden, DataKey::Bestow] {
                if let Some(v) = x.data.get(k) {
                    cards_in(v, &mut all);
                }
            }
        }
    }
    let mut n = BTreeMap::new();
    for c in all {
        *n.entry(g.db.get(c).name.to_string()).or_insert(0) += 1;
    }
    n
}

fn diff(a: &BTreeMap<String, i32>, b: &BTreeMap<String, i32>) -> Vec<String> {
    let mut out = vec![];
    for k in a.keys().chain(b.keys()).collect::<std::collections::BTreeSet<_>>() {
        let (x, y) = (a.get(k).copied().unwrap_or(0), b.get(k).copied().unwrap_or(0));
        if x != y {
            out.push(format!("{k} {x}->{y}"));
        }
    }
    out
}

/// the spells p was countered in, and where each should be
fn counter_places(g: &Game, k: &str, what: &str, from_gy: bool) -> Vec<String> {
    let mut bad = vec![];
    let log = g.log.clone().unwrap_or_default();
    for line in &log {
        let Some(rest) = line.trim().split_once(" counters ").map(|x| x.1) else { continue };
        let Some(name) = rest.strip_suffix(&format!(" with {k}")) else { continue };
        let Some(c) = g.db.id(name) else { continue };
        if log.iter().any(|l| l.contains(&format!("casts a copy of {name}"))) {
            continue;
        }
        let want = match k {
            "Counterspell" => "gy",
            "Force of Negation" | "Dissipate" => "exile",
            "Memory Lapse" => "library",
            _ => "hand",
        };
        let at = places(g, c);
        // (a flashback cast is exiled whatever countered it; a cycled madness card a Lapse put on top is drawn again)
        let flashback = from_gy || what.contains("[flashback_grant]");
        let redrawn = want == "library" && g.player(P).drawn_cards.contains(&c);
        let ok = at.contains(&want) || at.contains(&"command") || (flashback && at.contains(&"exile")) || redrawn;
        if !ok && !at.is_empty() {
            bad.push(format!("COUNTERED {what}: {name} is in {at:?}, not {want}"));
        }
    }
    bad
}

fn untapped(g: &Game) -> usize {
    g.player(P).lands.iter().chain(&g.player(P).perms).filter(|&&m| !g.perm(m).tapped).count()
}

#[allow(clippy::too_many_arguments)]
fn check(
    plays: bool,
    h: &Game,
    before: &BTreeMap<String, i32>,
    held: &[CardId],
    cast0: usize,
    spells: u32,
    cond: Cond,
    what: &str,
    from_gy: bool,
) -> Vec<String> {
    let mut found = vec![];
    let dv = diff(before, &census(h));
    if !dv.is_empty() && h.players.iter().all(|x| x.alive) && !h.over {
        found.push(format!("CARDS {what}: {dv:?}"));
    }
    let cast: Vec<CardId> = h.player(P).cast_names.iter().skip(cast0).copied().collect();
    match cond {
        Cond::Silence if h.player(P).spells_this_turn > spells => found.push(format!("CAST-LOCKED {what}")),
        // (a card drawn since is a card cast from the hand)
        Cond::Drannith if cast.iter().any(|x| !held.contains(x) && !h.player(P).drawn_cards.contains(x)) => found.push(
            format!("DRANNITH {what} {:?}", cast.iter().map(|&c| h.db.get(c).name.to_string()).collect::<Vec<_>>()),
        ),
        // (Demonic Embrace's own 3 life is the person's choice: the last life may be paid, CR 119.4)
        Cond::Fatal
            if plays
                && !what.contains("[embrace_person]")
                && !h.player(P).alive
                && h.winner != Some(P)
                && h.player(P).life <= 0 =>
        {
            found.push(format!("DIED {what}"))
        }
        Cond::Counter(k) => found.extend(counter_places(h, k, what, from_gy)),
        _ => {}
    }
    found
}

#[test]
fn every_caller_of_cast_card_leaves_each_card_in_one_zone_and_pays_nothing_it_does_not_cast() {
    let homes = homes();
    let mut bad: Vec<String> = vec![];
    for r in rows() {
        let key = match r.deck {
            "" => homes.get(r.card).cloned().unwrap_or_else(|| "yshtola".into()),
            "@pool" => pool_home(r.card),
            k => k.to_string(),
        };
        let mut reached = false;
        for cond in CONDS {
            let mut g = base(&key);
            let what = format!("[{}] {} {cond:?}", r.callers, r.card);
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let mut found = vec![];
                let mut reached = false;
                match r.how {
                    How::Plays => {
                        let c = (r.setup)(&mut g);
                        apply(&mut g, cond);
                        let n = options(&mut g, c, r.find).len();
                        for k in 0..n {
                            let mut h = g.clone();
                            if let Cond::Counter(x) = cond {
                                h.humans.add(Q, Arc::new(Answers(card(&h, x), AtomicBool::new(false))));
                            }
                            let opts = options(&mut h, c, r.find);
                            let Some(o) = opts.get(k) else { continue };
                            let a = o.act.clone().unwrap();
                            let before = census(&h);
                            let (mana, spells, life0) = (untapped(&h), h.player(P).spells_this_turn, h.player(P).life);
                            let held = h.player(P).hand.clone();
                            let cast0 = h.player(P).cast_names.len();
                            let from_gy = h.player(P).gy.contains(&c);
                            if act::perform(&mut h, P, &a).is_err() {
                                continue;
                            }
                            let _ = life::check_state(&mut h);
                            let what = format!("{what} [{}]", o.label);
                            reached |= h.player(P).spells_this_turn > spells;
                            found.extend(check(true, &h, &before, &held, cast0, spells, cond, &what, from_gy));
                            let ability =
                                matches!(a, Action::Ability { .. } | Action::Dsl { .. } | Action::Loyalty { .. })
                                    || o.label.starts_with("foretell ")
                                    || o.label.starts_with("plot ");
                            if !ability
                                && h.player(P).spells_this_turn == spells
                                && census(&h) == before
                                && h.player(P).hand == held
                                && (untapped(&h) < mana || h.player(P).life < life0)
                            {
                                found.push(format!(
                                    "PAID {what}: {} mana, {} life",
                                    mana - untapped(&h),
                                    life0 - h.player(P).life
                                ));
                            }
                        }
                    }
                    How::Call(f, human) => {
                        let c = (r.setup)(&mut g);
                        apply(&mut g, cond);
                        if let Cond::Counter(x) = cond {
                            g.humans.add(Q, Arc::new(Answers(card(&g, x), AtomicBool::new(false))));
                        }
                        if human {
                            let none = card(&g, "Wastes");
                            g.humans.add(P, Arc::new(Answers(none, AtomicBool::new(false))));
                        }
                        if human {
                            for c in ['W', 'U', 'B', 'R', 'G', 'C'] {
                                g.player_mut(P).pool.add(c, 9);
                            }
                        }
                        let before = census(&g);
                        let (mana, spells, life0) = (untapped(&g), g.player(P).spells_this_turn, g.player(P).life);
                        let held = g.player(P).hand.clone();
                        let cast0 = g.player(P).cast_names.len();
                        let from_gy = g.player(P).gy.contains(&c);
                        let _ = f(&mut g, c);
                        let _ = life::check_state(&mut g);
                        reached |= g.player(P).spells_this_turn > spells;
                        found.extend(check(true, &g, &before, &held, cast0, spells, cond, &what, from_gy));
                        if g.player(P).spells_this_turn == spells
                            && census(&g) == before
                            && g.player(P).hand == held
                            && (untapped(&g) < mana || g.player(P).life < life0)
                        {
                            found.push(format!(
                                "PAID {what}: {} mana, {} life",
                                mana - untapped(&g),
                                life0 - g.player(P).life
                            ));
                        }
                    }
                    How::Turns => {
                        let c = (r.setup)(&mut g);
                        g.player_mut(P).hand.push(c);
                        apply(&mut g, cond);
                        g.entered.clear(); // nothing for a Protege to copy: a copy drops the card (not a cast, reported)
                        if let Cond::Counter(x) = cond {
                            g.humans.add(Q, Arc::new(Answers(card(&g, x), AtomicBool::new(false))));
                        }
                        let before = census(&g);
                        let spells = g.player(P).spells_this_turn;
                        let held = g.player(P).hand.clone();
                        let cast0 = g.player(P).cast_names.len();
                        let i = g.player(P).hand.iter().position(|&x| x == c);
                        let run: sim_core::flow::Res = (|| {
                            if let Some(i) = i
                                && !g.db.get(c).sorcery
                                && !g.db.get(c).instant
                            {
                                g.player_mut(P).hand.remove(i);
                                zones::enter(
                                    &mut g,
                                    P,
                                    c,
                                    zones::Enter { sick: false, was_cast: true, ..Default::default() },
                                )?;
                            }
                            life::check_state(&mut g)?;
                            for _ in 0..2 {
                                turn::step_start(&mut g, P)?;
                                combat::combat(&mut g, P)?;
                                turn::end_step(&mut g, P)?;
                            }
                            life::check_state(&mut g)
                        })();
                        let _ = run;
                        reached |= g.player(P).cast_names.len() > cast0;
                        // (turns pass: the Silence of the first turn is over, the draws and lands are played)
                        let cond = if cond == Cond::Silence { Cond::Free } else { cond };
                        found.extend(check(false, &g, &before, &held, cast0, spells, cond, &what, false));
                    }
                    How::Resolve(x) => {
                        let c = (r.setup)(&mut g);
                        apply(&mut g, cond);
                        if let Cond::Counter(x) = cond {
                            g.humans.add(Q, Arc::new(Answers(card(&g, x), AtomicBool::new(false))));
                        }
                        let mut before = census(&g);
                        *before.entry(g.db.get(c).name.to_string()).or_insert(0) += 1; // (it is on the stack)
                        let spells = g.player(P).spells_this_turn;
                        let held = g.player(P).hand.clone();
                        let cast0 = g.player(P).cast_names.len();
                        let _ = cast::resolve(&mut g, P, c, &Ctx { x, ..Ctx::default() }, "hand");
                        let _ = life::check_state(&mut g);
                        reached |= g.player(P).spells_this_turn > spells;
                        found.extend(check(false, &g, &before, &held, cast0, spells, cond, &what, false));
                    }
                }
                (found, reached)
            }));
            match res {
                Ok((f, ok)) => {
                    reached |= ok && cond == Cond::Free;
                    bad.extend(f);
                }
                Err(_) => bad.push(format!("PANIC {what}")),
            }
        }
        if !reached {
            let mut g = base(&key);
            let c = (r.setup)(&mut g);
            let labels: Vec<String> = options(&mut g, c, r.find).iter().map(|o| o.label.clone()).collect();
            let all: Vec<String> =
                brain::main_options(&mut g, P, false).unwrap().iter().map(|o| o.label.clone()).collect();
            bad.push(format!("NOT-REACHED [{}] {} mine={labels:?} all={all:?}", r.callers, r.card));
        }
    }
    assert!(bad.is_empty(), "{} findings:\n{}", bad.len(), bad.join("\n"));
}

/// Sakashima's Protege's cascade put back only the revealed cards whose names lay nowhere else: a basic land with a
/// copy in the graveyard left the game with every cascade that revealed it
#[test]
fn a_cascade_puts_every_revealed_card_back() {
    let mut g = base("cloud");
    let (island, spell) = (card(&g, "Island"), card(&g, "Divination"));
    g.player_mut(P).library = vec![spell, island, island];
    g.player_mut(P).gy = vec![island];
    g.entered.clear();
    let c = card(&g, "Sakashima's Protege");
    zones::enter(&mut g, P, c, zones::Enter { sick: false, was_cast: true, ..Default::default() }).unwrap();
    life::check_state(&mut g).unwrap();
    assert_eq!(g.player(P).library.iter().filter(|&&x| x == island).count(), 2, "{:?}", g.log);
    assert_eq!(g.player(P).gy, vec![island, spell]);
}

/// a person with Tishana's Tidebinder who flashes it in while something is on the stack, once, and counters it
struct Tidebinder(CardId, AtomicBool);

impl Human for Tidebinder {
    fn ask(&self, g: &Game, seat: PlayerId, r: Request) -> Answer {
        if r.kind == "priority" {
            let held = g.player(seat).hand.iter().position(|&x| x == self.0);
            let now = r.data["stack"].as_array().is_some_and(|s| !s.is_empty());
            if let Some(i) = held.filter(|_| now && !self.1.swap(true, Ordering::SeqCst)) {
                return Answer::Action(serde_json::json!({"do": "cast", "card": i}));
            }
            return Answer::Action(serde_json::json!({"do": "pass"}));
        }
        if r.choices.is_empty() {
            return Answer::Yes;
        }
        Answer::Pick(0)
    }
    fn tell(&self, _: PlayerId, _: &'static str, _: &str) {}
}

/// Mosswort Bridge's and Windbrisk Heights' abilities countered: the card stays hidden (the ability, not the card, was
/// countered; the card was dropped from the game)
#[test]
fn a_countered_hideaway_ability_leaves_the_card_hidden() {
    for (land, lit) in [("Mosswort Bridge", "Grave Titan"), ("Windbrisk Heights", "Serra Angel")] {
        let mut g = base("cloud");
        let l = lands(&mut g, P, land, 1, false)[0];
        let c = card(&g, "Lightning Strike");
        g.perm_mut(l).data.set(DataKey::Hidden, Val::Card(c));
        for _ in 0..3 {
            perm(&mut g, P, lit);
        }
        g.player_mut(P).atk_count = (Some(g.turn_stamp()), 3);
        let tide = hand(&mut g, Q, &["Tishana's Tidebinder"])[0];
        g.player_mut(Q).mana.add(Kind::U, 8);
        g.humans.add(Q, Arc::new(Tidebinder(tide, AtomicBool::new(false))));
        let before = census(&g);
        let opts = options(&mut g, c, &land.split(' ').next().unwrap().to_lowercase());
        let o = opts.first().unwrap_or_else(|| panic!("{land}: not offered"));
        act::perform(&mut g, P, o.act.as_ref().unwrap()).unwrap();
        let log = g.log.as_ref().unwrap().join("\n");
        assert!(log.contains("Tidebinder counters"), "{land}: {log}");
        assert_eq!(census(&g), before, "{land}: {log}");
        assert!(g.perm(l).data.get(DataKey::Hidden).is_some(), "{land}: {log}");
    }
}

/// the AI turns down every optional draw that would take the card its next draw step needs (a compiled "you may draw",
/// a card-code one, Sylvan Library), and takes it where the step is skipped and an empty library loses nothing
#[test]
fn the_ai_leaves_the_card_its_next_draw_needs() {
    for (necro, left) in [(false, 1), (true, 0)] {
        let mut g = base("cloud");
        if necro {
            perm(&mut g, P, "Necropotence");
        }
        perm(&mut g, P, "Verduran Enchantress");
        g.player_mut(P).library.truncate(1);
        g.player_mut(P).hand.clear();
        let c = hand(&mut g, P, &["Rhystic Study"])[0];
        cast::cast_card(&mut g, P, c, "hand", Ctx::default()).unwrap();
        assert_eq!(g.player(P).library.len(), left, "Verduran Enchantress, necro {necro}: {:?}", g.log);
    }
    // Sylvan Library draws two before it puts two back or pays for them: one is left for the next draw step
    let mut g = base("cloud");
    perm(&mut g, P, "Sylvan Library");
    g.player_mut(P).library.truncate(3);
    turn::step_start(&mut g, P).unwrap();
    life::check_state(&mut g).unwrap();
    assert!(g.player(P).alive && g.player(P).library.len() >= 1, "{:?}", g.log);
}

/// extra turns change nothing about the next draw step's card, and each delayed draw adds one
#[test]
fn the_reserve_counts_delayed_draws_once_and_extra_turns_not_at_all() {
    let mut g = base("cloud");
    assert_eq!(guards::library_reserve(&g, P), 1);
    g.extra_turns.push((P, false));
    assert_eq!(guards::library_reserve(&g, P), 1);
    g.player_mut(P).delayed_draws = 2;
    assert_eq!(guards::library_reserve(&g, P), 3);
}

/// a reanimated Uro did not escape: it is sacrificed as it enters
#[test]
fn a_reanimated_uro_is_sacrificed() {
    let mut g = base("cloud");
    let c = card(&g, "Uro, Titan of Nature's Wrath");
    zones::enter(&mut g, P, c, zones::Enter::default()).unwrap();
    life::check_state(&mut g).unwrap();
    assert!(g.player(P).perms.iter().all(|&m| g.perm(m).cd != Some(c)), "{:?}", g.log);
    assert!(g.player(P).gy.contains(&c), "{:?}", g.log);
}

// ------------------------------------------------------------------ what a removal spell's text lets it target

/// P's main phase with every colour, and nothing on the battlefield but what is put there
fn clear() -> Game {
    let mut g = table(&["cloud", "yshtola", "cloud"]);
    g.active = Some(P);
    g.step = Step::Main1;
    g.round = 6;
    for q in [P, Q, R] {
        g.player_mut(q).hand.clear();
    }
    for l in ["Plains", "Island", "Swamp", "Mountain", "Forest", "Wastes"] {
        lands(&mut g, P, l, 4, false);
    }
    g
}

fn untapped_of_p(g: &Game) -> usize {
    g.player(P).lands.iter().filter(|&&l| !g.perm(l).tapped).count()
}

/// four of each colour (and colourless) in p's pool, for a person casting by hand
fn float(g: &mut Game, p: PlayerId) {
    for k in [Kind::W, Kind::U, Kind::B, Kind::R, Kind::G, Kind::C] {
        g.player_mut(p).mana.add(k, 4);
    }
}

/// a question P was asked, with its choices
type Asked = (String, Vec<String>);

/// P answers each question with the first choice holding the next of `picks`; every question is kept
struct Picks(std::sync::Mutex<(Vec<&'static str>, Vec<Asked>)>);
impl Human for Picks {
    fn ask(&self, _: &Game, _: PlayerId, r: Request) -> Answer {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do": "pass"}));
        }
        let mut s = self.0.lock().unwrap();
        let choices: Vec<String> = r.choices.iter().map(|c| c.to_string()).collect();
        s.1.push((r.prompt.to_string(), choices.clone()));
        if choices.is_empty() {
            return Answer::Yes;
        }
        let want = if s.0.is_empty() { "" } else { s.0.remove(0) };
        Answer::Pick(choices.iter().position(|c| c.contains(want)).unwrap_or(0))
    }
    fn tell(&self, _: PlayerId, _: &'static str, _: &str) {}
}

/// P casts `spell` by hand, answering with `picks`; the questions asked
fn by_hand(g: &mut Game, spell: &str, picks: &[&'static str]) -> Vec<Asked> {
    let c = hand(g, P, &[spell])[0];
    let h = Arc::new(Picks(std::sync::Mutex::new((picks.to_vec(), vec![]))));
    g.humans.add(P, h.clone());
    float(g, P);
    let said = sim_core::human::human::cast(g, P, c, "hand").unwrap();
    assert_eq!(said, None, "{spell}");
    life::check_state(g).unwrap();
    h.0.lock().unwrap().1.clone()
}

#[test]
fn a_person_chooses_the_mode_and_then_a_target_of_that_mode() {
    for (mode, gone, kept) in
        [("destroy", "Sol Ring", "Grave Titan"), ("damage", "Thalia, Guardian of Thraben", "Sol Ring")]
    {
        let mut g = clear();
        let a = perm(&mut g, Q, gone);
        let b = perm(&mut g, Q, kept);
        let asked = by_hand(&mut g, "Rip Apart", &[mode, gone]);
        assert!(asked[0].0.contains("choose a mode"), "{asked:?}");
        assert!(asked[1].1.iter().all(|x| !x.contains(kept)), "{asked:?}");
        assert_eq!(asked.len(), 2, "asked once: {asked:?}");
        assert!(!g.perm(a).on_bf && g.perm(b).on_bf, "{mode}");
    }
    // Abrade has no compiled modes: its artifact is a target like any other
    let mut g = clear();
    let ring = perm(&mut g, Q, "Sol Ring");
    by_hand(&mut g, "Abrade", &["Sol Ring"]);
    assert!(!g.perm(ring).on_bf, "Abrade destroys the artifact");
}

#[test]
fn the_ai_takes_the_mode_that_reaches_the_target_it_aimed_at() {
    for (spell, at) in [("Destroy Evil", "Rhystic Study"), ("Rip Apart", "Sol Ring"), ("Rip Apart", "Grave Titan")] {
        let mut g = clear();
        let m = perm(&mut g, Q, at);
        let c = hand(&mut g, P, &[spell])[0];
        let cast = brain::cast_removal(&mut g, P, c, &[m], 0, None).unwrap();
        life::check_state(&mut g).unwrap();
        // (3 damage does not kill the Titan: the destroy mode takes no creature, so it is dealt the damage)
        assert!(cast && (!g.perm(m).on_bf) == (at != "Grave Titan"), "{spell} at {at}");
    }
}

#[test]
fn a_removal_spell_pays_the_x_its_target_asks() {
    for (spell, at, paid) in [
        ("Disembowel", "Grave Titan", 7),
        ("Disembowel", "Sol Ring", 0),
        ("March of Otherworldly Light", "Sol Ring", 2),
        ("March of Otherworldly Light", "Phyrexian Arena", 4),
        ("Prismatic Ending", "Sol Ring", 1),
        ("Prismatic Ending", "Phyrexian Arena", 3),
    ] {
        let mut g = clear();
        let m = perm(&mut g, Q, at);
        let c = hand(&mut g, P, &[spell])[0];
        let aimable = sim_core::engine::removal::legal_targets(
            &g,
            P,
            g.db.get(c).tags.str(sim_core::tag::Tag::Rem).unwrap(),
            g.db.get(c).tags.str(sim_core::tag::Tag::Tgt).unwrap_or("c"),
            false,
            Some(c),
        )
        .contains(&m);
        assert_eq!(aimable, paid > 0, "{spell} at {at}");
        if paid == 0 {
            continue; // (an artifact is no target of Disembowel's)
        }
        let before = untapped_of_p(&g);
        assert!(brain::cast_removal(&mut g, P, c, &[m], 0, None).unwrap(), "{spell} at {at}");
        assert!(!g.perm(m).on_bf, "{spell} at {at}");
        assert_eq!(before - untapped_of_p(&g), paid, "{spell} at {at}: mana paid");
        // and a person, asked only for the target (X is what it asks), pays the same
        let mut g = clear();
        let m = perm(&mut g, Q, at);
        let asked = by_hand(&mut g, spell, &[at]);
        assert_eq!(asked.len(), 1, "{spell} at {at}: {asked:?}");
        assert!(!g.perm(m).on_bf, "{spell} at {at} by hand");
        let left = g.player(P).pool.total() + g.player(P).mana.total();
        assert_eq!(24 - left as usize, paid, "{spell} at {at} by hand: mana paid");
    }
    // converge: with Plains only, no second colour is spent
    let mut g = table(&["cloud", "yshtola", "cloud"]);
    lands(&mut g, P, "Plains", 8, false);
    let m = perm(&mut g, Q, "Phyrexian Arena");
    let c = hand(&mut g, P, &["Prismatic Ending"])[0];
    assert!(!sim_core::engine::removal::legal_targets(&g, P, "exile", "nl", false, Some(c)).contains(&m));
}

#[test]
fn a_blocked_or_blocking_creature_is_a_target_of_the_cards_that_say_so() {
    let mut g = clear();
    let attacker = perm(&mut g, P, "Serra Angel");
    let blocker = perm(&mut g, Q, "Grave Titan");
    let idle = perm(&mut g, Q, "Thalia, Guardian of Thraben");
    (g.in_combat, g.blocking, g.block_pairs) = (vec![attacker], vec![blocker], vec![(attacker, blocker)]);
    for (spell, want) in [("Smite", [true, false, false]), ("Divine Verdict", [true, true, false])] {
        let c = g.db.id(spell).unwrap();
        let got = [attacker, blocker, idle].map(|m| sim_core::human::legal::perm_allowed(&g, P, c, m));
        assert_eq!(got, want, "{spell}");
    }
}

#[test]
fn a_person_casting_a_burn_spell_is_asked_for_its_target_once() {
    let mut g = clear();
    let elves = perm(&mut g, Q, "Llanowar Elves");
    let titan = perm(&mut g, Q, "Grave Titan");
    let asked = by_hand(&mut g, "Lightning Strike", &["Llanowar Elves"]);
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!(!g.perm(elves).on_bf, "{asked:?}");
    assert!(g.perm(titan).on_bf);
}

#[test]
fn reprieve_returns_a_spell_and_draws_a_card() {
    let mut g = clear();
    g.active = Some(Q);
    lands(&mut g, Q, "Island", 6, false);
    for _ in 0..3 {
        let c = g.db.id("Wastes").unwrap();
        g.player_mut(P).library.push(c);
    }
    let held = hand(&mut g, P, &["Reprieve"])[0];
    let spell = hand(&mut g, Q, &["Divination"])[0];
    g.humans.add(P, Arc::new(Answers(held, AtomicBool::new(false))));
    float(&mut g, P);
    let before = g.player(P).library.len();
    cast::cast_card(&mut g, Q, spell, "hand", Ctx::default()).unwrap();
    assert!(g.player(Q).hand.contains(&spell), "Divination went back to its owner's hand");
    assert!(g.player(P).gy.contains(&held), "Reprieve resolved");
    assert_eq!(g.player(P).library.len(), before - 1, "and drew a card");
}

#[test]
fn lava_axe_hits_a_player_or_a_planeswalker_and_no_creature() {
    let mut g = clear();
    let angel = perm(&mut g, Q, "Serra Angel");
    let jace = perm(&mut g, Q, "Jace, the Mind Sculptor");
    let c = g.db.id("Lava Axe").unwrap();
    assert!(!sim_core::human::legal::perm_allowed(&g, P, c, angel));
    assert!(sim_core::human::legal::perm_allowed(&g, P, c, jace));
    let life = g.player(Q).life;
    let asked = by_hand(&mut g, "Lava Axe", &["Y'shtola (player"]);
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!(g.player(Q).life + g.player(R).life, life * 2 - 5, "{asked:?}");
}

/// The sweep: every removal spell of the data may be aimed, by the AI and a person, at each kind of permanent its
/// text says it destroys, exiles, returns or damages. Lands (no removal reaches them: they are kept apart) and spells
/// (the response window) are left out
#[test]
fn every_removal_may_aim_at_each_kind_of_permanent_its_text_names() {
    let data = |f: &str| -> serde_json::Value {
        let text = std::fs::read_to_string(format!("{}/../../../data/{f}", env!("CARGO_MANIFEST_DIR"))).unwrap();
        serde_json::from_str(&text).unwrap()
    };
    let (cards, cache) = (data("cards.json"), data("scryfall_cache.json"));
    let kinds: [(&str, &[&str]); 4] = [
        (
            "creature",
            &[
                "Grave Titan",
                "Thalia, Guardian of Thraben",
                "Serra Angel",
                "Llanowar Elves",
                "Man-o'-War",
                "Wall of Omens",
            ],
        ),
        ("artifact", &["Sol Ring", "The One Ring", "Thought Monitor"]),
        ("enchantment", &["Rhystic Study", "Smothering Tithe"]),
        ("planeswalker", &["Jace, the Mind Sculptor"]),
    ];
    let mut wrong = std::collections::BTreeSet::new();
    let mut seen = 0;
    for card in cards["cards"].as_array().unwrap() {
        let name = card["name"].as_str().unwrap();
        let Some(rem) = card["tags"]["rem"].as_str() else { continue };
        let types = card["types"].as_str().unwrap_or("");
        if !types.contains(['I', 'S']) {
            continue; // (an enters ability is the card's own code, not a spell's target)
        }
        let rec = &cache[name.to_lowercase()];
        let mut text = rec["oracle_text"].as_str().unwrap_or("").to_string();
        for f in rec["card_faces"].as_array().into_iter().flatten() {
            text.push('\n');
            text.push_str(f["oracle_text"].as_str().unwrap_or(""));
        }
        let text = text.to_lowercase();
        seen += 1;
        for (kind, reps) in kinds {
            let named = text.split(['.', '\n', '•']).any(|s| {
                let Some((verb, what)) = s.split_once("target ") else { return false };
                let acts = ["destroy", "exile", "return", "damage", "owner of", "put"];
                // the words of the target itself, up to what is said about it
                let end = what.find(" with ").or_else(|| what.find(" you ")).or_else(|| what.find(" to "));
                let what = &what[..end.unwrap_or(what.len())];
                // ("any target": a creature or a planeswalker, not every permanent)
                let any = (what.starts_with("any") || s.contains("any target"))
                    && matches!(kind, "creature" | "planeswalker");
                let permanent = what.contains("permanent") && kind != "planeswalker";
                acts.iter().any(|a| verb.contains(a))
                    && (any || permanent || what.split([',', ' ']).any(|w| w == kind || w == format!("{kind}s")))
            }) || matches!(kind, "creature" | "planeswalker") && text.contains("any target");
            if !named {
                continue;
            }
            let mut g = clear();
            let perms: Vec<_> = reps.iter().map(|n| perm(&mut g, Q, n)).collect();
            // (one of them tapped: Methods of the Mighty)
            g.perm_mut(perms[0]).tapped = true;
            (g.in_combat, g.blocking) = (perms.clone(), perms.clone());
            g.block_pairs = perms.iter().map(|&m| (m, m)).collect();
            for _ in 0..8 {
                let w = g.db.id("Wastes").unwrap();
                g.player_mut(P).hand.push(w);
            }
            let c = hand(&mut g, P, &[name])[0];
            let d = g.db.get(c);
            let tgt = d.tags.str(sim_core::tag::Tag::Tgt).unwrap_or("c");
            let ai = sim_core::engine::removal::legal_targets(&g, P, rem, tgt, false, Some(c));
            // (a mode that deals damage to any target asks for it as it resolves)
            if card["dsl"].to_string().contains("any_target")
                && sim_core::engine::removal::spell_modes(d).is_some()
                && matches!(kind, "creature" | "planeswalker")
            {
                continue;
            }
            let person = perms.iter().any(|&m| sim_core::human::legal::perm_allowed(&g, P, c, m));
            if !person {
                wrong.insert(format!("{name}: a person may not aim at any {kind}"));
            }
            // (a shrink or damage removal is aimed by the AI only at what it kills)
            if !perms.iter().any(|m| ai.contains(m)) && !(rem.starts_with("dmg") || rem.starts_with("shrink")) {
                wrong.insert(format!("{name}: the AI may not aim at any {kind}"));
            }
        }
    }
    assert!(seen > 100, "{seen} removal spells read");
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Staff of Domination's loop keeps three cards back only while an empty library would lose the game
#[test]
fn the_staff_loop_keeps_its_margin_only_while_an_empty_library_loses() {
    for (maniac, left) in [(false, sim_core::impls::karn_engines::SAFE_LIBRARY), (true, 0)] {
        let mut g = base("jin_gitaxias_retired");
        if maniac {
            perm(&mut g, P, "Laboratory Maniac");
        }
        let c = card(&g, "Wastes");
        g.player_mut(P).library = vec![c; 8];
        sim_core::impls::karn_engines::staff_draw_down(&mut g, P).unwrap();
        assert_eq!(g.player(P).library.len(), left, "maniac {maniac}");
    }
}

/// an ability that takes from your own library: a person may always, the AI leaves what its next draws need
#[test]
fn thrasios_leaves_the_ai_its_next_draw_and_a_person_any_card() {
    for (person, takes) in [(false, false), (true, true)] {
        let mut g = base("cloud");
        out(&mut g, "Thrasios, Triton Hero");
        let w = card(&g, "Wastes");
        g.player_mut(P).library = vec![w];
        if person {
            g.humans.add(P, Arc::new(Picks(std::sync::Mutex::new((vec![], vec![])))));
        }
        float(&mut g, P);
        let c = card(&g, "Thrasios, Triton Hero");
        let opts = options(&mut g, c, "thrasios");
        assert_eq!(opts.is_empty(), !takes, "person {person}: {:?}", opts.iter().map(|o| &o.label).collect::<Vec<_>>());
        if let Some(a) = opts.first().and_then(|o| o.act.as_ref()) {
            assert!(act::perform(&mut g, P, a).unwrap());
            assert!(g.player(P).library.is_empty(), "{:?}", g.log);
        }
    }
}

/// a margin of play is kept only where an empty library loses: not with a Laboratory Maniac, nor with the draw step
/// skipped, nor by a person
#[test]
fn a_margin_of_play_is_kept_only_while_there_is_a_draw_to_keep_cards_for() {
    for (with, kept) in [(None, true), (Some("Laboratory Maniac"), false), (Some("Necropotence"), false)] {
        let mut g = base("cloud");
        if let Some(c) = with {
            perm(&mut g, P, c);
        }
        g.player_mut(P).library.truncate(5);
        assert!(guards::may_draw(&g, P, 1), "{with:?}: the card itself may be taken");
        assert_eq!(guards::may_draw_keeping(&g, P, 1, 8), !kept, "{with:?}");
        assert!(guards::may_draw_keeping(&g, P, 1, 5), "{with:?}: at the margin");
        g.humans.add(P, Arc::new(Picks(std::sync::Mutex::new((vec![], vec![])))));
        assert!(guards::may_draw_keeping(&g, P, 1, 8), "{with:?}: a person decides");
    }
}

/// the board is past the search's limit: the next draw step's card is still kept
#[test]
fn a_large_board_does_not_make_the_ai_forget_its_next_draw() {
    let mut g = base("cloud");
    let limit = g.settings.search.board_limit;
    token(&mut g, Q, 1);
    for _ in 0..=limit {
        token(&mut g, P, 1);
    }
    g.board_cap = Some(limit);
    g.player_mut(P).library.truncate(5);
    assert_eq!(guards::library_reserve(&g, P), 1);
}
