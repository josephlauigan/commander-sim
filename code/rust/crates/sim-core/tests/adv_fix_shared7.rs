//! Sixth adversarial round on the shared-cause repairs: marked damage, batches of deaths, searches, put-in lands, player
//! targeting, two copies of a trigger, attack readings and leaving players.
//! A test marked `#[ignore = "advs7: ..., open"]` fails for a real defect.

use sim_core::ai::brain;
use sim_core::control::Answer;
use sim_core::engine::control::{Duration, gain_control, steal_token_artifacts};
use sim_core::engine::{cast, combat, life, stack, turn, zones};
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::impls::{combos, urza_loop};
use sim_core::settings::Profile;
use sim_core::state::{Ctx, Game, Step};
use sim_core::testkit::*;
use std::sync::{Arc, Mutex};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);
const S: PlayerId = PlayerId(3);
const KR: &str = "kraum-tymna-blue-breach-midrange";
const KRENKO: &str = "krenko-mono-red-goblins";
const EDGAR: &str = "edgar-markov-mardu-vampires";
const CHU: &str = "chulane-bant-value-combo";

fn seats(keys: &[&str]) -> Game {
    let mut g = table(keys);
    let mut s = (*g.settings).clone();
    s.profile = Profile::Loose;
    g.settings = Arc::new(s);
    g.active = Some(P);
    g.step = Step::Main1;
    for q in 0..keys.len() {
        g.player_mut(PlayerId(q as u8)).hand.clear();
    }
    g.log = Some(vec![]);
    g
}

fn settle(g: &mut Game) {
    stack::settle_stack(g).unwrap();
    life::check_state(g).unwrap();
}

fn body(g: &mut Game, who: PlayerId, p: i32, t: i32) -> PermId {
    let m = token(g, who, p.max(1));
    g.perm_mut(m).pow = p;
    g.perm_mut(m).tgh = t;
    m
}

fn give(g: &mut Game, m: PermId, kw: &'static str) {
    g.perm_mut(m).eot_kw.push(kw);
}

/// P attacks Q
fn fight(g: &mut Game, atk: &[PermId], blocks: &[(PermId, PermId)]) -> Vec<PermId> {
    g.step = Step::Combat;
    g.in_combat = atk.to_vec();
    g.atk_targets = atk.iter().map(|&a| (a, Q)).collect();
    let c = combat::resolve_blocks(g, P, atk.to_vec(), Q, blocks.to_vec(), &mut 0).unwrap();
    settle(g);
    c
}

fn named(g: &Game, p: PlayerId, name: &str) -> Vec<PermId> {
    let pl = g.player(p);
    pl.perms.iter().chain(&pl.lands).copied().filter(|&m| g.perm(m).on_bf && g.perm(m).name.contains(name)).collect()
}

fn has(g: &Game, p: PlayerId, name: &str) -> bool {
    g.player(p).perms.iter().any(|&m| g.perm(m).on_bf && g.perm(m).name == name)
}

fn leaves(g: &mut Game, q: PlayerId) {
    g.player_mut(q).life = 0;
    life::check_state(g).unwrap();
    settle(g);
    assert!(!g.player(q).alive);
}

/// a person: `act` at the first priority, then pass; the first option holding one of `wants`, in order; else cancel
fn person(
    g: &mut Game,
    who: PlayerId,
    act: Option<serde_json::Value>,
    wants: &'static [&'static str],
    yes: bool,
) -> Arc<Mutex<Vec<String>>> {
    let asked: Arc<Mutex<Vec<String>>> = Arc::default();
    let seen = asked.clone();
    let (mut act, mut next) = (act, 0);
    let h = ScriptHuman::from_fn(move |r| {
        seen.lock().unwrap().push(format!("{}: {} {:?}", r.kind, r.prompt, r.choices));
        match r.kind {
            "priority" => Answer::Action(act.take().unwrap_or_else(|| serde_json::json!({"do":"pass"}))),
            _ if r.choices.len() == 2 && r.choices[0] == "yes" => Answer::Pick(!yes as usize),
            _ => match wants.get(next).and_then(|w| r.choices.iter().position(|c| c.contains(w))) {
                Some(k) => {
                    next += 1;
                    Answer::Pick(k)
                }
                None => Answer::Cancel,
            },
        }
    });
    g.humans.add(who, Arc::new(h));
    asked
}

struct Dice(u64);

impl Dice {
    fn new(seed: u64) -> Dice {
        Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    fn roll(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) % n
    }
}

fn comes(g: &mut Game, p: PlayerId, name: &str) -> PermId {
    let c = card(g, name);
    let m = zones::enter(g, p, c, zones::Enter::default()).unwrap();
    settle(g);
    m
}

fn front(g: &mut Game, p: PlayerId, m: PermId) {
    let v = &mut g.player_mut(p).perms;
    v.retain(|&x| x != m);
    v.insert(0, m);
}

