//! Emrakul, the Exigent Doom (impls/exigent_doom.rs, engine/ward.rs, engine/mana.rs, engine/exile.rs,
//! impls/generic_paths.rs; the Jin-Gitaxias deck, retired 2026-12-27, seat `jin_gitaxias_retired`). Each expectation follows the Oracle text (data/scryfall_cache.json):
//! "When you cast this spell, untap all lands you control. Flying, trample. Ward-Sacrifice three permanents. {3}, Exile
//! this card from your hand: Target land gains '{T}: Add {C}{C}' until this card is cast from exile. You may cast this
//! card for as long as it remains exiled." The AI's numbers are PROVISIONAL; the tests pin the rules.
mod play_common;
use play_common::*;
use sim_core::ai::act::perform;
use sim_core::engine::exile::ExileId;
use sim_core::engine::mana::{self, Source};
use sim_core::engine::{cast, removal, values, ward, zones};
use sim_core::human::alt;
use sim_core::ids::CardId;
use sim_core::impls::{exigent_doom as ed, generic_paths};
use sim_core::state::{Ctx, DataKey, Step, Val};
use sim_core::testkit::parts;
use sim_core::testkit::parts::{can_pay_spell, cost_of, pay_spell};

const EM: &str = "Emrakul, the Exigent Doom";

