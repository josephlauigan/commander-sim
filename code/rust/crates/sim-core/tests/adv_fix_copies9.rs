//! Adversarial review of the eighth copy-effect repair round (`98d84fcb2..a2219a46e`). Tests that pass hold what the
//! round got right; an ignored one is an open defect and fails with `--ignored`. "New": it passes on `b1ca41441`.
mod play_common;

use play_common::{by_text, pool, seat};
use sim_core::cardcode::transform_away;
use sim_core::cards::{Colors, Types};
use sim_core::engine::remade::{self, Kind};
use sim_core::engine::{chars, combat, hooks, life, removal, stack, turn, values, zones};
use sim_core::hooks::Event;
use sim_core::ids::{PermId, PlayerId};
use sim_core::state::{Ctx, DataKey, Game, StackItem, StackKind, Val};
use sim_core::sym::intern;
use sim_core::testkit::*;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

/// an empty table, P0 to play
fn game() -> Game {
    let mut g = table(&["sheoldred", "seph", "sauron"]);
    for p in &mut g.players {
        p.hand.clear();
        p.perms.clear();
        p.lands.clear();
    }
    g.active = Some(P0);
    g
}

fn oko(g: &mut Game, m: PermId) {
    transform_away(g, m, intern("elk")).unwrap();
}

/// P0's Aura `name` on m
fn aura(g: &mut Game, m: PermId, name: &str, kind: &str) -> PermId {
    aura_of(g, P0, m, name, kind)
}

fn aura_of(g: &mut Game, p: PlayerId, m: PermId, name: &str, kind: &str) -> PermId {
    let a = perm(g, p, name);
    g.perm_mut(a).attached = Some(m);
    if !g.auras.contains(&a) {
        g.auras.push(a);
    }
    let prev = g.rem_src.replace(a);
    transform_away(g, m, intern(kind)).unwrap();
    g.rem_src = prev;
    a
}

fn sba(g: &mut Game) {
    life::check_state(g).unwrap();
    stack::settle_stack(g).unwrap();
}

fn destroy(g: &mut Game, m: PermId) {
    zones::die(g, m, "destroy").unwrap();
    sba(g);
}

/// a card resolves for P0
fn resolve(g: &mut Game, name: &str) {
    let c = card(g, name);
    sim_core::engine::cast::resolve(g, P0, c, &Ctx::default(), "hand").unwrap();
    stack::settle_stack(g).unwrap();
}

/// P0, a person, activates m's ability whose text starts so
fn activate(g: &mut Game, m: PermId, starts: &str) {
    let abs = sim_core::human::human::abilities_of(g, P0, m).unwrap();
    let (_, a) = abs.into_iter().find(|a| a.0.starts_with(starts)).expect("the ability is offered");
    let sim_core::human::human::AbilityKind::Extra(f) = a else { panic!("by the rules") };
    f(g, P0, m).unwrap();
    stack::settle_stack(g).unwrap();
}

fn pt(g: &Game, m: PermId) -> (i32, i32) {
    (values::epow(g, m), values::etgh(g, m))
}

/// m is a Vehicle crewed this turn (what every crew function sets)
fn crewed(g: &mut Game, m: PermId, body: (i32, i32)) {
    let now = g.turn_stamp();
    let x = g.perm_mut(m);
    x.data.set(DataKey::Anim, Val::Bool(true));
    x.data.set(DataKey::Crewed, Val::Stamp(now));
    (x.pow, x.tgh) = body;
}

// ---- 1. the list of changes

const MAKES_A_CREATURE: [(&str, &str); 3] =
    [("Kenrith's Transformation", "elk"), ("Darksteel Mutation", "mutate"), ("Reprobation", "coward")];

