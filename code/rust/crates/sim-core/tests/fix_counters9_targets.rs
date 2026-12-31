//! Card code's spells with several targets or modes (the last open part of the ninth round's item 2): targets and
//! modes are chosen as the spell is cast (CR 601.2b-c), kept on the item, open to redirects, and checked again as it
//! resolves: the illegal ones are left out and the spell does nothing only when all are illegal (608.2b). Each case is
//! run for the AI and for a person, with an opponent who answers it: Beast Within on a target (Strip Mine on a land),
//! or Deflecting Swat.
mod play_common;

use play_common::*;
use sim_core::engine::{cast, stack};
use sim_core::human::{Target, legal};
use sim_core::state::{Ctx, Step};
use sim_core::sym::intern;
use std::sync::{Arc, Mutex};

type Eye = Box<dyn FnMut(&Game, &Request) -> Answer + Send>;
type Picks = Vec<(Option<PermId>, Option<PlayerId>)>;

/// a person who sees the game with each question
struct Watch(Mutex<Eye>);

impl Human for Watch {
    fn ask(&self, g: &Game, _: PlayerId, r: Request) -> Answer {
        (self.0.lock().unwrap())(g, &r)
    }
    fn tell(&self, _: PlayerId, _: &'static str, _: &str) {}
    fn autopass(&self) -> Option<&'static str> {
        Some("all")
    }
}

fn watch(g: &mut Game, p: PlayerId, f: impl FnMut(&Game, &Request) -> Answer + Send + 'static) {
    g.humans.add(p, Arc::new(Watch(Mutex::new(Box::new(f)))));
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Fx {
    /// the permanent left the battlefield (destroyed, exiled, bounced or blinked)
    Gone,
    Tapped,
    /// +1/+0
    Pumped,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Who {
    Ai,
    Person,
}

struct Case {
    card: &'static str,
    /// X, kicks and the field the AI's mode is named by, as its own card code casts it
    ai: fn() -> Ctx,
    /// P1's (the caster's), P0's (who answers) and P2's permanents; names are not repeated
    mine: &'static [&'static str],
    theirs: &'static [&'static str],
    others: &'static [&'static str],
    /// a person's answers, each the text of the choice it takes
    wants: &'static [&'static str],
    /// the targets it is cast at
    targets: &'static [&'static str],
    /// those that show the effect, and how
    hits: &'static [&'static str],
    fx: Fx,
    /// with this target gone first, these still show the effect
    without: Option<(&'static str, &'static [&'static str])>,
    /// Deflecting Swat changes this target to that permanent, which then shows the effect (or, for a biter, does the
    /// biting)
    swat: Option<(&'static str, &'static str, &'static [&'static str])>,
    /// the AI never casts it this way (Mystic Confluence: its returns are a person's modes)
    person_only: bool,
}

fn plain() -> Ctx {
    Ctx::default()
}

const BASE: Case = Case {
    card: "",
    ai: plain,
    mine: &[],
    theirs: &[],
    others: &[],
    wants: &[],
    targets: &[],
    hits: &[],
    fx: Fx::Gone,
    without: None,
    swat: None,
    person_only: false,
};

const fn bite(card: &'static str) -> Case {
    Case {
        card,
        mine: &["Grave Titan"],
        theirs: &["Baneslayer Angel"],
        others: &["Serra Angel"],
        wants: &["Grave Titan", "Baneslayer Angel"],
        targets: &["Grave Titan", "Baneslayer Angel"],
        hits: &["Baneslayer Angel"],
        swat: Some(("Baneslayer Angel", "Serra Angel", &["Serra Angel"])),
        ..BASE
    }
}