fn tbl() -> Game {
    let mut g = table(&["jin_gitaxias_retired", "sheoldred"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g.player_mut(P0).hand.clear();
    g
}

fn in_exile(g: &Game, p: PlayerId, name: &str) -> bool {
    g.player(p).exile.iter().any(|&c| &*g.db.get(c).name == name)
}

fn on_bf(g: &Game, p: PlayerId, name: &str) -> Option<PermId> {
    g.player(p).perms.iter().copied().find(|&m| g.perm(m).on_bf && g.perm(m).name == name)
}

fn in_gy(g: &Game, p: PlayerId, name: &str) -> bool {
    g.player(p).gy.iter().any(|&c| &*g.db.get(c).name == name)
}

fn tapped_count(g: &Game, ls: &[PermId]) -> usize {
    ls.iter().filter(|&&l| g.perm(l).tapped).count()
}

/// pay for Emrakul as the AI does (`pay_spell`), without casting it
fn pay_em(g: &mut Game, c: CardId) -> bool {
    let (gn, pips) = cost_of(g, P0, c);
    pay_spell(g, P0, c, gn, &pips, false).unwrap()
}

/// the unit of land l in p's mana units (for a person: the sources it can tap)
fn unit_of(g: &Game, p: PlayerId, l: PermId) -> Option<mana::Unit> {
    mana::human_sources(g, p).into_iter().find(|u| u.src == Source::Land(l))
}

/// c exiled from p's hand with the permission, `land` having the ability (what the ability's resolution does)
fn exile_with_grant(g: &mut Game, p: PlayerId, c: CardId, land: PermId) -> ExileId {
    g.player_mut(p).hand.retain(|&x| x != c);
    let id = g.player_mut(p).exile.add(c, None);
    ed::grant_resolves(g, p, id, land).unwrap();
    id
}

// ================================================================== the data
#[test]
fn not_a_mana_source_and_attacks() {
    let mut g = tbl();
    let e = perm(&mut g, P0, EM);
    assert!(
        mana::mana_units(&g, P0, false).iter().all(|u| u.src != Source::Perm(e)),
        "Emrakul is not a mana creature (its 'Add {{C}}{{C}}' is a quoted ability)"
    );
    assert!(!g.perm(e).noatk, "it can attack");
    assert_eq!((values::epow(&g, e), values::etgh(&g, e)), (12, 12));
    assert!(sim_core::dsl::has_kw(&g, e, "flying") && sim_core::dsl::has_kw(&g, e, "trample"));
    assert!(g.db.get(g.perm(e).cd.unwrap()).tag(sim_core::tag::Tag::Leg), "legendary");
}

#[test]
fn legend_rule_one_emrakul() {
    let mut g = tbl();
    perm(&mut g, P0, EM);
    let c = card(&g, EM);
    zones::enter(&mut g, P0, c, zones::Enter { sick: false, ..Default::default() }).unwrap();
    sim_core::engine::life::check_state(&mut g).unwrap();
    assert_eq!(g.player(P0).perms.iter().filter(|&&m| g.perm(m).on_bf && g.perm(m).name == EM).count(), 1);
}

// ================================================================== the cast trigger
#[test]
fn cast_untaps_lands_not_rocks_and_pays_with_lands_first() {
    let mut g = tbl();
    let ls = lands(&mut g, P0, "Wastes", 10, false);
    let sol = perm(&mut g, P0, "Sol Ring");
    let stone = perm(&mut g, P0, "Mind Stone");
    let c = hand(&mut g, P0, &[EM])[0];
    assert!(can_pay_spell(&g, P0, c, 10, "", false));
    // the payment takes the lands before the rocks
    assert!(pay_em(&mut g, c));
    assert_eq!(tapped_count(&g, &ls), 10, "ten Wastes paid for it");
    assert!(!g.perm(sol).tapped && !g.perm(stone).tapped, "the rocks were not tapped");
    // the cast trigger untaps the lands
    g.player_mut(P0).mana = Default::default();
    let _ = cast::cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap();
    assert_eq!(tapped_count(&g, &ls), 0, "when you cast it, untap all lands you control");
    assert!(on_bf(&g, P0, EM).is_some());
}

#[test]
fn cast_untaps_only_lands() {
    let mut g = tbl();
    let ls = lands(&mut g, P0, "Wastes", 2, false);
    let sol = perm(&mut g, P0, "Sol Ring");
    let rock = perm(&mut g, P0, "Mind Stone");
    for m in [sol, rock] {
        g.perm_mut(m).tapped = true;
    }
    for &l in &ls {
        g.perm_mut(l).tapped = true;
    }
    let c = hand(&mut g, P0, &[EM])[0];
    let _ = cast::cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap();
    assert_eq!(tapped_count(&g, &ls), 0, "lands untap");
    assert!(g.perm(sol).tapped && g.perm(rock).tapped, "rocks do not");
}

#[test]
fn stun_counter_takes_a_counter_instead_of_untapping() {
    let mut g = tbl();
    let ls = lands(&mut g, P0, "Wastes", 2, false);
    for &l in &ls {
        g.perm_mut(l).tapped = true;
    }
    g.perm_mut(ls[0]).data.set(DataKey::Stun, Val::Int(1));
    let c = hand(&mut g, P0, &[EM])[0];
    let _ = cast::cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap();
    assert!(g.perm(ls[0]).tapped, "a stunned land stays tapped");
    assert_eq!(g.perm(ls[0]).data.int(DataKey::Stun), 0, "and loses the counter");
    assert!(!g.perm(ls[1]).tapped);
}

#[test]
fn countered_still_untaps() {
    let mut g = tbl();
    let ls = lands(&mut g, P0, "Wastes", 10, false);
    perm(&mut g, P1, "Void Mirror"); // counters a spell cast with no coloured mana: the Wastes paid for it
    let c = hand(&mut g, P0, &[EM])[0];
    // (the AI would not cast into a Void Mirror: pay and cast by hand)
    assert!(pay_em(&mut g, c));
    let _ = cast::cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap();
    assert_eq!(tapped_count(&g, &ls), 0, "the trigger is independent of the spell");
    assert!(in_gy(&g, P0, EM) && on_bf(&g, P0, EM).is_none(), "Void Mirror countered it");
}

#[test]
fn buster_sword_free_cast_untaps() {
    let mut g = tbl();
    let ls = lands(&mut g, P0, "Wastes", 3, false);
    for &l in &ls {
        g.perm_mut(l).tapped = true;
    }
    let a = token(&mut g, P0, 7); // +3/+2: 10 damage
    let s = perm(&mut g, P0, "Buster Sword");
    g.perm_mut(s).attached = Some(a);
    let c = hand(&mut g, P0, &[EM])[0];
    g.player_mut(P1).life = 40;
    sim_core::engine::combat::resolve_combat(&mut g, P0, &[a], P1, &[a]).unwrap();
    assert!(on_bf(&g, P0, EM).is_some(), "Buster Sword cast it free: {:?}", g.player(P0).hand);
    let _ = c;
    assert_eq!(tapped_count(&g, &ls), 0, "a free cast is a cast: the lands untap");
}

#[test]
fn forge_cast_untaps() {
    let mut g = tbl();
    let f = perm(&mut g, P0, "Mystic Forge");
    let ls = lands(&mut g, P0, "Wastes", 10, false);
    let c = take(&mut g, P0, EM);
    g.player_mut(P0).library.push(c);
    let cd = g.perm(f).cd.unwrap();
    let o = g.registry.get(cd).unwrap().options.unwrap()(&mut g, f, P0, Some(false)).unwrap();
    let cast_opt = o.iter().find(|o| o.label.contains("cast Emrakul")).expect("the Forge offers Emrakul from the top");
    assert!(perform(&mut g, P0, cast_opt.act.as_ref().unwrap()).unwrap());
    assert!(on_bf(&g, P0, EM).is_some());
    assert_eq!(tapped_count(&g, &ls), 0, "cast from the top of the library: the lands untap");
}

#[test]
fn amulet_put_does_not_untap() {
    let mut g = tbl();
    let ls = lands(&mut g, P0, "Wastes", 4, false);
    for &l in &ls {
        g.perm_mut(l).tapped = true;
    }
    let c = hand(&mut g, P0, &[EM])[0];
    let m = sim_core::impls::karn_cards::amulet_put(&mut g, P0, c).unwrap();
    assert!(m.is_some_and(|m| g.perm(m).on_bf), "put onto the battlefield");
    assert_eq!(tapped_count(&g, &ls), 4, "not cast: no trigger");
}

// ================================================================== ward
fn tokens_for_ward(g: &mut Game, p: PlayerId, n: u32) {
    g.player_mut(p).treasures += n;
}

#[test]
fn ward_ai_pays_three_tokens_first() {
    let mut g = tbl();
    let e = perm(&mut g, P0, EM);
    tokens_for_ward(&mut g, P1, 3);
    lands(&mut g, P1, "Swamp", 5, false);
    perm(&mut g, P1, "Sol Ring");
    removal::apply_removal(&mut g, Some(P1), e, "destroy", None).unwrap();
    assert_eq!(g.player(P1).treasures, 0, "three tokens were sacrificed first");
    assert_eq!(g.player(P1).lands.len(), 5, "no land, no nonland permanent");
    assert!(on_bf(&g, P1, "Sol Ring").is_some());
    assert!(!g.perm(e).on_bf, "and the destroy resolved");
}

#[test]
fn ward_ai_sacrifices_nonland_before_lands_and_keeps_four_lands() {
    let mut g = tbl();
    let e = perm(&mut g, P0, EM);
    lands(&mut g, P1, "Swamp", 6, false);
    perm(&mut g, P1, "Sol Ring");
    removal::apply_removal(&mut g, Some(P1), e, "destroy", None).unwrap();
    assert!(!g.perm(e).on_bf);
    assert!(on_bf(&g, P1, "Sol Ring").is_none(), "the nonland permanent goes first");
    assert_eq!(g.player(P1).lands.len(), 4, "then two lands, keeping four");
}

#[test]
fn ward_unpayable_is_not_targeted_and_counters() {
    let mut g = tbl();
    let e = perm(&mut g, P0, EM);
    lands(&mut g, P1, "Swamp", 2, false);
    let t = removal::legal_targets(&g, P1, "destroy", "nl", false, None);
    assert!(!t.contains(&e), "two permanents: the AI does not aim at it");
    assert!(!ward::ward_affordable(&g, P1, e, 0, ""));
    // forced through: the ward is not paid, the removal is countered
    removal::apply_removal(&mut g, Some(P1), e, "destroy", None).unwrap();
    assert!(g.perm(e).on_bf, "Emrakul lives");
    assert_eq!(g.player(P1).lands.len(), 2, "nothing was sacrificed");
    // with three it can be targeted
    lands(&mut g, P1, "Swamp", 1, false);
    assert!(ward::ward_affordable(&g, P1, e, 0, ""));
    assert!(removal::legal_targets(&g, P1, "destroy", "nl", false, None).contains(&e));
    assert!(ward::has_ward(&g, e));
}

#[test]
fn ward_own_targeting_free() {
    let mut g = tbl();
    let e = perm(&mut g, P0, EM);
    lands(&mut g, P0, "Wastes", 2, false);
    assert!(ward::pay_ward(&mut g, P0, e).unwrap(), "the controller's own spells and abilities never ward");
    assert_eq!(g.player(P0).lands.len(), 2);
}

#[test]
fn ward_tokens_count_as_permanents() {
    let mut g = tbl();
    let e = perm(&mut g, P0, EM);
    g.player_mut(P1).foods = 1;
    g.player_mut(P1).clues = 1;
    g.player_mut(P1).treasures = 1;
    assert!(ward::ward_affordable(&g, P1, e, 0, ""), "a Food, a Clue and a Treasure are three permanents");
    removal::apply_removal(&mut g, Some(P1), e, "destroy", None).unwrap();
    assert!(!g.perm(e).on_bf);
    assert_eq!((g.player(P1).foods, g.player(P1).clues, g.player(P1).treasures), (0, 0, 0));
}

#[test]
fn ward_person_payer_prompt() {
    // a person chooses three permanents (a land too), or lets it be countered
    for pay in [true, false] {
        let mut g = tbl();
        let e = perm(&mut g, P0, EM);
        lands(&mut g, P1, "Swamp", 4, false);
        let asked = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
        let log = asked.clone();
        let h = std::sync::Arc::new(ScriptHuman::from_fn(move |r| {
            if r.kind == "priority" {
                return Answer::Action(json!({"do": "pass"}));
            }
            log.lock().unwrap().push(format!("{}: {:?}", r.prompt, r.choices));
            if pay { Answer::Pick(0) } else { Answer::Decline }
        }));
        g.humans.add(P1, h);
        removal::apply_removal(&mut g, Some(P1), e, "destroy", None).unwrap();
        let q = asked.lock().unwrap().clone();
        assert!(q[0].contains("ward") && q[0].contains("1 of 3") && q[0].contains("let it be countered"), "{q:?}");
        assert!(q[0].contains("Swamp"), "lands are on the list: {q:?}");
        if pay {
            assert_eq!(q.len(), 3, "three choices: {q:?}");
            assert_eq!(g.player(P1).lands.len(), 1, "three lands sacrificed");
            assert!(!g.perm(e).on_bf);
        } else {
            assert_eq!(q.len(), 1);
            assert_eq!(g.player(P1).lands.len(), 4, "nothing sacrificed");
            assert!(g.perm(e).on_bf, "countered");
        }
    }
}

// ================================================================== the exile ability
/// a person at P0 who passes priority and picks the first choice containing `word`
fn person(g: &mut Game, word: &'static str) -> std::sync::Arc<std::sync::Mutex<Vec<String>>> {
    let asked = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
    let log = asked.clone();
    let h = std::sync::Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            return Answer::Action(json!({"do": "pass"}));
        }
        log.lock().unwrap().push(format!("{}: {:?}", r.prompt, r.choices));
        match r.choices.iter().position(|c| c.contains(word)) {
            Some(i) => Answer::Pick(i),
            None => Answer::Decline,
        }
    }));
    g.humans.add(P0, h);
    asked
}

