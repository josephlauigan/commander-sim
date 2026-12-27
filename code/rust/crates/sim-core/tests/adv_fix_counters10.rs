//! Independent adversarial review of f734f42f9..6a617c4e5 (round 8). Oracle: the committed Scryfall cache.
mod play_common;

use play_common::*;
use sim_core::engine::{cast, stack, zones};
use sim_core::hooks::Action;
use sim_core::state::{Ctx, DataKey, Step, Val};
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
fn game() -> Game {
    let mut g = table(&["tymna_esior", "seph", "zirda"]);
    g.active = Some(P1);
    g.step = Step::Main1;
    for p in [P0, P1, P2] {
        g.player_mut(p).hand.clear();
        g.player_mut(p).gy.clear();
    }
    g.log = Some(vec![]);
    g
}
fn log(g: &Game) -> String {
    g.log.as_ref().unwrap().join("\n")
}
fn choice(r: &Request, text: &str) -> Option<Answer> {
    r.choices.iter().position(|x| x.contains(text)).map(Answer::Pick)
}
/// a person at p who takes these choices in turn (the first choice once they run out), and passes
fn person(g: &mut Game, p: PlayerId, wants: &[&'static str]) {
    let mut wants: std::collections::VecDeque<_> = wants.to_vec().into();
    watch(g, p, move |_, r| {
        if priority(r) {
            Answer::Action(json!({"do":"pass"}))
        } else if r.choices.is_empty() {
            Answer::Yes
        } else if let Some(a) = wants.front().and_then(|w| choice(r, w)) {
            wants.pop_front();
            a
        } else {
            Answer::Pick(0)
        }
    });
}
fn mana(g: &mut Game, p: PlayerId) {
    pool(g, p, &[('W', 12), ('U', 12), ('B', 12), ('R', 12), ('G', 12), ('C', 12)]);
}
/// a spell of p's on the stack, as `cast_card` would put it there
fn on_stack(g: &mut Game, p: PlayerId, name: &str, ctx: Ctx) -> u32 {
    let c = g.db.id(name).unwrap();
    let it = stack::spell_item(g, p, c, ctx, 6.0);
    stack::push_item(g, it)
}

// ------------------------------------------------------------------ copies of abilities
/// P1 (a person) uses the ability of m with `rings` Rings of Brighthearth, and keeps the original's target for each copy
fn copied_ability(g: &mut Game, m: PermId, word: &'static str, target: &'static str, ask: &'static str, rings: usize) {
    for _ in 0..rings {
        perm(g, P1, "Rings of Brighthearth");
    }
    pool(g, P1, &[('C', 2 * rings as u32)]);
    let i = g.player(P1).perms.iter().position(|&x| x == m).unwrap();
    let (mut done, mut aimed) = (false, false);
    watch(g, P1, move |_, r| {
        if priority(r) {
            let go = !done;
            done = true;
            return Answer::Action(if go { json!({"do":"use","perm":i}) } else { json!({"do":"pass"}) });
        }
        if r.prompt.contains(ask) {
            if aimed {
                return Answer::Decline; // the copy keeps the original's target
            }
            aimed = true;
            return choice(r, target).unwrap_or_else(|| panic!("{target}: {r:?}"));
        }
        if r.choices.is_empty() { Answer::Yes } else { choice(r, word).unwrap_or(Answer::Pick(0)) }
    });
    sim_core::human::human::human_main(g, P1, false).unwrap();
}

#[test]
#[ignore = "advc10: copies of an ability skip the legality check, open"]
fn a_copied_venser_ability_does_not_exile_a_card_twice() {
    let mut g = game();
    let venser = perm(&mut g, P1, "Venser, the Sojourner");
    perm(&mut g, P1, "Sol Ring");
    let ring = g.db.id("Sol Ring").unwrap();
    copied_ability(&mut g, venser, "exile", "Sol Ring", "exile which permanent", 2);
    let n = g.player(P1).exile.iter().filter(|&&c| c == ring).count();
    assert_eq!(n, 1, "one card, exiled once: {}", log(&g));
}

// ------------------------------------------------------------------ adventures
#[test]
#[ignore = "advc10: an adventure with no target fizzles, open"]
fn faith_and_grief_with_no_target_resolves_and_goes_on_its_adventure() {
    let mut g = game();
    let c = hand(&mut g, P1, &["Ishgard, the Holy See // Faith & Grief"])[0];
    mana(&mut g, P1);
    let mut first = true;
    watch(&mut g, P1, move |_, r| {
        if priority(r) {
            return Answer::Action(json!({"do":"pass"}));
        }
        if first {
            first = false;
            return choice(r, "Faith & Grief").unwrap_or(Answer::Pick(0));
        }
        if r.choices.is_empty() { Answer::Yes } else { Answer::Decline } // "up to two": none
    });
    let why = sim_core::human::cards::cast_from_hand(&mut g, P1, c).unwrap();
    assert!(why.is_none(), "{why:?} {}", log(&g));
    assert!(log(&g).contains("Faith"), "it was cast: {}", log(&g));
    assert!(!g.player(P1).gy.contains(&c), "a spell with no targets resolves: {}", log(&g));
}

#[test]
#[ignore = "advc10: Overture's target is not rechecked for hexproof, open"]
fn overture_checks_that_its_player_may_still_be_targeted() {
    let mut g = game();
    let c = hand(&mut g, P1, &["Jidoor, Aristocratic Capital // Overture"])[0];
    mana(&mut g, P1);
    let before = g.player(P0).library.len();
    hand(&mut g, P0, &["Veil of Summer"]);
    pool(&mut g, P0, &[('G', 1)]);
    let mut done = false;
    watch(&mut g, P0, move |g, r| {
        if priority(r) {
            let go = !done && !g.stack.is_empty();
            done |= go;
            return Answer::Action(if go { json!({"do":"cast","card":0}) } else { json!({"do":"pass"}) });
        }
        Answer::Pick(0)
    });
    person(&mut g, P1, &["Overture", "Tymna"]);
    let why = sim_core::human::cards::cast_from_hand(&mut g, P1, c).unwrap();
    assert!(why.is_none(), "{why:?} {}", log(&g));
    assert!(log(&g).contains("Veil of Summer"), "{}", log(&g));
    assert!(g.player(P0).library.len() + 1 >= before, "hexproof from blue: not milled: {}", log(&g));
}

// ------------------------------------------------------------------ Settle the Wreckage
#[test]
#[ignore = "advc10: Settle aimed at a player who cannot be targeted, open"]
fn an_ai_does_not_waste_settle_on_a_hexproof_attacker() {
    let mut g = game();
    let attackers: Vec<_> = (0..3).map(|_| perm(&mut g, P0, "Baneslayer Angel")).collect();
    g.player_mut(P0).ring_prot = true; // The One Ring
    lands(&mut g, P1, "Plains", 5, false);
    let c = hand(&mut g, P1, &["Settle the Wreckage"])[0];
    g.active = Some(P0);
    g.step = Step::Combat;
    g.in_combat = attackers.clone();
    sim_core::ai::brain::attack_response(&mut g, P1, P0, &attackers).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(g.player(P1).hand.contains(&c), "the attacker can't be targeted: {}", log(&g));
}

#[test]
#[ignore = "advc10: Settle's land search is no search, open"]
fn settles_land_search_is_seen_as_a_search() {
    let mut g = game();
    g.active = Some(P0);
    g.step = Step::Combat;
    let a = perm(&mut g, P0, "Serra Angel");
    g.in_combat = vec![a];
    perm(&mut g, P1, "Archivist of Oghma");
    let c = hand(&mut g, P1, &["Settle the Wreckage"])[0];
    cast::cast_card(&mut g, P1, c, "hand", Ctx { victim: Some(P0), ..Ctx::default() }).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(a).on_bf);
    assert_eq!(g.player(P1).hand.len(), 1, "an opponent searched: Archivist draws: {}", log(&g));
}

