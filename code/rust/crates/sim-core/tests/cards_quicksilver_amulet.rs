//! Quicksilver Amulet (impls/karn_cards.rs: `amulet_put`, `amulet_options`, `amulet_go`), the Karn, Legacy Reforged
//! deck's "{4}, {T}: You may put a creature card from your hand onto the battlefield.": the rule, each clause of the
//! Oracle text on a hand-built position, and the AI's use of it. A person's option is in `practice_quicksilver_amulet.rs`.

use sim_core::ai::{act, brain};
use sim_core::engine::mana::{can_pay, total_mana};
use sim_core::engine::values::card_name;
use sim_core::engine::{cast, combat, turn, zones};
use sim_core::hooks::Opt;
use sim_core::ids::{PermId, PlayerId};
use sim_core::impls::karn_cards::{amulet_put, amulet_resolve};
use sim_core::state::{Ctx, DataKey, Game, Step, Val};
use sim_core::testkit::*;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);
const P3: PlayerId = PlayerId(3);

const AMULET: &str = "Quicksilver Amulet";
const BLIGHTSTEEL: &str = "Blightsteel Colossus";

/// seat 0 plays the Karn, Legacy Reforged deck
fn tbl() -> Game {
    table(&["jin_gitaxias", "kefka", "seph", "sauron"])
}

fn on(g: &Game, m: PermId) -> bool {
    g.perm(m).on_bf
}

fn named(g: &Game, p: PlayerId, name: &str) -> Vec<PermId> {
    g.player(p).perms.iter().copied().filter(|&m| card_name(g, m) == Some(name)).collect()
}

fn options(g: &mut Game, src: PermId, post: Option<bool>) -> Vec<Opt> {
    let f = g.registry.get(card(g, AMULET)).unwrap().options.unwrap();
    f(g, src, P0, post).unwrap()
}

fn labels(os: &[Opt]) -> Vec<String> {
    os.iter().map(|o| o.label.clone()).collect()
}

fn run(g: &mut Game, o: &Opt) -> bool {
    act::perform(g, P0, o.act.as_ref().unwrap()).unwrap()
}

/// the Amulet on P0's side of the table with `n` untapped Wastes
fn with_amulet(g: &mut Game, n: usize) -> PermId {
    lands(g, P0, "Wastes", n, false);
    perm(g, P0, AMULET)
}

/// the card named `name` into p's hand, then put onto the battlefield by the Amulet's effect
fn put(g: &mut Game, name: &str) -> Option<PermId> {
    let c = hand(g, P0, &[name])[0];
    amulet_put(g, P0, c).unwrap()
}

fn untapped(g: &Game) -> usize {
    g.player(P0).lands.iter().filter(|&&l| !g.perm(l).tapped).count()
}

// ======================================================== the rule
#[test]
fn the_activation_costs_four_and_taps_the_amulet_and_the_creature_comes_in_sick_and_untapped() {
    let mut g = tbl();
    let am = with_amulet(&mut g, 5);
    hand(&mut g, P0, &[BLIGHTSTEEL]);
    let os = options(&mut g, am, None);
    assert_eq!(os.len(), 1, "{:?}", labels(&os));
    assert!(os[0].label.contains(BLIGHTSTEEL));
    assert!(run(&mut g, &os[0]));
    assert!(g.perm(am).tapped, "{{T}}");
    assert_eq!(untapped(&g), 1, "{{4}} paid");
    let b = named(&g, P0, BLIGHTSTEEL);
    assert_eq!(b.len(), 1);
    assert!(!g.perm(b[0]).tapped, "it enters untapped");
    assert!(g.perm(b[0]).sick, "summoning sick: no haste");
    assert!(!combat::has_haste(&g, b[0]));
    assert_eq!(g.perm(b[0]).owner, P0);
    assert!(g.player(P0).hand.is_empty());
}

#[test]
fn it_is_an_activated_ability_not_a_mana_ability_and_karns_mana_may_pay_it() {
    // Karn's upkeep mana ("can't be spent to cast nonartifact spells") pays an ability, not a spell
    let mut g = tbl();
    let am = perm(&mut g, P0, AMULET);
    g.player_mut(P0).mana.set_art(4);
    hand(&mut g, P0, &[BLIGHTSTEEL]);
    assert_eq!(total_mana(&g, P0, false), 4);
    let os = options(&mut g, am, None);
    assert_eq!(os.len(), 1, "{:?}", labels(&os));
    assert!(run(&mut g, &os[0]));
    assert_eq!(g.player(P0).mana.art(), 0, "Karn's mana paid the {{4}}");
    assert_eq!(named(&g, P0, BLIGHTSTEEL).len(), 1);
    // it makes no mana: an untapped Amulet adds nothing to what p can spend
    let mut g = tbl();
    perm(&mut g, P0, AMULET);
    assert_eq!(total_mana(&g, P0, false), 0);
}

