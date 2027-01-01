//! The eighth round on the counterspell, redirect and priority-stop set: one test for each repair of the seventh
//! review that its own tests (`adv_fix_counters9.rs`) do not cover.
mod play_common;

use play_common::*;
use sim_core::engine::{cast, stack};
use sim_core::ids::PermId;
use sim_core::state::{Ctx, StackItem, Step};
use sim_core::tag::Tag;
use std::sync::{Arc, Mutex};

fn game() -> Game {
    let mut g = table(&["tymna_esior", "seph", "loot_retired"]);
    g.active = Some(P1);
    g.step = Step::Main1;
    for p in [P0, P1, P2] {
        g.player_mut(p).hand.clear();
    }
    g.log = Some(vec![]);
    g
}

fn log(g: &Game) -> String {
    g.log.as_ref().unwrap().join("\n")
}

type Eye = Box<dyn FnMut(&Game, &Request) -> Answer + Send>;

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

fn priority(r: &Request) -> bool {
    r.kind == "priority" || r.kind == "respond"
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

/// P0 sees every item as it is answered: what each activated ability has as its targets
fn seen_abilities(g: &mut Game) -> Arc<Mutex<Vec<StackItem>>> {
    let seen: Arc<Mutex<Vec<StackItem>>> = Arc::default();
    let eye = seen.clone();
    watch(g, P0, move |g, r| {
        if priority(r)
            && let Some(it) = g.stack.last()
        {
            eye.lock().unwrap().push(it.clone());
        }
        if priority(r) { Answer::Action(json!({"do":"pass"})) } else { Answer::Pick(0) }
    });
    hand(g, P0, &["Counterspell"]);
    lands(g, P0, "Island", 2, false);
    seen
}

fn mana(g: &mut Game, p: PlayerId) {
    pool(g, p, &[('W', 12), ('U', 12), ('B', 12), ('R', 12), ('G', 12), ('C', 12)]);
}

/// use the ability of p's permanent m whose label has `word`
fn use_ability(g: &mut Game, p: PlayerId, m: PermId, word: &'static str, wants: &[&'static str]) {
    let i = g.player(p).perms.iter().position(|&x| x == m).unwrap();
    let mut wants: std::collections::VecDeque<&'static str> = [word].iter().chain(wants).copied().collect();
    let mut done = false;
    watch(g, p, move |_, r| {
        if priority(r) {
            let go = !done;
            done = true;
            return Answer::Action(if go { json!({"do":"use","perm":i}) } else { json!({"do":"pass"}) });
        }
        if r.choices.is_empty() {
            return Answer::Yes;
        }
        match wants.front().and_then(|w| choice(r, w)) {
            Some(a) => {
                wants.pop_front();
                a
            }
            None => Answer::Pick(0),
        }
    });
    sim_core::human::human::human_main(g, p, false).unwrap();
}

#[test]
fn a_person_casting_a_copy_announces_its_mode_afresh() {
    let mut g = game();
    let study = perm(&mut g, P0, "Rhystic Study");
    let c = g.db.id("Golgari Charm").unwrap();
    person(&mut g, P1, &["destroy target enchantment", "Rhystic Study"]);
    cast::copy_spell(&mut g, P1, c, None, true).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(study).on_bf, "{}", log(&g));
}

#[test]
fn an_ai_casting_a_copy_announces_its_targets() {
    let mut g = game();
    perm(&mut g, P1, "Grave Titan");
    let a = perm(&mut g, P0, "Serra Angel");
    let c = g.db.id("Bite Down").unwrap();
    let seen = seen_abilities(&mut g);
    cast::cast_card(&mut g, P1, c, "copy", Ctx::default()).unwrap();
    stack::settle_stack(&mut g).unwrap();
    let seen = seen.lock().unwrap();
    let aimed = |it: &StackItem| it.card == Some(c) && it.ctx.slots.iter().any(|x| x.0 == Some(a));
    assert!(seen.iter().any(aimed), "{}", log(&g));
    assert!(!g.perm(a).on_bf, "{}", log(&g));
}