// ------------------------------------------------------------------ shields
fn shielded(g: &mut Game, p: PlayerId, name: &str) -> PermId {
    let m = perm(g, p, name);
    let turn = Val::Stamp(g.turn_stamp());
    g.perm_mut(m).data.set(DataKey::RegenShield, turn);
    m
}

#[test]
#[ignore = "advc10: a regeneration shield stops -X/-X, open"]
fn a_shield_does_not_save_from_toughness_zero() {
    let mut g = game();
    let m = shielded(&mut g, P0, "Serra Angel");
    let c = hand(&mut g, P1, &["Toxic Deluge"])[0];
    cast::cast_card(&mut g, P1, c, "hand", Ctx { deluge_x: Some(4), ..Ctx::default() }).unwrap();
    assert!(!g.perm(m).on_bf, "-4/-4 is no destruction: {}", log(&g));
}

#[test]
#[ignore = "advc10: a regenerated creature stays in combat, open"]
fn a_regenerated_attacker_is_removed_from_combat() {
    let mut g = game();
    g.active = Some(P0);
    g.step = Step::Combat;
    let m = shielded(&mut g, P0, "Serra Angel");
    g.in_combat = vec![m];
    zones::die(&mut g, m, "destroy").unwrap();
    assert!(g.perm(m).on_bf && g.perm(m).tapped);
    assert!(!g.in_combat.contains(&m), "CR 701.19a: removed from combat");
}

