//! The ninth round on copies, lost abilities and what the eighth review found (N1 to N8, O1 to O8).

mod play_common;
use play_common::{by_text, pool, seat};
use sim_core::cardcode::transform_away;
use sim_core::cards::{Colors, Types};
use sim_core::engine::remade::{self, Kind};
use sim_core::engine::{chars, hooks, mana, removal, stack, turn, values, zones};
use sim_core::hooks::{Call, Event};
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::state::{Ctx, DataKey, Game, StackItem, StackKind, Val};
use sim_core::sym::intern;
use sim_core::testkit::*;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn game() -> Game {
    let mut g = table(&["sheoldred", "seph", "sauron"]);
    for p in &mut g.players {
        p.hand.clear();
    }
    g.active = Some(P0);
    g
}

/// Oko's +1: no Aura
fn oko(g: &mut Game, m: PermId) {
    transform_away(g, m, intern("elk")).unwrap();
}

fn lives(g: &Game) -> i32 {
    g.players.iter().map(|p| p.life).sum()
}

/// the damage P0's Mayhem Devil deals as `f` is done, in life lost around the table
fn devil(g: &mut Game, f: impl FnOnce(&mut Game)) -> i32 {
    perm(g, P0, "Mayhem Devil");
    let l = lives(g);
    f(g);
    stack::settle_stack(g).unwrap();
    l - lives(g)
}

// ---- N1: what a permanent without abilities still has from others

#[test]
fn what_is_added_to_a_land_without_abilities_is_still_added() {
    let mut g = game();
    g.player_mut(P0).lands.clear();
    let seat = lands(&mut g, P0, "Seat of the Synod", 1, false)[0];
    lands(&mut g, P1, "Urborg, Tomb of Yawgmoth", 1, false); // every land is a Swamp too
    perm(&mut g, P0, "Crypt Ghast"); // whenever you tap a Swamp for mana, add an extra {B}
    oko(&mut g, seat);
    assert!(g.perm(seat).neutered);
    assert!(mana::can_pay(&g, P0, 1, "B", false), "Urborg's {{B}} and Crypt Ghast's");
}

#[test]
fn eldrazi_monument_eats_the_creature_mikaeus_brings_back_abilities_or_not() {
    let mut g = game();
    perm(&mut g, P0, "Eldrazi Monument");
    perm(&mut g, P0, "Mikaeus, the Unhallowed");
    let angel = perm(&mut g, P0, "Serra Angel");
    let recruiter = perm(&mut g, P0, "Recruiter of the Guard"); // a Human: Mikaeus gives it nothing
    oko(&mut g, angel);
    fire_upkeep(&mut g, P0);
    assert!(g.perm(recruiter).on_bf && !g.perm(angel).on_bf);
}

/// P0's `m` dies; is its card on the battlefield again?
fn comes_back(g: &mut Game, m: PermId) -> bool {
    let card = g.perm(m).cd.unwrap();
    zones::die(g, m, "destroy").unwrap();
    stack::settle_stack(g).unwrap();
    g.player(P0).perms.iter().any(|&x| g.perm(x).cd == Some(card))
}

#[test]
fn mikaeuss_undying_is_lost_with_the_abilities_that_go_after_he_arrives() {
    let mut g = game();
    perm(&mut g, P0, "Mikaeus, the Unhallowed");
    let angel = perm(&mut g, P0, "Serra Angel");
    oko(&mut g, angel);
    assert!(!comes_back(&mut g, angel));
}

#[test]
fn mikaeus_arriving_after_the_loss_gives_undying() {
    let mut g = game();
    let angel = perm(&mut g, P0, "Serra Angel");
    oko(&mut g, angel);
    perm(&mut g, P0, "Mikaeus, the Unhallowed");
    assert!(comes_back(&mut g, angel));
}

#[test]
fn an_elk_made_of_a_human_is_no_human_to_mikaeus() {
    let mut g = game();
    let recruiter = perm(&mut g, P0, "Recruiter of the Guard");
    oko(&mut g, recruiter);
    perm(&mut g, P0, "Mikaeus, the Unhallowed");
    assert!(comes_back(&mut g, recruiter));
}

fn fire_upkeep(g: &mut Game, p: PlayerId) {
    sim_core::engine::hooks::fire_trigger(g, sim_core::hooks::Event::Upkeep, sim_core::hooks::Call::Player { p })
        .unwrap();
    stack::settle_stack(g).unwrap();
}

// ---- N2: every way a land is sacrificed is a sacrifice

#[test]
fn a_fetch_land_cracked_is_a_sacrifice() {
    let mut g = game();
    let n = devil(&mut g, |g| {
        let island = card(g, "Island");
        g.player_mut(P1).library = vec![island; 4];
        let fetch = lands(g, P1, "Polluted Delta", 1, false)[0];
        turn::crack_fetch(g, P1, fetch).unwrap();
        assert!(!g.player(P1).lands.contains(&fetch));
    });
    assert_eq!(n, 2, "the life the fetch costs and the Devil's damage");
}

#[test]
fn a_land_creature_sacrificed_as_a_land_is_one_sacrifice() {
    let mut g = game();
    let n = devil(&mut g, |g| {
        g.player_mut(P1).lands.clear();
        lands(g, P1, "Dryad Arbor", 1, false);
        sim_core::impls::t3_korvold::sac_worst_land(g, P1).unwrap();
    });
    assert_eq!(n, 1);
}

#[test]
fn an_incubator_sacrificed_leaves_with_its_counters() {
    let mut g = game();
    perm(&mut g, P1, "Angelic Sleuth");
    g.player_mut(P1).tokens.incubate(2);
    let before = g.player(P1).tokens_there().clues;
    zones::sacrifice_one(&mut g, P1, zones::Sacrifice::Token("Incubator")).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.player(P1).tokens_there().clues, before + 1);
}