#[test]
fn exile_ability_grants_cc_and_permission_on_resolution() {
    let mut g = tbl();
    let ls = lands(&mut g, P0, "Wastes", 2, false);
    let c = hand(&mut g, P0, &[EM])[0];
    let asked = person(&mut g, "Wastes");
    pool(&mut g, P0, &[('C', 3)]);
    let alts = alt::hand_alts(&mut g, P0, c).unwrap();
    assert_eq!(alts.len(), 1, "{:?}", alts.iter().map(|a| a.0.clone()).collect::<Vec<_>>());
    assert!(alts[0].0.contains("exile this card"), "{}", alts[0].0);
    assert_eq!(alt::run(&mut g, P0, c, &alts[0].1).unwrap(), None);
    let q = asked.lock().unwrap().clone();
    assert_eq!(q.len(), 1, "the person is asked for the land once: {q:?}");
    assert!(in_exile(&g, P0, EM), "exiled from the hand");
    assert!(!g.player(P0).hand.contains(&c));
    assert_eq!(pool_total(&g, P0), 0, "{{3}} was paid");
    assert!(
        g.player(P0).exile.may_cast_ids().iter().any(|x| x.0 == c),
        "it may be cast for as long as it remains exiled"
    );
    let granted: Vec<PermId> = ls.iter().copied().filter(|&l| mana::exigent_grant(&g, l)).collect();
    assert_eq!(granted.len(), 1, "one land gained the ability");
    let u = unit_of(&g, P0, granted[0]).expect("a unit");
    assert_eq!((u.amt, u.cols.is_empty()), (2, true), "{{T}}: Add {{C}}{{C}}");
    assert_eq!(unit_of(&g, P0, ls.iter().copied().find(|l| !granted.contains(l)).unwrap()).unwrap().amt, 1);
    assert!(generic_paths::warped_in_exile(&g, P0).contains(&c), "listed as castable from exile");
}