#[test]
fn a_shield_is_used_once_and_does_not_stop_a_sacrifice_or_no_regeneration() {
    let mut g = game();
    let m = shielded(&mut g, P0, "Serra Angel");
    zones::die(&mut g, m, "destroy").unwrap();
    assert!(g.perm(m).on_bf);
    zones::die(&mut g, m, "destroy").unwrap();
    assert!(!g.perm(m).on_bf);
    let m = shielded(&mut g, P0, "Serra Angel");
    zones::die(&mut g, m, "sac").unwrap();
    assert!(!g.perm(m).on_bf);
    let m = shielded(&mut g, P0, "Serra Angel");
    let c = hand(&mut g, P1, &["Terror"])[0];
    cast::cast_card(&mut g, P1, c, "hand", Ctx { target: Some(m), ..Ctx::default() }).unwrap();
    assert!(!g.perm(m).on_bf, "{}", log(&g));
}

// ------------------------------------------------------------------ Phyresis Outbreak
#[test]
#[ignore = "advc10: an Army survives Phyresis Outbreak, open"]
fn phyresis_outbreak_kills_an_army_and_a_big_creature() {
    let mut g = game();
    zones::amass(&mut g, P0, 1).unwrap();
    let army = g.player(P0).perms.iter().copied().find(|&m| g.perm(m).army).unwrap();
    let big = perm(&mut g, P0, "Grave Titan");
    g.player_mut(P0).poison = 6;
    let c = hand(&mut g, P1, &["Phyresis Outbreak"])[0];
    cast::cast_card(&mut g, P1, c, "hand", Ctx::default()).unwrap();
    assert!(!g.perm(big).on_bf, "{}", log(&g));
    assert!(!g.perm(army).on_bf, "a 1/1 Army with -7/-7: {}", log(&g));
}

// ------------------------------------------------------------------ casts with no legal target
#[test]
#[ignore = "advc10: mandatory targets checked for removal only, open"]
fn a_spell_with_a_mandatory_target_is_not_cast_with_none() {
    let mut cast_anyway = vec![];
    for name in [
        "Act of Treason",
        "Skulduggery",
        "Dread Return",
        "Zombify",
        "Unearth",
        "Helping Hand",
        "Heat Shimmer",
        "Flicker",
        "Ephemerate",
        "Snakeskin Veil",
        "Rapier Wit",
        "Defile",
        "Tragic Slip",
        "Drown in Ichor",
        "Ray of Command",
        "Victimize",
        "Cackling Counterpart",
        "Run Behind",
        "Slip Out the Back",
        "Seize the Day",
        "Reanimate",
        "Sevinne's Reclamation",
    ] {
        let mut g = game();
        let c = g.db.id(name).unwrap();
        if cast::will_cast(&mut g, P1, c, "lib", "lib", &mut Ctx::default()).unwrap() {
            cast_anyway.push(name);
        }
    }
    assert!(cast_anyway.is_empty(), "no target exists (CR 601.2c): {cast_anyway:?}");
}

