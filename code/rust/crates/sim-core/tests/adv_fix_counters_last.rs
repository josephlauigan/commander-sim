//! The last review of fix-counters-2026-12-22 (rounds 11 to 13, 58e587c20..4aa265103). Ignored tests are defects the
//! review found; the others are attacks that held. Oracle text: code/data/scryfall_cache.json.
mod play_common;

use play_common::*;
use sim_core::engine::{cast, mana, stack, turn, zones};
use sim_core::state::{Ctx, Step};
use std::sync::{Arc, Mutex};

type Eye = Box<dyn FnMut(&Game, &Request) -> Answer + Send>;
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
fn priority(r: &Request) -> bool {
    r.kind == "priority" || r.kind == "respond"
}
fn blank(mut g: Game) -> Game {
    g.active = Some(P1);
    g.step = Step::Main1;
    for p in [P0, P1, P2] {
        g.player_mut(p).hand.clear();
        g.player_mut(p).gy.clear();
    }
    g.log = Some(vec![]);
    g
}
fn game() -> Game {
    blank(table(&["tymna_esior", "seph", "loot_retired"]))
}
fn log(g: &Game) -> String {
    g.log.as_ref().unwrap().join("\n")
}
/// a person at p who takes the choices containing these words in turn (else the first), and passes
fn person(g: &mut Game, p: PlayerId, wants: &[&'static str]) {
    let mut wants: std::collections::VecDeque<_> = wants.to_vec().into();
    watch(g, p, move |_, r| {
        if priority(r) {
            return Answer::Action(json!({"do":"pass"}));
        }
        if r.choices.is_empty() {
            return Answer::Yes;
        }
        match wants.front().and_then(|w| r.choices.iter().position(|x| x.contains(w))) {
            Some(i) => {
                wants.pop_front();
                Answer::Pick(i)
            }
            None => Answer::Pick(0),
        }
    });
}
/// a person at p who casts `c` once, as soon as something is on the stack, and takes the choices containing `name`
fn responder(g: &mut Game, p: PlayerId, c: sim_core::ids::CardId, name: &'static str) {
    let mut done = false;
    watch(g, p, move |g, r| {
        if priority(r) {
            let ix = g.player(p).hand.iter().position(|&x| x == c);
            if let Some(i) = ix.filter(|_| !done && !g.stack.is_empty()) {
                done = true;
                return Answer::Action(json!({"do":"cast","card":i}));
            }
            return Answer::Action(json!({"do":"pass"}));
        }
        r.choices.iter().position(|x| x.contains(name)).map_or(Answer::Pick(0), Answer::Pick)
    });
}
fn walker(g: &mut Game, p: PlayerId, name: &str) -> PermId {
    let m = perm(g, p, name);
    g.perm_mut(m).loyalty = Some(30);
    m
}
fn labels(g: &mut Game, p: PlayerId, m: PermId) -> Vec<String> {
    let options = g.registry.get(g.perm(m).card()).unwrap().options.unwrap();
    options(g, m, p, Some(false)).unwrap().into_iter().map(|o| o.label).collect()
}
/// the AI at p uses the option of `m` whose label contains `word`
fn ai_use(g: &mut Game, p: PlayerId, m: PermId, word: &str) -> bool {
    let options = g.registry.get(g.perm(m).card()).unwrap().options.unwrap();
    let opts = options(g, m, p, Some(false)).unwrap();
    let act = opts.into_iter().find(|o| o.label.contains(word)).and_then(|o| o.act).expect("the option");
    sim_core::ai::act::perform(g, p, &act).unwrap()
}
fn names(g: &Game, v: &[PermId]) -> Vec<String> {
    v.iter().map(|&m| g.perm(m).name.to_string()).collect()
}
fn land_taps_for_mana(g: &Game, p: PlayerId, l: PermId) -> bool {
    mana::mana_units(g, p, false)
        .iter()
        .any(|u| matches!(u.src, mana::Source::Land(x) | mana::Source::Perm(x) if x == l))
}
/// p uses ability 0 of the permanent `m` through the person's menu
fn use_own(g: &mut Game, p: PlayerId, m: PermId) {
    let abilities = sim_core::human::cards::abilities(g, p, m).unwrap();
    let _ = (abilities[0].act)(g, p, m).unwrap();
    stack::settle_stack(g).unwrap();
}

// ------------------------------------------------------------------ the AI's Rings of Brighthearth (jin_gitaxias)
/// Ugin's -3 has two legal targets here. The copy keeps the original's one, so it destroys it and the original then does
/// nothing: {2} for no effect. Either the copy takes the other permanent (CR 707.10c) or nothing is paid.
#[test]
#[ignore = "engine audit: the AI pays {2} for a Rings copy that keeps the original's one target (ai_rings_wants)"]
fn the_ais_rings_are_not_paid_for_a_copy_that_does_nothing() {
    let mut g = game();
    let ugin = walker(&mut g, P1, "Ugin, the Ineffable");
    perm(&mut g, P1, "Rings of Brighthearth");
    let two = lands(&mut g, P1, "Island", 2, false);
    let targets = [perm(&mut g, P0, "Mirran Crusader"), perm(&mut g, P0, "Koma, Cosmos Serpent")];
    assert!(ai_use(&mut g, P1, ugin, "-3"), "{}", log(&g));
    stack::settle_stack(&mut g).unwrap();
    let paid = two.iter().any(|&l| g.perm(l).tapped);
    let destroyed = targets.iter().filter(|&&m| !g.perm(m).on_bf).count();
    assert!(!paid || destroyed == 2, "paid {paid}, destroyed {destroyed}: {}", log(&g));
}

/// Tezzeret the Seeker's +1 with only two tapped artifacts: the copy untaps both and the original then untaps nothing
#[test]
#[ignore = "engine audit: the AI pays {2} for a Rings copy that keeps the original's one target (ai_rings_wants)"]
fn the_ais_rings_are_not_paid_to_untap_the_same_two_artifacts_twice() {
    let mut g = game();
    g.active = Some(P1);
    let tezzeret = walker(&mut g, P1, "Tezzeret the Seeker");
    perm(&mut g, P1, "Rings of Brighthearth");
    lands(&mut g, P1, "Island", 2, false);
    for name in ["Sol Ring", "Mana Vault"] {
        let rock = perm(&mut g, P1, name);
        g.perm_mut(rock).tapped = true;
    }
    assert!(ai_use(&mut g, P1, tezzeret, "+1"), "{}", log(&g));
    stack::settle_stack(&mut g).unwrap();
    assert!(!log(&g).contains("pays {2} for Rings"), "{}", log(&g));
}

// ------------------------------------------------------------------ Grist's -2
/// "you may sacrifice a creature. When you do, destroy target creature or planeswalker": the only target left in
/// response, so the sacrifice buys nothing. Before round 12 the AI kept its creature.
#[test]
#[ignore = "engine audit: the AI's Grist -2 sacrifices with no legal target for the reflexive trigger (grist_minus)"]
fn the_ais_grist_keeps_its_creature_when_nothing_can_be_destroyed() {
    let mut g = game();
    let grist = walker(&mut g, P1, "Grist, the Hunger Tide");
    let fodder = token(&mut g, P1, 1);
    perm(&mut g, P0, "Koma, Cosmos Serpent");
    let swords = hand(&mut g, P2, &["Swords to Plowshares"])[0];
    pool(&mut g, P2, &[('W', 2)]);
    responder(&mut g, P2, swords, "Koma");
    assert!(ai_use(&mut g, P1, grist, "-2"), "{}", log(&g));
    stack::settle_stack(&mut g).unwrap();
    assert!(g.perm(fodder).on_bf, "{}", log(&g));
}

#[test]
fn grist_minus_two_is_not_offered_against_protection_from_black() {
    let mut g = game();
    let grist = walker(&mut g, P1, "Grist, the Hunger Tide");
    token(&mut g, P1, 1);
    perm(&mut g, P0, "Mirran Crusader");
    assert!(!labels(&mut g, P1, grist).iter().any(|l| l.contains("-2")));
}

// ------------------------------------------------------------------ lands a person can now name
#[test]
#[ignore = "engine audit: gain_control lists a stolen land in perms and lands; remove_land leaves it in perms"]
fn a_land_agent_of_treachery_took_leaves_the_battlefield_whole() {
    let mut g = game();
    lands(&mut g, P0, "Island", 1, false);
    person(&mut g, P1, &["Island"]);
    let agent = take(&mut g, P1, "Agent of Treachery");
    zones::enter(&mut g, P1, agent, Default::default()).unwrap();
    stack::settle_stack(&mut g).unwrap();
    let island = g.player(P1).lands[0];
    sim_core::engine::removal::apply_removal(&mut g, Some(P0), island, "destroy", None).unwrap();
    assert!(!g.perm(island).on_bf, "{}", log(&g));
    assert!(!g.player(P1).perms.contains(&island), "a destroyed land is still in perms: {}", log(&g));
}

#[test]
#[ignore = "engine audit: Oath of Teferi returns a land with enter(), which lists it in perms: it taps for nothing"]
fn a_land_oath_of_teferi_returns_taps_for_mana() {
    let mut g = game();
    lands(&mut g, P1, "Forest", 1, false);
    person(&mut g, P1, &["Forest"]);
    let oath = take(&mut g, P1, "Oath of Teferi");
    zones::enter(&mut g, P1, oath, Default::default()).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!names(&g, &g.player(P1).lands).contains(&"Forest".to_string()), "exiled: {}", log(&g));
    turn::end_step(&mut g, P1).unwrap();
    stack::settle_stack(&mut g).unwrap();
    let (l, m) = (names(&g, &g.player(P1).lands), names(&g, &g.player(P1).perms));
    assert!(l.contains(&"Forest".to_string()), "lands {l:?}, perms {m:?}: {}", log(&g));
}