#[test]
fn an_ai_commandeer_gives_a_sweeper_a_new_target_player() {
    let mut g = game();
    let theirs = perm(&mut g, P1, "Sol Ring");
    let mine = perm(&mut g, P0, "Hedron Archive");
    let c = g.db.id("River's Rebuke").unwrap();
    let ctx = cast::spell_targets(&g, P1, c, Some(&Ctx { victim: Some(P0), ..Ctx::default() }));
    let it = stack::spell_item(&mut g, P1, c, ctx, 8.0);
    let id = stack::push_item(&mut g, it);
    assert!(sim_core::impls::t6_counters::commandeer(&mut g, P0, id).unwrap());
    let it = g.stack.pop().unwrap();
    cast::resolve(&mut g, P0, c, &it.ctx, "copy").unwrap();
    assert!(!g.perm(theirs).on_bf && g.perm(mine).on_bf, "P0 returns P1's permanents: {}", log(&g));
}

#[test]
fn settle_exiles_only_attackers_and_their_player_fetches_lands() {
    let mut g = game();
    g.active = Some(P0);
    g.step = Step::Combat;
    let attacker = perm(&mut g, P0, "Serra Angel");
    let home = perm(&mut g, P0, "Grave Titan");
    g.in_combat = vec![attacker];
    let c = hand(&mut g, P1, &["Settle the Wreckage"])[0];
    let before = g.player(P0).lands.len();
    let ctx = Ctx { victim: Some(P0), ..Ctx::default() };
    cast::cast_card(&mut g, P1, c, "hand", ctx).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(attacker).on_bf && g.perm(home).on_bf, "{}", log(&g));
    assert_eq!(g.player(P0).lands.len(), before + 1, "one basic land for one creature: {}", log(&g));
}

#[test]
fn lattice_is_worth_casting_with_a_removal_spell_that_can_take_an_artifact() {
    let mut g = game();
    hand(&mut g, P1, &["Exorcise"]);
    let c = hand(&mut g, P1, &["Mycosynth Lattice"])[0];
    let prio = g.registry.get(c).unwrap().prio.unwrap();
    assert!(prio(&g, P1, c) > 0, "Exorcise gains every permanent as a target");
}

#[test]
fn a_persons_walker_announces_its_target() {
    let mut g = game();
    let karn = perm(&mut g, P1, "Karn Liberated");
    let ring = perm(&mut g, P0, "Sol Ring");
    let seen = seen_abilities(&mut g);
    use_ability(&mut g, P1, karn, "exile target permanent", &["Sol Ring"]);
    let seen = seen.lock().unwrap();
    assert!(seen.iter().any(|it| it.ctx.target == Some(ring)), "{}", log(&g));
    assert!(!g.perm(ring).on_bf, "{}", log(&g));
}

#[test]
fn a_persons_theorist_announces_one_target_for_each_opponent() {
    let mut g = game();
    let jace = perm(&mut g, P1, "The Theorist, Jace Beleren");
    let a = perm(&mut g, P0, "Sol Ring");
    let b = perm(&mut g, P2, "Grave Titan");
    let seen = seen_abilities(&mut g);
    use_ability(&mut g, P1, jace, "for each opponent", &["Sol Ring", "Grave Titan"]);
    let seen = seen.lock().unwrap();
    let both = |it: &StackItem| {
        let ts: Vec<_> = it.ctx.target.iter().chain(&it.ctx.perms).collect();
        ts.contains(&&a) && ts.contains(&&b)
    };
    assert!(seen.iter().any(both), "{}", log(&g));
    assert!(!g.perm(a).on_bf && !g.perm(b).on_bf, "{}", log(&g));
}

#[test]
fn a_persons_magus_announces_its_lands() {
    let mut g = game();
    let magus = perm(&mut g, P1, "Magus of the Candelabra");
    let land = lands(&mut g, P1, "Forest", 1, true)[0];
    pool(&mut g, P1, &[('C', 1)]);
    let seen = seen_abilities(&mut g);
    use_ability(&mut g, P1, magus, "untap X target lands", &["X = 1"]);
    let seen = seen.lock().unwrap();
    assert!(seen.iter().any(|it| it.ctx.target == Some(land)), "{}", log(&g));
    assert!(!g.perm(land).tapped, "{}", log(&g));
}

#[test]
fn an_ais_priest_announces_the_players_it_targets() {
    let mut g = game();
    let priest = perm(&mut g, P1, "Priest of Forgotten Gods");
    token(&mut g, P1, 1);
    token(&mut g, P1, 1);
    let seen = seen_abilities(&mut g);
    let life = g.player(P2).life;
    let options = g.registry.get(g.perm(priest).card()).unwrap().options.unwrap();
    let act = options(&mut g, priest, P1, Some(false)).unwrap().into_iter().find_map(|o| o.act).unwrap();
    assert!(sim_core::ai::act::perform(&mut g, P1, &act).unwrap(), "{}", log(&g));
    let seen = seen.lock().unwrap();
    let aimed = |it: &StackItem| {
        let qs: Vec<_> = it.ctx.face.iter().chain(&it.ctx.faces).collect();
        qs.contains(&&P0) && qs.contains(&&P2)
    };
    assert!(seen.iter().any(aimed), "{}", log(&g));
    assert_eq!(g.player(P2).life, life - 2, "{}", log(&g));
}