#[test]
fn exile_ability_is_not_offered_without_the_mana_or_under_a_needle() {
    let mut g = tbl();
    lands(&mut g, P0, "Wastes", 2, false);
    let c = hand(&mut g, P0, &[EM])[0];
    person(&mut g, "Wastes");
    assert!(alt::hand_alts(&mut g, P0, c).unwrap().is_empty(), "no {{3}}");
    pool(&mut g, P0, &[('C', 3)]);
    assert_eq!(alt::hand_alts(&mut g, P0, c).unwrap().len(), 1);
    let n = perm(&mut g, P1, "Pithing Needle");
    g.perm_mut(n).data.set(DataKey::Imprint, Val::Card(c));
    assert!(alt::hand_alts(&mut g, P0, c).unwrap().is_empty(), "Pithing Needle naming Emrakul stops it");
}

#[test]
fn needle_stops_exile_ability() {
    exile_ability_is_not_offered_without_the_mana_or_under_a_needle();
}

#[test]
fn exile_ability_is_instant_speed_for_a_person() {
    // on an opponent's turn, with a spell on the stack's absence irrelevant: the ability of a card in the hand
    let mut g = tbl();
    lands(&mut g, P0, "Wastes", 2, false);
    let c = hand(&mut g, P0, &[EM])[0];
    person(&mut g, "Wastes");
    pool(&mut g, P0, &[('C', 3)]);
    g.active = Some(P1);
    g.step = Step::Combat;
    assert_eq!(alt::hand_alts(&mut g, P0, c).unwrap().len(), 1, "an activated ability: any time you have priority");
}