#[test]
#[ignore = "engine audit: Flash Photography's token copy of a land is made in perms: it taps for nothing"]
fn a_token_copy_of_a_land_taps_for_mana() {
    let mut g = game();
    lands(&mut g, P0, "Ancient Tomb", 1, false);
    lands(&mut g, P1, "Island", 6, false);
    person(&mut g, P1, &["Ancient Tomb"]);
    let c = hand(&mut g, P1, &["Flash Photography"])[0];
    cast::cast_card(&mut g, P1, c, "hand", Ctx::default()).unwrap();
    stack::settle_stack(&mut g).unwrap();
    let all = g.player(P1).perms.iter().chain(&g.player(P1).lands).copied();
    let copy = all.into_iter().find(|&m| &*g.perm(m).name == "Ancient Tomb").expect("a token copy");
    assert!(land_taps_for_mana(&g, P1, copy), "{}", log(&g));
}

#[test]
#[ignore = "engine audit: the untap step ignores DataKey::Frozen on lands (turn.rs)"]
fn a_land_frost_titan_taps_stays_tapped() {
    let mut g = game();
    let tomb = lands(&mut g, P0, "Ancient Tomb", 1, false)[0];
    person(&mut g, P1, &["Ancient Tomb"]);
    let titan = take(&mut g, P1, "Frost Titan");
    zones::enter(&mut g, P1, titan, Default::default()).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(g.perm(tomb).tapped, "{}", log(&g));
    g.active = Some(P0);
    turn::step_start(&mut g, P0).unwrap();
    assert!(g.perm(tomb).tapped, "it doesn't untap next turn: {}", log(&g));
}