fn library(g: &mut Game, p: PlayerId, names: &[&str]) {
    let cs: Vec<CardId> = names.iter().map(|n| card(g, n)).collect();
    g.player_mut(p).library = cs;
}

fn option(g: &mut Game, p: PlayerId, what: &str) -> bool {
    brain::main_options(g, p, false).unwrap().iter().any(|o| o.label.contains(what))
}

/// c from p's hand, mana no object, resolved
fn resolve(g: &mut Game, p: PlayerId, name: &str, ctx: Ctx) {
    for col in ['W', 'U', 'B', 'R', 'G'] {
        g.player_mut(p).pool.add(col, 6);
    }
    let c = hand(g, p, &[name])[0];
    cast::cast_card(g, p, c, "hand", ctx).unwrap();
    settle(g);
}

/// Q's Blood Artist first in its list, and three 1/1s
fn artist_board(keys: &[&str]) -> Game {
    let mut g = seats(keys);
    let a = perm(&mut g, Q, "Blood Artist");
    front(&mut g, Q, a);
    for _ in 0..3 {
        body(&mut g, Q, 1, 1);
    }
    g
}

// ------------------------------------------------------------------ batches of deaths

/// Massacre Wurm: four creatures die at once, so the Artist among them sees all four (Q: -2 and +1 for each)
#[test]
#[ignore = "advs7: Massacre Wurm shrinks and kills one creature at a time, open"]
fn massacre_wurms_victims_die_together() {
    let mut g = artist_board(&["lurrus", EDGAR]);
    comes(&mut g, P, "Massacre Wurm");
    assert_eq!((g.player(Q).life, g.player(P).life), (36, 36), "{:#?}", g.log);
}

#[test]
fn doomwake_and_contagion_engine_kill_together() {
    for (deck, name) in [("tymna_esior", "Doomwake Giant"), ("atraxa-infect", "Contagion Engine")] {
        let mut g = artist_board(&[deck, EDGAR]);
        comes(&mut g, P, name);
        assert_eq!((g.player(Q).life, g.player(P).life), (44, 36), "{name}: {:#?}", g.log);
    }
}

/// one Grave Pact trigger for each of three creatures that die together
#[test]
fn grave_pact_triggers_for_each_death_of_a_batch() {
    let mut g = seats(&["zirda", EDGAR]);
    perm(&mut g, Q, "Grave Pact");
    for _ in 0..3 {
        let m = body(&mut g, Q, 1, 1);
        g.perm_mut(m).fly = true;
    }
    for _ in 0..6 {
        body(&mut g, P, 2, 2);
    }
    settle(&mut g);
    comes(&mut g, P, "Thundermaw Hellkite");
    assert_eq!(g.player(P).perms.len(), 7 - 3, "{:?}", g.log);
}

/// undying, and an Artist that dies with the other: both deaths are seen by it, both come back once
#[test]
fn undying_creatures_of_a_batch_come_back_once() {
    let mut g = seats(&["tymna_esior", EDGAR]);
    let a = perm(&mut g, Q, "Blood Artist");
    front(&mut g, Q, a);
    perm(&mut g, Q, "Mikaeus, the Unhallowed");
    perm(&mut g, Q, "Young Wolf");
    settle(&mut g);
    let hits: Vec<(PermId, i32)> = g.player(Q).perms.iter().map(|&m| (m, 2)).collect();
    life::shrink_creatures(&mut g, &hits, false).unwrap();
    settle(&mut g);
    assert_eq!((g.player(P).life, g.player(Q).life), (38, 42), "{:?}", g.log);
    let plus = |n: &str| named(&g, Q, n).iter().map(|&m| g.perm(m).plus).collect::<Vec<_>>();
    assert_eq!((plus("Blood Artist"), plus("Young Wolf")), (vec![1], vec![1]), "{:?}", g.log);
    assert_eq!(g.resolving, 0);
}

/// a person reads why a creature died
#[test]
#[ignore = "advs7: a death from damage_creatures writes no log line, open"]
fn a_creature_killed_by_a_batch_is_in_the_log() {
    let mut g = seats(&["zirda", KR]);
    let b = perm(&mut g, Q, "Llanowar Elves");
    life::damage_creatures(&mut g, P, None, &[(b, 1)]).unwrap();
    assert!(!g.perm(b).on_bf);
    assert!(g.log.as_ref().unwrap().iter().any(|l| l.contains("Llanowar Elves")), "{:?}", g.log);
}

// ------------------------------------------------------------------ marked damage

/// CR 702.12b: damage dealt to an indestructible creature is still marked
#[test]
#[ignore = "advs7: removal damage to an indestructible creature is not marked, open"]
fn an_indestructible_creature_keeps_the_damage() {
    let mut g = seats(&["zirda", KR]);
    let b = body(&mut g, Q, 1, 4);
    give(&mut g, b, "indestructible");
    life::removal_damage(&mut g, P, None, b, 4, None).unwrap();
    settle(&mut g);
    assert_eq!((g.perm(b).on_bf, life::marked(&g, b)), (true, 4), "{:?}", g.log);
}