#[test]
fn exile_ability_fizzles_without_permission_if_land_dies() {
    let mut g = tbl();
    let ls = lands(&mut g, P0, "Wastes", 2, false);
    let c = take(&mut g, P0, EM);
    g.player_mut(P0).hand.retain(|&x| x != c);
    let id = g.player_mut(P0).exile.add(c, None);
    // the target land was destroyed in response
    sim_core::impls::lands::sac_land(&mut g, P0, ls[0]).unwrap();
    ed::grant_resolves(&mut g, P0, id, ls[0]).unwrap();
    assert!(in_exile(&g, P0, EM), "the card stays exiled");
    assert!(g.player(P0).exile.may_cast_ids().is_empty(), "with no permission");
    assert!(!mana::exigent_grant(&g, ls[1]));
    assert!(!generic_paths::warped_in_exile(&g, P0).contains(&c));
}

#[test]
fn granted_land_pays_for_emrakul_then_grant_ends_and_land_untaps() {
    let mut g = tbl();
    let ls = lands(&mut g, P0, "Wastes", 9, false);
    let c = take(&mut g, P0, EM);
    exile_with_grant(&mut g, P0, c, ls[0]);
    assert_eq!(mana::total_mana(&g, P0, false), 10, "nine Wastes and the granted {{C}}{{C}}");
    let o = generic_paths::exile_options(&mut g, P0, Some(false)).unwrap();
    let cast_opt = o.iter().find(|x| x.label.contains("Emrakul")).expect("the AI casts it from exile");
    assert!(perform(&mut g, P0, cast_opt.act.as_ref().unwrap()).unwrap());
    assert!(on_bf(&g, P0, EM).is_some(), "cast, and resolved");
    assert!(g.player(P0).exile.iter().all(|&x| x != c), "it left exile");
    assert!(!mana::exigent_grant(&g, ls[0]), "the land lost the ability as it was cast from exile");
    assert_eq!(tapped_count(&g, &ls), 0, "the cast trigger untapped every land");
}

