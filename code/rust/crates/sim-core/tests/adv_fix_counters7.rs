//! Adversarial tests for the fifth counterspell, redirect and priority-stop repair round.
mod play_common;

use play_common::*;
use sim_core::cards::Types;
use sim_core::control::Request as Req;
use sim_core::engine::zones::Enter;
use sim_core::engine::{cast, stack, turn, values, zones};
use sim_core::ids::CardId;
use sim_core::state::{CastLock, Ctx, DataKey, LockEnd, LockKind, StackKind, Step, Val};
use std::sync::{Arc, Mutex};

fn game() -> Game {
    let mut g = table(&["tymna_esior", "seph", "zirda"]);
    g.active = Some(P1);
    g.step = Step::Main1;
    for p in [P0, P1, P2] {
        g.player_mut(p).hand.clear();
    }
    g
}

type Eye = Box<dyn FnMut(&Game, &Req) -> Answer + Send>;

/// a person who sees the game with each question
struct Watch(Mutex<Eye>);

impl Human for Watch {
    fn ask(&self, g: &Game, _: PlayerId, r: Req) -> Answer {
        (self.0.lock().unwrap())(g, &r)
    }
    fn tell(&self, _: PlayerId, _: &'static str, _: &str) {}
    fn autopass(&self) -> Option<&'static str> {
        Some("all")
    }
}

fn watch(g: &mut Game, p: PlayerId, f: impl FnMut(&Game, &Req) -> Answer + Send + 'static) {
    g.humans.add(p, Arc::new(Watch(Mutex::new(Box::new(f)))));
}

fn is_priority(r: &Req) -> bool {
    r.kind == "priority" || r.kind == "respond"
}

/// a person who casts the first card in their hand once `when` holds, choosing what holds `want`
fn answers(
    g: &mut Game,
    p: PlayerId,
    want: &'static str,
    when: impl Fn(&Game) -> bool + Send + 'static,
) -> Arc<Mutex<Vec<String>>> {
    let log = Arc::new(Mutex::new(vec![]));
    let seen = log.clone();
    let mut done = false;
    watch(g, p, move |g, r| {
        seen.lock().unwrap().push(format!("{} | {} | {:?}", r.kind, r.prompt, r.choices));
        if is_priority(r) {
            let go = !done && when(g);
            done |= go;
            Answer::Action(if go { json!({"do":"cast","card":0}) } else { json!({"do":"pass"}) })
        } else if r.choices.is_empty() {
            Answer::Yes
        } else {
            Answer::Pick(r.choices.iter().position(|c| c.contains(want)).unwrap_or(0))
        }
    });
    log
}

fn top_is(g: &Game, kind: StackKind) -> bool {
    g.stack.last().is_some_and(|x| x.kind == kind)
}

fn on_stack(g: &mut Game, p: PlayerId, name: &str, ctx: Ctx) -> u32 {
    let c = take(g, p, name);
    let it = stack::spell_item(g, p, c, ctx, 3.0);
    stack::push_item(g, it)
}

/// every zone of every player that holds card c
fn zones_of(g: &Game, c: CardId) -> Vec<String> {
    let mut v = vec![];
    for q in &g.players {
        let mut at = |z: &str, n: usize| v.extend((0..n).map(|_| format!("P{} {z}", q.id.0)));
        at("hand", q.hand.iter().filter(|&&x| x == c).count());
        at("gy", q.gy.iter().filter(|&&x| x == c).count());
        at("library", q.library.iter().filter(|&&x| x == c).count());
        at("exile", q.exile.iter().filter(|&&x| x == c).count());
        at("battlefield", q.perms.iter().chain(&q.lands).filter(|&&m| g.perm(m).cd == Some(c)).count());
    }
    v
}

fn silence(g: &mut Game, p: PlayerId) {
    let end = LockEnd::Turn(g.turn_stamp());
    g.player_mut(p).cast_locks.push(CastLock { kind: LockKind::AllSpells, end });
    g.locks_used = true;
}

// ------------------------------------------------------------------ copiers (Kitsa, Stella Lee)

fn copier(g: &mut Game, name: &str) -> PermId {
    let m = perm(g, P1, name);
    g.perm_mut(m).eot_pt = (3, 0);
    lands(g, P1, "Swamp", 4, false);
    if name.starts_with("Stella") {
        let c = take(g, P1, "Dark Ritual");
        g.player_mut(P1).turn_casts = Some((g.turn_stamp(), vec![c; 3]));
        g.player_mut(P1).spells_this_turn = 3;
    }
    m
}

/// CR 602.2b, 601.2h: {2} and {T} are paid as the ability is activated, before anyone may respond
fn copier_pays_first(name: &'static str) {
    let mut g = game();
    let m = copier(&mut g, name);
    hand(&mut g, P0, &["Swords to Plowshares"]);
    pool(&mut g, P0, &[('W', 1)]);
    let seen = Arc::new(Mutex::new(vec![]));
    let s = seen.clone();
    watch(&mut g, P0, move |g, r| {
        if is_priority(r) && top_is(g, StackKind::Ability) {
            s.lock().unwrap().push(g.perm(m).tapped);
        }
        if is_priority(r) { Answer::Action(json!({"do":"pass"})) } else { Answer::Pick(0) }
    });
    let c = hand(&mut g, P1, &["Night's Whisper"])[0];
    cast::cast_card(&mut g, P1, c, "hand", Ctx::default()).unwrap();
    let seen = seen.lock().unwrap().clone();
    assert!(!seen.is_empty(), "{name}: the AI's copy ability never went on the stack");
    assert!(seen.iter().all(|&t| t), "{name}: untapped while its own ability waits on the stack");
}