// ------------------------------------------------------------------ new person casts and costs
/// a person at P1 answers Swords to Plowshares on their Koma with `spell`
fn answer_swords(g: &mut Game, spell: &'static str, pick: &'static str) -> sim_core::ids::CardId {
    g.active = Some(P0);
    let koma = perm(g, P1, "Koma, Cosmos Serpent");
    let c = hand(g, P1, &[spell])[0];
    responder(g, P1, c, pick);
    let swords = hand(g, P0, &["Swords to Plowshares"])[0];
    cast::cast_card(g, P0, swords, "hand", Ctx { target: Some(koma), ..Ctx::default() }).unwrap();
    stack::settle_stack(g).unwrap();
    c
}

/// CR 119.4 and 119.8: a life total that can't change can't pay 5 life
#[test]
#[ignore = "engine audit: bend() offers and takes Redirect Lightning's 5 life under a locked life total"]
fn a_locked_life_total_cannot_pay_redirect_lightning() {
    let mut g = game();
    perm(&mut g, P0, "Mirran Crusader");
    pool(&mut g, P1, &[('R', 1), ('C', 2)]);
    g.player_mut(P1).life_locked = true;
    let before = g.player(P1).pool.total();
    answer_swords(&mut g, "Redirect Lightning", "pay 5 life");
    let spent = before - g.player(P1).pool.total();
    assert!(spent != 1, "cast for {{R}} and no life: {}", log(&g));
}