#[test]
fn grant_leaves_with_the_land() {
    let mut g = tbl();
    let ls = lands(&mut g, P0, "Wastes", 2, false);
    let c = take(&mut g, P0, EM);
    exile_with_grant(&mut g, P0, c, ls[0]);
    assert!(sim_core::engine::turn::remove_land(&mut g, P0, ls[0], Some(zones::Zone::Hand)));
    let again = lands(&mut g, P0, "Wastes", 1, false)[0];
    assert!(!mana::exigent_grant(&g, again), "a new permanent has no ability");
    assert_eq!(mana::total_mana(&g, P0, false), 2);
    assert!(generic_paths::warped_in_exile(&g, P0).contains(&c), "the permission stays with the card");
}

#[test]
fn permission_is_object_bound() {
    let mut g = tbl();
    let ls = lands(&mut g, P0, "Wastes", 2, false);
    let c = take(&mut g, P0, EM);
    exile_with_grant(&mut g, P0, c, ls[0]);
    assert!(generic_paths::warped_in_exile(&g, P0).contains(&c));
    // it leaves exile (the first object is gone) and is exiled again by something else: a new object
    let i = g.player(P0).exile.iter().position(|&x| x == c).unwrap();
    g.player_mut(P0).exile.remove(i);
    g.player_mut(P0).exile.push(c);
    assert!(!generic_paths::warped_in_exile(&g, P0).contains(&c), "the new object has no permission");
    assert!(g.player(P0).exile.may_cast_ids().is_empty());
    // the land keeps the ability for good: only a cast of that object ends it
    assert!(mana::exigent_grant(&g, ls[0]));
}

#[test]
fn cast_from_exile_sorcery_speed_and_drannith_stops_it() {
    let mut g = tbl();
    let ls = lands(&mut g, P0, "Wastes", 9, false);
    let c = take(&mut g, P0, EM);
    exile_with_grant(&mut g, P0, c, ls[0]);
    let offered = |g: &mut Game| {
        generic_paths::exile_options(g, P0, Some(false)).unwrap().iter().any(|o| o.label.contains("Emrakul"))
    };
    assert!(offered(&mut g), "main phase, empty stack");
    g.step = Step::Combat;
    assert!(!offered(&mut g), "a creature at sorcery speed: not in combat");
    g.step = Step::Main1;
    let drannith = perm(&mut g, P1, "Drannith Magistrate");
    assert!(!offered(&mut g), "Drannith Magistrate: no casting from anywhere but the hand");
    zones::exile_perm(&mut g, drannith).unwrap();
    assert!(offered(&mut g));
    // a person's check agrees
    g.player_mut(P0).pool.add('C', 10);
    assert_eq!(sim_core::human::legal::check_cast_warp(&g, P0, c), None);
    g.step = Step::Combat;
    assert!(sim_core::human::legal::check_cast_warp(&g, P0, c).is_some());
}

#[test]
fn exiled_card_safe_from_wheel_amulet_buster_discard() {
    let mut g = tbl();
    let ls = lands(&mut g, P0, "Wastes", 2, false);
    let c = take(&mut g, P0, EM);
    exile_with_grant(&mut g, P0, c, ls[0]);
    assert!(!sim_core::engine::values::hand_proper(&g, P0).contains(&c));
    // Quicksilver Amulet puts a creature card from the hand: not this one
    assert_eq!(sim_core::impls::karn_cards::amulet_put(&mut g, P0, c).unwrap(), None);
    // Wheel of Fortune: each player discards their hand and draws seven
    let w = hand(&mut g, P0, &["Wheel of Fortune"])[0];
    cast::resolve(&mut g, P0, w, &Ctx::default(), "hand").unwrap();
    assert!(in_exile(&g, P0, EM) && !in_gy(&g, P0, EM), "the wheel does not touch the exile zone");
    assert!(g.player(P0).exile.may_cast_ids().iter().any(|x| x.0 == c));
    // an opposing discard effect finds nothing of it
    zones::discard_random(&mut g, P0, 20).unwrap();
    assert!(in_exile(&g, P0, EM));
}