#[test]
#[ignore = "advc10: target permanent refuses a land, open"]
fn target_permanent_takes_a_land() {
    let mut refused = vec![];
    for name in ["Beast Within", "Vindicate", "Generous Gift", "Chaos Warp", "Assassin's Trophy"] {
        let mut g = game();
        lands(&mut g, P0, "Command Tower", 1, true);
        let c = g.db.id(name).unwrap();
        if !cast::will_cast(&mut g, P1, c, "lib", "lib", &mut Ctx::default()).unwrap() {
            refused.push(name);
        }
    }
    assert!(refused.is_empty(), "a land is a permanent: {refused:?}");
}

// ------------------------------------------------------------------ cast copies
#[test]
#[ignore = "advc10: a free fused cast pays {W}, open"]
fn a_free_fused_wear_tear_costs_nothing() {
    let mut g = game();
    perm(&mut g, P0, "Sol Ring");
    perm(&mut g, P0, "Phyrexian Arena");
    let c = hand(&mut g, P1, &["Wear // Tear"])[0];
    person(&mut g, P1, &["Sol Ring", "Phyrexian Arena"]);
    pool(&mut g, P1, &[('W', 1)]);
    let t = perms_named(&g, P0, "Sol Ring")[0];
    let ctx = Ctx { target: Some(t), ..Ctx::default() };
    let r = cast::cast_held(&mut g, P1, c, "hand", "hand", ctx, |_| Ok(true)).unwrap();
    assert!(r.was_cast());
    assert_eq!(pool_total(&g, P1), 1, "cast without paying its mana cost, both halves: {}", log(&g));
}

#[test]
fn a_copied_karn_ability_does_not_exile_a_card_twice() {
    let mut g = game();
    let karn = perm(&mut g, P1, "Karn Liberated");
    perm(&mut g, P0, "Sol Ring");
    let ring = g.db.id("Sol Ring").unwrap();
    copied_ability(&mut g, karn, "-3", "Sol Ring", "exile which permanent", 2);
    let n = g.player(P0).exile.iter().filter(|&&c| c == ring).count();
    assert_eq!(n, 1, "one card, exiled once: {}", log(&g));
}

#[test]
#[ignore = "advc10: an AI copy hands a helpful mode to an opponent, open"]
fn an_ai_copy_of_a_helpful_mode_stays_helpful() {
    let mut g = game();
    let mine = perm(&mut g, P1, "Serra Angel");
    // what the AI would cast each card for: artifacts to destroy, a small creature to exile
    for name in ["Sol Ring", "Mana Vault", "Mind Stone", "Arcane Signet", "Phyrexian Arena", "Dark Confidant"] {
        perm(&mut g, P0, name);
    }
    let kept = |name: &str, x: i32, slot: (Option<PermId>, Option<PlayerId>), mode: usize| {
        let c = g.db.id(name).unwrap();
        let (target, face) = slot;
        let ctx =
            Ctx { modes: Some(vec![mode]), x, slots: vec![slot], target, face, announced: true, ..Ctx::default() };
        let copy = cast::spell_targets(&g, P1, c, Some(&ctx));
        assert_eq!((copy.modes, copy.slots), (ctx.modes, ctx.slots), "{name}");
    };
    kept("Heliod's Intervention", 5, (None, Some(P1)), 1);
    kept("Silverquill Charm", 0, (Some(mine), None), 0);
}

#[test]
#[ignore = "advc10: an AI copy of removal loses its only target, open"]
fn an_ai_copy_of_removal_keeps_its_only_target() {
    let mut g = game();
    let m = perm(&mut g, P0, "Serra Angel");
    let c = g.db.id("Swords to Plowshares").unwrap();
    let ctx = Ctx { target: Some(m), ..Ctx::default() };
    assert_eq!(cast::spell_targets(&g, P1, c, Some(&ctx)).target, Some(m));
    // ... and one whose target no AI would choose
    let own = game_with_own();
    let (g, m) = own;
    let ctx = Ctx { target: Some(m), ..Ctx::default() };
    assert_eq!(cast::spell_targets(&g, P1, c, Some(&ctx)).target, Some(m), "new targets are optional (CR 707.10c)");
}
fn game_with_own() -> (Game, PermId) {
    let mut g = game();
    let m = perm(&mut g, P1, "Serra Angel");
    (g, m)
}