#[test]
#[ignore = "engine audit: Staff of Compleation takes 1 life from a locked life total (staff_destroy)"]
fn a_locked_life_total_cannot_pay_the_staff() {
    let mut g = game();
    let staff = perm(&mut g, P1, "Staff of Compleation");
    let own = perm(&mut g, P1, "Grave Titan");
    g.player_mut(P1).life_locked = true;
    person(&mut g, P1, &["Grave Titan"]);
    use_own(&mut g, P1, staff);
    assert!(g.perm(own).on_bf && !g.perm(staff).tapped, "{}", log(&g));
}

#[test]
fn a_cancelled_staff_activation_pays_nothing() {
    let mut g = game();
    let staff = perm(&mut g, P1, "Staff of Compleation");
    perm(&mut g, P1, "Grave Titan");
    person(&mut g, P1, &["cancel"]);
    use_own(&mut g, P1, staff);
    assert!(!g.perm(staff).tapped, "{}", log(&g));
    assert_eq!(g.player(P1).life, 40);
}

/// Void Winnower: opponents can't cast spells with even mana values (Bolt Bend's is 4)
#[test]
#[ignore = "engine audit: bend() asks no lock: Bolt Bend (mana value 4) is cast under Void Winnower"]
fn void_winnower_stops_bolt_bend() {
    let mut g = game();
    perm(&mut g, P0, "Void Winnower");
    pool(&mut g, P1, &[('R', 6), ('C', 6)]);
    let bend = answer_swords(&mut g, "Bolt Bend", "Mirran");
    assert!(g.player(P1).hand.contains(&bend), "{}", log(&g));
}

// ------------------------------------------------------------------ Void Winnower and Disrupting Shoal
/// Shoal's mana value on the stack is X + 2: against a mana value 2 spell X = 2 makes it 4, which Winnower forbids
#[test]
#[ignore = "engine audit: the AI casts Disrupting Shoal with an even X under Void Winnower (winnower_cast asks max_x, \
            counter_cost_base sets X to the spell's mana value)"]
fn the_ais_shoal_cannot_have_an_even_mana_value() {
    let mut g = blank(table_with(&["tymna_esior", "kinnan-bonder-mana-combo", "loot_retired"], 2, 40));
    g.active = Some(P0);
    lands(&mut g, P1, "Island", 3, false);
    hand(&mut g, P1, &["Disrupting Shoal", "Snapcaster Mage"]);
    perm(&mut g, P0, "Void Winnower");
    let tutor = hand(&mut g, P0, &["Demonic Tutor"])[0];
    stack::cast_window(&mut g, P0, tutor, "hand", Ctx::default(), 10.0, vec![(P1, 10.0)]).unwrap();
    assert!(!log(&g).contains("casts Disrupting Shoal"), "{}", log(&g));
}

/// against a mana value 3 spell the pitched Shoal has mana value 5: legal, and no land is needed
#[test]
#[ignore = "engine audit: winnower_cast asks max_x >= 1 of a pitched Shoal too: a tapped-out AI is refused an odd X"]
fn a_tapped_out_ai_may_still_pitch_an_odd_shoal() {
    let mut g = game();
    g.active = Some(P0);
    lands(&mut g, P1, "Island", 3, true);
    hand(&mut g, P1, &["Disrupting Shoal", "Windfall"]);
    let study = card(&g, "Rhystic Study");
    assert!(stack::pick_counter(&g, P1, study).is_some(), "without Winnower");
    perm(&mut g, P0, "Void Winnower");
    assert!(stack::pick_counter(&g, P1, study).is_some(), "with Winnower, X = 3");
}

/// the same for a person: the pitched card's mana value 2 makes X = 2 and the Shoal's mana value 4
#[test]
#[ignore = "engine audit: a person's pitched Disrupting Shoal asks Void Winnower nothing about its X (cast_counterspell)"]
fn a_persons_shoal_cannot_have_an_even_mana_value() {
    let mut g = game();
    perm(&mut g, P1, "Void Winnower");
    let cards = hand(&mut g, P0, &["Disrupting Shoal", "Counterspell"]);
    responder(&mut g, P0, cards[0], "Counterspell");
    lands(&mut g, P1, "Island", 2, false);
    let signet = hand(&mut g, P1, &["Arcane Signet"])[0];
    cast::cast_card(&mut g, P1, signet, "hand", Ctx::default()).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(g.player(P0).hand.contains(&cards[0]), "{}", log(&g));
}