#[test]
fn what_cannot_be_sacrificed_is_not_offered() {
    let mut g = game();
    let a = perm(&mut g, P1, "Alexios, Deimos of Kosmos");
    assert!(!zones::sacrificeable(&g, P1).contains(&zones::Sacrifice::Perm(a)));
}

// ---- a compiled "destroy" picks among every permanent its words take

#[test]
fn a_compiled_destroy_of_an_artifact_or_enchantment_takes_one_that_is_no_creature() {
    for name in ["Reclamation Sage", "Cathar Commando", "Portable Hole"] {
        let mut g = game();
        let ring = perm(&mut g, P1, "Sol Ring");
        let c = card(&g, name);
        lands(&mut g, P0, "Plains", 4, false);
        lands(&mut g, P0, "Forest", 4, false);
        sim_core::engine::cast::resolve(&mut g, P0, c, &sim_core::state::Ctx::default(), "hand").unwrap();
        stack::settle_stack(&mut g).unwrap();
        if name == "Cathar Commando" {
            let m = *g.player(P0).perms.iter().find(|&&m| g.perm(m).cd == Some(c)).unwrap();
            g.perm_mut(m).sick = false;
            let i = sim_core::dsl::human_abilities(&g, P0, m).first().unwrap().1;
            sim_core::dsl::activate(&mut g, P0, m, i).unwrap();
            stack::settle_stack(&mut g).unwrap();
        }
        assert!(!g.perm(ring).on_bf, "{name}");
    }
}

// ---- O6: an Aura or Equipment without abilities gives nothing

/// every Aura card: put on a creature and made to lose its abilities, it changes nothing about the creature
#[test]
fn no_aura_without_abilities_gives_its_creature_anything() {
    let g = game();
    let auras: Vec<String> = g.db.iter().filter(|d| d.has_subtype("aura")).map(|d| d.name.to_string()).collect();
    let kws = ["flying", "first strike", "trample", "lifelink", "vigilance", "hexproof", "indestructible", "menace"];
    let read = |g: &Game, m: PermId| {
        let has = kws.map(|k| sim_core::engine::chars::has_keyword(g, m, k));
        let c = sim_core::engine::chars::colors(g, m);
        let prot = sim_core::engine::values::protected_from(g, m, sim_core::cards::Colors::from_letters("WUBRG"));
        (sim_core::engine::values::epow(g, m), sim_core::engine::values::etgh(g, m), has, c, prot)
    };
    let mut bad = vec![];
    for name in &auras {
        let mut g = game();
        let a = perm(&mut g, P0, "Sram, Senior Edificer");
        let before = read(&g, a);
        let aura = perm(&mut g, P0, "Sol Ring"); // (stand-in record, turned into the Aura without an enters effect)
        let c = g.db.id(name).unwrap();
        let x = g.perm_mut(aura);
        (x.cd, x.attached, x.neutered) = (Some(c), Some(a), true);
        g.auras.push(aura);
        g.bf_ver += 1;
        if read(&g, a) != before {
            bad.push(name.clone());
        }
    }
    assert!(auras.len() > 30 && bad.is_empty(), "{} auras; {bad:?}", auras.len());
}

// ---- N7: what changed a permanent ends with its source, and the rest still holds

/// an Aura of `name` on m, doing what it does (`kind`)
fn aura(g: &mut Game, m: PermId, name: &str, kind: &str) -> PermId {
    let p = if g.perm(m).owner == P0 { P1 } else { P0 };
    let a = perm(g, p, name);
    g.perm_mut(a).attached = Some(m);
    g.auras.push(a);
    let prev = g.rem_src.replace(a);
    transform_away(g, m, intern(kind)).unwrap();
    g.rem_src = prev;
    a
}

/// what a permanent is, all of it
fn look(g: &Game, m: PermId) -> (Types, Vec<&'static str>, Colors, i32, i32, bool, bool, bool) {
    (
        values::ptypes(g, m),
        chars::subtypes(g, m),
        chars::colors(g, m),
        chars::power(g, m),
        chars::toughness(g, m),
        g.perm(m).neutered,
        g.perm(m).lifelink,
        values::indestructible(g, m),
    )
}

const AURAS: [(&str, &str); 3] =
    [("Kenrith's Transformation", "elk"), ("Darksteel Mutation", "mutate"), ("Reprobation", "coward")];

#[test]
fn an_aura_that_leaves_gives_back_what_it_took() {
    for (name, kind) in AURAS {
        let mut g = game();
        let w = perm(&mut g, P1, "Wurmcoil Engine");
        let before = look(&g, w);
        let a = aura(&mut g, w, name, kind);
        assert!(g.perm(w).neutered && look(&g, w) != before, "{name}");
        zones::die(&mut g, a, "destroy").unwrap();
        stack::settle_stack(&mut g).unwrap();
        assert_eq!(look(&g, w), before, "{name}");
        zones::die(&mut g, w, "destroy").unwrap();
        stack::settle_stack(&mut g).unwrap();
        let wurms = g.player(P1).perms.iter().filter(|&&m| g.perm(m).token).count();
        assert_eq!(wurms, 2, "{name}: its death trigger is back");
    }
}

#[test]
fn an_aura_that_phases_out_says_nothing_until_it_is_back() {
    let mut g = game();
    let w = perm(&mut g, P1, "Wurmcoil Engine");
    let before = look(&g, w);
    let a = aura(&mut g, w, "Darksteel Mutation", "mutate");
    let changed = look(&g, w);
    zones::phase_out(&mut g, &[a]);
    assert_eq!(look(&g, w), before);
    turn::phase_in_for(&mut g, P0);
    assert_eq!(look(&g, w), changed);
}