/// the damage dealt is what lifelink and "dealt damage this way" read, dead or not
#[test]
#[ignore = "advs7: removal_damage reports 0 for damage a creature survives, open"]
fn removal_damage_reports_what_a_survivor_took() {
    let mut g = seats(&["zirda", KR]);
    let b = body(&mut g, Q, 1, 4);
    let d = life::removal_damage(&mut g, P, None, b, 2, None).unwrap();
    assert_eq!((d, life::marked(&g, b)), (2, 2), "{:?}", g.log);
}

/// CR 702.16e: all damage from a red source is prevented
#[test]
#[ignore = "advs7: removal_damage kills a creature with protection from the source, open"]
fn prevented_removal_damage_marks_and_kills_nothing() {
    let mut g = seats(&["zirda", KR]);
    let s = body(&mut g, P, 1, 1);
    g.perm_mut(s).colors = sim_core::cards::Colors::from_letters("R");
    let b = body(&mut g, Q, 1, 4);
    give(&mut g, b, "pro_R");
    life::damage_creatures(&mut g, P, Some(s), &[(b, 5)]).unwrap();
    assert!(g.perm(b).on_bf && life::marked(&g, b) == 0, "control: the batch path prevents it {:?}", g.log);
    let d = life::removal_damage(&mut g, P, Some(s), b, 5, None).unwrap();
    assert_eq!((d, life::marked(&g, b), g.perm(b).on_bf), (0, 0, true), "{:?}", g.log);
}

/// CR 120.3d: damage from a source with infect is -1/-1 counters, not marked damage
#[test]
#[ignore = "advs7: damage_creatures ignores infect and wither, open"]
fn infect_damage_is_counters() {
    let mut g = seats(&["zirda", KR]);
    let s = body(&mut g, P, 1, 1);
    give(&mut g, s, "infect");
    let b = body(&mut g, Q, 3, 4);
    life::damage_creatures(&mut g, P, Some(s), &[(b, 2)]).unwrap();
    assert_eq!((g.perm(b).plus, life::marked(&g, b)), (-2, 0), "{:?}", g.log);
}

#[test]
#[ignore = "advs7: damage_creatures reads printed deathtouch only, open"]
fn granted_deathtouch_kills_outside_combat() {
    let mut g = seats(&["zirda", KR]);
    let s = body(&mut g, P, 1, 1);
    give(&mut g, s, "deathtouch");
    let b = body(&mut g, Q, 3, 4);
    life::damage_creatures(&mut g, P, Some(s), &[(b, 1)]).unwrap();
    assert!(!g.perm(b).on_bf, "{:?}", g.log);
}

/// regeneration removes the damage, a deathtouch source's too: the next 3 damage does not kill a 3/4
#[test]
fn regeneration_clears_the_marks() {
    let mut g = seats(&["zirda", KR]);
    let s = body(&mut g, P, 1, 1);
    g.perm_mut(s).dt = true;
    let b = body(&mut g, Q, 3, 4);
    let st = g.turn_stamp();
    g.player_mut(Q).regen_turn = Some(st);
    life::damage_creatures(&mut g, P, Some(s), &[(b, 3)]).unwrap();
    settle(&mut g);
    assert!(g.perm(b).on_bf && g.perm(b).tapped && life::marked(&g, b) == 0, "{:?}", g.log);
    life::damage_creatures(&mut g, P, None, &[(b, 3)]).unwrap();
    assert!(g.perm(b).on_bf);
}

/// combat, a change of control and burn add up; blinked, the creature is a new object without damage
#[test]
fn marks_follow_the_object() {
    let mut g = seats(&["zirda", KR]);
    let (a, b) = (body(&mut g, P, 3, 9), body(&mut g, Q, 0, 5));
    fight(&mut g, &[a], &[(a, b)]);
    assert_eq!(life::marked(&g, b), 3);
    gain_control(&mut g, P, b, Duration::Permanent);
    assert_eq!(life::marked(&g, b), 3);
    life::damage_creatures(&mut g, Q, None, &[(b, 2)]).unwrap();
    assert!(!g.perm(b).on_bf, "{:?}", g.log);

    let h = perm(&mut g, Q, "Steel Hellkite");
    life::damage_creatures(&mut g, P, None, &[(h, 4)]).unwrap();
    assert_eq!(life::marked(&g, h), 4);
    sim_core::impls::t2::blink(&mut g, Q, h).unwrap();
    settle(&mut g);
    let back = named(&g, Q, "Steel Hellkite");
    assert!(back.len() == 1 && life::marked(&g, back[0]) == 0, "{:?}", g.log);
}