// ------------------------------------------------------------------ Garth's Braingeyser under a draw limit
/// Narset, Parter of Veils: opponents draw no more than one card a turn, so no X decks them
#[test]
#[ignore = "engine audit: braingeyser_kill asks no draw limit: the AI's Braingeyser at an opponent draws them one card"]
fn braingeyser_is_no_kill_under_narset() {
    let mut g = game();
    let garth = perm(&mut g, P1, "Garth One-Eye");
    lands(&mut g, P1, "Island", 8, false);
    g.player_mut(P0).library.truncate(3);
    perm(&mut g, P1, "Narset, Parter of Veils");
    let l = labels(&mut g, P1, garth);
    assert!(!l.iter().any(|x| x.contains("Braingeyser") && x.contains(" at ")), "{l:?}");
}

// ------------------------------------------------------------------ an earthbent land
fn earthbend(g: &mut Game, p: PlayerId) -> PermId {
    let forest = lands(g, p, "Forest", 1, false)[0];
    let cub = take(g, p, "Badgermole Cub");
    zones::enter(g, p, cub, Default::default()).unwrap();
    stack::settle_stack(g).unwrap();
    assert!(g.is_creature(forest), "earthbent: {}", log(g));
    forest
}

/// "When it dies or is exiled, return it to the battlefield tapped": only `turn::remove_land` does
#[test]
#[ignore = "engine audit: an earthbent land that leaves through die() or exile_perm() is not returned"]
fn an_earthbent_land_destroyed_by_its_owners_staff_returns() {
    let mut g = game();
    let forest = earthbend(&mut g, P1);
    let staff = perm(&mut g, P1, "Staff of Compleation");
    person(&mut g, P1, &["Forest"]);
    use_own(&mut g, P1, staff);
    assert!(!g.perm(forest).on_bf, "{}", log(&g));
    assert!(names(&g, &g.player(P1).lands).contains(&"Forest".to_string()), "{}", log(&g));
}

/// CR 704.5f: under -2/-2 the 1/1 land creature dies (and then returns)
#[test]
#[ignore = "engine audit: sba_toughness reads the perms list only: an earthbent land with no toughness stays"]
fn an_earthbent_land_with_no_toughness_dies() {
    let mut g = game();
    let forest = earthbend(&mut g, P1);
    perm(&mut g, P0, "Elesh Norn, Grand Cenobite");
    sim_core::engine::life::check_state(&mut g).unwrap();
    assert!(!g.perm(forest).on_bf, "toughness {}: {}", sim_core::engine::values::etgh(&g, forest), log(&g));
}

#[test]
fn a_person_with_only_an_earthbent_land_to_exile_is_refused_before_paying() {
    let mut g = game();
    let forest = earthbend(&mut g, P0);
    let cub = g.player(P0).perms.iter().copied().find(|&m| &*g.perm(m).name == "Badgermole Cub").unwrap();
    zones::exile_perm(&mut g, cub).unwrap();
    let c = hand(&mut g, P1, &["Swords to Plowshares"])[0];
    pool(&mut g, P1, &[('W', 1)]);
    person(&mut g, P1, &["Forest"]);
    let _ = sim_core::human::human::cast(&mut g, P1, c, "hand").unwrap();
    assert!(g.perm(forest).on_bf && g.player(P1).hand.contains(&c), "{}", log(&g));
    assert_eq!(g.player(P1).pool.total(), 1);
}

// ------------------------------------------------------------------ attacks that held
/// cast for nothing, Cyclonic Rift can't be overloaded (CR 118.9a) and with no target it is not cast
#[test]
fn a_free_rift_with_no_target_is_not_cast() {
    let mut g = game();
    lands(&mut g, P0, "Island", 2, false);
    let c = take(&mut g, P1, "Cyclonic Rift");
    assert!(!cast::cast_card(&mut g, P1, c, "gy", Ctx::default()).unwrap(), "{}", log(&g));
}