#[test]
fn putting_a_creature_in_is_not_a_cast_so_the_on_cast_trigger_and_cast_counts_do_not_see_it() {
    // control: casting Cityscape Leveler destroys a nonland permanent as it is cast, and counts as a spell
    let mut g = tbl();
    let victim = perm(&mut g, P1, "Lyra Dawnbringer");
    let lev = hand(&mut g, P0, &["Cityscape Leveler"])[0];
    assert!(
        cast::cast_card(&mut g, P0, lev, "hand", Ctx::default())
            .map(sim_core::engine::cast::CastOutcome::resolved)
            .unwrap()
    );
    assert!(!on(&g, victim), "control: the cast trigger fires");
    assert_eq!(g.player(P0).spells_this_turn, 1);
    // the Amulet: no cast trigger, no spell counted, no Powerstone for the opponent
    let mut g = tbl();
    let victim = perm(&mut g, P1, "Lyra Dawnbringer");
    let reservoir = perm(&mut g, P0, "Aetherflux Reservoir");
    let am = with_amulet(&mut g, 4);
    let life = g.player(P0).life;
    hand(&mut g, P0, &["Cityscape Leveler"]);
    let os = options(&mut g, am, None);
    assert!(run(&mut g, &os[0]));
    let lev = named(&g, P0, "Cityscape Leveler");
    assert_eq!(lev.len(), 1, "it is on the battlefield");
    assert!(on(&g, victim), "Cityscape Leveler's on-cast trigger did not fire");
    assert!(named(&g, P1, "Powerstone").is_empty());
    assert_eq!(g.player(P0).spells_this_turn, 0, "not a spell");
    assert!(g.player(P0).turn_casts.is_none() || g.player(P0).turn_casts.as_ref().unwrap().1.is_empty());
    assert_eq!(g.player(P0).life, life, "Aetherflux Reservoir saw no cast");
    assert!(on(&g, reservoir));
    // its attack trigger does fire
    let titan = perm(&mut g, P2, "Grave Titan");
    g.perm_mut(lev[0]).sick = false;
    combat::resolve_combat(&mut g, P0, &[lev[0]], P2, &[]).unwrap();
    assert!(!on(&g, titan), "whenever it attacks, destroy up to one target nonland permanent");
}

#[test]
fn the_enters_trigger_and_replacement_effects_apply() {
    // Duplicant: its enter trigger exiles a creature and it takes the size (the imprint)
    let mut g = tbl();
    let lyra = perm(&mut g, P1, "Lyra Dawnbringer");
    let am = with_amulet(&mut g, 4);
    let _ = am;
    let d = put(&mut g, "Duplicant").unwrap();
    assert!(!on(&g, lyra), "Duplicant's enter trigger exiled Lyra");
    assert_eq!(sim_core::engine::values::epow(&g, d), 5, "and it is a 5/5");
    // Wurmcoil Engine: the enters of a permanent that was not cast, and its death trigger later
    let w = put(&mut g, "Wurmcoil Engine").unwrap();
    assert!(on(&g, w));
    zones::die(&mut g, w, "destroy").unwrap();
    assert_eq!(g.player(P0).perms.iter().filter(|&&m| g.perm(m).token).count(), 2, "two Wurm tokens");
    // Platinum Angel: its static ability works once it is on the battlefield (a player at 0 life does not lose)
    let a = put(&mut g, "Platinum Angel").unwrap();
    assert!(on(&g, a));
    g.player_mut(P0).life = 0;
    sim_core::engine::life::check_state(&mut g).unwrap();
    assert!(g.player(P0).alive, "Platinum Angel: you can't lose the game");
    g.player_mut(P0).life = 20;
    // Blightsteel Colossus: infect and the shuffle-back replacement are still the permanent's own
    let b = put(&mut g, BLIGHTSTEEL).unwrap();
    let lib = g.player(P0).library.len();
    zones::die(&mut g, b, "sac").unwrap(); // (indestructible)
    assert_eq!(g.player(P0).library.len(), lib + 1, "Blightsteel Colossus is shuffled into the library");
}