#[test]
fn oko_stays_when_an_older_aura_goes() {
    let mut g = game();
    let w = perm(&mut g, P1, "Wurmcoil Engine");
    let a = aura(&mut g, w, "Kenrith's Transformation", "elk");
    oko(&mut g, w);
    zones::die(&mut g, a, "destroy").unwrap();
    // Oko's Elk keeps the artifact type Kenrith's Transformation had taken
    assert!(values::ptypes(&g, w).has(Types::ARTIFACT) && values::ptypes(&g, w).has(Types::CREATURE));
    assert_eq!(chars::subtypes(&g, w), ["elk"]);
    assert_eq!((chars::power(&g, w), chars::toughness(&g, w)), (3, 3));
    assert!(g.perm(w).neutered && !g.perm(w).lifelink);
}

#[test]
fn the_latest_loss_takes_an_earlier_indestructibility() {
    let mut g = game();
    let w = perm(&mut g, P1, "Wurmcoil Engine");
    let a = aura(&mut g, w, "Darksteel Mutation", "mutate");
    assert!(values::indestructible(&g, w));
    oko(&mut g, w);
    assert!(!values::indestructible(&g, w), "Oko's later loss takes it");
    zones::die(&mut g, a, "destroy").unwrap();
    assert!(g.perm(w).neutered);
}

#[test]
fn counters_are_kept_through_a_darksteel_mutation() {
    let mut g = game();
    let a = perm(&mut g, P1, "Serra Angel");
    g.perm_mut(a).plus = 2;
    aura(&mut g, a, "Darksteel Mutation", "mutate");
    assert_eq!((chars::power(&g, a), chars::toughness(&g, a)), (2, 3));
}

#[test]
fn what_was_granted_before_the_loss_is_lost_and_what_comes_after_is_not() {
    let mut g = game();
    let angel = perm(&mut g, P1, "Serra Angel");
    perm(&mut g, P1, "Always Watching"); // nontoken creatures +1/+1 and vigilance
    assert!(sim_core::dsl::has_kw(&g, angel, "vigilance"));
    oko(&mut g, angel);
    assert!(!sim_core::dsl::has_kw(&g, angel, "vigilance"), "the older anthem's ability is lost with the rest");
    assert_eq!(chars::power(&g, angel), 4, "its +1/+1 is no ability");
    let elves = perm(&mut g, P1, "Llanowar Elves");
    oko(&mut g, elves);
    perm(&mut g, P1, "Always Watching");
    assert!(sim_core::dsl::has_kw(&g, elves, "vigilance"), "granted by what came after");
}

#[test]
fn the_tidebinders_hold_ends_as_it_leaves() {
    let mut g = game();
    let angel = perm(&mut g, P1, "Serra Angel");
    let tide = perm(&mut g, P0, "Tishana's Tidebinder");
    remade::apply(&mut g, angel, Kind::Bound, Some(tide));
    assert!(g.perm(angel).neutered && !sim_core::dsl::has_kw(&g, angel, "flying"));
    zones::die(&mut g, tide, "destroy").unwrap();
    assert!(!g.perm(angel).neutered && sim_core::dsl::has_kw(&g, angel, "flying"));
}

#[test]
fn tezzerets_creatures_stop_being_creatures_at_the_next_turn() {
    let mut g = game();
    let ring = perm(&mut g, P0, "Sol Ring");
    let tez = perm(&mut g, P0, "Tezzeret the Seeker");
    (sim_core::impls::rules::TEZZ_ULT.eff)(&mut g, P0, tez).unwrap();
    assert!(g.is_creature(ring) && values::ptypes(&g, ring).has(Types::ARTIFACT));
    assert_eq!((chars::power(&g, ring), chars::toughness(&g, ring)), (5, 5));
    g.round += 1;
    turn::step_start(&mut g, P1).unwrap();
    assert!(!g.is_creature(ring) && !g.perm(ring).data.truthy(DataKey::Anim));
}

#[test]
fn an_elk_that_is_flickered_is_itself_again() {
    let mut g = game();
    let angel = perm(&mut g, P1, "Serra Angel");
    let before = look(&g, angel);
    oko(&mut g, angel);
    let c = g.perm(angel).card();
    zones::leave(&mut g, angel).unwrap();
    let back = zones::enter(&mut g, P1, c, zones::Enter::default()).unwrap();
    assert_eq!(look(&g, back), before);
}

#[test]
fn a_commander_as_an_elk_is_still_the_commander() {
    let mut g = game();
    let sheoldred = perm(&mut g, P0, "Sheoldred, the Apocalypse");
    g.perm_mut(sheoldred).is_cmd = true;
    oko(&mut g, sheoldred);
    assert!(g.perm(sheoldred).is_cmd && sim_core::cardcode::is_legendary(&g, sheoldred));
    let c = g.perm(sheoldred).card();
    zones::die(&mut g, sheoldred, "destroy").unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(g.player(P0).cmd_zone_of(c), "to the command zone");
}

// ---- O7: an artifact that is no creature becomes one

#[test]
fn an_oko_elk_made_of_a_mana_rock_attacks_and_taps_for_nothing() {
    let mut g = game();
    g.player_mut(P0).lands.clear();
    let ring = perm(&mut g, P0, "Sol Ring");
    oko(&mut g, ring);
    assert!(g.is_creature(ring) && values::ptypes(&g, ring).has(Types::ARTIFACT));
    assert_eq!((chars::power(&g, ring), chars::toughness(&g, ring)), (3, 3));
    assert!(!mana::can_pay(&g, P0, 1, "", false));
    assert!(g.creature_field(P0).any(|&m| m == ring));
}

// ---- the channel lands and Ugin's Binding