/// toughness that falls later, on a creature and on an animated land
#[test]
fn toughness_that_falls_later_meets_the_marks() {
    let mut g = seats(&["zirda", KR]);
    let b = body(&mut g, Q, 2, 2);
    g.perm_mut(b).eot_pt = (0, 3);
    let l = lands(&mut g, Q, "Mutavault", 1, false)[0];
    let l = sim_core::impls::lands::animate(&mut g, Q, l, 2, 5, &[], false);
    life::damage_creatures(&mut g, P, None, &[(b, 3), (l, 3)]).unwrap();
    life::shrink_creatures(&mut g, &[(b, 1), (l, 1)], false).unwrap();
    assert!(g.perm(b).on_bf && g.perm(l).on_bf, "toughness 4 with 3 marked: {:?}", g.log);
    life::shrink_creatures(&mut g, &[(b, 1), (l, 1)], false).unwrap();
    assert!(!g.perm(b).on_bf && !g.perm(l).on_bf, "toughness 3 with 3 marked: {:?}", g.log);
}

/// CR 702.19b: lethal damage for a trampler counts what is marked already
#[test]
fn trample_counts_the_marks() {
    let mut g = seats(&["zirda", KR]);
    let (a, b) = (body(&mut g, P, 5, 9), body(&mut g, Q, 0, 4));
    give(&mut g, a, "trample");
    life::damage_creatures(&mut g, P, None, &[(b, 3)]).unwrap();
    fight(&mut g, &[a], &[(a, b)]);
    assert_eq!((g.player(Q).life, g.perm(b).on_bf), (36, false), "{:?}", g.log);
}

// ------------------------------------------------------------------ put-in lands

/// the AI fetches a shock land for the colour it is missing: Yuriko, with only Islands out, needs the black mana
#[test]
#[ignore = "advs7: a fetched shock land enters tapped when only its colour is missing, open"]
fn a_fetched_shock_land_is_paid_for_when_its_colour_is_needed() {
    let castable = |fetch: bool, n: usize| {
        let mut g = seats(&["yuriko-dimir-ninjas", KR]);
        g.player_mut(P).turns = 6;
        g.player_mut(P).life = 36;
        lands(&mut g, P, "Island", n, false);
        library(&mut g, P, &["Watery Grave", "Island", "Island"]);
        if fetch {
            hand(&mut g, P, &["Polluted Delta"]);
            turn::play_land(&mut g, P).unwrap();
        } else {
            lands(&mut g, P, "Watery Grave", 1, false);
        }
        settle(&mut g);
        (option(&mut g, P, "Yuriko"), g.player(P).life, g.log)
    };
    for n in [2, 3, 4, 5] {
        assert!(castable(false, n).0, "control: {n} Islands and an untapped Watery Grave");
        let got = castable(true, n);
        assert!(got.0, "{n} Islands: {got:?}");
    }
}

/// a shock land a person puts in: asked once, 2 life at 2 or 3, not offered at 1
#[test]
fn a_person_pays_a_put_in_shock_land_once() {
    for (life, left, asks) in [(1, 1, 0), (2, 0, 1), (3, 1, 1)] {
        let mut g = seats(&[KR, KRENKO]);
        g.player_mut(P).life = life;
        let asked = person(&mut g, P, None, &["Breeding Pool"], true);
        library(&mut g, P, &["Breeding Pool", "Island"]);
        resolve(&mut g, P, "Nature's Lore", Ctx::default());
        assert!(g.player(P).life == left, "{life}: {:?}", g.log);
        assert_eq!(asked.lock().unwrap().iter().filter(|a| a.contains("pay 2 life")).count(), asks);
    }
}

fn tatyova() -> Game {
    let mut g = seats(&["tatyova-simic-landfall", KR]);
    perm(&mut g, P, "Tatyova, Benthic Druid");
    lands(&mut g, P, "Forest", 5, false);
    lands(&mut g, P, "Island", 5, false);
    g.player_mut(P).library = [vec![card(&g, "Forest"); 30], vec![card(&g, "Island"); 5]].concat();
    settle(&mut g);
    g
}

/// every land an effect puts in is one landfall: Tatyova gives 1 life a land
#[test]
fn ramp_spells_give_a_landfall_a_land() {
    let mut cast = 0;
    for name in [
        "Nature's Lore",
        "Three Visits",
        "Harrow",
        "Kodama's Reach",
        "Rampant Growth",
        "Cultivate",
        "Skyshroud Claim",
        "Explosive Vegetation",
        "Migration Path",
        "Wood Elves",
        "Farhaven Elf",
        "Solemn Simulacrum",
        "Springbloom Druid",
        "Hour of Promise",
        "Boundless Realms",
    ] {
        let mut g = tatyova();
        if g.db.id(name).is_none() {
            continue;
        }
        let (life, made) = (g.player(P).life, g.perms.len());
        let c = hand(&mut g, P, &[name])[0];
        brain::do_cast(&mut g, P, c, None).unwrap();
        settle(&mut g);
        let new = (made..g.perms.len())
            .filter(|&i| g.perm(PermId(i as u32)).cd.is_some_and(|c| g.db.get(c).land))
            .count() as i32;
        cast += i32::from(new > 0);
        assert_eq!(g.player(P).life - life, new, "{name}: {:?}", g.log);
    }
    assert!(cast >= 8, "control: {cast} of them put lands in");
}