#[test]
fn an_ais_ioreth_announces_what_it_untaps() {
    let mut g = game();
    let ioreth = perm(&mut g, P1, "Ioreth of the Healing House");
    let ring = perm(&mut g, P1, "Sol Ring");
    g.perm_mut(ring).tapped = true;
    let seen = seen_abilities(&mut g);
    let options = g.registry.get(g.perm(ioreth).card()).unwrap().options.unwrap();
    let act = options(&mut g, ioreth, P1, Some(false)).unwrap().into_iter().find_map(|o| o.act).unwrap();
    assert!(sim_core::ai::act::perform(&mut g, P1, &act).unwrap(), "{}", log(&g));
    let seen = seen.lock().unwrap();
    assert!(seen.iter().any(|it| it.ctx.target == Some(ring)), "{}", log(&g));
    assert!(!g.perm(ring).tapped, "{}", log(&g));
}

#[test]
fn an_ai_stops_activating_once_a_player_has_lost() {
    let mut g = game();
    let sprite = perm(&mut g, P1, "Walking Ballista");
    g.perm_mut(sprite).plus = 3;
    g.player_mut(P0).life = 1;
    let options = g.registry.get(g.perm(sprite).card()).unwrap().options.unwrap();
    let act = options(&mut g, sprite, P1, Some(false)).unwrap().into_iter().find_map(|o| o.act).unwrap();
    assert!(sim_core::ai::act::perform(&mut g, P1, &act).unwrap(), "{}", log(&g));
    assert!(!g.player(P0).alive, "{}", log(&g));
}

#[test]
fn phyresis_outbreak_shrinks_the_creatures_that_survive_it() {
    let mut g = game();
    let a = perm(&mut g, P0, "Serra Angel");
    let c = hand(&mut g, P1, &["Phyresis Outbreak"])[0];
    cast::cast_card(&mut g, P1, c, "hand", Ctx::default()).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(g.perm(a).on_bf, "{}", log(&g));
    assert_eq!(sim_core::engine::values::etgh(&g, a), 3, "4 toughness, one poison counter: {}", log(&g));
}

#[test]
fn terror_cannot_be_regenerated() {
    let g = game();
    let c = g.db.id("Terror").unwrap();
    assert!(g.db.get(c).tag(Tag::Noregen));
}

/// P1 casts an adventure at P0's permanent, and P0 destroys that permanent in response
fn adventure_in_response(card: &'static str, choice_word: &'static str) -> Game {
    let mut g = game();
    perm(&mut g, P0, "Sol Ring");
    hand(&mut g, P0, &["Beast Within"]);
    pool(&mut g, P0, &[('G', 1), ('C', 2)]);
    let mut done = false;
    watch(&mut g, P0, move |g, r| {
        if priority(r) {
            let go = !done && !g.stack.is_empty();
            done |= go;
            return Answer::Action(if go { json!({"do":"cast","card":0}) } else { json!({"do":"pass"}) });
        }
        choice(r, "Sol Ring").unwrap_or(Answer::Pick(0))
    });
    let c = hand(&mut g, P1, &[card])[0];
    mana(&mut g, P1);
    person(&mut g, P1, &[choice_word, "Sol Ring"]);
    let why = sim_core::human::cards::cast_from_hand(&mut g, P1, c).unwrap();
    assert!(why.is_none(), "{why:?}\n{}", log(&g));
    stack::settle_stack(&mut g).unwrap();
    g
}

#[test]
fn an_adventure_with_no_target_left_goes_to_the_graveyard() {
    let g = adventure_in_response("Brazen Borrower // Petty Theft", "Petty Theft");
    let c = g.db.id("Brazen Borrower // Petty Theft").unwrap();
    assert!(g.player(P1).gy.contains(&c), "it did not resolve, so it is not on an adventure: {}", log(&g));
}