#[test]
fn boseiju_destroys_a_nonbasic_land_a_person_picks_and_its_controller_searches() {
    let mut g = game();
    let shock = lands(&mut g, P1, "Breeding Pool", 1, false)[0];
    let ring = perm(&mut g, P1, "Sol Ring");
    let forest = card(&g, "Forest");
    g.player_mut(P1).library = vec![forest; 3];
    let c = hand(&mut g, P0, &["Boseiju, Who Endures"])[0];
    let h = seat(&mut g, P0, vec![by_text("Breeding Pool")]);
    pool(&mut g, P0, &[('G', 2)]);
    let alts = sim_core::human::alt::hand_alts(&mut g, P0, c).unwrap();
    sim_core::human::alt::pick_and_run(&mut g, P0, c, alts).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(h.asked().iter().any(|r| r.choices.len() >= 2), "asked which");
    assert!(!g.player(P1).lands.contains(&shock), "destroyed");
    assert!(g.perm(ring).on_bf);
    assert_eq!(g.player(P1).lands.len(), 1, "they searched for a Forest");
}

#[test]
fn otawara_returns_the_persons_own_artifact() {
    let mut g = game();
    let ring = perm(&mut g, P0, "Sol Ring");
    let c = hand(&mut g, P0, &["Otawara, Soaring City"])[0];
    seat(&mut g, P0, vec![by_text("Sol Ring")]);
    pool(&mut g, P0, &[('U', 4)]);
    let alts = sim_core::human::alt::hand_alts(&mut g, P0, c).unwrap();
    sim_core::human::alt::pick_and_run(&mut g, P0, c, alts).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(ring).on_bf && g.player(P0).hand.contains(&card(&g, "Sol Ring")));
}

#[test]
fn ugins_binding_leaves_the_graveyard_to_return_everything_as_a_big_colorless_spell_is_cast() {
    for big in [true, false] {
        let mut g = game();
        let angel = perm(&mut g, P1, "Serra Angel");
        perm(&mut g, P1, "Sol Ring");
        let mine = perm(&mut g, P0, "Sol Ring");
        let binding = card(&g, "Ugin's Binding");
        g.player_mut(P0).gy.push(binding);
        let name = if big { "Ulamog's Crusher" } else { "Sol Ring" };
        let c = hand(&mut g, P0, &[name])[0];
        sim_core::engine::cast::on_cast(&mut g, P0, c).unwrap();
        stack::settle_stack(&mut g).unwrap();
        assert_eq!(!g.perm(angel).on_bf, big, "{name}");
        assert!(g.perm(mine).on_bf);
        assert_eq!(g.player(P0).exile.contains(&binding), big);
    }
}

// ---- N6 and the leave-duration of an ability of a permanent that lost its abilities

#[test]
fn an_annihilator_trigger_on_the_stack_survives_the_loss() {
    let mut g = game();
    perm(&mut g, P1, "Llanowar Elves");
    perm(&mut g, P1, "Serra Angel");
    perm(&mut g, P1, "Sol Ring");
    let u = perm(&mut g, P0, "Ulamog's Crusher");
    g.resolving = 1;
    sim_core::engine::combat::attack_triggers(&mut g, P0, &[u], P1).unwrap();
    oko(&mut g, u);
    g.resolving = 0;
    stack::flush_if_idle(&mut g).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.player(P1).perms.len(), 1);
}

#[test]
fn an_exile_until_it_leaves_still_returns_when_the_abilities_went_first() {
    let mut g = game();
    perm(&mut g, P1, "Serra Angel");
    let ring = card(&g, "Banishing Light");
    g.resolving = 1;
    sim_core::engine::cast::resolve(&mut g, P0, ring, &Default::default(), "hand").unwrap();
    let light = *g.player(P0).perms.last().unwrap();
    oko(&mut g, light);
    g.resolving = 0;
    stack::flush_if_idle(&mut g).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(g.player(P1).perms.is_empty(), "the trigger exiles it");
    zones::die(&mut g, light, "destroy").unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.player(P1).perms.len(), 1, "and it comes back as the Light leaves");
}

// ---- a person makes every choice: their Oko, their Braids

#[test]
fn a_person_aims_their_own_okos_elk_at_what_they_like() {
    let mut g = game();
    let oko_walker = perm(&mut g, P0, "Oko, Thief of Crowns");
    let theirs = perm(&mut g, P1, "Serra Angel");
    let mine = perm(&mut g, P0, "Sol Ring");
    seat(&mut g, P0, vec![by_text("Sol Ring")]);
    let abs = sim_core::human::human::abilities_of(&mut g, P0, oko_walker).unwrap();
    let (_, plus) = abs.into_iter().find(|a| a.0.starts_with("+1")).expect("+1 offered");
    let sim_core::human::human::AbilityKind::Extra(act) = plus else { panic!("by the rules") };
    act(&mut g, P0, oko_walker).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(g.is_creature(mine) && g.perm(mine).neutered, "their own Sol Ring is the Elk");
    assert!(!g.perm(theirs).neutered);
}

fn end_step(g: &mut Game, p: PlayerId) {
    sim_core::engine::hooks::fire_trigger(g, sim_core::hooks::Event::EndStep, sim_core::hooks::Call::Player { p })
        .unwrap();
    stack::settle_stack(g).unwrap();
}

#[test]
fn a_person_may_sacrifice_to_braids_or_not_and_chooses_what() {
    for (answer, lost) in [("Sol Ring", true), ("sacrifice nothing", false)] {
        let mut g = game();
        g.player_mut(P0).lands.clear();
        perm(&mut g, P0, "Braids, Arisen Nightmare");
        let ring = perm(&mut g, P0, "Sol Ring");
        seat(&mut g, P0, vec![by_text(answer)]);
        let life = g.player(P1).life;
        end_step(&mut g, P0);
        assert_eq!(!g.perm(ring).on_bf, lost, "{answer}");
        assert_eq!(life - g.player(P1).life, if lost { 2 } else { 0 }, "{answer}");
    }
}