#[test]
#[ignore = "advs7: Farseek's land gives no landfall, open"]
fn farseeks_land_is_a_landfall() {
    let mut g = tatyova();
    let life = g.player(P).life;
    resolve(&mut g, P, "Farseek", Ctx::default());
    assert_eq!((g.player(P).lands.len(), g.player(P).life), (11, life + 1), "{:?}", g.log);
}

/// Chaos Warp reveals a land and puts it onto the battlefield
#[test]
#[ignore = "advs7: the land Chaos Warp puts in gives no landfall, open"]
fn chaos_warps_land_is_a_landfall() {
    let mut g = tatyova();
    let ring = perm(&mut g, P, "Sol Ring");
    library(&mut g, P, &["Forest"; 12]);
    let life = g.player(P).life;
    resolve(&mut g, Q, "Chaos Warp", Ctx { target: Some(ring), ..Ctx::default() });
    assert_eq!(g.player(P).lands.len() + named(&g, P, "Sol Ring").len(), 11, "control: something came: {:?}", g.log);
    assert!(named(&g, P, "Sol Ring").is_empty(), "control: a land came: {:?}", g.log);
    assert_eq!(g.player(P).life, life + 1, "{:?}", g.log);
}

/// a Dryad Arbor exiled by a Containment Priest on such a path does not swallow the landfall of the next land
#[test]
fn a_land_kept_out_does_not_swallow_the_next_landfall() {
    let mut g = tatyova();
    let ring = perm(&mut g, P, "Sol Ring");
    perm(&mut g, Q, "Containment Priest");
    library(&mut g, P, &["Dryad Arbor"; 12]);
    settle(&mut g);
    resolve(&mut g, Q, "Chaos Warp", Ctx { target: Some(ring), ..Ctx::default() });
    let life = g.player(P).life;
    let c = card(&g, "Forest");
    turn::play_land_card(&mut g, P, c, "plays").unwrap();
    settle(&mut g);
    assert_eq!(g.player(P).life, life + 1, "{:?}", g.log);
}

/// CR 701.23, 603.3: an ability's search ends with its shuffle before the landfall trigger draws, so the card known to be on
/// top is not what Tatyova draws (1 in 40)
#[test]
#[ignore = "advs7: a land found by an ability gives its landfall before the shuffle, open"]
fn an_abilitys_search_is_shuffled_before_landfall() {
    let mut known = 0;
    for seed in 0..20 {
        let mut g = table_with(&["tatyova-simic-landfall", KR], seed, 40);
        g.active = Some(P);
        g.step = Step::Main1;
        g.player_mut(P).hand.clear();
        perm(&mut g, P, "Tatyova, Benthic Druid");
        let e = perm(&mut g, P, "Sakura-Tribe Elder");
        settle(&mut g);
        g.player_mut(P).library = [vec![card(&g, "Forest"); 40], vec![card(&g, "Counterspell")]].concat();
        let cd = g.perm(e).cd;
        zones::die(&mut g, e, "sac").unwrap();
        let find = |g: &mut Game| zones::land_ramp(g, P, 1, true);
        stack::ability_run(&mut g, P, None, cd, "search for a basic land", None, None, find).unwrap();
        settle(&mut g);
        known += usize::from(g.player(P).hand.contains(&card(&g, "Counterspell")));
    }
    assert!(known <= 4, "the old top card was drawn {known} times of 20");
}

// ------------------------------------------------------------------ searches

/// what P has left of a search under Q's Opposition Agent: cards in hand, lands and graveyard beyond the spell itself
fn searched_under_agent(name: &str, seated: bool) -> (usize, usize) {
    let mut g = seats(&[KR, KRENKO]);
    perm(&mut g, Q, "Opposition Agent");
    library(
        &mut g,
        P,
        &["Forest", "Sol Ring", "Island", "Llanowar Elves", "Basalt Monolith", "Rhystic Study", "Swamp"],
    );
    settle(&mut g);
    if seated {
        let h = ScriptHuman::from_fn(move |r| match r.kind {
            "priority" | "respond" => Answer::Action(serde_json::json!({"do":"pass"})),
            _ if r.choices.is_empty() => Answer::Yes,
            _ => Answer::Pick(0),
        });
        g.humans.add(P, Arc::new(h));
    }
    resolve(&mut g, P, name, Ctx::default());
    let pl = g.player(P);
    let mine = pl.hand.len() + pl.lands.len() + pl.gy.iter().filter(|&&c| *g.db.get(c).name != *name).count();
    (mine, g.player(Q).hand.len())
}

const SEARCHES: [&str; 8] = [
    "Demonic Tutor",
    "Rampant Growth",
    "Cultivate",
    "Fabricate",
    "Entomb",
    "Gifts Ungiven",
    "Eladamri's Call",
    "Idyllic Tutor",
];