#[test]
fn only_a_creature_card_from_the_hand_is_put_in() {
    let mut g = tbl();
    let am = with_amulet(&mut g, 4);
    // a graveyard, a library and a command-zone creature: nothing to put in
    let gy = card(&g, BLIGHTSTEEL);
    g.player_mut(P0).library.retain(|&c| c != gy);
    g.player_mut(P0).gy.push(gy);
    let mycosynth = take(&mut g, P0, "Mycosynth Golem");
    g.player_mut(P0).library.push(mycosynth); // in the library
    assert!(g.player(P0).library.contains(&mycosynth));
    set_commander(&mut g, P0, "Karn, Legacy Reforged");
    assert!(options(&mut g, am, None).is_empty(), "no creature card in hand");
    assert!(amulet_put(&mut g, P0, gy).unwrap().is_none(), "the graveyard is not the hand");
    assert!(amulet_put(&mut g, P0, mycosynth).unwrap().is_none(), "nor is the library");
    let cmd = g.player(P0).cmd;
    assert!(amulet_put(&mut g, P0, cmd).unwrap().is_none(), "nor is the command zone");
    assert!(g.player(P0).gy.contains(&gy) && named(&g, P0, BLIGHTSTEEL).is_empty());
    // a noncreature card in hand is not put in either
    let sol = hand(&mut g, P0, &["Sol Ring"])[0];
    assert!(amulet_put(&mut g, P0, sol).unwrap().is_none());
    assert!(options(&mut g, am, None).is_empty());
    // Karn, back in the hand (Command Beacon), is a creature card in the hand: he can be put in
    g.player_mut(P0).hand.push(cmd);
    g.player_mut(P0).cmd_in_zone = false;
    let os = options(&mut g, am, None);
    assert_eq!(os.len(), 1, "{:?}", labels(&os));
    assert!(os[0].label.contains("Karn"));
    assert!(run(&mut g, &os[0]));
    assert_eq!(named(&g, P0, "Karn, Legacy Reforged").len(), 1);
}

#[test]
fn it_cannot_be_activated_tapped_short_of_mana_or_with_no_creature_in_hand() {
    let mut g = tbl();
    let am = with_amulet(&mut g, 4);
    hand(&mut g, P0, &[BLIGHTSTEEL]);
    assert_eq!(options(&mut g, am, None).len(), 1);
    // tapped
    g.perm_mut(am).tapped = true;
    assert!(options(&mut g, am, None).is_empty());
    let os = {
        g.perm_mut(am).tapped = false;
        options(&mut g, am, None)
    };
    g.perm_mut(am).tapped = true;
    assert!(!run(&mut g, &os[0]), "the activation itself refuses a tapped Amulet");
    assert!(named(&g, P0, BLIGHTSTEEL).is_empty() && untapped(&g) == 4, "and spends nothing");
    // short of mana: three lands
    let mut g = tbl();
    let am = with_amulet(&mut g, 3);
    hand(&mut g, P0, &[BLIGHTSTEEL]);
    assert!(!can_pay(&g, P0, 4, "", false));
    assert!(options(&mut g, am, None).is_empty());
    // no creature card in hand (a Sol Ring is not one)
    let mut g = tbl();
    let am = with_amulet(&mut g, 6);
    hand(&mut g, P0, &["Sol Ring"]);
    assert!(options(&mut g, am, None).is_empty());
}

#[test]
fn the_legend_rule_applies_to_a_creature_put_in() {
    // (Karn is not used: as the commander he would go to the command zone, not the graveyard)
    const LEGEND: &str = "Kyodai, Soul of Kamigawa";
    let mut g = tbl();
    perm(&mut g, P0, LEGEND);
    let c = hand(&mut g, P0, &[LEGEND])[0];
    with_amulet(&mut g, 6);
    // the rule itself: a second one put in leaves one on the battlefield and one in the graveyard
    amulet_put(&mut g, P0, c).unwrap();
    assert_eq!(named(&g, P0, LEGEND).len(), 1, "one stays");
    assert_eq!(g.player(P0).gy.iter().filter(|&&x| x == c).count(), 1, "the other went to the graveyard");
}