#[test]
#[ignore = "advc7: the AI taps and pays for Kitsa only as the copy ability resolves, open"]
fn an_ais_kitsa_pays_before_the_responses() {
    copier_pays_first("Kitsa, Otterball Elite");
}

#[test]
#[ignore = "advc7: the AI taps Stella Lee only as the copy ability resolves, open"]
fn an_ais_stella_lee_pays_before_the_responses() {
    copier_pays_first("Stella Lee, Wild Card");
}

/// the spell is countered in response to the copy ability: there is nothing left to copy
fn copier_needs_its_spell(name: &'static str) {
    let mut g = game();
    copier(&mut g, name);
    hand(&mut g, P0, &["Counterspell"]);
    pool(&mut g, P0, &[('U', 2)]);
    let log = answers(&mut g, P0, "Night's Whisper", |g| top_is(g, StackKind::Ability));
    let c = hand(&mut g, P1, &["Night's Whisper"])[0];
    cast::cast_card(&mut g, P1, c, "hand", Ctx::default()).unwrap();
    assert!(g.player(P0).hand.is_empty(), "{name}: Counterspell was cast: {:?}", log.lock().unwrap());
    assert!(g.player(P1).hand.is_empty(), "{name}: copied a spell that was already countered");
}

#[test]
#[ignore = "advc7: Kitsa copies a target that was countered in response, open"]
fn an_ais_kitsa_does_not_copy_a_countered_spell() {
    copier_needs_its_spell("Kitsa, Otterball Elite");
}

#[test]
#[ignore = "advc7: Stella Lee copies a target that was countered in response, open"]
fn an_ais_stella_lee_does_not_copy_a_countered_spell() {
    copier_needs_its_spell("Stella Lee, Wild Card");
}

// ------------------------------------------------------------------ Teleportation Circle

/// a card P1 controls that belongs to P0
fn borrowed(g: &mut Game, name: &str) -> PermId {
    let c = take(g, P0, name);
    zones::enter(g, P1, c, Enter { orig: Some(P0), sick: false, ..Default::default() }).unwrap();
    perms_named(g, P1, name)[0]
}

#[test]
#[ignore = "advc7: Teleportation Circle blinks a stolen rock back to its owner, open"]
fn the_circle_does_not_give_back_a_stolen_mana_rock() {
    let mut g = game();
    let circle = perm(&mut g, P1, "Teleportation Circle");
    let ring = borrowed(&mut g, "Sol Ring");
    g.perm_mut(ring).tapped = true;
    turn::end_step(&mut g, P1).unwrap();
    let _ = circle;
    assert!(has_perm(&g, P1, "Sol Ring"), "blinked back to its owner");
}

#[test]
#[ignore = "advc7: a flicker blinks a stolen creature back to its owner, open"]
fn a_flicker_does_not_give_back_a_stolen_creature() {
    for key in ["seph", "zirda", "brago-azorius-blink-control"] {
        let mut g = table(&["tymna_esior", key, "zirda"]);
        g.active = Some(P1);
        g.step = Step::Main1;
        perm(&mut g, P1, "Teleportation Circle");
        borrowed(&mut g, "Wall of Omens");
        turn::end_step(&mut g, P1).unwrap();
        assert!(has_perm(&g, P1, "Wall of Omens"), "{key}: blinked back to its owner");
    }
}

#[test]
fn the_circle_does_not_blink_a_mana_creature_as_a_rock() {
    let mut bad = vec![];
    let db = db();
    let dorks: Vec<String> = (0..db.len())
        .map(|i| db.get(CardId(i as u16)))
        .filter(|d| d.creature && d.tags.str(sim_core::tag::Tag::Rock).is_some() && !d.land)
        .map(|d| d.name.to_string())
        .take(40)
        .collect();
    for name in &dorks {
        let mut g = game();
        perm(&mut g, P1, "Teleportation Circle");
        let m = perm(&mut g, P1, name);
        g.perm_mut(m).tapped = true;
        g.perm_mut(m).plus = 1;
        turn::end_step(&mut g, P1).unwrap();
        if !g.perm(m).on_bf {
            bad.push(name.clone());
        }
    }
    assert!(bad.is_empty(), "{bad:?} of {dorks:?}");
}

// ------------------------------------------------------------------ Hullbreaker Horror

#[test]
#[ignore = "advc7: Hullbreaker Horror counters the spell in place of returning it, open"]
fn hullbreaker_returns_the_spell_a_person_picks() {
    let mut bad = vec![];
    for name in ["Demonic Tutor", "Supreme Verdict"] {
        let mut g = game();
        perm(&mut g, P0, "Hullbreaker Horror");
        let id = on_stack(&mut g, P1, name, Ctx::default());
        let c = g.stack.iter().find(|x| x.id == id).unwrap().card.unwrap();
        watch(&mut g, P0, move |_, r| {
            if is_priority(r) {
                return Answer::Action(json!({"do":"pass"}));
            }
            match r.choices.iter().position(|x| x.contains("return target spell") || x.contains(name)) {
                Some(i) => Answer::Pick(i),
                None => Answer::Pick(0),
            }
        });
        let b = hand(&mut g, P0, &["Brainstorm"])[0];
        cast::cast_card(&mut g, P0, b, "hand", Ctx::default()).unwrap();
        stack::settle_stack(&mut g).unwrap();
        if !g.player(P1).hand.contains(&c) {
            bad.push(format!("{name}: {:?}", zones_of(&g, c)));
        }
    }
    assert!(bad.is_empty(), "not returned to its owner's hand: {bad:?}");
}

// ------------------------------------------------------------------ compiled triggers with modes