/// the same cast with targets: it is resolved as the overloaded wipe though nothing was paid
#[test]
#[ignore = "engine audit: a free-cast Cyclonic Rift resolves as its overload (the card's one AI mode)"]
fn a_free_rift_returns_one_permanent() {
    let mut g = game();
    perm(&mut g, P0, "Mirran Crusader");
    perm(&mut g, P0, "Koma, Cosmos Serpent");
    let c = take(&mut g, P1, "Cyclonic Rift");
    assert!(cast::cast_card(&mut g, P1, c, "gy", Ctx::default()).unwrap(), "{}", log(&g));
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.player(P0).perms.len(), 1, "{}", log(&g));
}

#[test]
fn a_cancelled_koma_sacrifice_taps_nothing() {
    let mut g = game();
    let koma = perm(&mut g, P1, "Koma, Cosmos Serpent");
    let coil = zones::Tokens { types: vec!["serpent"], ..zones::Tokens::new(1, 3) };
    let snake = zones::make_tokens(&mut g, P1, coil).unwrap()[0];
    let rock = perm(&mut g, P0, "Sol Ring");
    person(&mut g, P1, &["Sol Ring", "cancel"]);
    use_own(&mut g, P1, koma);
    assert!(g.perm(snake).on_bf && !g.perm(rock).tapped, "{}", log(&g));
}

/// the numbers and targets of an ability do not outlive it, also when every target is gone as it resolves
#[test]
fn ajanis_split_is_empty_after_its_target_left_in_response() {
    let mut g = game();
    let ajani = walker(&mut g, P1, "Ajani, Sleeper Agent");
    perm(&mut g, P1, "Serra Angel");
    let swords = hand(&mut g, P2, &["Swords to Plowshares"])[0];
    pool(&mut g, P2, &[('W', 2)]);
    responder(&mut g, P2, swords, "Serra Angel");
    assert!(ai_use(&mut g, P1, ajani, "-3"), "{}", log(&g));
    stack::settle_stack(&mut g).unwrap();
    assert!(g.walker_split.is_empty() && g.aim_split.is_empty() && g.walker_aim.is_none(), "{}", log(&g));
}

#[test]
fn the_ais_stage_leaves_a_legendary_land_it_already_has() {
    let mut g = game();
    let stage = lands(&mut g, P1, "Thespian's Stage", 1, false)[0];
    lands(&mut g, P1, "Island", 2, false);
    lands(&mut g, P1, "Gaea's Cradle", 1, false);
    lands(&mut g, P0, "Gaea's Cradle", 1, false);
    g.active = Some(P0);
    let options = g.registry.get(g.perm(stage).card()).unwrap().land_options.unwrap();
    assert!(options(&mut g, stage, P1, None).unwrap().is_empty());
}

/// Lightning Greaves gives shroud, so equipping its wearer is no legal activation. The AI still offers it (the Boots,
/// the Cloak, a second Greaves), pays, and (now that its own Rings send the equip through the ability window) the equip
/// does nothing. A free equip repeats until its actions run out (jin_gitaxias-716: 32 equips in turn 9, 30 in turn 10).
#[test]
#[ignore = "engine audit: the AI offers and pays for an equip onto a shrouded creature, which its Rings window now stops"]
fn the_ai_does_not_pay_to_equip_a_shrouded_creature() {
    let mut g = game();
    perm(&mut g, P1, "Rings of Brighthearth");
    let creature = perm(&mut g, P1, "Mirran Crusader");
    let greaves = perm(&mut g, P1, "Lightning Greaves");
    g.perm_mut(greaves).attached = Some(creature);
    let cloak = perm(&mut g, P1, "Whispersilk Cloak");
    lands(&mut g, P1, "Island", 2, false);
    let options = sim_core::ai::brain::main_options(&mut g, P1, false).unwrap();
    let equip = options.into_iter().find(|o| o.label == "equip Whispersilk Cloak").and_then(|o| o.act);
    if let Some(act) = equip {
        sim_core::ai::act::perform(&mut g, P1, &act).unwrap();
        stack::settle_stack(&mut g).unwrap();
        let spent = 2 - mana::total_mana(&g, P1, false);
        assert!(g.perm(cloak).attached == Some(creature) || spent == 0, "{spent} mana for nothing\n{}", log(&g));
    }
}