#[test]
fn the_ai_never_offers_the_twin_of_a_legendary_creature_it_controls_but_does_offer_a_lone_one() {
    // Elesh Norn costs seven (so it is wanted on cost alone), is legendary, and is payable by no one here
    const LEGEND: &str = "Elesh Norn, Grand Cenobite";
    let mut g = tbl();
    perm(&mut g, P0, LEGEND);
    let am = with_amulet(&mut g, 6);
    hand(&mut g, P0, &[LEGEND]);
    assert!(options(&mut g, am, None).is_empty(), "the twin would lose the legend rule");
    let mut g = tbl();
    let am = with_amulet(&mut g, 6);
    hand(&mut g, P0, &[LEGEND]);
    let os = options(&mut g, am, None);
    assert_eq!(os.len(), 1, "control: with no twin it is offered");
    assert!(os[0].label.contains("Elesh Norn"));
}

#[test]
fn unwinding_clock_untaps_it_for_a_second_use_on_an_opponents_turn() {
    let mut g = tbl();
    perm(&mut g, P0, "Unwinding Clock");
    let am = with_amulet(&mut g, 8);
    hand(&mut g, P0, &[BLIGHTSTEEL, "Mycosynth Golem"]);
    let os = options(&mut g, am, Some(true));
    g.active = Some(P0);
    let os2 = options(&mut g, am, Some(true));
    assert_eq!(os2.len(), 1, "{:?} {:?}", labels(&os), labels(&os2));
    assert!(run(&mut g, &os2[0]));
    assert!(g.perm(am).tapped);
    assert!(options(&mut g, am, None).is_empty(), "tapped: not again this turn");
    // an opponent's untap step: the Clock untaps P0's artifacts, the Amulet included
    g.player_mut(P1).hand.clear();
    let filler = card(&g, "Counterspell");
    g.player_mut(P1).library = vec![filler; 20];
    turn::step_start(&mut g, P1).unwrap();
    assert!(!g.perm(am).tapped, "Unwinding Clock untapped the Amulet");
    g.active = Some(P1);
    let os3 = options(&mut g, am, None);
    assert_eq!(os3.len(), 1, "usable again at instant speed: {:?}", labels(&os3));
    assert!(run(&mut g, &os3[0]));
    assert_eq!(named(&g, P0, BLIGHTSTEEL).len() + named(&g, P0, "Mycosynth Golem").len(), 2);
}

// ======================================================== the AI
#[test]
fn the_ai_prefers_blightsteel_then_the_creature_worth_most_among_those_it_cannot_pay_for() {
    let mut g = tbl();
    let am = with_amulet(&mut g, 4);
    hand(&mut g, P0, &["Duplicant", "Mycosynth Golem", "Platinum Angel", BLIGHTSTEEL]);
    let os = options(&mut g, am, None);
    assert_eq!(os.len(), 1, "one activation offered");
    assert!(os[0].label.contains(BLIGHTSTEEL), "{:?}", labels(&os));
    assert_eq!(os[0].utility, 8.0, "Blightsteel Colossus with opponents alive is the best target");
    // without it the formula's ranking (card worth, enters value, half the power) puts Mycosynth Golem first
    let b = card(&g, BLIGHTSTEEL);
    g.player_mut(P0).hand.retain(|&c| c != b);
    let os = options(&mut g, am, None);
    assert_eq!(os.len(), 1);
    assert_eq!(os[0].label, "Quicksilver Amulet: Mycosynth Golem", "{:?}", labels(&os));
    assert!(os[0].utility < 8.0);
    // with no opponent alive the Colossus has no special rank: it still wins on its size, but at the plain utility
    let mut g = tbl();
    let am = with_amulet(&mut g, 4);
    hand(&mut g, P0, &["Mycosynth Golem", BLIGHTSTEEL]);
    for q in [P1, P2, P3] {
        g.player_mut(q).alive = false;
    }
    let os = options(&mut g, am, None);
    assert_eq!(os.len(), 1);
    assert!(os[0].label.contains(BLIGHTSTEEL), "{:?}", labels(&os));
    assert!(os[0].utility < 8.0, "no opponents: not the 8.0 of a Colossus that ends a game, got {}", os[0].utility);
}