#[test]
fn a_fused_wear_tear_is_paid_in_full_as_it_is_cast() {
    let mut g = game();
    perm(&mut g, P0, "Sol Ring");
    perm(&mut g, P0, "Phyrexian Arena");
    let c = hand(&mut g, P1, &["Wear // Tear"])[0];
    pool(&mut g, P1, &[('R', 1), ('C', 1), ('W', 1)]);
    let paid: Arc<Mutex<Option<u32>>> = Arc::default();
    let eye = paid.clone();
    watch(&mut g, P0, move |g, r| {
        if priority(r) && !g.stack.is_empty() {
            eye.lock().unwrap().get_or_insert(pool_total(g, P1));
        }
        if priority(r) { Answer::Action(json!({"do":"pass"})) } else { Answer::Pick(0) }
    });
    hand(&mut g, P0, &["Counterspell"]);
    lands(&mut g, P0, "Island", 2, false);
    // (split.rs asks which half, or both fused, before the targets)
    person(&mut g, P1, &["fused", "Sol Ring", "Phyrexian Arena"]);
    sim_core::human::human::cast(&mut g, P1, c, "hand").unwrap();
    assert_eq!(*paid.lock().unwrap(), Some(0), "all three mana are paid with the spell on the stack: {}", log(&g));
}

/// with no creature to tap the spell still draws its card
#[test]
fn an_ai_casts_repel_the_darkness_for_its_card() {
    let mut g = game();
    let c = hand(&mut g, P1, &["Repel the Darkness"])[0];
    assert!(cast::will_cast(&mut g, P1, c, "hand", "hand", &mut Ctx::default()).unwrap());
}

#[test]
fn a_redirected_ioreth_untaps_the_new_target() {
    let mut g = game();
    let ioreth = perm(&mut g, P1, "Ioreth of the Healing House");
    let ring = perm(&mut g, P1, "Sol Ring");
    let forest = lands(&mut g, P1, "Forest", 1, true)[0];
    g.perm_mut(ring).tapped = true;
    hand(&mut g, P0, &["Deflecting Swat"]);
    pool(&mut g, P0, &[('R', 1), ('C', 2)]);
    let announced: Arc<Mutex<Option<PermId>>> = Arc::default();
    let eye = announced.clone();
    let mut done = false;
    watch(&mut g, P0, move |g, r| {
        if priority(r) {
            let go = !done && !g.stack.is_empty();
            done |= go;
            if go {
                *eye.lock().unwrap() = g.stack.last().unwrap().ctx.target;
            }
            return Answer::Action(if go { json!({"do":"cast","card":0}) } else { json!({"do":"pass"}) });
        }
        let other = if *eye.lock().unwrap() == Some(ring) { "Forest" } else { "Sol Ring" };
        choice(r, other).unwrap_or(Answer::Pick(0))
    });
    let options = g.registry.get(g.perm(ioreth).card()).unwrap().options.unwrap();
    let act = options(&mut g, ioreth, P1, Some(false)).unwrap().into_iter().find_map(|o| o.act).unwrap();
    assert!(sim_core::ai::act::perform(&mut g, P1, &act).unwrap(), "{}", log(&g));
    let was = announced.lock().unwrap().expect("announced on the stack");
    let now = if was == ring { forest } else { ring };
    assert!(!g.perm(now).tapped && g.perm(was).tapped, "{}", log(&g));
}

#[test]
fn a_redirected_karn_takes_a_card_from_the_new_player() {
    let mut g = game();
    let karn = perm(&mut g, P1, "Karn Liberated");
    hand(&mut g, P0, &["Deflecting Swat", "Llanowar Elves"]);
    hand(&mut g, P2, &["Grave Titan"]);
    pool(&mut g, P0, &[('R', 1), ('C', 2)]);
    let mut done = false;
    watch(&mut g, P0, move |g, r| {
        if priority(r) {
            let go = !done && !g.stack.is_empty();
            done |= go;
            return Answer::Action(if go { json!({"do":"cast","card":0}) } else { json!({"do":"pass"}) });
        }
        choice(r, "Loot").unwrap_or(Answer::Pick(0)) // (the retired Zirda deck's seat)
    });
    use_ability(&mut g, P1, karn, "exiles a card", &["Tymna"]);
    assert_eq!((g.player(P0).hand.len(), g.player(P2).hand.len()), (1, 0), "{}", log(&g));
}