#[test]
fn a_land_creature_given_to_braids_may_be_answered_with_a_land() {
    let mut g = game();
    perm(&mut g, P0, "Braids, Arisen Nightmare");
    lands(&mut g, P0, "Dryad Arbor", 1, false);
    g.player_mut(P1).lands.clear();
    let swamp = lands(&mut g, P1, "Swamp", 1, false)[0];
    let life = g.player(P1).life;
    end_step(&mut g, P0);
    assert!(!g.player(P1).lands.contains(&swamp), "a land shares a type with Dryad Arbor");
    assert_eq!(g.player(P1).life, life);
}

#[test]
fn a_compiled_destroy_takes_what_it_can_destroy() {
    let mut g = game();
    let god = perm(&mut g, P1, "Wurmcoil Engine");
    let other = perm(&mut g, P1, "Sol Ring");
    g.perm_mut(god).data.set(DataKey::Indestr, sim_core::state::Val::Bool(true));
    let seal = perm(&mut g, P0, "Seal of Primordium");
    let abs = sim_core::dsl::human_abilities(&g, P0, seal);
    sim_core::dsl::activate(&mut g, P0, seal, abs[0].1).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(g.perm(god).on_bf && !g.perm(other).on_bf);
}

#[test]
fn burn_aimed_at_a_planeswalker_takes_its_loyalty() {
    let mut g = game();
    let walker = perm(&mut g, P1, "Ajani, Sleeper Agent");
    g.perm_mut(walker).loyalty = Some(3);
    let bolt = card(&g, "Lightning Bolt");
    let ai = removal::legal_targets(&g, P0, "dmg3", "cp", false, Some(bolt));
    assert_eq!(ai, [walker]);
    removal::apply_removal(&mut g, Some(P0), walker, "dmg2", Some(bolt)).unwrap();
    assert_eq!(g.perm(walker).loyalty, Some(1));
    removal::apply_removal(&mut g, Some(P0), walker, "dmg3", Some(bolt)).unwrap();
    assert!(!g.perm(walker).on_bf);
}

// ---- 8 (O2). 601.2c: no spell without the targets it has to have, compiled, hand-tagged or with its own code

/// does the AI cast `name` with `mine` on its battlefield, `theirs` on an opponent's and `gy` in its graveyard?
fn ai_casts(name: &str, mine: &[&str], theirs: &[&str], gy: &[&str]) -> (bool, bool) {
    ai_casts_after(name, mine, theirs, gy, |_| {})
}

/// `ai_casts` once `set` has had the table
fn ai_casts_after(
    name: &str,
    mine: &[&str],
    theirs: &[&str],
    gy: &[&str],
    set: impl FnOnce(&mut Game),
) -> (bool, bool) {
    let mut g = table(&["molecule_man", "seph", "sauron"]);
    let sw = card(&g, "Swamp");
    for p in &mut g.players {
        p.hand.clear();
        p.lands.clear();
        p.perms.clear();
        p.gy.clear();
        p.library = vec![sw; 30];
    }
    for l in ["Plains", "Island", "Swamp", "Mountain", "Forest"] {
        lands(&mut g, P0, l, 3, false);
    }
    let cmds: Vec<_> = g.db.iter().filter_map(|d| g.db.id(&d.name)).filter(|&c| g.player(P0).is_commander(c)).collect();
    for c in cmds {
        g.player_mut(P0).set_cmd_zone(c, false);
    }
    for n in mine {
        perm(&mut g, P0, n);
    }
    for n in theirs {
        perm(&mut g, P1, n);
    }
    for n in gy {
        let c = card(&g, n);
        g.player_mut(P0).gy.push(c);
    }
    let c = hand(&mut g, P0, &[name])[0];
    (g.active, g.round) = (Some(P0), 4);
    set(&mut g);
    pool(&mut g, P0, &[('W', 9), ('U', 9), ('B', 9), ('R', 9), ('G', 9)]);
    let person = sim_core::human::legal::check_cast(&mut g, P0, c, "hand").is_none();
    g.player_mut(P0).pool = Default::default();
    sim_core::ai::brain::main(&mut g, P0, false).unwrap();
    stack::settle_stack(&mut g).unwrap();
    (!g.player(P0).hand.contains(&c), person)
}