#[test]
fn the_ai_does_not_activate_with_no_target_or_for_a_creature_it_can_cast_for_four_or_less() {
    // an empty hand, and a hand with only noncreature cards
    let mut g = tbl();
    let am = with_amulet(&mut g, 6);
    g.player_mut(P0).hand.clear();
    assert!(options(&mut g, am, None).is_empty());
    hand(&mut g, P0, &["Sol Ring", "Skullclamp"]);
    assert!(options(&mut g, am, None).is_empty());
    // creatures of mana value four or less (Solemn Simulacrum 4, Hangarback Walker X, Ornithopter 0): cast, not put in
    let mut g = tbl();
    let am = with_amulet(&mut g, 4);
    hand(&mut g, P0, &["Solemn Simulacrum", "Ornithopter"]);
    assert!(options(&mut g, am, None).is_empty(), "the Amulet waits for a bigger one");
    // and a creature that costs more but that the player can pay for now is cast instead
    let mut g = tbl();
    let am = with_amulet(&mut g, 7);
    hand(&mut g, P0, &["Platinum Angel"]);
    g.active = Some(P0);
    assert!(options(&mut g, am, Some(true)).is_empty(), "seven mana pays for the seven-drop: cast it");
    // with a castable seven-drop also in hand the mana is for casting it in the main phase; at the end-of-turn window
    // (where it cannot be cast) the Amulet puts in the Colossus
    let mut g = tbl();
    let am = with_amulet(&mut g, 7);
    hand(&mut g, P0, &["Platinum Angel", BLIGHTSTEEL]);
    g.active = Some(P0);
    assert!(options(&mut g, am, Some(true)).is_empty(), "the Angel is cast first");
    let os = options(&mut g, am, None);
    assert_eq!(os.len(), 1);
    assert!(os[0].label.contains(BLIGHTSTEEL), "{:?}", labels(&os));
}

#[test]
fn the_ai_does_not_put_in_the_twin_of_a_legendary_creature_it_controls() {
    let mut g = tbl();
    perm(&mut g, P0, "Karn, Legacy Reforged");
    let am = with_amulet(&mut g, 4);
    hand(&mut g, P0, &["Karn, Legacy Reforged"]);
    assert!(options(&mut g, am, None).is_empty());
    hand(&mut g, P0, &["Duplicant"]);
    let os = options(&mut g, am, None);
    assert_eq!(os.len(), 1);
    assert!(os[0].label.contains("Duplicant"));
}

#[test]
fn the_ai_uses_it_in_its_second_main_phase_and_at_an_opponents_end_step_not_before_combat() {
    let mut g = tbl();
    let am = with_amulet(&mut g, 4);
    hand(&mut g, P0, &[BLIGHTSTEEL]);
    g.active = Some(P0);
    assert!(options(&mut g, am, Some(false)).is_empty(), "not in the first main phase");
    assert_eq!(options(&mut g, am, Some(true)).len(), 1, "after the plays, in the second");
    g.active = Some(P1);
    assert!(options(&mut g, am, Some(true)).is_empty(), "the second main phase of its own turn only");
    assert_eq!(options(&mut g, am, None).len(), 1, "the end-of-turn window, on another player's turn");
}

#[test]
fn the_ai_does_not_tap_out_of_a_play_it_still_wants() {
    // a castable artifact it wants to play: the mana is for that
    let mut g = tbl();
    let am = with_amulet(&mut g, 6);
    hand(&mut g, P0, &[BLIGHTSTEEL, "Mind Stone"]);
    g.active = Some(P0);
    assert!(brain::card_utility(&g, P0, &brain::Situation::new(&g, P0), card(&g, "Mind Stone")).is_some());
    assert!(options(&mut g, am, Some(true)).is_empty(), "Mind Stone is cast first");
    // at the end-of-turn window a sorcery-speed artifact cannot be cast: it does not hold the Amulet back
    assert_eq!(options(&mut g, am, None).len(), 1);
}

#[test]
fn the_ai_puts_the_creature_in_at_the_end_of_the_turn_before_its_own() {
    let mut g = tbl();
    let am = with_amulet(&mut g, 4);
    g.player_mut(P0).hand.clear();
    hand(&mut g, P0, &[BLIGHTSTEEL]);
    g.active = Some(P3);
    g.step = Step::End;
    brain::end_of_turn_window(&mut g, P0).unwrap();
    assert_eq!(named(&g, P0, BLIGHTSTEEL).len(), 1, "put in at the end of the opponent's turn");
    assert!(g.perm(am).tapped);
}