/// a mode with no target, a player for a target, or "up to": the spell may be cast with no permanent to aim at
#[test]
fn a_spell_with_another_way_is_cast_on_an_empty_board() {
    for name in ["Eldrazi Confluence", "Kozilek's Command", "Mardu Charm", "Warping Wail", "Fatehold Charm"] {
        let mut g = game();
        let c = hand(&mut g, P1, &[name])[0];
        assert!(cast::will_cast(&mut g, P1, c, "hand", "hand", &mut Ctx::default()).unwrap(), "{name}");
    }
    // the other half of its "or", or another mode, has something to aim at
    for name in ["Awaken the Inferno", "Emerald Charm", "Glorious Decay", "Untimely Malfunction"] {
        let mut g = game();
        match name {
            "Awaken the Inferno" => drop(perm(&mut g, P0, "Jace, the Mind Sculptor")),
            "Emerald Charm" => drop(lands(&mut g, P0, "Forest", 1, true)),
            "Glorious Decay" => {
                let x = take(&mut g, P0, "Sol Ring");
                g.player_mut(P0).gy.push(x);
            }
            _ => drop(token(&mut g, P0, 1)),
        }
        let c = hand(&mut g, P1, &[name])[0];
        assert!(cast::will_cast(&mut g, P1, c, "hand", "hand", &mut Ctx::default()).unwrap(), "{name}");
    }
}

/// Faith & Grief taken with Commandeer: "your graveyard" is its new controller's as it resolves
#[test]
fn a_commandeered_faith_and_grief_returns_the_new_controllers_cards() {
    let mut g = game();
    g.active = Some(P0);
    let mine_ = take(&mut g, P0, "Sol Ring");
    let theirs = take(&mut g, P1, "Arcane Signet");
    g.player_mut(P0).gy.push(mine_);
    g.player_mut(P1).gy.push(theirs);
    let c = hand(&mut g, P0, &["Ishgard, the Holy See // Faith & Grief"])[0];
    mana(&mut g, P0);
    hand(&mut g, P1, &["Commandeer"]);
    pool(&mut g, P1, &[('U', 7)]);
    let mut done = false;
    watch(&mut g, P1, move |g, r| {
        if priority(r) {
            let go = !done && !g.stack.is_empty();
            done |= go;
            return Answer::Action(if go { json!({"do":"cast","card":0}) } else { json!({"do":"pass"}) });
        }
        choice(r, "Arcane Signet").unwrap_or(Answer::Pick(0))
    });
    person(&mut g, P0, &["Faith & Grief", "Sol Ring"]);
    let why = sim_core::human::cards::cast_from_hand(&mut g, P0, c).unwrap();
    assert!(why.is_none(), "{why:?}\n{}", log(&g));
    stack::settle_stack(&mut g).unwrap();
    assert!(g.player(P1).hand.contains(&theirs), "{}", log(&g));
    assert!(g.player(P0).gy.contains(&mine_), "{}", log(&g));
}

/// P1's regeneration ability is moved by P0's Spellskite onto the Spellskite, which then has the shield
fn shield_moved_to_the_spellskite(was: &'static str, dying: &'static str, extra: &[&str]) -> (Game, PermId) {
    let mut g = game();
    let m = perm(&mut g, P1, dying);
    for &n in extra {
        perm(&mut g, P1, n);
    }
    let skite = perm(&mut g, P0, "Spellskite");
    pool(&mut g, P0, &[('U', 1)]);
    let i = g.player(P0).perms.iter().position(|&x| x == skite).unwrap();
    let mut done = false;
    watch(&mut g, P0, move |g, r| {
        if priority(r) {
            let go = !done && !g.stack.is_empty();
            done |= go;
            return Answer::Action(if go { json!({"do":"use","perm":i}) } else { json!({"do":"pass"}) });
        }
        choice(r, was).unwrap_or(Answer::Pick(0))
    });
    sim_core::engine::zones::die(&mut g, m, "destroy").unwrap();
    (g, skite)
}

#[test]
fn a_redirected_welding_jar_shields_the_new_artifact() {
    let (mut g, skite) = shield_moved_to_the_spellskite("Wurmcoil Engine", "Wurmcoil Engine", &["Welding Jar"]);
    sim_core::engine::zones::die(&mut g, skite, "destroy").unwrap();
    assert!(g.perm(skite).on_bf, "{}", log(&g));
}

#[test]
fn a_redirected_goblin_chirurgeon_shields_the_new_creature() {
    let extra = ["Goblin Chirurgeon", "Mogg Fanatic"];
    let (mut g, skite) = shield_moved_to_the_spellskite("Grave Titan", "Grave Titan", &extra);
    sim_core::engine::zones::die(&mut g, skite, "destroy").unwrap();
    assert!(g.perm(skite).on_bf, "{}", log(&g));
}