// ================================================================== the granted land's mana
#[test]
fn granted_workshop_tomb_tower_sphere_cases() {
    // Mishra's Workshop: {C}{C}{C} for artifact spells only; with the grant a nonartifact spell is paid {C}{C} too
    let mut g = tbl();
    let w = lands(&mut g, P0, "Mishra's Workshop", 1, false)[0];
    let em = card(&g, EM);
    let sol = card(&g, "Sol Ring");
    assert_eq!(mana::total_mana_spell(&g, P0, em, false), 0, "a nonartifact spell: none");
    assert_eq!(mana::total_mana_spell(&g, P0, sol, false), 3, "an artifact spell: its own {{C}}{{C}}{{C}}");
    g.perm_mut(w).data.set(DataKey::ExigentGrant, Val::List(vec![Val::Player(P0), Val::Int(0)]));
    assert_eq!(mana::total_mana_spell(&g, P0, em, false), 2, "granted: {{C}}{{C}} for anything");
    assert_eq!(mana::total_mana_spell(&g, P0, sol, false), 3, "an artifact spell keeps the Workshop's three");

    // Ancient Tomb at 2 life: its own ability would kill, the granted one deals no damage
    let mut g = tbl();
    let t = lands(&mut g, P0, "Ancient Tomb", 1, false)[0];
    g.player_mut(P0).life = 2;
    assert_eq!(mana::total_mana(&g, P0, false), 0, "no Tomb at 2 life");
    g.perm_mut(t).data.set(DataKey::ExigentGrant, Val::List(vec![Val::Player(P0), Val::Int(0)]));
    assert_eq!(mana::total_mana(&g, P0, false), 2);
    assert!(parts::pay(&mut g, P0, 2, "", false).unwrap());
    assert_eq!(g.player(P0).life, 2, "the granted {{C}}{{C}} deals no damage");
    // and above 2 life too: the payer takes the painless ability
    let mut g = tbl();
    let t = lands(&mut g, P0, "Ancient Tomb", 1, false)[0];
    g.perm_mut(t).data.set(DataKey::ExigentGrant, Val::List(vec![Val::Player(P0), Val::Int(0)]));
    assert!(parts::pay(&mut g, P0, 2, "", false).unwrap());
    assert_eq!(g.player(P0).life, 40, "a granted Tomb never hurts");

    // Urza's Tower with the other Tron lands keeps its three
    let mut g = tbl();
    let tower = lands(&mut g, P0, "Urza's Tower", 1, false)[0];
    lands(&mut g, P0, "Urza's Mine", 1, false);
    lands(&mut g, P0, "Urza's Power Plant", 1, false);
    let before = mana::total_mana(&g, P0, false);
    g.perm_mut(tower).data.set(DataKey::ExigentGrant, Val::List(vec![Val::Player(P0), Val::Int(0)]));
    assert_eq!(mana::total_mana(&g, P0, false), before, "Tron: three from the Tower already: the grant adds nothing");
    assert_eq!(unit_of(&g, P0, tower).unwrap().amt, 3);

    // Damping Sphere: a land tapped for two or more mana makes {C} instead
    let mut g = tbl();
    let l = lands(&mut g, P0, "Wastes", 1, false)[0];
    g.perm_mut(l).data.set(DataKey::ExigentGrant, Val::List(vec![Val::Player(P0), Val::Int(0)]));
    assert_eq!(mana::total_mana(&g, P0, false), 2);
    perm(&mut g, P1, "Damping Sphere");
    assert_eq!(mana::total_mana(&g, P0, false), 1, "Damping Sphere: one {{C}}");
}

#[test]
fn granted_swamp_alt() {
    // a Swamp with the grant: {B} or {C}{C}, one ability per tap
    let mut g = tbl();
    let s = lands(&mut g, P0, "Swamp", 1, false)[0];
    g.perm_mut(s).data.set(DataKey::ExigentGrant, Val::List(vec![Val::Player(P0), Val::Int(0)]));
    assert!(mana::can_pay(&g, P0, 0, "B", false), "{{B}}");
    assert!(mana::can_pay(&g, P0, 2, "", false), "{{C}}{{C}}");
    assert!(!mana::can_pay(&g, P0, 0, "G", false), "not green");
    assert!(!mana::can_pay(&g, P0, 0, "BB", false), "one ability per tap");
    assert!(!mana::can_pay(&g, P0, 1, "B", false), "{{B}} and one more: no");
    assert!(!mana::can_pay(&g, P0, 3, "", false));
    assert!(parts::pay(&mut g, P0, 0, "B", false).unwrap());
    assert!(g.perm(s).tapped);
    let mut g = tbl();
    let s = lands(&mut g, P0, "Swamp", 1, false)[0];
    g.perm_mut(s).data.set(DataKey::ExigentGrant, Val::List(vec![Val::Player(P0), Val::Int(0)]));
    assert!(parts::pay(&mut g, P0, 2, "", false).unwrap());
    assert!(g.perm(s).tapped);
}