#[test]
fn a_redirect_cannot_aim_both_halves_of_hidden_strings_at_one_permanent() {
    for (name, kicks) in [("Hidden Strings", 0), ("Comet Storm", 1)] {
        let mut g = game();
        let a = perm(&mut g, P1, "Serra Angel");
        let b = perm(&mut g, P1, "Grave Titan");
        perm(&mut g, P2, "Baneslayer Angel");
        let ctx = Ctx {
            slots: vec![(Some(a), None), (Some(b), None)],
            target: Some(a),
            perms: vec![b],
            kicks,
            announced: true,
            ..Ctx::default()
        };
        let id = on_stack(&mut g, P0, name, ctx);
        hand(&mut g, P1, &["Deflecting Swat"]);
        pool(&mut g, P1, &[('R', 3)]);
        let seen = Arc::new(Mutex::new(vec![]));
        let s2 = seen.clone();
        let mut done = false;
        watch(&mut g, P1, move |g, r| {
            if priority(r) {
                let go = !done && !g.stack.is_empty();
                done |= go;
                return Answer::Action(if go { json!({"do":"cast","card":0}) } else { json!({"do":"pass"}) });
            }
            s2.lock().unwrap().push(format!("{} {:?}", r.prompt, r.choices));
            if r.prompt.contains("new target") {
                return choice(r, "Grave Titan")
                    .filter(|_| !r.choices[0].contains("Grave Titan"))
                    .unwrap_or(Answer::Pick(0));
            }
            Answer::Pick(0)
        });
        let it = stack::window_pushed(&mut g, P0, id, false).unwrap();
        let s = &it.ctx.slots;
        assert!(
            seen.lock().unwrap().iter().any(|x| x.contains("new target")),
            "{name} {:#?} {}",
            seen.lock().unwrap(),
            log(&g)
        );
        assert!(s[0] != s[1], "{name}: 'another target' {s:?} {:#?}", seen.lock().unwrap());
    }
}

#[test]
fn interlude_and_flicker_return_a_commander_and_a_stolen_creature_to_their_owner() {
    let mut g = game();
    let cmd = g.player(P1).cmd;
    let name = g.db.get(cmd).name.to_string();
    let m = perm(&mut g, P1, &name);
    g.perm_mut(m).is_cmd = true;
    let theirs = perm(&mut g, P0, "Grave Titan");
    sim_core::impls::marchesa::steal(&mut g, P1, theirs, false).unwrap();
    let tok = token(&mut g, P1, 1);
    let c = hand(&mut g, P1, &["Eerie Interlude"])[0];
    let ctx = Ctx {
        slots: vec![(Some(m), None), (Some(theirs), None), (Some(tok), None)],
        target: Some(m),
        perms: vec![theirs, tok],
        announced: true,
        ..Ctx::default()
    };
    cast::cast_card(&mut g, P1, c, "hand", ctx).unwrap();
    assert!(!g.perm(m).on_bf && !g.perm(theirs).on_bf && !g.perm(tok).on_bf, "{}", log(&g));
    sim_core::impls::galadriel::eot_returns(&mut g).unwrap();
    let back = perms_named(&g, P1, &name);
    assert!(back.len() == 1 && g.perm(back[0]).is_cmd, "{}", log(&g));
    assert_eq!(perms_named(&g, P0, "Grave Titan").len(), 1, "its owner's control: {}", log(&g));
    assert!(perms_named(&g, P1, "Grave Titan").is_empty());
}

#[test]
fn a_shield_ends_with_the_turn_and_goes_before_a_welding_jar() {
    let mut g = game();
    let m = shielded(&mut g, P0, "Mana Vault");
    let jar = perm(&mut g, P0, "Welding Jar");
    zones::die(&mut g, m, "destroy").unwrap();
    assert!(g.perm(m).on_bf && g.perm(jar).on_bf, "the shield is already there: {}", log(&g));
    let m = shielded(&mut g, P0, "Serra Angel");
    g.active = Some(P2);
    zones::die(&mut g, m, "destroy").unwrap();
    assert!(!g.perm(m).on_bf, "until end of turn");
}