#[test]
fn the_ai_casts_the_amulet_when_it_holds_a_creature_it_cannot_afford() {
    let mut g = tbl();
    let lands = lands(&mut g, P0, "Wastes", 4, false);
    g.player_mut(P0).hand.clear();
    hand(&mut g, P0, &[AMULET, BLIGHTSTEEL]);
    let os = brain::main_options(&mut g, P0, false).unwrap();
    let ls: Vec<(f64, String)> = os.iter().map(|o| (o.utility, o.label.clone())).collect();
    let o = os.iter().find(|o| o.label == AMULET).unwrap_or_else(|| panic!("{ls:?}"));
    assert!(run(&mut g, o), "the cast goes through");
    assert_eq!(named(&g, P0, AMULET).len(), 1, "the Amulet is on the battlefield");
    assert!(lands.iter().all(|&l| g.perm(l).tapped), "paid its {{4}}");
}

// ======================================================== fixes after the adversarial review
/// the ways a card can sit in `Player::hand` while it is really in exile (`values::hand_proper`)
fn stage_in_exile(g: &mut Game, kind: &str, c: sim_core::ids::CardId) {
    let pl = g.player_mut(P0);
    match kind {
        "impulse" => pl.impulse.push(c),
        "impulse_long" => pl.impulse_long.push((c, 99)),
        "stolen" => {
            pl.stolen.insert(c, P1);
        }
        "agent" => pl.agent_ids.push(c),
        _ => unreachable!(),
    }
}

#[test]
fn a_card_in_exile_staged_in_the_hand_is_never_offered_or_put_in() {
    for kind in ["impulse", "impulse_long", "stolen", "agent"] {
        let mut g = tbl();
        let am = with_amulet(&mut g, 4);
        g.player_mut(P0).hand.clear();
        let c = hand(&mut g, P0, &[BLIGHTSTEEL])[0];
        assert_eq!(options(&mut g, am, None).len(), 1, "{kind}: control: a real hand card is offered");
        stage_in_exile(&mut g, kind, c);
        assert!(options(&mut g, am, None).is_empty(), "{kind}: not offered");
        assert!(amulet_put(&mut g, P0, c).unwrap().is_none(), "{kind}: not put in");
        assert!(named(&g, P0, BLIGHTSTEEL).is_empty() && g.player(P0).hand.contains(&c), "{kind}: left where it was");
        amulet_resolve(&mut g, P0, c.0 as i64).unwrap();
        assert!(named(&g, P0, BLIGHTSTEEL).is_empty(), "{kind}: the resolution does not take it either");
    }
}

#[test]
fn a_card_that_leaves_the_real_hand_while_the_ability_is_on_the_stack_is_not_put_in() {
    // the choice was Blightsteel Colossus; before the ability resolves it is in exile (staged), or gone from the hand
    for staged in [true, false] {
        let mut g = tbl();
        let am = with_amulet(&mut g, 4);
        g.player_mut(P0).hand.clear();
        let chosen = hand(&mut g, P0, &[BLIGHTSTEEL])[0];
        hand(&mut g, P0, &["Duplicant"]);
        let opt = options(&mut g, am, None).into_iter().next().unwrap();
        assert!(opt.label.contains(BLIGHTSTEEL));
        let Some(sim_core::hooks::Action::Ability { arg, .. }) = opt.act else { panic!() };
        if staged {
            stage_in_exile(&mut g, "impulse_long", chosen);
        } else {
            g.player_mut(P0).hand.retain(|&c| c != chosen);
        }
        amulet_resolve(&mut g, P0, arg).unwrap();
        assert!(named(&g, P0, BLIGHTSTEEL).is_empty(), "staged={staged}: the chosen card is not put in");
        assert_eq!(named(&g, P0, "Duplicant").len(), 1, "staged={staged}: the best other wanted creature is");
    }
    // and with nothing else left, nothing is put in
    for staged in [true, false] {
        let mut g = tbl();
        g.player_mut(P0).hand.clear();
        let chosen = hand(&mut g, P0, &[BLIGHTSTEEL])[0];
        if staged {
            stage_in_exile(&mut g, "stolen", chosen);
        } else {
            g.player_mut(P0).hand.clear();
        }
        amulet_resolve(&mut g, P0, chosen.0 as i64).unwrap();
        assert!(named(&g, P0, BLIGHTSTEEL).is_empty(), "staged={staged}");
        assert!(g.player(P0).perms.is_empty());
    }
}

#[test]
fn an_amulet_that_lost_its_abilities_is_not_ready() {
    let mut g = tbl();
    let am = with_amulet(&mut g, 4);
    hand(&mut g, P0, &[BLIGHTSTEEL]);
    assert_eq!(options(&mut g, am, None).len(), 1);
    g.perm_mut(am).neutered = true;
    assert!(options(&mut g, am, None).is_empty());
}