// ================================================================== the AI's use of the ability
#[test]
fn ai_exiles_only_when_far_from_casting_and_no_amulet() {
    let mut g = tbl();
    lands(&mut g, P0, "Wastes", 4, false);
    let c = hand(&mut g, P0, &[EM])[0];
    let opts = |g: &mut Game, post| g.registry.get(c).unwrap().hand_options.unwrap()(g, c, P0, post).unwrap();
    assert!(opts(&mut g, Some(false)).is_empty(), "never in its first main phase");
    g.step = Step::Main2;
    assert_eq!(opts(&mut g, Some(true)).len(), 1, "second main phase, ten mana away, {{3}} spare");
    assert_eq!(opts(&mut g, None).len(), 1, "or the end-of-turn window");
    // close enough to cast soon: it keeps the card
    lands(&mut g, P0, "Wastes", 4, false);
    assert!(opts(&mut g, Some(true)).is_empty(), "eight mana: it will cast it soon");
    // a Quicksilver Amulet up: the cheaper way needs the card in hand
    let mut g = tbl();
    lands(&mut g, P0, "Wastes", 4, false);
    let c = hand(&mut g, P0, &[EM])[0];
    g.step = Step::Main2;
    perm(&mut g, P0, "Quicksilver Amulet");
    assert!(g.registry.get(c).unwrap().hand_options.unwrap()(&mut g, c, P0, Some(true)).unwrap().is_empty());
    // a card in hand that the AI wants to pay for takes the mana first
    let mut g = tbl();
    lands(&mut g, P0, "Wastes", 4, false);
    let c = hand(&mut g, P0, &[EM, "Sol Ring"])[0];
    g.step = Step::Main2;
    let o = g.registry.get(c).unwrap().hand_options.unwrap()(&mut g, c, P0, Some(true)).unwrap();
    assert!(o.is_empty(), "Sol Ring wants the mana: {:?}", o.iter().map(|x| &x.label).collect::<Vec<_>>());
}

#[test]
fn ai_picks_wastes_over_utility_lands() {
    let mut g = tbl();
    lands(&mut g, P0, "Wastes", 3, false);
    let m = lands(&mut g, P0, "Mutavault", 1, false)[0];
    let saga = lands(&mut g, P0, "Urza's Saga", 1, false)[0];
    let tower = lands(&mut g, P0, "Urza's Tower", 1, false)[0];
    let c = hand(&mut g, P0, &[EM])[0];
    g.step = Step::Main2;
    let o = g.registry.get(c).unwrap().hand_options.unwrap()(&mut g, c, P0, Some(true)).unwrap();
    assert_eq!(o.len(), 1);
    assert!(perform(&mut g, P0, o[0].act.as_ref().unwrap()).unwrap());
    let granted: Vec<PermId> = g.player(P0).lands.iter().copied().filter(|&l| mana::exigent_grant(&g, l)).collect();
    assert_eq!(granted.len(), 1);
    let name = g.perm(granted[0]).name;
    assert!(&*name == "Wastes" || &*name == "Urza's Tower", "not a utility land or the Saga: {name}");
    assert!(!mana::exigent_grant(&g, m) && !mana::exigent_grant(&g, saga));
    let _ = tower;
    assert!(in_exile(&g, P0, EM));
    assert!(g.player(P0).exile.may_cast_ids().iter().any(|x| x.0 == c));
}

#[test]
fn prio_is_high_only_when_payable() {
    let mut g = tbl();
    let c = hand(&mut g, P0, &[EM])[0];
    let f = g.registry.get(c).unwrap().prio.unwrap();
    assert_eq!(f(&g, P0, c), 0, "not affordable");
    lands(&mut g, P0, "Wastes", 10, false);
    assert_eq!(f(&g, P0, c), ed::EXIGENT_PRIO);
}