#[test]
fn the_agent_takes_what_the_ai_finds() {
    for name in SEARCHES.into_iter().filter(|&n| n != "Entomb") {
        let (mine, agents) = searched_under_agent(name, false);
        assert!(mine == 0 && agents > 0, "{name}: {mine} {agents}");
    }
}

#[test]
#[ignore = "advs7: a person's searches ignore Opposition Agent, open"]
fn the_agent_takes_what_a_person_finds() {
    let wrong: Vec<_> =
        SEARCHES.iter().map(|&n| (n, searched_under_agent(n, true))).filter(|x| x.1.0 > 0 || x.1.1 == 0).collect();
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
#[ignore = "advs7: Farseek ignores Opposition Agent, open"]
fn the_agent_takes_farseeks_land() {
    assert_eq!(searched_under_agent("Farseek", false), (0, 1));
}

/// CR 701.23d: "a card" names no quality, so a person must find one
#[test]
#[ignore = "advs7: a person may fail to find with Entomb, open"]
fn entomb_must_find_a_card() {
    let mut g = seats(&[KR, KRENKO]);
    let asked = person(&mut g, P, None, &["Sol Ring"], true);
    library(&mut g, P, &["Forest", "Sol Ring", "Island"]);
    resolve(&mut g, P, "Entomb", Ctx::default());
    let asked = asked.lock().unwrap();
    assert!(asked.iter().any(|a| a.contains("Entomb")), "control: {asked:?}");
    assert!(!asked.iter().any(|a| a.contains("find nothing")), "{asked:?}");
}

// ------------------------------------------------------------------ player targeting

/// a life total that can't change makes a player a legal target, not a player the burn finishes
#[test]
#[ignore = "advs7: Breya and Disintegrate count a player whose life can't change as dead, open"]
fn burn_is_not_aimed_to_kill_a_locked_player() {
    let offered = |locked: bool, name: &str| {
        let mut g = seats(&["kefka", KR, KRENKO]);
        g.player_mut(Q).life = 3;
        g.player_mut(Q).life_locked = locked;
        if name == "Breya" {
            lands(&mut g, P, "Island", 8, false);
            perm(&mut g, P, "Breya, Etherium Shaper");
            for _ in 0..3 {
                perm(&mut g, P, "Ornithopter");
            }
        } else {
            lands(&mut g, P, "Mountain", 8, false);
            hand(&mut g, P, &[name]);
        }
        settle(&mut g);
        let name = if name == "Disintegrate" { "Disintegrate the face" } else { name };
        option(&mut g, P, name)
    };
    let mut wrong = vec![];
    for name in ["Breya", "Disintegrate", "Lightning Bolt"] {
        assert!(offered(false, name), "control: {name}");
        if offered(true, name) {
            wrong.push(name);
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// Bojuka Bog targets a player: with protection from everything (Teferi's Protection, The One Ring) that player keeps
/// the graveyard, the other opponent is the target
#[test]
#[ignore = "advs7: Bojuka Bog exiles the graveyard of a player it can't target, open"]
fn bojuka_bog_does_not_target_a_protected_player() {
    let bogged = |seated: bool, protected: bool| {
        let mut g = seats(&["lurrus", KR, KRENKO]);
        for q in [Q, R] {
            let n = if q == Q { 12 } else { 2 };
            let cs = vec![card(&g, "Massacre Wurm"); n];
            g.player_mut(q).gy = cs;
        }
        g.player_mut(Q).ring_prot = protected;
        if seated {
            person(&mut g, P, None, &["Kraum"], true);
        }
        let c = card(&g, "Bojuka Bog");
        turn::play_land_card(&mut g, P, c, "plays").unwrap();
        settle(&mut g);
        g.player(Q).gy.is_empty()
    };
    for seated in [false, true] {
        assert!(bogged(seated, false), "control, seated: {seated}");
    }
    let wrong: Vec<bool> = [false, true].into_iter().filter(|&seated| bogged(seated, true)).collect();
    assert!(wrong.is_empty(), "exiled all the same, seated: {wrong:?}");
}

// ------------------------------------------------------------------ two copies

/// a phased-out or blanked copy does not trigger, a second working one does
#[test]
fn only_working_copies_trigger() {
    for (name, keys) in [("Rhystic Study", KR), ("Smothering Tithe", KR), ("Sheoldred, the Apocalypse", EDGAR)] {
        for (copies, dead, want) in [(1, "", 1), (2, "", 2), (2, "phased", 1), (2, "neutered", 1)] {
            let mut g = seats(&[keys, KRENKO]);
            library(&mut g, P, &["Forest"; 20]);
            library(&mut g, Q, &["Forest"; 20]);
            let ms: Vec<PermId> = (0..copies).map(|_| perm(&mut g, P, name)).collect();
            for (i, &m) in ms.iter().enumerate() {
                g.perm_mut(m).name = ["Copy A", "Copy B"][i]; // no legend rule
            }
            match dead {
                "phased" => g.perm_mut(ms[1]).phased = true,
                "neutered" => g.perm_mut(ms[1]).neutered = true,
                _ => {}
            }
            g.active = Some(Q);
            let before = (g.player(P).hand.len(), g.player(P).treasures, g.player(Q).life);
            if name == "Rhystic Study" {
                let c = hand(&mut g, Q, &["Mind Stone"])[0];
                lands(&mut g, Q, "Mountain", 2, false);
                assert!(brain::do_cast(&mut g, Q, c, None).unwrap());
            } else {
                zones::draw(&mut g, Q, 1, false).unwrap();
            }
            settle(&mut g);
            let got = match name {
                "Rhystic Study" => g.player(P).hand.len() - before.0,
                "Smothering Tithe" => (g.player(P).treasures - before.1) as usize,
                _ => ((before.2 - g.player(Q).life) / 2) as usize,
            };
            assert_eq!(got, want, "{name}: {copies} copies, one {dead}: {:?}", g.log);
        }
    }
}

/// "This ability triggers only once each turn" is said by each Jin-Gitaxias of itself
#[test]
#[ignore = "advs7: the once-each-turn mark is shared by all copies of Jin-Gitaxias, open"]
fn a_second_jin_gitaxias_has_its_own_trigger() {
    let mut g = seats(&["jin_gitaxias", KR]);
    lands(&mut g, P, "Island", 12, false);
    perm(&mut g, P, "Jin-Gitaxias, Progress Tyrant");
    for want in [2, 4] {
        let c = hand(&mut g, P, &["Mind Stone"])[0];
        assert!(brain::do_cast(&mut g, P, c, None).unwrap());
        settle(&mut g);
        assert_eq!(named(&g, P, "Mind Stone").len(), want, "{:?}", g.log);
        let j = perm(&mut g, P, "Jin-Gitaxias, Progress Tyrant");
        g.perm_mut(j).name = "Jin copy"; // no legend rule
    }
}

// ------------------------------------------------------------------ attack triggers

/// creatures put onto the battlefield attacking join once, tapped
#[test]
fn attackers_that_join_deal_their_damage_once() {
    for (names, want) in [
        (&["Hanweir Garrison"][..], 4),
        (&["Brimaz, King of Oreskos"], 4),
        (&["Paladin Class", "Hanweir Garrison"], 4),
        (&["Isshin, Two Heavens as One", "Hanweir Garrison"], 9),
    ] {
        let mut g = seats(&[KR, KRENKO]);
        for n in names {
            let m = perm(&mut g, P, n);
            g.perm_mut(m).sick = false;
        }
        settle(&mut g);
        let made = g.perms.len();
        combat::combat(&mut g, P).unwrap();
        settle(&mut g);
        assert_eq!(40 - g.player(Q).life, want, "{names:?}: {:?}", g.log);
        assert!((made..g.perms.len()).all(|i| g.perms[i].tapped), "{names:?}");
    }
}

// ------------------------------------------------------------------ combo readings

/// Rule of Law: Goblin Engineer and then Godo are two spells
#[test]
#[ignore = "advs7: the Welder and Engineer line ignores a one-spell lock, open"]
fn the_welder_line_counts_its_two_spells() {
    let ready = |lock: Option<&str>| {
        let mut g = seats(&[KR, KRENKO, EDGAR, CHU]);
        for n in ["Goblin Welder", "Mind Stone", "Sol Ring"] {
            let m = perm(&mut g, P, n);
            g.perm_mut(m).sick = false;
        }
        lands(&mut g, P, "Mountain", 12, false);
        hand(&mut g, P, &["Godo, Bandit Warlord", "Goblin Engineer"]);
        library(&mut g, P, &["Mountain", "Helm of the Host", "Hammer of Nazahn"]);
        if let Some(n) = lock {
            perm(&mut g, Q, n);
        }
        settle(&mut g);
        combos::ready_to_go(&g, P, combos::combo_index("Goblin Welder + Goblin Engineer, then Godo").unwrap())
    };
    assert!(ready(None), "control");
    assert!(!ready(Some("Rule of Law")));
}

/// the odds are worked out beside the game: they are the same each time and leave its dice alone
#[test]
fn urzas_odds_do_not_touch_the_game() {
    let mut g = seats(&["urza-mono-blue-artifacts", KR, KRENKO, EDGAR]);
    lands(&mut g, P, "Island", 3, false);
    let mut names = vec!["Walking Ballista", "Fabricate", "Trinket Mage", "Mystic Forge", "The One Ring", "Brainstorm"];
    names.extend(["Sensei's Divining Top", "Thought Monitor", "Thoughtcast", "Ponder"]);
    names.extend(["Island"; 45]);
    names.extend(["Counterspell"; 15]);
    names.extend(["Mind Stone"; 22]);
    library(&mut g, P, &names);
    for n in ["Urza, Lord High Artificer", "Basalt Monolith", "Rings of Brighthearth"] {
        let m = perm(&mut g, P, n);
        g.perm_mut(m).sick = false;
    }
    let mut twin = g.clone();
    let odds: Vec<f64> = (0..3).map(|_| urza_loop::chance(&g, P, &[]).unwrap()).collect();
    assert!(odds[0] > 0.0 && odds.iter().all(|&o| o == odds[0]), "{odds:?}");
    for _ in 0..50 {
        assert_eq!(g.rng.random().to_bits(), twin.rng.random().to_bits());
    }
}

// ------------------------------------------------------------------ leaving players

/// two holders of exiled cards leave at once: what they held returns to the owner still there
#[test]
fn two_players_who_leave_at_once_give_back_what_they_held() {
    let mut g = seats(&[KR, KRENKO, EDGAR, CHU]);
    let light = card(&g, "Banishing Light");
    for (holder, prey) in [(R, "Steel Hellkite"), (Q, "Rhystic Study")] {
        perm(&mut g, S, prey);
        settle(&mut g);
        zones::enter(&mut g, holder, light, zones::Enter::default()).unwrap();
        settle(&mut g);
        assert!(!has(&g, S, prey), "control: {:?}", g.log);
    }
    for q in [Q, R] {
        g.player_mut(q).life = 0;
    }
    life::check_state(&mut g).unwrap();
    settle(&mut g);
    assert!(!g.player(Q).alive && !g.player(R).alive);
    assert!(has(&g, S, "Steel Hellkite") && has(&g, S, "Rhystic Study"), "{:?}", g.log);
}

/// a card held by an Oblivion Ring effect whose own owner has left stays away when the holder leaves
#[test]
fn a_held_card_whose_owner_left_does_not_return() {
    let mut g = seats(&[KR, KRENKO, EDGAR, CHU]);
    perm(&mut g, R, "Steel Hellkite");
    comes(&mut g, Q, "Banishing Light");
    assert!(!has(&g, R, "Steel Hellkite"), "control: {:?}", g.log);
    leaves(&mut g, R);
    leaves(&mut g, Q);
    assert!(g.players.iter().all(|q| q.perms.iter().all(|&m| g.perm(m).name != "Steel Hellkite")), "{:?}", g.log);
}

/// CR 800.4a: a commander another player reanimated is exiled as that player leaves; its owner may move it to the
/// command zone (903.9a)
#[test]
fn a_reanimated_commander_goes_home_when_its_holder_leaves() {
    let mut g = seats(&[KR, KRENKO, EDGAR]);
    let c = g.player(R).cmd;
    g.player_mut(R).set_cmd_zone(c, false);
    zones::enter(&mut g, Q, c, zones::Enter { orig: Some(R), ..Default::default() }).unwrap();
    settle(&mut g);
    assert!(named(&g, Q, "Edgar Markov").len() == 1, "control");
    leaves(&mut g, Q);
    assert!(g.player(R).cmd_zone_of(c), "{:?}", g.log);
    assert!(named(&g, R, "Edgar Markov").is_empty() && named(&g, P, "Edgar Markov").is_empty());
}

/// Treasures stolen from hand to hand while players leave: a full account kept beside the game agrees, 3000 times
#[test]
fn treasure_loans_agree_with_a_full_account() {
    let mut d = Dice::new(7);
    for run in 0..3000 {
        let mut g = seats(&[KR, KRENKO, EDGAR, CHU]);
        let mut held = [[0u32; 4]; 4]; // held[holder][owner]
        for (q, row) in held.iter_mut().enumerate() {
            row[q] = d.roll(4) as u32;
            g.player_mut(PlayerId(q as u8)).treasures = row[q];
        }
        let mut alive = [true; 4];
        for _ in 0..7 {
            if d.roll(4) == 0 && alive.iter().filter(|&&a| a).count() > 2 {
                let q = d.roll(4) as usize;
                if !std::mem::take(&mut alive[q]) {
                    continue;
                }
                g.player_mut(PlayerId(q as u8)).life = 0;
                life::check_state(&mut g).unwrap();
                held.iter_mut().for_each(|row| row[q] = 0);
                for o in 0..4 {
                    let n = std::mem::take(&mut held[q][o]);
                    held[o][o] += if alive[o] { n } else { 0 };
                }
            } else {
                let (t, v) = (d.roll(4) as usize, d.roll(4) as usize);
                if t == v || !alive[t] || !alive[v] {
                    continue;
                }
                steal_token_artifacts(&mut g, PlayerId(t as u8), PlayerId(v as u8));
                for o in 0..4 {
                    held[t][o] += std::mem::take(&mut held[v][o]);
                }
            }
            for q in (0..4).filter(|&q| alive[q]) {
                let want: u32 = held[q].iter().sum();
                assert_eq!(g.player(PlayerId(q as u8)).treasures, want, "run {run} seat {q}: {held:?}");
            }
        }
    }
}