#[test]
#[ignore = "advc7: a person's modal trigger with a target does nothing, open"]
fn a_modal_landfall_trigger_targets_its_creature() {
    let mut bad = vec![];
    for (name, person) in [
        ("Retreat to Kazandu", false),
        ("Retreat to Kazandu", true),
        ("Retreat to Hagra", false),
        ("Retreat to Hagra", true),
    ] {
        let mut g = game();
        perm(&mut g, P1, name);
        let m = perm(&mut g, P1, "Grave Titan");
        let (life, foe) = (g.player(P1).life, g.player(P0).life);
        let asked = Arc::new(Mutex::new(vec![]));
        if person {
            let a = asked.clone();
            watch(&mut g, P1, move |_, r| {
                a.lock().unwrap().push(format!("{} {:?}", r.prompt, r.choices));
                if is_priority(r) { Answer::Action(json!({"do":"pass"})) } else { Answer::Pick(0) }
            });
        }
        let l = hand(&mut g, P1, &["Forest"])[0];
        g.player_mut(P1).hand.clear();
        turn::play_land_card(&mut g, P1, l, "plays").unwrap();
        stack::settle_stack(&mut g).unwrap();
        let x = g.perm(m);
        let done = x.plus > 0 || x.eot_pt.0 > 0 || g.player(P1).life != life || g.player(P0).life != foe;
        if !done {
            bad.push(format!("{name}, person {person}: nothing happened; {:?}", asked.lock().unwrap()));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

// ------------------------------------------------------------------ a refused cast loses nothing

#[test]
#[ignore = "advc7: a suspended card under a lock is lost, open"]
fn a_suspended_card_that_cannot_be_cast_stays_exiled() {
    let mut bad = vec![];
    for lock in ["Teferi, Time Raveler", "Drannith Magistrate", "Silence", "Rule of Law"] {
        let mut g = game();
        match lock {
            "Silence" => silence(&mut g, P1),
            _ => {
                perm(&mut g, P0, lock);
            }
        }
        g.step = Step::Start;
        let c = take(&mut g, P1, "Profane Tutor");
        g.player_mut(P1).exile.push(c);
        g.player_mut(P1).suspended.push((c, 1));
        if lock == "Rule of Law" {
            g.player_mut(P1).turn_casts = Some((g.turn_stamp(), vec![c]));
        }
        turn::upkeep(&mut g, P1).unwrap();
        if zones_of(&g, c) != ["P1 exile"] {
            bad.push(format!("{lock}: {:?}", zones_of(&g, c)));
        }
    }
    assert!(bad.is_empty(), "Profane Tutor left exile without being cast: {bad:?}");
}

#[test]
#[ignore = "advc7: Beseech the Mirror's card is lost under Drannith Magistrate, open"]
fn beseech_bargained_under_drannith_loses_no_card() {
    let mut g = game();
    perm(&mut g, P0, "Drannith Magistrate");
    perm(&mut g, P1, "Sol Ring");
    let want = take(&mut g, P1, "Necropotence");
    g.player_mut(P1).library = vec![want];
    lands(&mut g, P1, "Swamp", 4, false);
    let b = hand(&mut g, P1, &["Beseech the Mirror"])[0];
    cast::cast_card(&mut g, P1, b, "hand", Ctx::default()).unwrap();
    stack::settle_stack(&mut g).unwrap();
    // (the tutor needs a target; every other seat's copy of the card stays where it was)
    assert!(zones_of(&g, want).iter().any(|z| z.starts_with("P1")), "{:?}", zones_of(&g, want));
}

#[test]
#[ignore = "advc7: Gix's exiled spells are lost under Drannith Magistrate, open"]
fn gix_under_drannith_loses_no_card() {
    let mut g = game();
    perm(&mut g, P0, "Drannith Magistrate");
    let gix = perm(&mut g, P1, "Gix, Yawgmoth Praetor");
    let ring = take(&mut g, P0, "Sol Ring");
    for p in [P0, P1, P2] {
        g.player_mut(p).library = if p == P1 { vec![] } else { vec![ring; 6] };
    }
    lands(&mut g, P1, "Swamp", 7, false);
    hand(&mut g, P1, &["Swamp", "Swamp", "Swamp"]);
    let f = g.registry.get(g.perm(gix).card()).copied().unwrap().options.unwrap();
    for post in [Some(false), Some(true), None] {
        for o in f(&mut g, gix, P1, post).unwrap() {
            let mut sim = g.clone();
            sim_core::ai::act::perform(&mut sim, P1, &o.act.unwrap()).unwrap();
            stack::settle_stack(&mut sim).unwrap();
            assert_eq!(zones_of(&sim, ring).len(), 12, "{}: {:?}", o.label, zones_of(&sim, ring));
        }
    }
}

/// Silent-Blade Oni casts a card of the damaged player's hand: under a lock that player keeps it
#[test]
#[ignore = "advc7: a refused free cast leaves the card in the caster's hand, open"]
fn an_oni_under_a_lock_does_not_steal_the_card() {
    let mut g = game();
    perm(&mut g, P2, "Rule of Law");
    let oni = perm(&mut g, P1, "Silent-Blade Oni");
    let c = hand(&mut g, P0, &["Night's Whisper"])[0];
    g.player_mut(P1).turn_casts = Some((g.turn_stamp(), vec![c]));
    let f = g.registry.get(g.perm(oni).card()).copied().unwrap().combat_damage.unwrap();
    f(&mut g, oni, P1, oni, P0, 6).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(zones_of(&g, c), ["P0 hand"]);
}

/// Urza's free card is cast from exile: Drannith Magistrate stops it
#[test]
#[ignore = "advc7: Urza's free cast is asked as a cast from hand, open"]
fn an_ais_urza_casts_nothing_under_drannith() {
    let mut g = game();
    perm(&mut g, P0, "Drannith Magistrate");
    let urza = perm(&mut g, P1, "Urza, Lord High Artificer");
    let ring = take(&mut g, P1, "Sol Ring");
    g.player_mut(P1).library = vec![ring];
    sim_core::impls::t5::urza_top(&mut g, urza, P1).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(zones_of(&g, ring), ["P1 exile"]);
}

// ------------------------------------------------------------------ one count of artifacts

#[test]
#[ignore = "advc7: All That Glitters misses Treasures and artifact lands, open"]
fn metalcraft_and_glitters_count_every_artifact() {
    let mut g = game();
    lands(&mut g, P1, "Seat of the Synod", 1, false);
    g.player_mut(P1).treasures = 2;
    let titan = perm(&mut g, P1, "Grave Titan");
    let bare = values::epow(&g, titan);
    let a = perm(&mut g, P1, "All That Glitters");
    g.perm_mut(a).attached = Some(titan);
    if !g.auras.contains(&a) {
        g.auras.push(a);
    }
    assert_eq!(values::artifact_count(&g, P1), 3);
    assert_eq!(values::epow(&g, titan) - bare, 4, "three artifacts and the Aura itself");
}

#[test]
#[ignore = "advc7: the AI's metalcraft check misses Treasures, open"]
fn an_ai_with_metalcraft_from_treasures_may_cast_dispatch() {
    let mut g = game();
    perm(&mut g, P0, "Grave Titan");
    g.player_mut(P1).treasures = 3;
    lands(&mut g, P1, "Plains", 1, false);
    let c = hand(&mut g, P1, &["Dispatch"])[0];
    let s = sim_core::ai::brain::Situation::new(&g, P1);
    let o = sim_core::ai::brain::removal_options(&g, P1, &s);
    assert!(!o.is_empty(), "three Treasures are metalcraft ({c:?})");
}

#[test]
#[ignore = "advc7: Tezzeret the Seeker misses artifact lands, open"]
fn tezzerets_untap_and_ultimate_reach_artifact_lands() {
    let mut g = game();
    let seat = lands(&mut g, P1, "Seat of the Synod", 1, true)[0];
    let t = perm(&mut g, P1, "Tezzeret the Seeker");
    g.perm_mut(t).loyalty = Some(4);
    let f = g.registry.get(g.perm(t).card()).copied().unwrap().options.unwrap();
    let o = f(&mut g, t, P1, Some(false)).unwrap().into_iter().find(|o| o.label.ends_with("+1")).expect("offered");
    assert!(sim_core::ai::act::perform(&mut g, P1, &o.act.unwrap()).unwrap());
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(seat).tapped, "an artifact land is an artifact Tezzeret may untap");
}

// ------------------------------------------------------------------ a target that is no longer legal (CR 608.2b)

/// every single-target removal spell of a known deck, cast by an AI at a person's Grave Titan: in response all their
/// creatures get hexproof (Heroic Intervention), or the Titan goes back to their hand (Unsummon). The spell's one target
/// is illegal, so none of its instructions happen
#[test]
#[ignore = "advc7: removal still does its riders to a target that gained hexproof, open"]
fn removal_does_nothing_to_a_target_that_became_illegal() {
    let db = db();
    let names: std::collections::BTreeSet<String> = decks()
        .iter()
        .flat_map(|d| d.cards.iter().cloned())
        .filter(|n| {
            db.id(n).is_some_and(|c| {
                let d = db.get(c);
                (d.instant || d.sorcery) && d.tags.has(sim_core::tag::Tag::Rem) && !d.tags.has(sim_core::tag::Tag::Ctr)
            })
        })
        .collect();
    // not a removal spell with the Titan as its one target: modes, or an artifact or enchantment as the target; and Bitter
    // Triumph's 3 life is a cost
    const OTHER: [&str; 7] = [
        "Bitter Triumph",
        "Eldrazi Confluence",
        "Invoke the Divine",
        "Rakdos Charm",
        "Rending Vines",
        "You Find Some Prisoners",
        "Kozilek's Command",
    ];
    let mut bad = vec![];
    let mut held = vec![];
    for name in names.iter().filter(|n| !OTHER.contains(&n.as_str())) {
        for answer in ["Heroic Intervention", "Unsummon"] {
            let mut g = game();
            let m = perm(&mut g, P0, "Grave Titan");
            let other = perm(&mut g, P0, "Sun Titan");
            g.player_mut(P0).hand.clear();
            hand(&mut g, P0, &[answer]);
            pool(&mut g, P0, &[('G', 2), ('U', 1)]);
            let log = answers(&mut g, P0, "Grave Titan", |g| top_is(g, StackKind::Spell));
            let c = hand(&mut g, P1, &[name])[0];
            let state = |g: &Game| {
                g.players.iter().map(|q| (q.life, q.hand.len(), q.perms.len(), q.treasures)).collect::<Vec<_>>()
            };
            let mut want = state(&g);
            (want[0].1, want[1].1) = (0, 0);
            if answer == "Unsummon" {
                want[0].1 += 1;
                want[0].2 -= 1;
            }
            cast::cast_card(&mut g, P1, c, "hand", Ctx { target: Some(m), ..Ctx::default() }).unwrap();
            stack::settle_stack(&mut g).unwrap();
            if !g.player(P0).gy.iter().any(|&x| &*g.db.get(x).name == answer) {
                bad.push(format!("{name} / {answer}: no answer: {:?}", log.lock().unwrap()));
                continue;
            }
            let now = state(&g);
            let took = if g.perm(other).on_bf { "" } else { "took another creature " };
            if now == want && took.is_empty() {
                held.push(name.clone());
            } else {
                bad.push(format!("{name} / {answer}: {took}(life, hand, permanents, Treasures) {want:?} -> {now:?}"));
            }
        }
    }
    assert!(bad.is_empty(), "{} held, {} did not:\n{}", held.len(), bad.len(), bad.join("\n"));
}

// ------------------------------------------------------------------ Spellskite and Return the Favor reach abilities

fn ability_at(g: &mut Game, by: PermId, at: PermId) -> u32 {
    let c = g.perm(by).cd.unwrap();
    let o = g.perm(by).owner;
    let mut it = stack::spell_item(g, o, c, Ctx { source: Some(by), target: Some(at), ..Ctx::default() }, 5.0);
    (it.kind, it.zone, it.generic) = (StackKind::Ability, "ability", false);
    stack::push_item(g, it)
}

#[test]
#[ignore = "advc7: Spellskite is not offered for an activated ability, open"]
fn spellskite_can_take_the_target_of_an_activated_ability() {
    let mut g = game();
    let titan = perm(&mut g, P0, "Grave Titan");
    let skite = perm(&mut g, P0, "Spellskite");
    let src = perm(&mut g, P1, "Walking Ballista");
    seat(&mut g, P0, vec![]);
    pool(&mut g, P0, &[('U', 1)]);
    ability_at(&mut g, src, titan);
    let list = sim_core::human::abilities::permanent_abilities(&g, P0, skite);
    assert!(list.iter().any(|a| a.label.contains("Spellskite")), "\"target spell or ability\"");
}

// ------------------------------------------------------------------ permissions

/// two Voidwalkers each let P0 play a Sol Ring this turn, one of P1's and one of P2's: casting the first leaves the other
#[test]
fn one_cast_uses_one_dauthi_permission() {
    let mut g = game();
    g.active = Some(P0);
    seat(&mut g, P0, vec![]);
    let c = take(&mut g, P1, "Sol Ring");
    for q in [P1, P2] {
        let m = perm(&mut g, P0, "Dauthi Voidwalker");
        g.player_mut(q).exile.push(c);
        let list = vec![Val::Stamp(g.turn_stamp()), Val::Card(c)];
        g.perm_mut(m).data.set(DataKey::Dauthi, Val::List(list));
    }
    let why = sim_core::human::human::apply(&mut g, P0, &json!({"do":"cast","card":c.0,"zone":"ex"})).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(has_perm(&g, P0, "Sol Ring"), "{why:?}");
    assert!(sim_core::human::gaps_c::exile_permits(&g, P0, c).is_some(), "the other permission is gone too");
}

/// the freely cast card is countered into exile: a new object, and the permission that let P0 cast it is spent
#[test]
#[ignore = "advc7: a card countered into exile may be cast free again, open"]
fn a_permission_is_spent_by_a_main_phase_cast() {
    let mut bad = vec![];
    for by in ["Urza", "Dauthi"] {
        let mut g = game();
        g.active = Some(P0);
        answers(&mut g, P0, "", |_| false);
        let c = take(&mut g, P0, "Sol Ring");
        g.player_mut(P0).exile.push(c);
        if by == "Urza" {
            g.player_mut(P0).free_play.push(c);
        } else {
            let m = perm(&mut g, P0, "Dauthi Voidwalker");
            let list = vec![Val::Stamp(g.turn_stamp()), Val::Card(c)];
            g.perm_mut(m).data.set(DataKey::Dauthi, Val::List(list));
        }
        hand(&mut g, P1, &["Dissipate"]);
        pool(&mut g, P1, &[('U', 3)]);
        answers(&mut g, P1, "Sol Ring", |g| top_is(g, StackKind::Spell));
        sim_core::human::human::apply(&mut g, P0, &json!({"do":"cast","card":c.0,"zone":"ex"})).unwrap();
        assert!(g.player(P0).exile.contains(&c) && g.player(P1).hand.is_empty(), "{:?}", zones_of(&g, c));
        if sim_core::human::gaps_c::exile_permits(&g, P0, c).is_some() {
            bad.push(by);
        }
    }
    assert!(bad.is_empty(), "may be cast again: {bad:?}");
}

/// a response cast free from exile and returned by Reprieve goes to its owner's hand
#[test]
#[ignore = "advc7: a card cast from exile and returned to hand goes back to exile, open"]
fn a_waived_response_returned_by_reprieve_goes_to_hand() {
    let mut g = game();
    let mine = perm(&mut g, P0, "Grave Titan");
    perm(&mut g, P1, "Sun Titan");
    let c = take(&mut g, P0, "Misdirection");
    g.player_mut(P0).exile.push(c);
    g.player_mut(P0).free_play.push(c);
    let mut done = false;
    watch(&mut g, P0, move |g, r| {
        if is_priority(r) {
            let go = !done && top_is(g, StackKind::Spell);
            done |= go;
            return Answer::Action(if go { json!({"do":"cast","zone":"ex","card":c.0}) } else { json!({"do":"pass"}) });
        }
        Answer::Pick(r.choices.iter().position(|x| x.contains("Sun Titan")).unwrap_or(0))
    });
    hand(&mut g, P2, &["Reprieve"]);
    pool(&mut g, P2, &[('W', 3)]);
    let log = answers(&mut g, P2, "Misdirection", move |g| g.stack.last().is_some_and(|x| x.card == Some(c)));
    let swords = hand(&mut g, P1, &["Swords to Plowshares"])[0];
    cast::cast_card(&mut g, P1, swords, "hand", Ctx { target: Some(mine), ..Ctx::default() }).unwrap();
    assert!(g.player(P2).gy.len() == 1, "Reprieve: {:?}", log.lock().unwrap());
    assert!(g.player(P0).hand.contains(&c), "{:?}", zones_of(&g, c));
}

// ------------------------------------------------------------------ choices of a person

/// Venser: "return target spell or permanent" is no "you may" and no "up to one", and Venser himself is a permanent
#[test]
#[ignore = "advc7: Venser offers no target and leaves itself out, open"]
fn venser_offers_a_person_exactly_the_legal_targets() {
    let mut g = game();
    perm(&mut g, P1, "Sol Ring");
    perm(&mut g, P1, "Wall of Omens");
    let log = answers(&mut g, P0, "Sol Ring", |_| false);
    let c = take(&mut g, P0, "Venser, Shaper Savant");
    zones::enter(&mut g, P0, c, Default::default()).unwrap();
    stack::settle_stack(&mut g).unwrap();
    let log = log.lock().unwrap();
    let q = log.iter().find(|x| x.contains("Venser") && x.contains("Sol Ring")).expect("asked");
    assert!(q.contains("Venser, Shaper Savant") && q.matches("Venser").count() > 1, "Venser is a legal target: {q}");
}

/// cancelling a copy spell at its target costs nothing
#[test]
fn cancelling_a_copy_spell_costs_nothing() {
    for name in ["Twincast", "Flare of Duplication", "Return the Favor"] {
        let mut g = game();
        for n in ["Night's Whisper", "Divination"] {
            on_stack(&mut g, P1, n, Ctx::default());
        }
        let c = hand(&mut g, P0, &[name])[0];
        pool(&mut g, P0, &[('U', 4), ('R', 4)]);
        let mut tried = false;
        watch(&mut g, P0, move |_, r| {
            if is_priority(r) {
                let go = !std::mem::replace(&mut tried, true);
                return Answer::Action(if go { json!({"do":"cast","card":0}) } else { json!({"do":"pass"}) });
            }
            if r.choices.is_empty() { Answer::No } else { Answer::Decline }
        });
        let last = hand(&mut g, P1, &["Demonic Tutor"])[0];
        cast::cast_card(&mut g, P1, last, "hand", Ctx::default()).unwrap();
        assert!(g.player(P0).hand.contains(&c), "{name}: the card is gone");
        assert_eq!(pool_total(&g, P0), 8, "{name}: mana was spent");
    }
}

// ------------------------------------------------------------------ the copy pass

/// the trial of a copy never touches the game: its random numbers, its statistics, its log
#[test]
fn a_copy_pass_trial_leaves_the_game_alone() {
    let mut runs = vec![];
    for person in [false, true] {
        let mut g = game();
        if person {
            hand(&mut g, P0, &["Counterspell"]);
            pool(&mut g, P0, &[('U', 2)]);
            seat(&mut g, P0, (0..200).map(|_| pass()).collect());
        }
        let c = take(&mut g, P1, "Gamble");
        for _ in 0..3 {
            cast::copy_spell(&mut g, P1, c, None, false).unwrap();
        }
        runs.push(format!("{:?}", g.rng));
    }
    assert_eq!(runs[0], runs[1], "a person at the table changed the random numbers the copies use");
}

/// a person is asked again before the copy that kills them, wherever in a batch of forty it is
#[test]
fn two_people_are_each_asked_again_before_the_copy_that_kills_them() {
    let mut g = game();
    let asked = Arc::new(Mutex::new(vec![]));
    for (p, life) in [(P0, 17), (P2, 23)] {
        hand(&mut g, p, &["Counterspell"]);
        pool(&mut g, p, &[('U', 2)]);
        g.player_mut(p).life = life;
        let a = asked.clone();
        watch(&mut g, p, move |g, r| {
            if is_priority(r) {
                a.lock().unwrap().push((p, g.player(p).life));
            }
            if is_priority(r) { Answer::Action(json!({"do":"pass"})) } else { Answer::Pick(0) }
        });
    }
    let c = take(&mut g, P1, "Grapeshot");
    for q in [P0, P2] {
        for _ in 0..40 {
            if g.over || !g.player(q).alive {
                break;
            }
            let it = Ctx { face: Some(q), ..Ctx::default() };
            cast::copy_spell(&mut g, P1, c, Some(&it), false).unwrap();
        }
    }
    let asked = asked.lock().unwrap().clone();
    println!("{asked:?}");
    assert!(asked.contains(&(P0, 1)), "{asked:?}");
}

// ------------------------------------------------------------------ casts during a resolution, and what is copied

/// Teferi, Time Raveler: an opponent casts only when they could cast a sorcery, so not while another spell resolves
#[test]
#[ignore = "advc7: Teferi does not stop a cast while a spell resolves, open"]
fn teferi_stops_a_free_cast_during_a_resolution() {
    let mut g = game();
    perm(&mut g, P0, "Teferi, Time Raveler");
    perm(&mut g, P1, "Sol Ring");
    let want = take(&mut g, P1, "Necropotence");
    g.player_mut(P1).library = vec![want];
    lands(&mut g, P1, "Swamp", 4, false);
    let b = hand(&mut g, P1, &["Beseech the Mirror"])[0];
    cast::cast_card(&mut g, P1, b, "hand", Ctx::default()).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!has_perm(&g, P1, "Necropotence"), "cast while Beseech the Mirror was resolving");
}

/// CR 707.10: a copy of a spell has its X
#[test]
#[ignore = "advc7: the AI's copy of a spell with X has X = 0, open"]
fn an_ais_jin_gitaxias_copies_x() {
    let mut g = game();
    perm(&mut g, P1, "Jin-Gitaxias, Progress Tyrant");
    let c = hand(&mut g, P1, &["Walking Ballista"])[0];
    g.last_x = 6; // the mana paid for {X}{X}, which the Ballista reads
    cast::cast_card(&mut g, P1, c, "hand", Ctx { x: 3, ..Ctx::default() }).unwrap();
    stack::settle_stack(&mut g).unwrap();
    let v: Vec<i32> = perms_named(&g, P1, "Walking Ballista").iter().map(|&m| g.perm(m).plus).collect();
    assert_eq!(v, vec![3, 3]);
}

#[test]
#[ignore = "advc7: Return the Favor is not offered for an ability, open"]
fn return_the_favor_can_redirect_an_ability() {
    let mut g = game();
    let titan = perm(&mut g, P0, "Grave Titan");
    perm(&mut g, P2, "Sun Titan");
    let src = perm(&mut g, P1, "Walking Ballista");
    let c = hand(&mut g, P0, &["Return the Favor"])[0];
    pool(&mut g, P0, &[('R', 4)]);
    let log = answers(&mut g, P0, "Sun Titan", |g| top_is(g, StackKind::Ability));
    stack::ability_window(&mut g, P1, Some(src), "1 damage", Some(5.0), Some(titan)).unwrap();
    assert!(
        !g.player(P0).hand.contains(&c),
        "\"target spell or ability with a single target\": {:?}",
        log.lock().unwrap()
    );
}

// ------------------------------------------------------------------ enters triggers: the target answered

/// every permanent of an owned or tier 6 deck whose enters trigger an AI aims at a person's Grave Titan: with hexproof in
/// response nothing of theirs moves, and with the Titan gone no other creature is taken instead
#[test]
fn an_enter_trigger_does_not_reach_an_answered_target() {
    let db = db();
    let t6 = tier("t6");
    let mine = [
        "arzakon",
        "captain_sisay",
        "jin_gitaxias",
        "lurrus",
        "mikaeus",
        "molecule_man",
        "noctis",
        "tymna_esior",
        "zirda",
    ];
    let extra =
        ["Fiend Hunter", "All-Fates Stalker", "Touch the Spirit Realm", "Loki's Scepter", "Ravenous Chupacabra"];
    let names: std::collections::BTreeSet<String> = decks()
        .iter()
        .filter(|d| mine.contains(&&*d.key) || t6.contains(&&*d.key))
        .flat_map(|d| d.cards.iter().cloned())
        .chain(extra.iter().map(|x| x.to_string()))
        .filter(|n| db.id(n).is_some_and(|c| db.get(c).perm && !db.get(c).land))
        .collect();
    let (mut bad, mut held) = (vec![], vec![]);
    for name in &names {
        for answer in ["Heroic Intervention", "Unsummon"] {
            let mut g = game();
            let m = perm(&mut g, P0, "Grave Titan");
            let other = perm(&mut g, P0, "Sun Titan");
            g.perm_mut(m).plus = 4;
            g.player_mut(P0).hand.clear();
            hand(&mut g, P0, &[answer]);
            pool(&mut g, P0, &[('G', 2), ('U', 1)]);
            answers(&mut g, P0, "Grave Titan", move |g| {
                g.stack
                    .last()
                    .is_some_and(|x| x.kind == StackKind::Trigger && x.controller == P1 && x.ctx.target == Some(m))
            });
            let c = take(&mut g, P1, name);
            let life = g.player(P0).life;
            if zones::enter(&mut g, P1, c, Enter { was_cast: true, ..Default::default() }).is_err() {
                continue;
            }
            if stack::settle_stack(&mut g).is_err() || !g.player(P0).hand.iter().all(|&x| &*g.db.get(x).name != answer)
            {
                continue; // it was never aimed at the Titan
            }
            let theirs = |x: PermId| g.perm(x).on_bf && g.perm(x).owner == P0;
            let ok = theirs(other)
                && g.player(P0).life == life
                && (answer == "Unsummon" || (theirs(m) && g.perm(m).plus == 4 && !g.perm(m).tapped));
            if name == "Archon of Cruelty" {
                continue; // it targets a player, who sacrifices a creature
            }
            if ok { held.push(format!("{name}/{answer}")) } else { bad.push(format!("{name} / {answer}")) }
        }
    }
    println!("held: {held:?}");
    assert!(held.len() > 6, "the triggers were never aimed: {held:?}");
    assert!(bad.is_empty(), "{bad:?}");
}

/// a doubled removal trigger of an AI takes two creatures, with a person at the table as without one
#[test]
#[ignore = "advc7: both of an AI's doubled triggers take one target, open"]
fn an_ais_doubled_removal_triggers_spread_their_targets() {
    let mut bad = vec![];
    let names = [
        ("Solitude", "Grave Titan"),
        ("Ravenous Chupacabra", "Grave Titan"),
        ("Noxious Gearhulk", "Grave Titan"),
        ("Fiend Hunter", "Grave Titan"),
        ("All-Fates Stalker", "Grave Titan"),
        ("Loki's Scepter", "Grave Titan"),
        ("Meteor Golem", "Grave Titan"),
        ("Skyclave Apparition", "Dark Confidant"),
        ("Zealous Conscripts", "Grave Titan"),
    ];
    for (name, prey) in names {
        let mut left = vec![];
        for person in [false, true] {
            let mut g = game();
            for _ in 0..2 {
                perm(&mut g, P0, prey);
            }
            g.player_mut(P0).hand.clear();
            if person {
                watch(
                    &mut g,
                    P0,
                    |_, r| {
                        if is_priority(r) { Answer::Action(json!({"do":"pass"})) } else { Answer::Pick(0) }
                    },
                );
            }
            perm(&mut g, P1, "Panharmonicon");
            let c = take(&mut g, P1, name);
            zones::enter(&mut g, P1, c, Default::default()).unwrap();
            stack::settle_stack(&mut g).unwrap();
            left.push(perms_named(&g, P0, prey).len());
        }
        if left != [0, 0] {
            bad.push(format!("{name}: of two {prey}, left without a person {}, with one {}", left[0], left[1]));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// a loyalty ability that was countered leaves no target behind for the next one
#[test]
fn a_countered_loyalty_ability_leaves_no_aim() {
    let mut g = game();
    perm(&mut g, P0, "Grave Titan");
    let u = perm(&mut g, P1, "Ugin, the Ineffable");
    g.perm_mut(u).loyalty = Some(7);
    let binder = hand(&mut g, P0, &["Tishana's Tidebinder"])[0];
    pool(&mut g, P0, &[('U', 3)]);
    let log = answers(&mut g, P0, "Ugin", |g| top_is(g, StackKind::Ability));
    let f = g.registry.get(g.perm(u).card()).copied().unwrap().options.unwrap();
    let o = f(&mut g, u, P1, Some(false)).unwrap().into_iter().find(|o| o.label.ends_with("-3")).expect("offered");
    sim_core::ai::act::perform(&mut g, P1, &o.act.unwrap()).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.player(P0).hand.contains(&binder), "{:?}", log.lock().unwrap());
    assert!(has_perm(&g, P0, "Grave Titan"), "the ability was countered: {:?}", log.lock().unwrap());
    assert!(g.walker_aim.is_none());
}

/// a copy of a legendary permanent spell meets the legend rule, and leaves no card behind
#[test]
fn a_copied_legendary_artifact_keeps_one() {
    let mut g = game();
    perm(&mut g, P1, "Jin-Gitaxias, Progress Tyrant");
    let c = hand(&mut g, P1, &["Mox Amber"])[0];
    cast::cast_card(&mut g, P1, c, "hand", Ctx::default()).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(perms_named(&g, P1, "Mox Amber").len(), 1);
    assert!(g.player(P1).gy.iter().filter(|&&x| x == c).count() <= 1);
}

/// how long a person's batch pass takes per copy (printed; `--nocapture`)
#[test]
fn a_batch_of_copies_is_quick_for_a_person() {
    let mut g = game();
    for n in ["Grave Titan", "Sun Titan", "Wall of Omens", "Sol Ring", "Rhystic Study"] {
        for p in [P0, P1, P2] {
            perm(&mut g, p, n);
        }
    }
    hand(&mut g, P0, &["Counterspell", "Brainstorm", "Swords to Plowshares"]);
    lands(&mut g, P0, "Island", 8, false);
    watch(&mut g, P0, |_, r| if is_priority(r) { Answer::Action(json!({"do":"pass"})) } else { Answer::Pick(0) });
    let c = take(&mut g, P1, "Grapeshot");
    let t = std::time::Instant::now();
    for _ in 0..40 {
        cast::copy_spell(&mut g, P1, c, Some(&Ctx { face: Some(P2), ..Ctx::default() }), false).unwrap();
    }
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    println!("40 copies with a person: {ms:.1} ms");
    assert!(ms < 5000.0);
}

/// Deadly Dispute sacrifices "an artifact or creature": a Clue, a Food and an artifact land are artifacts
#[test]
#[ignore = "advc7: Deadly Dispute accepts a Treasure but no other artifact token or land, open"]
fn deadly_dispute_may_sacrifice_any_artifact() {
    let mut bad = vec![];
    for what in ["treasure", "clue", "food", "blood", "Seat of the Synod"] {
        let mut g = game();
        g.active = Some(P0);
        match what {
            "treasure" => g.player_mut(P0).treasures = 1,
            "clue" => g.player_mut(P0).clues = 1,
            "food" => g.player_mut(P0).foods = 1,
            "blood" => g.player_mut(P0).bloods = 1,
            land => {
                lands(&mut g, P0, land, 1, false);
            }
        }
        hand(&mut g, P0, &["Deadly Dispute"]);
        pool(&mut g, P0, &[('B', 2)]);
        answers(&mut g, P0, "", |_| false);
        if let Some(why) =
            sim_core::human::human::apply(&mut g, P0, &json!({"do":"cast","card":0,"zone":"hand"})).unwrap()
        {
            bad.push(format!("{what}: {why}"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// Mycosynth Lattice makes each permanent an artifact, once: lands and creatures with it, and the counted tokens stay one
#[test]
#[ignore = "advc7: Mycosynth Lattice makes nothing an artifact, open"]
fn lattice_counts_each_permanent_once() {
    let mut g = game();
    perm(&mut g, P1, "Mycosynth Lattice");
    perm(&mut g, P1, "Grave Titan");
    perm(&mut g, P1, "Sol Ring");
    lands(&mut g, P1, "Island", 2, false);
    lands(&mut g, P1, "Seat of the Synod", 1, false);
    let theirs = perm(&mut g, P0, "Grave Titan");
    g.player_mut(P1).treasures = 2;
    assert_eq!(values::artifact_count(&g, P1), 8);
    assert!(values::is_artifact_perm(&g, theirs) && values::ptypes(&g, theirs).has(Types::ARTIFACT));
}

/// two combat damage triggers of Derevi wait together: they untap two permanents, not one of them twice
#[test]
#[ignore = "advc7: two waiting triggers of an AI take one target when a person is seated, open"]
fn two_derevi_triggers_untap_two_permanents() {
    let mut left = vec![];
    for person in [false, true] {
        let mut g = game();
        g.active = Some(P1);
        g.step = Step::Combat;
        if person {
            answers(&mut g, P0, "", |_| false);
        }
        perm(&mut g, P1, "Derevi, Empyrial Tactician");
        let dorks: Vec<PermId> = ["Bloom Tender", "Selvala, Heart of the Wilds"].map(|n| perm(&mut g, P1, n)).to_vec();
        let hitters = [perm(&mut g, P1, "Serra Angel"), perm(&mut g, P1, "Serra Angel")];
        for &m in &dorks {
            g.perm_mut(m).tapped = true;
        }
        sim_core::engine::combat::resolve_combat(&mut g, P1, &hitters, P0, &hitters).unwrap();
        stack::settle_stack(&mut g).unwrap();
        left.push(dorks.iter().filter(|&&m| g.perm(m).tapped).count());
    }
    assert_eq!(left, [0, 0], "still tapped without a person, and with one");
}