fn cases() -> Vec<Case> {
    vec![
        Case {
            card: "Baral's Expertise",
            theirs: &["Grave Titan", "Baneslayer Angel", "Wurmcoil Engine"],
            others: &["Serra Angel"],
            wants: &["Grave Titan", "Baneslayer Angel", "Wurmcoil Engine"],
            targets: &["Grave Titan", "Baneslayer Angel", "Wurmcoil Engine"],
            hits: &["Grave Titan", "Baneslayer Angel", "Wurmcoil Engine"],
            without: Some(("Grave Titan", &["Baneslayer Angel", "Wurmcoil Engine"])),
            swat: Some(("Grave Titan", "Serra Angel", &["Serra Angel", "Baneslayer Angel"])),
            ..BASE
        },
        Case { without: Some(("Grave Titan", &[])), ..bite("Bite Down") },
        Case { without: Some(("Grave Titan", &[])), ..bite("Hard-Hitting Question") },
        Case {
            wants: &["a creature you control", "Grave Titan", "Baneslayer Angel"],
            without: Some(("Grave Titan", &[])),
            ..bite("Compel Brutality")
        },
        Case { without: Some(("Grave Titan", &[])), ..bite("Diplomatic Relations") },
        Case { without: Some(("Grave Titan", &[])), ..bite("Knockout Maneuver") },
        Case { without: Some(("Grave Titan", &[])), ..bite("Chelonian Tackle") },
        Case { without: Some(("Grave Titan", &[])), ..bite("Burrog Barrage") },
        Case { without: Some(("Grave Titan", &[])), ..bite("Infectious Bite") },
        Case {
            card: "Casualties of War",
            theirs: &["Sol Ring", "Grave Titan", "Rhystic Study", "Command Tower", "Liliana of the Veil"],
            others: &["Arcane Signet"],
            wants: &[
                "destroy target artifact",
                "destroy target creature",
                "destroy target enchantment",
                "destroy target land",
                "destroy target planeswalker",
                "Sol Ring",
                "Grave Titan",
                "Rhystic Study",
                "Command Tower",
                "Liliana",
            ],
            targets: &["Sol Ring", "Grave Titan", "Rhystic Study", "Command Tower", "Liliana of the Veil"],
            hits: &["Sol Ring", "Grave Titan", "Rhystic Study", "Command Tower", "Liliana of the Veil"],
            without: Some(("Sol Ring", &["Grave Titan", "Rhystic Study", "Command Tower", "Liliana of the Veil"])),
            swat: Some(("Sol Ring", "Arcane Signet", &["Arcane Signet", "Grave Titan"])),
            ..BASE
        },
        Case {
            card: "Decimate",
            theirs: &["Sol Ring", "Grave Titan", "Rhystic Study", "Command Tower"],
            others: &["Arcane Signet"],
            wants: &["Sol Ring", "Grave Titan", "Rhystic Study", "Command Tower"],
            targets: &["Sol Ring", "Grave Titan", "Rhystic Study", "Command Tower"],
            hits: &["Sol Ring", "Grave Titan", "Rhystic Study", "Command Tower"],
            without: Some(("Sol Ring", &["Grave Titan", "Rhystic Study", "Command Tower"])),
            swat: Some(("Sol Ring", "Arcane Signet", &["Arcane Signet", "Grave Titan"])),
            ..BASE
        },
        Case {
            card: "Chandra's Ignition",
            mine: &["Grave Titan", "Llanowar Elves"],
            theirs: &["Baneslayer Angel"],
            wants: &["Grave Titan"],
            targets: &["Grave Titan"],
            hits: &["Baneslayer Angel", "Llanowar Elves"],
            ..BASE
        },
        Case {
            card: "Nibelheim Aflame",
            mine: &["Grave Titan", "Llanowar Elves"],
            theirs: &["Baneslayer Angel"],
            wants: &["Grave Titan"],
            targets: &["Grave Titan"],
            hits: &["Baneslayer Angel", "Llanowar Elves"],
            ..BASE
        },
        Case {
            card: "Comet Storm",
            ai: || Ctx { x: 6, kicks: 1, ..Ctx::default() },
            theirs: &["Baneslayer Angel", "Grave Titan"],
            others: &["Serra Angel"],
            wants: &["kick once", "X = 6", "Grave Titan", "Baneslayer Angel"],
            targets: &["Grave Titan", "Baneslayer Angel"],
            hits: &["Grave Titan", "Baneslayer Angel"],
            without: Some(("Grave Titan", &["Baneslayer Angel"])),
            swat: Some(("Grave Titan", "Serra Angel", &["Serra Angel", "Baneslayer Angel"])),
            ..BASE
        },
        Case {
            card: "Crackle with Power",
            ai: || Ctx { x: 2, ..Ctx::default() },
            theirs: &["Baneslayer Angel", "Grave Titan"],
            others: &["Serra Angel"],
            wants: &["X = 2", "Grave Titan", "Baneslayer Angel"],
            targets: &["Grave Titan", "Baneslayer Angel"],
            hits: &["Grave Titan", "Baneslayer Angel"],
            without: Some(("Grave Titan", &["Baneslayer Angel"])),
            swat: Some(("Grave Titan", "Serra Angel", &["Serra Angel", "Baneslayer Angel"])),
            ..BASE
        },
        Case {
            card: "Curse of the Swine",
            ai: || Ctx { x: 2, ..Ctx::default() },
            theirs: &["Baneslayer Angel", "Grave Titan"],
            others: &["Serra Angel"],
            wants: &["X = 2", "Grave Titan", "Baneslayer Angel"],
            targets: &["Grave Titan", "Baneslayer Angel"],
            hits: &["Grave Titan", "Baneslayer Angel"],
            without: Some(("Grave Titan", &["Baneslayer Angel"])),
            swat: Some(("Grave Titan", "Serra Angel", &["Serra Angel", "Baneslayer Angel"])),
            ..BASE
        },
        Case {
            card: "Dismantling Wave",
            theirs: &["Sol Ring", "Arcane Signet"],
            others: &["Rhystic Study"],
            wants: &["Sol Ring", "Rhystic Study"],
            targets: &["Sol Ring", "Rhystic Study"],
            hits: &["Sol Ring", "Rhystic Study"],
            without: Some(("Sol Ring", &["Rhystic Study"])),
            swat: Some(("Sol Ring", "Arcane Signet", &["Arcane Signet", "Rhystic Study"])),
            ..BASE
        },
        Case {
            card: "Rabid Attack",
            mine: &["Serra Angel", "Baneslayer Angel"],
            wants: &["Serra Angel", "Baneslayer Angel"],
            targets: &["Serra Angel", "Baneslayer Angel"],
            hits: &["Serra Angel", "Baneslayer Angel"],
            fx: Fx::Pumped,
            without: Some(("Serra Angel", &["Baneslayer Angel"])),
            ..BASE
        },
        Case {
            card: "Eerie Interlude",
            mine: &["Kitchen Finks", "Eternal Witness", "Llanowar Elves"],
            wants: &["Kitchen Finks", "Eternal Witness"],
            targets: &["Kitchen Finks", "Eternal Witness"],
            hits: &["Kitchen Finks", "Eternal Witness"],
            without: Some(("Kitchen Finks", &["Eternal Witness"])),
            swat: Some(("Kitchen Finks", "Llanowar Elves", &["Llanowar Elves", "Eternal Witness"])),
            ..BASE
        },
        Case {
            card: "Repel the Darkness",
            theirs: &["Grave Titan", "Baneslayer Angel"],
            others: &["Llanowar Elves"],
            wants: &["Grave Titan", "Baneslayer Angel"],
            targets: &["Grave Titan", "Baneslayer Angel"],
            hits: &["Grave Titan", "Baneslayer Angel"],
            fx: Fx::Tapped,
            without: Some(("Grave Titan", &["Baneslayer Angel"])),
            swat: Some(("Grave Titan", "Llanowar Elves", &["Llanowar Elves", "Baneslayer Angel"])),
            ..BASE
        },
        Case {
            card: "Hidden Strings",
            theirs: &["Grave Titan", "Baneslayer Angel"],
            others: &["Llanowar Elves"],
            wants: &["Grave Titan", "Baneslayer Angel", "tap it", "tap it"],
            targets: &["Grave Titan", "Baneslayer Angel"],
            hits: &["Grave Titan", "Baneslayer Angel"],
            fx: Fx::Tapped,
            without: Some(("Grave Titan", &["Baneslayer Angel"])),
            swat: Some(("Grave Titan", "Llanowar Elves", &["Llanowar Elves", "Baneslayer Angel"])),
            ..BASE
        },
        Case {
            card: "Ghostly Flicker",
            mine: &["Kitchen Finks", "Eternal Witness", "Llanowar Elves"],
            wants: &["Kitchen Finks", "Eternal Witness"],
            targets: &["Kitchen Finks", "Eternal Witness"],
            hits: &["Kitchen Finks", "Eternal Witness"],
            without: Some(("Kitchen Finks", &["Eternal Witness"])),
            swat: Some(("Kitchen Finks", "Llanowar Elves", &["Llanowar Elves", "Eternal Witness"])),
            ..BASE
        },
        Case {
            card: "Shatterskull Smashing // Shatterskull, the Hammer Pass",
            ai: || Ctx { x: 6, ..Ctx::default() },
            theirs: &["Baneslayer Angel", "Wurmcoil Engine"],
            others: &["Serra Angel"],
            wants: &["X = 6", "Baneslayer Angel", "Wurmcoil Engine", "6 ("],
            targets: &["Baneslayer Angel", "Wurmcoil Engine"],
            hits: &["Baneslayer Angel", "Wurmcoil Engine"],
            without: Some(("Baneslayer Angel", &["Wurmcoil Engine"])),
            swat: Some(("Baneslayer Angel", "Serra Angel", &["Serra Angel", "Wurmcoil Engine"])),
            ..BASE
        },
        Case {
            card: "Golgari Charm",
            ai: || Ctx { mode: Some(intern("ench")), ..Ctx::default() },
            theirs: &["Rhystic Study"],
            others: &["Phyrexian Arena"],
            wants: &["destroy target enchantment", "Rhystic Study"],
            targets: &["Rhystic Study"],
            hits: &["Rhystic Study"],
            swat: Some(("Rhystic Study", "Phyrexian Arena", &["Phyrexian Arena"])),
            ..BASE
        },
        Case {
            card: "Silverquill Charm",
            ai: || Ctx { x: 2, ..Ctx::default() },
            theirs: &["Llanowar Elves"],
            others: &["Birds of Paradise"],
            wants: &["exile target creature", "Llanowar Elves"],
            targets: &["Llanowar Elves"],
            hits: &["Llanowar Elves"],
            swat: Some(("Llanowar Elves", "Birds of Paradise", &["Birds of Paradise"])),
            ..BASE
        },
        Case {
            card: "Witherbloom Charm",
            ai: || Ctx { x: 3, ..Ctx::default() },
            theirs: &["Sol Ring"],
            others: &["Arcane Signet"],
            wants: &["destroy target nonland", "Sol Ring"],
            targets: &["Sol Ring"],
            hits: &["Sol Ring"],
            swat: Some(("Sol Ring", "Arcane Signet", &["Arcane Signet"])),
            ..BASE
        },
        Case {
            card: "Heliod's Intervention",
            ai: || Ctx { x: 2, rem_kind: Some(intern("destroy")), ..Ctx::default() },
            theirs: &["Sol Ring", "Rhystic Study"],
            others: &["Arcane Signet"],
            wants: &["artifacts and/or enchantments", "X = 2", "Sol Ring", "Rhystic Study"],
            targets: &["Sol Ring", "Rhystic Study"],
            hits: &["Sol Ring", "Rhystic Study"],
            without: Some(("Sol Ring", &["Rhystic Study"])),
            swat: Some(("Sol Ring", "Arcane Signet", &["Arcane Signet", "Rhystic Study"])),
            ..BASE
        },
        Case {
            card: "Prismari Charm",
            theirs: &["Dark Confidant", "Ragavan, Nimble Pilferer"],
            others: &["Esper Sentinel"],
            wants: &["1 damage to each", "Dark Confidant", "Ragavan"],
            targets: &["Dark Confidant", "Ragavan, Nimble Pilferer"],
            hits: &["Dark Confidant", "Ragavan, Nimble Pilferer"],
            without: Some(("Dark Confidant", &["Ragavan, Nimble Pilferer"])),
            swat: Some(("Dark Confidant", "Esper Sentinel", &["Esper Sentinel", "Ragavan, Nimble Pilferer"])),
            ..BASE
        },
        Case {
            card: "Mystic Confluence",
            theirs: &["Grave Titan", "Baneslayer Angel"],
            others: &["Llanowar Elves"],
            wants: &["return target creature", "Grave Titan", "return target creature", "Baneslayer Angel", "draw a"],
            targets: &["Grave Titan", "Baneslayer Angel"],
            hits: &["Grave Titan", "Baneslayer Angel"],
            without: Some(("Grave Titan", &["Baneslayer Angel"])),
            swat: Some(("Grave Titan", "Llanowar Elves", &["Llanowar Elves", "Baneslayer Angel"])),
            person_only: true,
            ..BASE
        },
    ]
}