#[test]
fn no_spell_is_cast_without_the_targets_it_has_to_have() {
    // (spell, what gives it a target: mine, theirs, graveyard)
    type Case = (&'static str, &'static [&'static str], &'static [&'static str], &'static [&'static str]);
    let cases: [Case; 8] = [
        ("Academic Ascent", &["Serra Angel"], &[], &[]),
        ("Cloudshift", &["Serra Angel"], &[], &[]),
        ("Raise Dead", &[], &[], &["Serra Angel"]),
        ("Regrowth", &[], &[], &["Sol Ring"]),
        ("Zombify", &[], &[], &["Serra Angel"]),
        ("Infectious Bite", &["Serra Angel"], &["Llanowar Elves"], &[]),
        ("Rapier Wit", &[], &["Serra Angel"], &[]),
        ("Argivian Find", &[], &[], &["Sol Ring"]),
    ];
    let mut bad = vec![];
    for (name, mine, theirs, gy) in cases {
        let (ai, person) = ai_casts(name, &[], &[], &[]);
        if ai || person {
            bad.push(format!("{name}: with no target, AI {ai} person {person}"));
        }
        let (_, person) = ai_casts(name, mine, theirs, gy);
        if !person {
            bad.push(format!("{name}: with a target the person is refused"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn a_spell_with_a_mode_that_needs_no_permanent_is_still_cast() {
    for name in ["Misery Charm", "Kolaghan's Command", "Sign in Blood"] {
        let (_, person) = ai_casts(name, &[], &[], &[]);
        assert!(person, "{name}");
    }
}

// ---- the review's "not tested" list

#[test]
fn a_stop_inside_a_resolving_ability_leaves_nothing_reading_through_the_loss() {
    let mut g = game();
    let wurm = perm(&mut g, P1, "Massacre Wurm");
    oko(&mut g, wurm);
    let r: Result<(), sim_core::flow::Stop> = stack::resolving(&mut g, wurm, |g| {
        assert!(g.own_cd(wurm).is_some(), "its own ability reads its card");
        Err(sim_core::flow::Stop::OutOfWork)
    });
    assert!(r.is_err());
    assert_eq!(g.own_cd(wurm), None);
}

#[test]
fn nested_abilities_each_read_their_own_source() {
    let mut g = game();
    let wurm = perm(&mut g, P1, "Massacre Wurm");
    let angel = perm(&mut g, P1, "Serra Angel");
    oko(&mut g, wurm);
    oko(&mut g, angel);
    let reads = |g: &Game| (g.own_cd(wurm).is_some(), g.own_cd(angel).is_some());
    stack::resolving(&mut g, wurm, |g| {
        stack::resolving(g, wurm, |g| assert_eq!(reads(g), (true, false)));
        assert_eq!(reads(g), (true, false), "the second of the same source ended: the first goes on");
        stack::resolving(g, angel, |g| assert_eq!(reads(g), (false, true)));
        assert_eq!(reads(g), (true, false));
    });
    assert_eq!(reads(&g), (false, false));
}

/// a creature that became a Forest, tapped for mana by a person who then backs out of the spell: the mana stays in the
/// pool and the permanent stays what the Aura made it
#[test]
fn a_payment_taken_back_leaves_the_remade_land_tapped_and_still_a_forest() {
    let mut g = game();
    g.player_mut(P0).lands.clear();
    let angel = perm(&mut g, P0, "Serra Angel");
    aura(&mut g, angel, "Song of the Dryads", "forest");
    let forest = look(&g, angel);
    perm(&mut g, P1, "Llanowar Elves");
    let grasp = hand(&mut g, P0, &["Lightning Strike"])[0];
    let src = sim_core::human::mana::sources(&g, P0).into_iter().find(|s| s.colours.contains('G')).expect("a Forest");
    sim_core::human::mana::tap(&mut g, P0, src.id as i64, Some('G')).unwrap();
    seat(&mut g, P0, vec![by_text("cancel")]);
    sim_core::human::human::cast(&mut g, P0, grasp, "hand").unwrap();
    assert!(g.player(P0).hand.contains(&grasp));
    assert_eq!(g.player(P0).pool.total(), 1);
    assert!(g.perm(angel).tapped && look(&g, angel) == forest, "{:?}", look(&g, angel));
}

/// a land tapped by an opponent's effect is only tapped: it stays what it is and gives its mana once untapped
#[test]
fn a_remade_land_an_opponent_taps_untaps_and_gives_mana_again() {
    let mut g = game();
    g.player_mut(P0).lands.clear();
    let angel = perm(&mut g, P0, "Serra Angel");
    aura(&mut g, angel, "Song of the Dryads", "forest");
    let forest = look(&g, angel);
    g.perm_mut(angel).tapped = true;
    assert_eq!(mana::total_mana(&g, P0, false), 0);
    g.perm_mut(angel).tapped = false;
    assert_eq!((mana::total_mana(&g, P0, false), look(&g, angel) == forest), (1, true));
}

#[test]
fn a_removal_cards_other_half_is_offered_from_the_graveyard() {
    let mut g = game();
    let charm = card(&g, "Misery Charm");
    g.player_mut(P0).gy = vec![charm];
    lands(&mut g, P0, "Swamp", 2, false);
    assert!(sim_core::ai::brain::gy_value(&mut g, P0, charm).unwrap().is_some(), "two life from an opponent");
}

// ---- CR 202.3e: a spell's mana value on the stack counts its X

fn march_on_the_stack(g: &mut Game, x: i32) -> (CardId, u32) {
    let march = card(g, "March of Otherworldly Light");
    g.stack_pushes += 1;
    let id = g.stack_pushes;
    g.stack.push(StackItem {
        id,
        controller: P1,
        card: Some(march),
        ctx: Ctx { x, ..Ctx::default() },
        zone: "hand",
        imp: 6.0,
        aff: vec![],
        generic: true,
        kind: StackKind::Spell,
        name: "March of Otherworldly Light".into(),
        passed: vec![],
        countered: false,
        countered_by: None,
    });
    (march, id)
}

#[test]
fn mental_misstep_takes_march_only_with_no_x() {
    for (x, takes) in [(0, true), (1, false), (3, false)] {
        let mut g = game();
        let (march, _) = march_on_the_stack(&mut g, x);
        assert_eq!(stack::counter_ok(&g, card(&g, "Mental Misstep"), march), takes, "X = {x}");
        // {X}{W} at mana value 4 or more: Disdainful Stroke
        assert_eq!(stack::counter_ok(&g, card(&g, "Disdainful Stroke"), march), x >= 3, "X = {x}");
    }
}

#[test]
fn chalice_of_the_void_reads_the_x_of_the_spell_being_cast() {
    let mut g = game();
    let chalice = perm(&mut g, P0, "Chalice of the Void");
    g.perm_mut(chalice).data.set(DataKey::Charge, Val::Int(1));
    let march = card(&g, "March of Otherworldly Light");
    for (x, countered) in [(0, true), (2, false)] {
        let ctx = Ctx { x, ..Ctx::default() };
        assert_eq!(hooks::cast_countered(&g, P1, march, &ctx), countered, "X = {x}");
    }
}

#[test]
fn mana_drain_gives_the_mana_value_the_spell_had_on_the_stack() {
    let mut g = game();
    let (_, id) = march_on_the_stack(&mut g, 3);
    let drain = card(&g, "Mana Drain");
    stack::resolve_counter(&mut g, P0, drain, id).unwrap();
    assert_eq!(g.player(P0).drain_mana, 4);
}

#[test]
fn the_ai_casts_no_march_into_the_chalice_its_x_would_meet() {
    // for a two-drop March is {2}{W}, mana value 3
    for (charge, cast) in [(3, false), (5, true)] {
        let charged = |g: &mut Game| {
            let chalice = perm(g, P0, "Chalice of the Void");
            g.perm_mut(chalice).data.set(DataKey::Charge, Val::Int(charge));
        };
        let (cast_it, _) = ai_casts_after("March of Otherworldly Light", &[], &["Stoneforge Mystic"], &[], charged);
        assert_eq!(cast_it, cast, "Chalice on {charge}");
    }
}

#[test]
fn a_loss_that_keeps_the_creature_types_keeps_them_for_every_reader() {
    for kind in [Kind::Kasmina, Kind::Bound] {
        let mut g = game();
        let recruiter = perm(&mut g, P0, "Recruiter of the Guard");
        let tide = perm(&mut g, P1, "Tishana's Tidebinder");
        remade::apply(&mut g, recruiter, kind, Some(tide));
        assert!(g.perm(recruiter).neutered);
        assert!(values::card_tag(&g, recruiter, sim_core::tag::Tag::Human), "{kind:?}: still a Human");
        perm(&mut g, P0, "Mikaeus, the Unhallowed"); // nothing for a Human
        assert!(!comes_back(&mut g, recruiter), "{kind:?}");
    }
}

/// what an older static ability grants goes with the abilities (CR 613.7); what arrives later is given to the Elk too
#[test]
fn an_elk_has_the_granted_mana_of_a_newer_cryptolith_rite_only() {
    for rite_first in [true, false] {
        let mut g = game();
        for p in &mut g.players {
            p.lands.clear();
        }
        if rite_first {
            perm(&mut g, P0, "Cryptolith Rite");
        }
        let angel = perm(&mut g, P0, "Serra Angel");
        oko(&mut g, angel);
        if !rite_first {
            perm(&mut g, P0, "Cryptolith Rite");
        }
        assert_eq!(mana::can_pay(&g, P0, 1, "", false), !rite_first, "rite first: {rite_first}");
    }
}

#[test]
fn an_elk_dethrones_by_a_newer_marchesa_only() {
    for marchesa_first in [true, false] {
        let mut g = game();
        if marchesa_first {
            perm(&mut g, P0, "Marchesa, the Black Rose");
        }
        let angel = perm(&mut g, P0, "Serra Angel");
        oko(&mut g, angel);
        if !marchesa_first {
            perm(&mut g, P0, "Marchesa, the Black Rose");
        }
        sim_core::engine::combat::attack_triggers(&mut g, P0, &[angel], P1).unwrap();
        stack::settle_stack(&mut g).unwrap();
        assert_eq!(g.perm(angel).plus, i32::from(!marchesa_first), "marchesa first: {marchesa_first}");
    }
}

#[test]
fn an_older_auras_protection_goes_with_the_abilities() {
    for ward_first in [true, false] {
        let mut g = game();
        let angel = perm(&mut g, P0, "Serra Angel");
        let ward = |g: &mut Game| {
            let a = perm(g, P0, "Spectra Ward");
            g.perm_mut(a).attached = Some(angel);
            if !g.auras.contains(&a) {
                g.auras.push(a);
            }
        };
        if ward_first {
            ward(&mut g);
        }
        oko(&mut g, angel);
        if !ward_first {
            ward(&mut g);
        }
        let red = Colors::from_letters("R");
        assert_eq!(values::protected_from(&g, angel, red), !ward_first, "ward first: {ward_first}");
    }
}

// ---- N3: the cards that count or pick a type read the one reader

/// P0's artifact token (a Thopter: no card, its maker's words say artifact)
fn thopter(g: &mut Game) -> PermId {
    let mut spec = zones::Tokens::new(1, 1);
    spec.types = vec![intern("artifact")];
    zones::make_tokens(g, P0, spec).unwrap()[0]
}

#[test]
fn an_artifact_token_is_an_artifact_to_what_counts_artifacts() {
    let mut g = game();
    for p in &mut g.players {
        p.lands.clear();
    }
    let angel = perm(&mut g, P0, "Serra Angel");
    let a = perm(&mut g, P0, "All That Glitters");
    g.perm_mut(a).attached = Some(angel);
    if !g.auras.contains(&a) {
        g.auras.push(a);
    }
    let before = chars::power(&g, angel);
    lands(&mut g, P0, "Spire of Industry", 1, false);
    assert!(!mana::can_pay(&g, P0, 0, "B", false));
    thopter(&mut g);
    assert_eq!(chars::power(&g, angel), before + 1, "All That Glitters");
    assert!(mana::can_pay(&g, P0, 0, "B", false), "Spire of Industry");
}

/// "artifact, enchantment, or creature with power 4 or greater": the power is asked of a creature only
#[test]
fn a_power_bound_is_asked_of_creatures_only() {
    for name in ["Exorcise", "Make Your Move"] {
        for target in ["Sol Ring", "Rhystic Study"] {
            let (ai, person) = ai_casts(name, &[], &[target], &[]);
            assert!(person, "{name} at {target} (AI {ai})");
        }
        let (ai, person) = ai_casts(name, &[], &["Llanowar Elves"], &[]);
        assert!(!ai && !person, "{name} at a 1/1: AI {ai} person {person}");
    }
}

/// a spell on the stack is a target too: with none, a person can't cast what has to aim at one (CR 601.2c)
#[test]
fn a_spell_that_targets_a_spell_waits_for_one() {
    for name in ["Twincast", "Commandeer", "Imp's Mischief", "Misdirection", "Bolt Bend", "Drown in the Loch"] {
        for spell in [false, true] {
            let mut g = game();
            for l in ["Island", "Swamp", "Mountain"] {
                lands(&mut g, P0, l, 3, false);
            }
            let c = hand(&mut g, P0, &[name])[0];
            if spell {
                march_on_the_stack(&mut g, 0);
            }
            pool(&mut g, P0, &[('U', 9), ('B', 9), ('R', 9)]);
            let why = sim_core::human::legal::check_cast(&mut g, P0, c, "hand");
            let refused = why.as_deref().is_some_and(|w| w.contains("no legal target"));
            assert_eq!(refused, !spell, "{name}, a spell on the stack: {spell}: {why:?}");
        }
    }
    // a split card casts the half that needs no spell
    let mut g = game();
    lands(&mut g, P0, "Island", 6, false);
    lands(&mut g, P0, "Mountain", 3, false);
    let c = hand(&mut g, P0, &["Expansion // Explosion"])[0];
    pool(&mut g, P0, &[('U', 9), ('R', 9)]);
    assert_eq!(sim_core::human::legal::check_cast(&mut g, P0, c, "hand"), None);
}

// ---- N6: a resolving ability's own code reads its card after the permanent lost its abilities (CR 113.7a)

/// queue what `f` triggers, take `src`'s abilities with the trigger still waiting, then let it resolve
fn lost_while_waiting(g: &mut Game, src: PermId, f: impl FnOnce(&mut Game)) {
    g.resolving = 1;
    f(g);
    oko(g, src);
    g.resolving = 0;
    stack::flush_if_idle(g).unwrap();
    stack::settle_stack(g).unwrap();
}

#[test]
fn liesa_returns_to_hand_after_it_loses_its_abilities() {
    let mut g = game();
    let liesa = perm(&mut g, P0, "Liesa, Forgotten Archangel");
    let elf = perm(&mut g, P0, "Llanowar Elves");
    stack::settle_stack(&mut g).unwrap();
    lost_while_waiting(&mut g, liesa, |g| zones::die(g, elf, "destroy").unwrap());
    assert_eq!(g.t12_due.iter().map(|d| d.3).collect::<Vec<_>>(), [true]);
}

#[test]
fn an_auras_enters_ability_attaches_it_though_it_lost_its_abilities() {
    let mut g = game();
    let angel = perm(&mut g, P1, "Serra Angel");
    perm(&mut g, P0, "Llanowar Elves"); // (Enchant creature you control)
    g.resolving = 1;
    let aura = perm(&mut g, P0, "Chains of Custody");
    g.perm_mut(aura).neutered = true;
    g.resolving = 0;
    stack::flush_if_idle(&mut g).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(angel).on_bf);
}

#[test]
fn oppositions_upkeep_tap_resolves_though_it_lost_its_abilities() {
    let mut g = game();
    let opposition = perm(&mut g, P0, "Opposition");
    for _ in 0..3 {
        perm(&mut g, P0, "Llanowar Elves");
    }
    let rock = perm(&mut g, P1, "Sol Ring");
    stack::settle_stack(&mut g).unwrap();
    g.active = Some(P1);
    g.resolving = 1;
    hooks::fire_trigger(&mut g, Event::Upkeep, Call::Player { p: P1 }).unwrap();
    g.perm_mut(opposition).neutered = true;
    g.resolving = 0;
    stack::flush_if_idle(&mut g).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(g.perm(rock).tapped);
}

#[test]
fn a_cast_trigger_resolves_though_its_source_lost_its_abilities() {
    for (name, spell) in [("Topiary Lecturer", "Grave Titan"), ("Speed, Young Avenger", "Sol Ring")] {
        let mut g = game();
        let src = perm(&mut g, P0, name);
        perm(&mut g, P0, "Goblin Guide");
        let land = lands(&mut g, P0, "Mountain", 1, false)[0];
        stack::settle_stack(&mut g).unwrap();
        let c = card(&g, spell);
        g.cur_cast = Some((c, Ctx::default(), "hand"));
        lost_while_waiting(&mut g, src, |g| sim_core::engine::cast::on_cast(g, P0, c).unwrap());
        if name == "Topiary Lecturer" {
            assert_eq!(g.perm(src).plus, 1, "{name}");
        } else {
            assert!(g.perm(land).tapped, "{name}");
        }
    }
}

/// Oko's Elk made of an animated land is still an Elk creature without abilities once the animation is over
#[test]
fn an_animated_land_made_an_elk_stays_one_as_the_animation_ends() {
    let mut g = game();
    let l = lands(&mut g, P0, "Mutavault", 1, false)[0];
    let m = sim_core::impls::lands::animate(&mut g, P0, l, 2, 2, &[], false);
    oko(&mut g, m);
    sim_core::impls::lands::revert_animated(&mut g).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(g.perm(m).on_bf && g.perm(m).neutered && g.is_creature(m));
    assert_eq!((values::epow(&g, m), values::etgh(&g, m)), (3, 3));
}

/// a token its maker only named an artifact (a Thopter, a Servo, a Myr) is one to every artifact count
#[test]
fn a_token_named_an_artifact_counts_for_a_construct() {
    let mut g = game();
    let spec = zones::Tokens { types: vec!["thopter", "artifact"], ..zones::Tokens::new(1, 1) };
    let thopter = zones::make_tokens(&mut g, P0, spec).unwrap()[0];
    let arts = sim_core::impls::common::construct_arts(&g, P0);
    sim_core::impls::common::make_construct(&mut g, P0, arts).unwrap();
    let construct = *g.player(P0).perms.iter().find(|&&m| m != thopter).unwrap();
    assert_eq!((arts, values::epow(&g, construct)), (1, 2));
}