#[test]
#[ignore = "adv9: Song of the Dryads on a creature another Aura remade leaves a creature, open (new)"]
fn a_remade_creature_under_song_of_the_dryads_is_only_a_forest() {
    let mut bad = vec![];
    for (name, kind) in MAKES_A_CREATURE {
        for (land, k) in [("Song of the Dryads", "forest"), ("Imprisoned in the Moon", "moon")] {
            let mut g = game();
            let m = perm(&mut g, P1, "Serra Angel");
            let first = aura(&mut g, m, name, kind);
            aura(&mut g, m, land, k);
            sba(&mut g);
            let ty = values::ptypes(&g, m);
            if ty != Types::LAND || g.is_creature(m) || g.perm(first).on_bf {
                bad.push(format!("{name}, {land}: {ty:?}, the first Aura still there: {}", g.perm(first).on_bf));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
#[ignore = "adv9: the Forest made of an Oko's Elk is an Elk creature, open (new)"]
fn an_oko_elk_under_song_of_the_dryads_is_only_a_forest() {
    let mut g = game();
    let m = perm(&mut g, P1, "Serra Angel");
    oko(&mut g, m);
    aura(&mut g, m, "Song of the Dryads", "forest");
    sba(&mut g);
    assert!(!g.is_creature(m) && !chars::subtypes(&g, m).contains(&"elk"), "{:?}", chars::subtypes(&g, m));
}

#[test]
#[ignore = "adv9: a creature stays remade when the first Aura fell off under Song of the Dryads, open (older)"]
fn an_aura_that_fell_off_under_song_of_the_dryads_has_ended_when_the_song_leaves() {
    let mut g = game();
    let m = perm(&mut g, P1, "Serra Angel");
    let first = aura(&mut g, m, "Kenrith's Transformation", "elk");
    let song = aura(&mut g, m, "Song of the Dryads", "forest");
    if g.perm(first).on_bf {
        destroy(&mut g, first); // (it should have fallen off by itself)
    }
    destroy(&mut g, song);
    assert_eq!((pt(&g, m), g.perm(m).fly, g.perm(m).neutered), ((4, 4), true, false));
}

#[test]
#[ignore = "adv9: indestructible granted after the loss is wiped as the Aura leaves, open (new)"]
fn chance_for_glory_outlasts_an_older_aura() {
    let mut g = game();
    let m = perm(&mut g, P0, "Llanowar Elves");
    let a = aura(&mut g, m, "Kenrith's Transformation", "elk");
    resolve(&mut g, "Chance for Glory");
    assert!(values::indestructible(&g, m), "newer than the loss");
    destroy(&mut g, a);
    assert!(values::indestructible(&g, m), "its own duration goes on");
}

#[test]
#[ignore = "adv9: indestructible granted after the loss is wiped as a second change comes, open (new)"]
fn what_was_granted_after_a_loss_outlasts_an_effect_that_takes_no_ability() {
    let mut g = game();
    let m = perm(&mut g, P0, "Sol Ring");
    oko(&mut g, m);
    resolve(&mut g, "Chance for Glory");
    assert!(values::indestructible(&g, m));
    remade::apply(&mut g, m, Kind::Tezzeret, None); // it takes no ability
    assert!(values::indestructible(&g, m));
}

#[test]
#[ignore = "adv9: a Vehicle bound while crewed is a creature for good once the Tidebinder leaves, open (new)"]
fn a_vehicle_that_lost_its_abilities_while_crewed_is_no_creature_later() {
    let mut g = game();
    let v = perm(&mut g, P0, "Esika's Chariot");
    crewed(&mut g, v, (4, 4));
    let tide = perm(&mut g, P1, "Tishana's Tidebinder"); // it answers the attack trigger
    remade::apply(&mut g, v, Kind::Bound, Some(tide));
    turn::step_start(&mut g, P1).unwrap();
    sim_core::impls::rules2::uncrew(&mut g, P0);
    assert!(!g.is_creature(v), "the crewing ended with its turn");
    destroy(&mut g, tide);
    assert!(!g.is_creature(v), "nothing crews it");
}

#[test]
#[ignore = "adv9: an artifact Karn animated and an Aura made an Elk dies at Karn's next turn, open (older, worse now)"]
fn an_elk_karn_had_animated_stays_a_3_3() {
    let mut g = game();
    let karn = perm(&mut g, P0, "Karn, the Great Creator");
    let stone = perm(&mut g, P0, "Mind Stone");
    seat(&mut g, P0, vec![by_text("Mind Stone")]);
    activate(&mut g, karn, "+1");
    aura_of(&mut g, P1, stone, "Kenrith's Transformation", "elk");
    sim_core::human::walkers::karn_revert(&mut g, P0); // P0's next turn
    sba(&mut g);
    assert!(g.perm(stone).on_bf);
    assert_eq!(pt(&g, stone), (3, 3));
}

#[test]
#[ignore = "adv9: Tezzeret's 5/5 artifacts last through an extra turn, open (older: they lasted for good)"]
fn tezzerets_artifacts_are_no_creatures_in_the_extra_turn() {
    let mut g = game();
    let ring = perm(&mut g, P0, "Sol Ring");
    turn::step_start(&mut g, P0).unwrap();
    remade::apply(&mut g, ring, Kind::Tezzeret, None);
    turn::step_start(&mut g, P0).unwrap(); // the extra turn
    assert!(!g.is_creature(ring));
}

#[test]
fn three_auras_on_one_creature_each_end_alone_in_every_order() {
    for order in [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]] {
        let mut g = game();
        let m = perm(&mut g, P1, "Serra Angel");
        let auras: Vec<PermId> = MAKES_A_CREATURE.iter().map(|&(n, k)| aura(&mut g, m, n, k)).collect();
        let mut left = vec![0, 1, 2];
        for i in order {
            destroy(&mut g, auras[i]);
            left.retain(|&x| x != i);
            let want = match left.last() {
                Some(0) => ((3, 3), "elk"),
                Some(1) => ((0, 1), "insect"),
                Some(_) => ((0, 1), "coward"),
                None => ((4, 4), "angel"),
            };
            assert_eq!(pt(&g, m), want.0, "{order:?} {left:?}");
            assert!(chars::subtypes(&g, m).contains(&want.1), "{order:?} {left:?}");
            assert_eq!(values::indestructible(&g, m), left.last() == Some(&1), "{order:?} {left:?}");
            assert_eq!(g.perm(m).fly, left.is_empty());
        }
    }
}

#[test]
fn a_mirage_mirror_remade_while_it_is_a_copy_is_itself_after_both() {
    let mut g = game();
    perm(&mut g, P0, "Serra Angel");
    let mirror = perm(&mut g, P0, "Mirage Mirror");
    lands(&mut g, P0, "Island", 3, false);
    seat(&mut g, P0, vec![by_text("Serra Angel")]);
    activate(&mut g, mirror, "{2}");
    let a = aura(&mut g, mirror, "Kenrith's Transformation", "elk");
    turn::end_step(&mut g, P0).unwrap();
    assert_eq!((g.is_creature(mirror), pt(&g, mirror)), (true, (3, 3)));
    destroy(&mut g, a);
    assert!(!g.is_creature(mirror) && !g.perm(mirror).neutered);
}

// ---- 2. what a static ability grants, by timestamp

const KWS: [&str; 16] = [
    "flying",
    "haste",
    "trample",
    "vigilance",
    "deathtouch",
    "lifelink",
    "hexproof",
    "shroud",
    "indestructible",
    "menace",
    "first strike",
    "double strike",
    "reach",
    "unblockable",
    "undying",
    "ward",
];

fn keywords(g: &Game, m: PermId) -> Vec<&'static str> {
    let mut v: Vec<&'static str> = KWS.into_iter().filter(|k| chars::has_keyword(g, m, k)).collect();
    let more = [
        ("haste", combat::has_haste(g, m)),
        ("can't be the target", values::untargetable(g, m)),
        ("indestructible", values::indestructible(g, m)),
        ("protection", values::prot_colors(g, m) != Colors::NONE),
    ];
    v.extend(more.into_iter().filter(|x| x.1 && !v.contains(&x.0)).map(|x| x.0).collect::<Vec<_>>());
    v
}

/// every permanent card in the data that gives a creature a keyword, on the battlefield before and after the loss
#[test]
fn every_static_grant_is_lost_with_an_older_source_and_given_by_a_newer_one() {
    // (Kyodai's is no static ability; Silverblade's pairs as it enters; Tetsuko reads the power, 3 on an Elk)
    let not_these = ["Kyodai, Soul of Kamigawa", "Silverblade Paladin", "Tetsuko Umezawa, Fugitive"];
    let db = db();
    let put = |g: &mut Game, m: PermId, name: &str| {
        let c = card(g, name);
        let (land, on) = (g.db.get(c).land, g.db.get(c).has_subtype("aura"));
        let s = if land { lands(g, P0, name, 1, false)[0] } else { perm(g, P0, name) };
        if on {
            g.perm_mut(s).attached = Some(m);
            g.auras.push(s);
        }
    };
    let mut seen = 0;
    for d in db.iter().filter(|d| !d.instant && !d.sorcery && !d.has_subtype("equipment")) {
        if not_these.contains(&&*d.name) {
            continue;
        }
        let mut g = game();
        let m = perm(&mut g, P0, "Llanowar Elves");
        put(&mut g, m, &d.name);
        let before = keywords(&g, m);
        if before.is_empty() {
            continue;
        }
        seen += 1;
        oko(&mut g, m);
        assert_eq!(keywords(&g, m), Vec::<&str>::new(), "{} is older than the loss", d.name);
        let mut g = game();
        let m = perm(&mut g, P0, "Llanowar Elves");
        oko(&mut g, m);
        put(&mut g, m, &d.name);
        assert_eq!(keywords(&g, m), before, "{} is newer than the loss", d.name);
    }
    assert!(seen >= 60, "only {seen}");
}

#[test]
#[ignore = "adv9: an Equipment attached before the loss still gives its keywords, open (older)"]
fn boots_worn_before_oko_give_nothing_to_the_elk() {
    let mut g = game();
    let m = perm(&mut g, P1, "Serra Angel");
    let boots = perm(&mut g, P1, "Swiftfoot Boots");
    g.perm_mut(boots).attached = Some(m);
    oko(&mut g, m);
    assert!(!combat::has_haste(&g, m) && !values::untargetable(&g, m));
}

// ---- 3. an ability already on the stack reads its source's card

#[test]
fn a_trigger_of_a_permanent_that_lost_its_abilities_does_not_start() {
    for (name, event) in [("Speed, Young Avenger", Event::Cast), ("Textbook Tabulator", Event::Cast)] {
        let mut g = game();
        let m = perm(&mut g, P0, name);
        let heard = |g: &Game| hooks::hooked(g, event).iter().any(|x| x.0 == m);
        assert!(heard(&g), "{name}");
        oko(&mut g, m);
        assert!(!heard(&g), "{name}");
    }
}

#[test]
fn every_exile_until_it_leaves_returns_though_the_abilities_went_before_it_resolved() {
    let cards = [
        "All-Fates Stalker",
        "Cast Out",
        "Citizen's Arrest",
        "Grasp of Fate",
        "Hostage Taker",
        "Ossification",
        "Portable Hole",
        "Prayer of Binding",
        "Static Net",
        "Static Prison",
        "Touch the Spirit Realm",
        "Werefox Bodyguard",
        "White Auracite",
        "Lagrella, the Magpie",
    ];
    for name in cards {
        let mut g = game();
        let theirs = perm(&mut g, P1, if name == "Portable Hole" { "Sol Ring" } else { "Serra Angel" });
        lands(&mut g, P0, "Plains", 3, false);
        g.resolving = 1;
        let c = card(&g, name);
        sim_core::engine::cast::resolve(&mut g, P0, c, &Ctx::default(), "hand").unwrap();
        let src = g.player(P0).perms.iter().copied().find(|&m| g.perm(m).cd == Some(c)).expect(name);
        oko(&mut g, src);
        g.resolving = 0;
        stack::flush_if_idle(&mut g).unwrap();
        stack::settle_stack(&mut g).unwrap();
        assert!(!g.perm(theirs).on_bf, "{name}: the trigger still exiles");
        destroy(&mut g, src);
        assert_eq!(g.player(P1).perms.len(), 1, "{name}: and it comes back");
    }
}

// ---- 5. the targets a spell has to have

#[test]
#[ignore = "adv9: Wear // Tear is refused with only an enchantment to destroy, open (new)"]
fn wear_tear_is_cast_at_an_enchantment_alone() {
    let mut g = game();
    perm(&mut g, P1, "Rhystic Study");
    let c = hand(&mut g, P0, &["Wear // Tear"])[0];
    lands(&mut g, P0, "Plains", 4, false);
    pool(&mut g, P0, &[('R', 4), ('W', 4)]);
    assert_eq!(sim_core::human::legal::check_cast(&mut g, P0, c, "hand"), None);
}

// ---- 6. what the AI aims at

#[test]
#[ignore = "adv9: the AI fires removal of any permanent at a basic land, open (new)"]
fn the_ai_spends_no_removal_on_a_basic_land_with_a_bomb_on_the_table() {
    let mut at_lands = 0;
    for seed in 0..300 {
        let mut g = game();
        g.rng = sim_core::rng::Rng::named(&format!("adv9:{seed}"));
        for q in [P1, PlayerId(2)] {
            lands(&mut g, q, "Swamp", 8, false);
        }
        perm(&mut g, P1, "Grave Pact");
        lands(&mut g, P0, "Mountain", 4, false);
        let warp = hand(&mut g, P0, &["Chaos Warp"])[0];
        let tg = removal::legal_targets(&g, P0, "tuck", "p", false, Some(warp));
        let before: usize = g.players.iter().skip(1).map(|p| p.lands.len()).sum();
        assert!(sim_core::ai::brain::cast_removal(&mut g, P0, warp, &tg, 0, None).unwrap());
        stack::settle_stack(&mut g).unwrap();
        let warped = g.players.iter().skip(1).map(|p| p.lands.len()).sum::<usize>() < before;
        at_lands += usize::from(warped);
    }
    assert_eq!(at_lands, 0, "of 300 Chaos Warps");
}

// ---- 7. sacrificing a land

#[test]
fn a_sacrificed_land_is_seen_once_by_everyone() {
    for (land, token) in [("Evolving Wilds", false), ("Darksteel Citadel", false), ("Evolving Wilds", true)] {
        let mut g = game();
        perm(&mut g, P0, "Korvold, Fae-Cursed King"); // draws for a sacrifice
        perm(&mut g, P0, "Titania, Protector of Argoth"); // an Elemental for a land card in the graveyard
        perm(&mut g, P1, "Tergrid, God of Fright // Tergrid's Lantern"); // takes it
        let l = lands(&mut g, P0, land, 1, false)[0];
        g.perm_mut(l).token = token;
        sim_core::impls::lands::sac_land(&mut g, P0, l).unwrap();
        stack::settle_stack(&mut g).unwrap();
        let card = usize::from(!token);
        assert_eq!(g.player(P0).hand.len(), 1, "{land} token {token}");
        assert_eq!(g.player(P0).perms.len(), 2 + card, "{land} token {token}");
        assert_eq!(g.player(P1).lands.len(), card, "{land} token {token}");
        assert!(g.player(P0).gy.is_empty());
    }
}

#[test]
#[ignore = "adv9: a land creature Tergrid takes is no land put into a graveyard, open (older)"]
fn a_land_creature_tergrid_takes_was_still_put_into_the_graveyard() {
    let mut g = game();
    perm(&mut g, P0, "Titania, Protector of Argoth");
    perm(&mut g, P1, "Tergrid, God of Fright // Tergrid's Lantern");
    let arbor = lands(&mut g, P0, "Dryad Arbor", 1, false)[0];
    sim_core::impls::lands::sac_land(&mut g, P0, arbor).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert_eq!(g.player(P0).perms.len(), 2, "Titania and an Elemental");
}

// ---- 8, 9. Boseiju and Oko

#[test]
#[ignore = "adv9: the AI channels Boseiju at an indestructible permanent, open (older; now it also gives a land)"]
fn the_ai_keeps_boseiju_when_all_it_could_hit_is_indestructible() {
    let mut g = game();
    perm(&mut g, P1, "The One Ring");
    lands(&mut g, P1, "Forest", 1, false);
    let c = hand(&mut g, P0, &["Boseiju, Who Endures"])[0];
    lands(&mut g, P0, "Forest", 6, false);
    let options = g.registry.get(c).unwrap().hand_options.unwrap();
    assert!(options(&mut g, c, P0, Some(false)).unwrap().is_empty());
}

#[test]
#[ignore = "adv9: a person's Oko +1 may target what has protection from his colours, open (new)"]
fn a_persons_oko_is_offered_nothing_with_protection_from_green() {
    let mut g = game();
    let o = perm(&mut g, P0, "Oko, Thief of Crowns");
    let angel = perm(&mut g, P1, "Serra Angel");
    let sword = perm(&mut g, P1, "Sword of Feast and Famine");
    g.perm_mut(sword).attached = Some(angel);
    let h = seat(&mut g, P0, vec![by_text("Sword of Feast and Famine")]);
    activate(&mut g, o, "+1");
    let offered = h.asked().iter().flat_map(|r| r.choices.clone()).collect::<Vec<_>>();
    assert!(!offered.iter().any(|c| c.contains("Serra Angel")), "{offered:?}");
}

#[test]
#[ignore = "adv9: a person's Oko gains loyalty from +1 with nothing to target, open (new)"]
fn a_persons_oko_cannot_use_his_plus_one_without_a_target() {
    let mut g = game();
    let o = perm(&mut g, P0, "Oko, Thief of Crowns");
    let before = g.perm(o).loyalty;
    seat(&mut g, P0, vec![]);
    activate(&mut g, o, "+1");
    assert_eq!(g.perm(o).loyalty, before);
}

#[test]
fn a_persons_oko_exchanges_an_artifact_land_for_a_creature() {
    let mut g = game();
    let o = perm(&mut g, P0, "Oko, Thief of Crowns");
    g.perm_mut(o).loyalty = Some(6);
    let citadel = lands(&mut g, P0, "Darksteel Citadel", 1, false)[0];
    let elves = perm(&mut g, P1, "Llanowar Elves");
    seat(&mut g, P0, vec![by_text("Darksteel Citadel"), by_text("Llanowar Elves")]);
    activate(&mut g, o, "-5");
    assert_eq!((g.perm(elves).owner, g.perm(citadel).owner), (P0, P1));
    assert!(g.player(P1).lands.contains(&citadel) && g.player(P0).lands.is_empty());
}

#[test]
#[ignore = "adv9: Mikaeus gives a crewed Vehicle no undying, open (older)"]
fn a_crewed_vehicle_that_dies_beside_mikaeus_comes_back() {
    let mut g = game();
    perm(&mut g, P0, "Mikaeus, the Unhallowed");
    let v = perm(&mut g, P0, "Esika's Chariot");
    crewed(&mut g, v, (4, 4));
    let c = g.perm(v).cd;
    destroy(&mut g, v);
    assert!(g.player(P0).perms.iter().any(|&m| g.perm(m).cd == c), "a non-Human creature");
}

// ---- 4, 10. counts, and X in mana value

#[test]
#[ignore = "adv9: sheoldred::artifact_count leaves out artifact lands, open (older)"]
fn an_artifact_land_is_an_artifact_you_control() {
    let mut g = game();
    lands(&mut g, P0, "Darksteel Citadel", 1, false);
    assert_eq!(sim_core::impls::sheoldred::artifact_count(&g, P0), 1);
}

fn march(g: &mut Game, x: i32) -> u32 {
    let c = card(g, "March of Otherworldly Light");
    g.stack_pushes += 1;
    let id = g.stack_pushes;
    g.stack.push(StackItem {
        id,
        controller: P1,
        card: Some(c),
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
    id
}

/// two of one card on the stack: `counter_ok` is asked by card, and reads the X of the upper one for both
#[test]
#[ignore = "adv9: of two copies of a card on the stack the lower one is read with the upper one's X, open (new)"]
fn mental_misstep_may_take_the_lower_of_two_marches() {
    let mut g = game();
    march(&mut g, 0);
    march(&mut g, 3);
    let (misstep, c) = (card(&g, "Mental Misstep"), card(&g, "March of Otherworldly Light"));
    let some = g.stack.iter().any(|it| it.card == Some(c) && stack::counter_ok(&g, misstep, c));
    assert!(some, "the one with X = 0 has mana value 1");
}