/// a new Amulet (`sick`) that Karn, the Great Creator's +1 made a creature (the walker sets `DataKey::Anim`)
fn animate(g: &mut Game, m: PermId) {
    let x = g.perm_mut(m);
    x.data.set(DataKey::Anim, Val::Bool(true));
    x.pow = 4;
    x.tgh = 4;
    assert!(g.is_creature(m));
}

fn new_amulet(g: &mut Game) -> PermId {
    let c = take(g, P0, AMULET);
    sim_core::engine::zones::enter(g, P0, c, sim_core::engine::zones::Enter::default()).unwrap()
}

#[test]
fn an_animated_amulet_that_came_this_turn_cannot_pay_its_tap_cost_unless_it_has_haste() {
    // an ordinary new Amulet is not a creature: no summoning sickness for it
    let mut g = tbl();
    lands(&mut g, P0, "Wastes", 4, false);
    let am = new_amulet(&mut g);
    assert!(g.perm(am).sick);
    hand(&mut g, P0, &[BLIGHTSTEEL]);
    assert_eq!(options(&mut g, am, None).len(), 1, "a new ordinary Amulet works at once");
    // animated: it cannot tap
    animate(&mut g, am);
    assert!(options(&mut g, am, None).is_empty());
    // with haste (Swiftfoot Boots) it can
    let boots = perm(&mut g, P0, "Swiftfoot Boots");
    g.perm_mut(boots).attached = Some(am);
    let os = options(&mut g, am, None);
    assert_eq!(os.len(), 1, "{:?}", labels(&os));
    assert!(run(&mut g, &os[0]));
    assert!(g.perm(am).tapped);
}

#[test]
fn a_pithing_needle_naming_the_amulet_stops_the_activation() {
    let mut g = tbl();
    let am = with_amulet(&mut g, 4);
    hand(&mut g, P0, &[BLIGHTSTEEL]);
    let os = options(&mut g, am, None);
    assert_eq!(os.len(), 1);
    let n = perm(&mut g, P1, "Pithing Needle");
    let c = card(&g, AMULET);
    g.perm_mut(n).data.set(DataKey::Imprint, Val::Card(c));
    assert!(options(&mut g, am, None).is_empty(), "no option while the Needle names it");
    assert!(!run(&mut g, &os[0]), "and a stale option is refused");
    assert!(!g.perm(am).tapped && named(&g, P0, BLIGHTSTEEL).is_empty());
    assert_eq!(untapped(&g), 4, "nothing was spent");
}

#[test]
fn a_creature_the_ai_can_pay_for_but_not_cast_is_still_put_in() {
    // Void Mirror counters a spell cast with no coloured mana: seven Wastes pay for Platinum Angel and the AI would not cast it
    let mut g = tbl();
    let am = with_amulet(&mut g, 7);
    hand(&mut g, P0, &["Platinum Angel"]);
    g.active = Some(P0);
    assert!(options(&mut g, am, Some(true)).is_empty(), "control: payable and castable, so it is cast, not put in");
    perm(&mut g, P1, "Void Mirror");
    let angel = card(&g, "Platinum Angel");
    assert!(!cast::castable(&g, P0, angel, "hand"), "the AI expects the Mirror to counter it");
    let os = options(&mut g, am, Some(true));
    assert_eq!(os.len(), 1, "the Amulet bypasses the cast: {:?}", labels(&os));
    assert!(os[0].label.contains("Platinum Angel"));
}

#[test]
fn an_affordable_sorcery_speed_creature_is_put_in_at_the_end_of_the_turn_window() {
    let mut g = tbl();
    let am = with_amulet(&mut g, 7);
    hand(&mut g, P0, &["Platinum Angel"]);
    g.active = Some(P0);
    assert!(options(&mut g, am, Some(true)).is_empty(), "control: in its own main phase it is cast");
    g.active = Some(P3);
    g.step = Step::End;
    let os = options(&mut g, am, None);
    assert_eq!(os.len(), 1, "it cannot be cast at the opponent's end step: {:?}", labels(&os));
    assert!(os[0].label.contains("Platinum Angel"));
    assert!(run(&mut g, &os[0]));
    assert_eq!(named(&g, P0, "Platinum Angel").len(), 1);
}