#[test]
fn a_player_who_cannot_lose_goes_on_after_an_ai_action() {
    let mut g = game();
    perm(&mut g, P1, "Platinum Angel");
    g.player_mut(P1).life = -3;
    lands(&mut g, P1, "Forest", 1, false);
    let c = hand(&mut g, P1, &["Llanowar Elves"])[0];
    let act = Action::Cast { card: c, zone: Some("hand") };
    assert!(sim_core::ai::act::perform(&mut g, P1, &act).unwrap(), "{}", log(&g));
    assert!(g.player(P1).alive && !g.over, "{}", log(&g));
    assert_eq!(perms_named(&g, P1, "Llanowar Elves").len(), 1);
}

#[test]
fn a_cancelled_copy_is_not_cast_and_a_copy_may_be_kicked() {
    let mut g = game();
    let titan = perm(&mut g, P0, "Grave Titan");
    let c = g.db.id("Lightning Bolt").unwrap();
    watch(&mut g, P1, |_, r| if priority(r) { Answer::Action(json!({"do":"pass"})) } else { Answer::Decline });
    let casts = g.player(P1).spells_this_turn;
    sim_core::human::human::cast_copy(&mut g, P1, c).unwrap();
    assert_eq!(g.player(P1).spells_this_turn, casts, "cancelled: {}", log(&g));
    assert!(g.player(P0).life == 40 && g.stack.is_empty());
    person(&mut g, P1, &["Grave Titan"]);
    let c = g.db.id("Into the Roil").unwrap();
    sim_core::human::human::cast_copy(&mut g, P1, c).unwrap();
    assert!(!g.perm(titan).on_bf, "{}", log(&g));
    assert!(!g.player(P1).gy.contains(&c), "a copy goes to no zone");
}

#[test]
fn phyresis_outbreak_kills_the_indestructible_and_ends_with_the_turn() {
    let mut g = game();
    let idol = perm(&mut g, P0, "Serra Angel");
    g.perm_mut(idol).eot_kw.push("indestructible");
    let big = perm(&mut g, P0, "Grave Titan");
    let mine = perm(&mut g, P1, "Serra Angel");
    g.player_mut(P0).poison = 3;
    let c = hand(&mut g, P1, &["Phyresis Outbreak"])[0];
    cast::cast_card(&mut g, P1, c, "hand", Ctx::default()).unwrap();
    assert!(!g.perm(idol).on_bf, "toughness 0 is no destruction: {}", log(&g));
    assert_eq!(sim_core::engine::values::epow(&g, big), 2, "6/6 with -4/-4");
    assert_eq!(sim_core::engine::values::epow(&g, mine), 4, "opponents' creatures only");
}

#[test]
fn settle_takes_what_attacks_and_gives_a_tapped_basic_for_each() {
    let mut g = game();
    g.active = Some(P0);
    g.step = Step::Combat;
    let a = perm(&mut g, P0, "Serra Angel");
    let home = perm(&mut g, P0, "Grave Titan");
    let tok = token(&mut g, P0, 1);
    let stolen = perm(&mut g, P2, "Baneslayer Angel");
    sim_core::impls::marchesa::steal(&mut g, P0, stolen, false).unwrap();
    g.in_combat = vec![a, tok, stolen];
    let basics = |g: &Game| g.player(P0).lands.len();
    let n0 = basics(&g);
    let left =
        g.player(P0).library.iter().filter(|&&c| matches!(&*g.db.get(c).name, "Plains" | "Island" | "Swamp")).count();
    let c = hand(&mut g, P1, &["Settle the Wreckage"])[0];
    cast::cast_card(&mut g, P1, c, "hand", Ctx { victim: Some(P0), ..Ctx::default() }).unwrap();
    assert!(!g.perm(a).on_bf && !g.perm(tok).on_bf && !g.perm(stolen).on_bf && g.perm(home).on_bf, "{}", log(&g));
    let baneslayer = g.db.id("Baneslayer Angel").unwrap();
    assert!(g.player(P2).exile.contains(&baneslayer), "a stolen attacker goes to its owner's exile");
    assert_eq!(basics(&g), n0 + left.min(3), "{}", log(&g));
}