struct Ran {
    g: Game,
    ids: Vec<(&'static str, PermId, i32)>,
    /// the targets on the item when it could first be answered
    picks: Picks,
}

impl Ran {
    fn id(&self, name: &str) -> PermId {
        self.ids.iter().find(|x| x.0 == name).unwrap_or_else(|| panic!("no {name}")).1
    }

    fn shows(&self, name: &str, fx: Fx) -> bool {
        let (_, m, power) = *self.ids.iter().find(|x| x.0 == name).unwrap();
        match fx {
            Fx::Gone => !self.g.perm(m).on_bf,
            Fx::Tapped => self.g.perm(m).tapped,
            Fx::Pumped => sim_core::engine::values::epow(&self.g, m) == power + 1,
        }
    }

    fn log(&self) -> String {
        self.g.log.as_ref().unwrap().join("\n")
    }
}

/// what P0 does while the spell waits
#[derive(Clone, Default)]
struct Answering {
    /// Beast Within at each of these in turn
    kill: Vec<&'static str>,
    /// Deflecting Swat: this target becomes that one
    swat: Option<(&'static str, &'static str)>,
    /// ... or this player
    swat_player: Option<(PlayerId, PlayerId)>,
}

fn run(c: &Case, who: Who, answer: Answering) -> Ran {
    let mut g = table(&["tymna_esior", "seph", "loot_retired"]);
    g.active = Some(P1);
    g.step = Step::Main1;
    for p in [P0, P1, P2] {
        g.player_mut(p).hand.clear();
    }
    g.log = Some(vec![]);
    let mut ids = vec![];
    for (p, names) in [(P1, c.mine), (P0, c.theirs), (P2, c.others)] {
        for &name in names {
            let card = g.db.id(name).unwrap_or_else(|| panic!("{name}"));
            let m = if g.db.get(card).land {
                lands(&mut g, p, name, 1, false);
                *g.player(p).lands.last().unwrap()
            } else {
                perm(&mut g, p, name)
            };
            if name == "Liliana of the Veil" {
                g.perm_mut(m).loyalty = Some(3);
            }
            let power = if g.is_creature(m) { sim_core::engine::values::epow(&g, m) } else { 0 };
            ids.push((name, m, power));
        }
    }
    // (Settle the Wreckage exiles attacking creatures only: the others' creatures are attacking)
    if c.card == "Settle the Wreckage" {
        g.in_combat = ids.iter().map(|x| x.1).filter(|&m| g.is_creature(m) && g.perm(m).owner != P1).collect();
    }
    // (a person's Beast Within is offered no land: Strip Mine takes one)
    let land_of = |n: &str| g.db.id(n).is_some_and(|k| g.db.get(k).land);
    let strip = answer.kill.iter().any(|n| land_of(n)).then(|| {
        lands(&mut g, P0, "Strip Mine", 1, false);
        g.player(P0).lands.len() - 1
    });
    let mut kit: Vec<&str> =
        answer.kill.iter().filter(|n| !g.db.get(g.db.id(n).unwrap()).land).map(|_| "Beast Within").collect();
    if answer.swat.is_some() || answer.swat_player.is_some() {
        kit.push("Deflecting Swat");
    }
    hand(&mut g, P0, &kit);
    pool(&mut g, P0, &[('G', 20), ('R', 5), ('C', 5)]);
    let label = |g: &Game, m: PermId| legal::describe_target(g, P0, Target::Perm(m));
    let seen: Arc<Mutex<Option<Picks>>> = Arc::default();
    let out = seen.clone();
    let mut kill: Vec<PermId> = answer.kill.iter().map(|n| ids.iter().find(|x| x.0 == *n).unwrap().1).collect();
    let mut swat =
        answer.swat.map(|(a, b)| (ids.iter().find(|x| x.0 == a).unwrap().1, ids.iter().find(|x| x.0 == b).unwrap().1));
    let mut swat_player = answer.swat_player;
    let mut aim: Option<PermId> = None;
    let mut change: Option<(String, String)> = None;
    let card = c.card;
    let mut asked = 0;
    watch(&mut g, P0, move |g, r| {
        if std::env::var_os("DBG").is_some() && r.kind != "priority" && r.kind != "respond" {
            eprintln!("{card}: {} {:?}", r.prompt, r.choices);
        }
        asked += 1;
        assert!(asked < 300, "P0 asked too often: {} {:?}", r.prompt, r.choices);
        if r.kind == "priority" || r.kind == "respond" {
            let waiting = g.stack.last().filter(|x| x.card.is_some_and(|k| &*g.db.get(k).name == card));
            let Some(item) = waiting else { return Answer::Action(json!({"do":"pass"})) };
            seen.lock().unwrap().get_or_insert_with(|| item.ctx.slots.clone());
            if !kill.is_empty() {
                let m = kill.remove(0);
                aim = Some(m);
                let land = g.players.iter().any(|q| q.lands.contains(&m));
                return Answer::Action(match strip.filter(|_| land) {
                    Some(i) => json!({"do":"use","land":i}),
                    None => json!({"do":"cast","card":0}),
                });
            }
            if let Some((a, b)) = swat.take() {
                change = Some((label(g, a), label(g, b)));
                return Answer::Action(json!({"do":"cast","card":0}));
            }
            if let Some((a, b)) = swat_player.take() {
                let label = |q| legal::describe_target(g, P0, Target::Player(q));
                change = Some((label(a), label(b)));
                return Answer::Action(json!({"do":"cast","card":0}));
            }
            return Answer::Action(json!({"do":"pass"}));
        }
        let find = |s: &str| r.choices.iter().position(|x| x == s);
        if let Some((from, to)) = &change
            && r.prompt.contains("choose a new target for")
        {
            let kept = r.choices[0] == format!("keep the target: {from}");
            // (a single target must change: its prompt has no "keep")
            let single = !r.choices[0].starts_with("keep");
            let at = || find(to).unwrap_or_else(|| panic!("{card}: no {to} in {:?}", r.choices));
            return Answer::Pick(if kept || single { at() } else { 0 });
        }
        if let Some(m) = aim
            && let Some(i) = find(&label(g, m))
        {
            aim = None;
            return Answer::Pick(i);
        }
        if r.choices.is_empty() {
            return Answer::Yes;
        }
        Answer::Pick(0)
    });
    match who {
        Who::Ai => {
            let k = hand(&mut g, P1, &[c.card])[0];
            cast::cast_card(&mut g, P1, k, intern("hand"), (c.ai)()).unwrap();
        }
        Who::Person => {
            hand(&mut g, P1, &[c.card]);
            pool(&mut g, P1, &[('W', 9), ('U', 9), ('B', 9), ('R', 9), ('G', 9), ('C', 9)]);
            let mut wants: Vec<&str> = c.wants.to_vec();
            let mut first = true;
            watch(&mut g, P1, move |_, r| {
                if r.kind == "priority" || r.kind == "respond" {
                    let go = std::mem::take(&mut first);
                    return Answer::Action(if go { json!({"do":"cast","card":0}) } else { json!({"do":"pass"}) });
                }
                if r.choices.is_empty() {
                    return Answer::Yes;
                }
                match wants.first().and_then(|w| r.choices.iter().position(|x| x.contains(w))) {
                    Some(i) => {
                        wants.remove(0);
                        Answer::Pick(i)
                    }
                    // (with nothing more wanted, no more targets)
                    None => {
                        let none = wants.is_empty().then(|| r.choices.iter().position(|x| x.starts_with("no ")));
                        Answer::Pick(none.flatten().unwrap_or(0))
                    }
                }
            });
            sim_core::human::human::human_main(&mut g, P1, false).unwrap();
        }
    }
    stack::settle_stack(&mut g).unwrap();
    let picks = out.lock().unwrap().clone().unwrap_or_default();
    Ran { g, ids, picks }
}

fn each(mut check: impl FnMut(&Case, Who) -> Option<String>) {
    let mut bad = vec![];
    for c in cases() {
        for who in [Who::Ai, Who::Person] {
            if c.person_only && who == Who::Ai {
                continue;
            }
            let found = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check(&c, who)));
            match found {
                Ok(Some(why)) => bad.push(format!("{} [{who:?}]: {why}", c.card)),
                Ok(None) => {}
                Err(_) => bad.push(format!("{} [{who:?}]: panicked", c.card)),
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// every target is on the item as it can first be answered, and each is affected
#[test]
fn each_spell_is_cast_at_its_targets() {
    each(|c, who| {
        let ran = run(c, who, Answering::default());
        let mut want: Vec<PermId> = c.targets.iter().map(|n| ran.id(n)).collect();
        let mut got: Vec<PermId> = ran.picks.iter().filter_map(|x| x.0).collect();
        want.sort_by_key(|m| m.0);
        got.sort_by_key(|m| m.0);
        if got != want {
            return Some(format!("targets {got:?}, want {want:?}\n{}", ran.log()));
        }
        let missed: Vec<&&str> = c.hits.iter().filter(|n| !ran.shows(n, c.fx)).collect();
        (!missed.is_empty()).then(|| format!("not affected: {missed:?}\n{}", ran.log()))
    });
}

/// with one target gone the others are still affected, and the spell does not fizzle
#[test]
fn one_illegal_target_is_left_out() {
    each(|c, who| {
        let (gone, rest) = c.without?;
        let ran = run(c, who, Answering { kill: vec![gone], ..Default::default() });
        let missed: Vec<&&str> = rest.iter().filter(|n| !ran.shows(n, c.fx)).collect();
        if !missed.is_empty() {
            return Some(format!("not affected: {missed:?}\n{}", ran.log()));
        }
        // (a bite with no biter leaves its victim alone, and nothing else is picked to bite)
        let spared: Vec<&&str> = c.hits.iter().filter(|n| **n != gone && !rest.contains(n)).collect();
        if let Some(n) = spared.iter().find(|n| ran.shows(n, c.fx)) {
            return Some(format!("{n} affected without {gone}\n{}", ran.log()));
        }
        ran.log().contains("fizzles").then(|| format!("fizzled\n{}", ran.log()))
    });
}

/// with every target gone it does nothing at all, and nothing else is chosen in their place
#[test]
fn a_spell_with_no_legal_target_left_does_nothing() {
    each(|c, who| {
        let ran = run(c, who, Answering { kill: c.targets.to_vec(), ..Default::default() });
        let hand = ran.g.player(P1).hand.len();
        let poison = ran.g.player(P0).poison + ran.g.player(P2).poison;
        let spared = c.hits.iter().filter(|n| !c.targets.contains(n));
        let touched: Vec<&&str> = spared.filter(|n| ran.shows(n, c.fx)).collect();
        let fizzled = ran.log().contains("fizzles");
        (!fizzled || !touched.is_empty() || hand > 0 || poison > 0)
            .then(|| format!("fizzled {fizzled}, touched {touched:?}, hand {hand}, poison {poison}\n{}", ran.log()))
    });
}

/// Deflecting Swat changes one target, and that one is what the spell acts on
#[test]
fn a_target_can_be_redirected() {
    // (the AI's Rabid Attack targets every creature it has, so only a person leaves one to move a target to)
    let rabid = Case {
        card: "Rabid Attack",
        mine: &["Serra Angel", "Baneslayer Angel", "Grave Titan"],
        wants: &["Serra Angel", "Baneslayer Angel"],
        targets: &["Serra Angel", "Baneslayer Angel"],
        fx: Fx::Pumped,
        ..BASE
    };
    let ran = run(&rabid, Who::Person, Answering { swat: Some(("Serra Angel", "Grave Titan")), ..Default::default() });
    let pumped = ["Serra Angel", "Baneslayer Angel", "Grave Titan"].map(|n| ran.shows(n, Fx::Pumped));
    assert_eq!(pumped, [false, true, true], "Rabid Attack\n{}", ran.log());
    each(|c, who| {
        let (from, to, hit) = c.swat?;
        let ran = run(c, who, Answering { swat: Some((from, to)), ..Default::default() });
        let missed: Vec<&&str> = hit.iter().filter(|n| !ran.shows(n, c.fx)).collect();
        if !missed.is_empty() {
            return Some(format!("not affected: {missed:?}\n{}", ran.log()));
        }
        ran.shows(from, c.fx).then(|| format!("{from} still affected\n{}", ran.log()))
    });
}

/// Chandra's Ignition and Nibelheim Aflame target the creature that does the damage: the Grave Titan would kill the
/// Shivan Dragon; with the target moved to the Dragon, it deals the damage and survives
#[test]
fn the_creature_that_deals_the_damage_can_be_changed() {
    let mut bad = vec![];
    for card in ["Chandra's Ignition", "Nibelheim Aflame"] {
        for who in [Who::Ai, Who::Person] {
            for moved in [false, true] {
                let c = Case {
                    card,
                    mine: &["Grave Titan", "Shivan Dragon"],
                    theirs: &["Baneslayer Angel"],
                    wants: &["Grave Titan"],
                    ..BASE
                };
                let swat = moved.then_some(("Grave Titan", "Shivan Dragon"));
                let ran = run(&c, who, Answering { swat, ..Default::default() });
                let gone = ["Grave Titan", "Shivan Dragon", "Baneslayer Angel"].map(|n| ran.shows(n, Fx::Gone));
                // (Baneslayer Angel has protection from Dragons: the Dragon's damage to it is prevented, CR 702.16e)
                if gone != [false, !moved, !moved] {
                    bad.push(format!("{card} [{who:?}, moved {moved}]: gone {gone:?}\n{}", ran.log()));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// River's Rebuke and Settle the Wreckage target a player: what that player has goes, and a changed target's instead
#[test]
fn a_sweeper_takes_the_player_it_targets() {
    let wipes = [("River's Rebuke", "Sol Ring"), ("Settle the Wreckage", "Serra Angel")];
    let mut bad = vec![];
    for (card, second) in wipes {
        for who in [Who::Ai, Who::Person] {
            for moved in [false, true] {
                let c = Case {
                    card,
                    theirs: &["Grave Titan", "Baneslayer Angel"],
                    others: if card == "River's Rebuke" { &["Sol Ring"] } else { &["Serra Angel"] },
                    wants: &["Tymna/Esior"],
                    ..BASE
                };
                let swat_player = moved.then_some((P0, P2));
                let ran = run(&c, who, Answering { swat_player, ..Default::default() });
                // (P0 is "Tymna/Esior"'s opponent; the person names them by their label)
                let goes: &[&str] = if moved { &[second] } else { &["Grave Titan", "Baneslayer Angel"] };
                let stays: &[&str] = if moved { &["Grave Titan", "Baneslayer Angel"] } else { &[second] };
                let at = ran.picks.first().and_then(|x| x.1);
                if at != Some(P0)
                    || goes.iter().any(|n| !ran.shows(n, Fx::Gone))
                    || stays.iter().any(|n| ran.shows(n, Fx::Gone))
                {
                    bad.push(format!("{card} [{who:?}, moved {moved}]: aimed {at:?}\n{}", ran.log()));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Regrowth and its kind: the card returned is the target, chosen as the spell is cast, open to a redirect, and with
/// it gone the spell does nothing (Unnatural Restoration does not proliferate either). Without one it can't be cast
#[test]
fn a_card_returned_from_the_graveyard_is_a_target() {
    for name in ["Regrowth", "Unnatural Restoration", "Raise Dead", "Argivian Find"] {
        for who in [Who::Ai, Who::Person] {
            for case in ["plain", "moved", "gone"] {
                let mut g = table(&["tymna_esior", "seph", "loot_retired"]);
                g.active = Some(P1);
                g.step = Step::Main1;
                for p in [P0, P1, P2] {
                    g.player_mut(p).hand.clear();
                }
                g.log = Some(vec![]);
                let back = match name {
                    "Raise Dead" => ["Grave Titan", "Llanowar Elves"],
                    "Argivian Find" => ["Wurmcoil Engine", "Sol Ring"],
                    _ => ["Grave Titan", "Sol Ring"],
                };
                let cards: Vec<_> = back.iter().map(|n| g.db.id(n).unwrap()).collect();
                g.player_mut(P1).gy.extend(cards.clone());
                let walker = perm(&mut g, P1, "Liliana of the Veil");
                g.perm_mut(walker).loyalty = Some(3);
                let shaman = perm(&mut g, P0, "Deathrite Shaman");
                let slot = g.player(P0).perms.iter().position(|&x| x == shaman).unwrap();
                hand(&mut g, P0, &["Deflecting Swat"]);
                pool(&mut g, P0, &[('R', 3), ('G', 1)]);
                let seen: Arc<Mutex<Option<usize>>> = Arc::default();
                let out = seen.clone();
                let mut done = false;
                let gy = cards.clone();
                watch(&mut g, P0, move |g, r| {
                    if r.kind == "priority" || r.kind == "respond" {
                        let top = g.stack.last().filter(|x| x.card.is_some_and(|k| &*g.db.get(k).name == name));
                        let Some(item) = top else { return Answer::Action(json!({"do":"pass"})) };
                        let t = item.ctx.cards.first().and_then(|t| gy.iter().position(|x| x == t));
                        seen.lock().unwrap().get_or_insert(t.unwrap_or(9));
                        if case != "plain" && !std::mem::replace(&mut done, true) {
                            // moved: Deflecting Swat; gone: Deathrite Shaman exiles the card under it
                            let act = match case {
                                "moved" => json!({"do":"cast","card":0}),
                                _ => json!({"do":"use","perm":slot}),
                            };
                            return Answer::Action(act);
                        }
                        return Answer::Action(json!({"do":"pass"}));
                    }
                    if r.prompt.contains("choose a new target") {
                        // the other card: after "keep", or the first of a single target's new ones
                        return Answer::Pick(usize::from(r.choices[0].starts_with("keep")));
                    }
                    if r.choices.is_empty() {
                        return Answer::Yes;
                    }
                    // (Raise Dead's "your graveyard" targets are offered again after Swat's first choice: keep it)
                    if r.prompt.contains("return which") {
                        return Answer::Decline;
                    }
                    // Deathrite Shaman's creature ability, then the card the spell targets
                    let want = if r.prompt.contains("which card") {
                        g.db.get(gy[0]).name.to_string()
                    } else {
                        "creature card".into()
                    };
                    Answer::Pick(r.choices.iter().position(|x| x.contains(&want)).unwrap_or(0))
                });
                let c = hand(&mut g, P1, &[name])[0];
                let mine = cards.clone();
                match who {
                    Who::Ai => {
                        cast::cast_card(&mut g, P1, c, intern("hand"), Ctx::default()).unwrap();
                    }
                    Who::Person => {
                        pool(&mut g, P1, &[('W', 3), ('B', 3), ('G', 3), ('C', 3)]);
                        let mut first = true;
                        watch(&mut g, P1, move |g, r| {
                            if r.kind == "priority" || r.kind == "respond" {
                                let go = std::mem::take(&mut first);
                                return Answer::Action(if go {
                                    json!({"do":"cast","card":0})
                                } else {
                                    json!({"do":"pass"})
                                });
                            }
                            if r.choices.is_empty() {
                                return Answer::Yes;
                            }
                            let want = &*g.db.get(mine[0]).name;
                            Answer::Pick(r.choices.iter().position(|x| x.contains(want)).unwrap_or(0))
                        });
                        sim_core::human::human::human_main(&mut g, P1, false).unwrap();
                    }
                }
                stack::settle_stack(&mut g).unwrap();
                let at = out.lock().unwrap().unwrap_or(9);
                let log = g.log.as_ref().unwrap().join("\n");
                let names = |v: &[_]| v.iter().map(|&k| g.db.get(k).name.to_string()).collect::<Vec<_>>();
                let (held, left) = (names(&g.player(P1).hand), names(&g.player(P1).gy));
                let tag = format!("{name} [{who:?}, {case}] aimed {at}, hand {held:?}, graveyard {left:?}\n{log}");
                assert!(at < 2, "{tag}");
                let loyalty = g.perm(walker).loyalty.unwrap();
                let got = |k: usize| g.player(P1).hand.contains(&cards[k]);
                match case {
                    "plain" => assert!(got(at) && !got(1 - at), "{tag}"),
                    "moved" => assert!(!got(at) && got(1 - at), "{tag}"),
                    _ => assert!(!got(0) && !got(1) && loyalty == 3, "{tag}"),
                }
            }
        }
    }
    let mut g = table(&["tymna_esior", "seph"]);
    g.active = Some(P1);
    g.step = Step::Main1;
    let c = hand(&mut g, P1, &["Regrowth"])[0];
    assert!(legal::check_cast(&mut g, P1, c, "hand").is_some_and(|why| why.contains("no legal target")));
}