#[test]
fn an_ability_does_nothing_to_a_target_that_gained_hexproof_in_response() {
    let mut g = game();
    let elspeth = perm(&mut g, P1, "Elspeth, Knight-Errant");
    let angel = perm(&mut g, P0, "Serra Angel");
    hand(&mut g, P0, &["Heroic Intervention"]);
    pool(&mut g, P0, &[('G', 2)]);
    let mut done = false;
    watch(&mut g, P0, move |g, r| {
        if priority(r) {
            let go = !done && !g.stack.is_empty();
            done |= go;
            return Answer::Action(if go { json!({"do":"cast","card":0}) } else { json!({"do":"pass"}) });
        }
        Answer::Pick(0)
    });
    copied_ability(&mut g, elspeth, "+3/+3", "Serra Angel", "which creature gets +3/+3", 0);
    assert!(log(&g).contains("Heroic Intervention"), "{}", log(&g));
    assert_eq!(sim_core::engine::values::epow(&g, angel), 4, "CR 608.2b: {}", log(&g));
}

#[test]
fn a_player_with_no_life_has_lost_once_an_ai_action_is_done() {
    let mut tried = 0;
    for name in
        ["Endless Atlas", "Retrofitter Foundry", "Staff of Domination", "Lightning Greaves", "Karn, Scion of Urza"]
    {
        let mut g = game();
        let m = perm(&mut g, P1, name);
        perm(&mut g, P1, "Serra Angel");
        lands(&mut g, P1, "Island", 9, false);
        let Some(f) = g.registry.get(g.perm(m).card()).and_then(|i| i.options) else { continue };
        let Some(act) = f(&mut g, m, P1, Some(false)).unwrap().into_iter().find_map(|o| o.act) else { continue };
        g.player_mut(P2).life = 0;
        assert!(sim_core::ai::act::perform(&mut g, P1, &act).unwrap(), "{name}");
        assert!(!g.player(P2).alive, "{name}: CR 704.3: {}", log(&g));
        tried += 1;
    }
    assert!(tried >= 2, "{tried}");
}

/// A spell that can be cast with no target (no "target" in one of its modes, or "up to" / "any number of" only) is not
/// refused on an empty board: the guard of the hand list `cast::CASTABLE_ON_AN_EMPTY_BOARD`
#[test]
fn no_spell_that_needs_no_target_is_refused_on_an_empty_board() {
    let text = std::fs::read_to_string(data_dir().join("scryfall_cache.json")).unwrap();
    let cache: Value = serde_json::from_str(&text).unwrap();
    let oracle = |name: &str| {
        let e = &cache[name.to_lowercase().as_str()];
        let faces = e["card_faces"].as_array().into_iter().flatten().filter_map(|f| f["oracle_text"].as_str());
        e["oracle_text"].as_str().into_iter().chain(faces).collect::<Vec<_>>().join("\n").to_lowercase()
    };
    let free = |mode: &str| {
        mode.match_indices("target").all(|(i, _)| {
            let before = mode[..i].trim_end().trim_end_matches(" other");
            before.ends_with("any number of") || before.rsplitn(2, ' ').last().is_some_and(|x| x.ends_with("up to"))
        })
    };
    let mut g = game();
    person(&mut g, P1, &[]);
    let (mut refused, mut walked) = (vec![], 0);
    for c in (0..g.db.len()).map(|i| sim_core::ids::CardId(i as _)) {
        let d = g.db.get(c);
        let name = d.name.to_string();
        if !(d.instant || d.sorcery) || oracle(&name).is_empty() || oracle(&name).contains("only during combat") {
            continue;
        }
        walked += 1;
        let words = oracle(&name);
        let any = if words.contains('•') { words.split('•').skip(1).any(free) } else { free(&words) };
        if any && !cast::will_cast(&mut g, P1, c, "hand", "hand", &mut Ctx::default()).unwrap() {
            refused.push(name);
        }
    }
    assert!(walked > 500, "{walked}");
    assert!(refused.is_empty(), "{refused:?}");
}
