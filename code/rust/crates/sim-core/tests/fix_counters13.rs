//! Round 13 counterspell repair regressions. Oracle: committed Scryfall cache.
mod play_common;

use play_common::*;
use sim_core::engine::{cast, stack, zones};
use sim_core::hooks::Action;
use sim_core::ids::CardId;
use sim_core::state::{Ctx, DataKey, Step, Val};
use std::sync::{Arc, Mutex};

/// each permanent the questions named, with the ones offered for it
type Asked = Vec<(PermId, Vec<PermId>)>;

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
    let mut g = table(&["tymna_esior", "seph", "loot_retired"]);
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

/// p uses loyalty ability `index` of `m`; what the stack item targets as P2 first gets priority over it
fn activate(g: &mut Game, p: PlayerId, m: PermId, index: i64) -> (bool, Vec<PermId>) {
    let seen: Arc<Mutex<Vec<PermId>>> = Arc::default();
    let eye = seen.clone();
    watch(g, P2, move |g, r| {
        if priority(r) {
            if let Some(it) = g.stack.iter().find(|it| it.ctx.source == Some(m)) {
                *eye.lock().unwrap() = it.ctx.target.iter().chain(&it.ctx.perms).copied().collect();
            }
            Answer::Action(json!({"do":"pass"}))
        } else {
            Answer::Pick(0)
        }
    });
    let opts = sim_core::impls::common::walker_options(g, m, p, Some(false)).unwrap();
    let act =
        opts.into_iter().filter_map(|o| o.act).find(|a| matches!(a, Action::Ability { arg, .. } if *arg == index));
    let Some(Action::Ability { src, f, arg }) = act else { return (false, vec![]) };
    let did = f(g, src, p, arg).unwrap();
    let t = seen.lock().unwrap().clone();
    (did, t)
}

/// P2 answers the first item on the stack by casting `spell` at the permanent it offers under `name`
fn answer_with(g: &mut Game, spell: &'static str, name: &'static str) {
    hand(g, P2, &[spell]);
    mana(g, P2);
    let mut done = false;
    watch(g, P2, move |g, r| {
        if priority(r) {
            let go = !done && !g.stack.is_empty();
            done |= go;
            Answer::Action(if go { json!({"do":"cast","card":0}) } else { json!({"do":"pass"}) })
        } else {
            choice(r, name).unwrap_or(Answer::Pick(0))
        }
    });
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

fn walker(g: &mut Game, p: PlayerId, name: &str) -> PermId {
    let m = perm(g, p, name);
    g.perm_mut(m).loyalty = Some(30);
    m
}

fn sorted(mut v: Vec<PermId>) -> Vec<PermId> {
    v.sort_by_key(|m| m.0);
    v
}

fn counters(g: &Game, m: PermId) -> i32 {
    g.perm(m).plus
}

// ------------------------------------------------------------------ item 11: Ajani, Sleeper Agent -3
#[test]
fn an_ai_ajani_announces_its_creatures_and_distributes_all_three() {
    for n in [1, 2, 3] {
        let mut g = game();
        let a = walker(&mut g, P1, "Ajani, Sleeper Agent");
        let cs: Vec<PermId> = ["Serra Angel", "Ragavan, Nimble Pilferer", "Elvish Archdruid"][..n]
            .iter()
            .map(|c| perm(&mut g, P1, c))
            .collect();
        let (did, t) = activate(&mut g, P1, a, 1);
        assert!(did, "{}", log(&g));
        assert_eq!(sorted(t), cs, "{n}: targets on the item: {}", log(&g));
        let got: Vec<i32> = cs.iter().map(|&m| counters(&g, m)).collect();
        assert_eq!(got.iter().sum::<i32>(), 3, "{n}: all three are distributed: {got:?}");
        assert!(got.iter().all(|&x| x >= 1), "{n}: {got:?}");
        assert!(cs.iter().all(|&m| g.perm(m).eot_kw.contains(&"vigilance")));
    }
}

#[test]
fn a_person_distributes_ajanis_counters_and_may_target_nothing() {
    let mut g = game();
    let a = walker(&mut g, P1, "Ajani, Sleeper Agent");
    let titan = perm(&mut g, P1, "Grave Titan");
    let angel = perm(&mut g, P1, "Serra Angel");
    person(&mut g, P1, &["Serra Angel", "Grave Titan", "no more targets", "2"]);
    let (did, t) = activate(&mut g, P1, a, 1);
    assert!(did, "{}", log(&g));
    assert_eq!(t, vec![angel, titan], "{}", log(&g));
    assert_eq!((counters(&g, angel), counters(&g, titan)), (2, 1), "the person's split: {}", log(&g));

    let mut g = game();
    let a = walker(&mut g, P1, "Ajani, Sleeper Agent");
    let titan = perm(&mut g, P1, "Grave Titan");
    person(&mut g, P1, &["no more targets"]);
    let (did, t) = activate(&mut g, P1, a, 1);
    assert!(did, "up to three: none is legal: {}", log(&g));
    assert!(t.is_empty());
    assert_eq!(counters(&g, titan), 0);
}

#[test]
fn ajanis_counters_on_a_creature_gone_in_response_go_nowhere_else() {
    let mut g = game();
    let a = walker(&mut g, P1, "Ajani, Sleeper Agent");
    let titan = perm(&mut g, P1, "Grave Titan");
    let angel = perm(&mut g, P1, "Serra Angel");
    person(&mut g, P1, &["Serra Angel", "Grave Titan", "no more targets", "2"]);
    answer_with(&mut g, "Swords to Plowshares", "Serra Angel");
    let opts = sim_core::impls::common::walker_options(&mut g, a, P1, Some(false)).unwrap();
    let act = opts.into_iter().filter_map(|o| o.act).find(|x| matches!(x, Action::Ability { arg: 1, .. })).unwrap();
    let Action::Ability { src, f, arg } = act else { unreachable!() };
    assert!(f(&mut g, src, P1, arg).unwrap());
    assert!(!g.perm(angel).on_bf, "{}", log(&g));
    assert_eq!(counters(&g, titan), 1, "only its own share: {}", log(&g));
}

// ------------------------------------------------------------------ item 11: Calix, Destiny's Hand -3
#[test]
fn calix_announces_both_targets_and_exiles_until_the_link_leaves() {
    for human in [false, true] {
        let mut g = game();
        let c = walker(&mut g, P1, "Calix, Destiny's Hand");
        let link = perm(&mut g, P1, "Phyrexian Arena");
        let victim = perm(&mut g, P0, "Grave Titan");
        perm(&mut g, P0, "Sol Ring"); // neither a creature nor an enchantment
        if human {
            person(&mut g, P1, &["Grave Titan", "Phyrexian Arena"]);
        }
        let (did, t) = activate(&mut g, P1, c, 1);
        assert!(did, "{human}: {}", log(&g));
        assert_eq!(t, vec![victim, link], "{human}: {}", log(&g));
        assert!(!g.perm(victim).on_bf, "{}", log(&g));
        zones::die(&mut g, link, "destroy").unwrap();
        assert_eq!(perms_named(&g, P0, "Grave Titan").len(), 1, "returns with the link: {}", log(&g));
    }
}

#[test]
fn a_persons_calix_takes_the_enchantment_they_name() {
    let mut g = game();
    let c = walker(&mut g, P1, "Calix, Destiny's Hand");
    let arena = perm(&mut g, P1, "Phyrexian Arena");
    let study = perm(&mut g, P1, "Rhystic Study");
    let victim = perm(&mut g, P0, "Grave Titan");
    person(&mut g, P1, &["Grave Titan", "Phyrexian Arena"]);
    assert!(activate(&mut g, P1, c, 1).0);
    zones::die(&mut g, study, "destroy").unwrap();
    assert!(perms_named(&g, P0, "Grave Titan").is_empty(), "not the link: {}", log(&g));
    zones::die(&mut g, arena, "destroy").unwrap();
    assert_eq!(perms_named(&g, P0, "Grave Titan").len(), 1, "{}", log(&g));
    let _ = victim;
}

#[test]
fn calix_exiles_nothing_when_its_enchantment_is_gone_as_it_resolves() {
    let mut g = game();
    let c = walker(&mut g, P1, "Calix, Destiny's Hand");
    let link = perm(&mut g, P1, "Phyrexian Arena");
    perm(&mut g, P1, "Rhystic Study");
    let victim = perm(&mut g, P0, "Grave Titan");
    person(&mut g, P1, &["Grave Titan", "Phyrexian Arena"]);
    answer_with(&mut g, "Disenchant", "Phyrexian Arena");
    let opts = sim_core::impls::common::walker_options(&mut g, c, P1, Some(false)).unwrap();
    let act = opts.into_iter().filter_map(|o| o.act).find(|x| matches!(x, Action::Ability { arg: 1, .. })).unwrap();
    let Action::Ability { src, f, arg } = act else { unreachable!() };
    assert!(f(&mut g, src, P1, arg).unwrap());
    assert!(!g.perm(link).on_bf, "{}", log(&g));
    assert!(g.perm(victim).on_bf, "no other enchantment stands in: {}", log(&g));
}

#[test]
fn a_redirected_calix_target_keeps_its_own_restriction() {
    let mut g = game();
    let c = walker(&mut g, P1, "Calix, Destiny's Hand");
    let link = perm(&mut g, P1, "Phyrexian Arena");
    let other = perm(&mut g, P1, "Rhystic Study");
    let victim = perm(&mut g, P0, "Serra Angel");
    let theirs = perm(&mut g, P0, "Ragavan, Nimble Pilferer");
    let got: Arc<Mutex<Asked>> = Arc::default();
    let eye = got.clone();
    watch(&mut g, P2, move |g, r| {
        if priority(r) {
            if let Some(it) = g.stack.iter().find(|it| it.ctx.source == Some(c)) {
                let mut all = vec![];
                for old in [victim, link] {
                    let mut one = it.clone();
                    one.ctx.target = Some(old);
                    all.push((old, stack::ability_new_targets(g, &one)));
                }
                *eye.lock().unwrap() = all;
            }
            Answer::Action(json!({"do":"pass"}))
        } else {
            Answer::Pick(0)
        }
    });
    person(&mut g, P1, &["Serra Angel", "Phyrexian Arena"]);
    let opts = sim_core::impls::common::walker_options(&mut g, c, P1, Some(false)).unwrap();
    let act = opts.into_iter().filter_map(|o| o.act).find(|x| matches!(x, Action::Ability { arg: 1, .. })).unwrap();
    let Action::Ability { src, f, arg } = act else { unreachable!() };
    assert!(f(&mut g, src, P1, arg).unwrap());
    let got = got.lock().unwrap().clone();
    assert_eq!(got.len(), 2, "{}", log(&g));
    assert_eq!(got[0].1, vec![theirs], "the exiled one: not one of its controller's");
    assert_eq!(got[1].1, vec![other], "the link: an enchantment its controller controls");
}

// ------------------------------------------------------------------ item 12: Teferi, Who Slows the Sunset +1
#[test]
fn teferis_three_targets_are_all_on_the_item_and_each_keeps_its_kind() {
    for human in [false, true] {
        let mut g = game();
        let t = walker(&mut g, P1, "Teferi, Who Slows the Sunset");
        let rock = perm(&mut g, P0, "Sol Ring");
        let angel = perm(&mut g, P0, "Serra Angel");
        let land = lands(&mut g, P0, "Island", 1, false)[0];
        let life = g.player(P1).life;
        if human {
            person(&mut g, P1, &["Sol Ring", "Serra Angel", "Island"]);
        }
        let got: Arc<Mutex<Vec<Vec<PermId>>>> = Arc::default();
        let eye = got.clone();
        watch(&mut g, P2, move |g, r| {
            if priority(r) {
                if let Some(it) = g.stack.iter().find(|it| it.ctx.source == Some(t)) {
                    let mut all = vec![it.ctx.target.iter().chain(&it.ctx.perms).copied().collect::<Vec<_>>()];
                    for old in [rock, angel, land] {
                        let mut one = it.clone();
                        one.ctx.target = Some(old);
                        all.push(stack::ability_new_targets(g, &one));
                    }
                    *eye.lock().unwrap() = all;
                }
                Answer::Action(json!({"do":"pass"}))
            } else {
                Answer::Pick(0)
            }
        });
        // (a second of each kind to change to)
        let rock2 = perm(&mut g, P0, "Mind Stone");
        let angel2 = perm(&mut g, P0, "Ragavan, Nimble Pilferer");
        let land2 = lands(&mut g, P0, "Swamp", 1, true)[0];
        let opts = sim_core::impls::common::walker_options(&mut g, t, P1, Some(false)).unwrap();
        let act = opts.into_iter().filter_map(|o| o.act).find(|x| matches!(x, Action::Ability { arg: 0, .. })).unwrap();
        let Action::Ability { src, f, arg } = act else { unreachable!() };
        assert!(f(&mut g, src, P1, arg).unwrap());
        let got = got.lock().unwrap().clone();
        assert_eq!(got[0], vec![rock, angel, land], "{human}: {}", log(&g));
        assert_eq!(got[1], vec![rock2], "{human}: the artifact target takes artifacts");
        assert_eq!(got[2], vec![angel2], "{human}: the creature target takes creatures");
        assert_eq!(got[3], vec![land2], "{human}: the land target takes lands");
        assert!(g.perm(rock).tapped && g.perm(angel).tapped && g.perm(land).tapped, "{}", log(&g));
        assert_eq!(g.player(P1).life, life + 2);
    }
}

// ------------------------------------------------------------------ item 12: The Theorist's -2 changed on the stack
#[test]
fn a_persons_theorist_target_changes_only_within_that_opponent() {
    let mut g = game();
    let t = walker(&mut g, P1, "The Theorist, Jace Beleren");
    let ring = perm(&mut g, P0, "Sol Ring");
    let stone = perm(&mut g, P0, "Mind Stone");
    let angel = perm(&mut g, P2, "Serra Angel");
    let other = perm(&mut g, P2, "Ragavan, Nimble Pilferer");
    let got: Arc<Mutex<Vec<Vec<PermId>>>> = Arc::default();
    let eye = got.clone();
    watch(&mut g, P2, move |g, r| {
        if priority(r) {
            if let Some(it) = g.stack.iter().find(|it| it.ctx.source == Some(t)) {
                let mut all = vec![];
                for old in [ring, angel] {
                    let mut one = it.clone();
                    one.ctx.target = Some(old);
                    all.push(stack::ability_new_targets(g, &one));
                }
                *eye.lock().unwrap() = all;
            }
            Answer::Action(json!({"do":"pass"}))
        } else {
            Answer::Pick(0)
        }
    });
    use_ability(&mut g, P1, t, "for each opponent", &["Sol Ring", "Serra Angel"]);
    let got = got.lock().unwrap().clone();
    assert_eq!(got, vec![vec![stone], vec![other]], "{}", log(&g));
    assert!(!g.perm(ring).on_bf && !g.perm(angel).on_bf, "{}", log(&g));
}

// ------------------------------------------------------------------ item 12: cast copies name their targets as cast
/// a prepared creature of p's
fn prepared(g: &mut Game, p: PlayerId, name: &str) -> PermId {
    let m = perm(g, p, name);
    g.perm_mut(m).data.set(DataKey::Prepared, Val::Bool(true));
    lands(g, p, "Plains", 1, false);
    lands(g, p, "Island", 2, false);
    lands(g, p, "Mountain", 2, false);
    lands(g, p, "Swamp", 1, false);
    mana(g, p); // (a person's mana is what is in their pool)
    m
}

/// the items on the stack as P2 gets priority over them
fn seen_items(g: &mut Game) -> Arc<Mutex<Vec<Ctx>>> {
    let seen: Arc<Mutex<Vec<Ctx>>> = Arc::default();
    let eye = seen.clone();
    watch(g, P2, move |g, r| {
        if priority(r) {
            if let Some(it) = g.stack.last() {
                eye.lock().unwrap().push(it.ctx.clone());
            }
            Answer::Action(json!({"do":"pass"}))
        } else {
            Answer::Pick(0)
        }
    });
    hand(g, P2, &["Counterspell"]);
    lands(g, P2, "Island", 2, false);
    seen
}

/// the AI's prepared-copy option of `m`, taken
fn ai_copy(g: &mut Game, p: PlayerId, m: PermId) -> bool {
    let options = g.registry.get(g.perm(m).card()).unwrap().options.unwrap();
    let Some(act) = options(g, m, p, Some(false)).unwrap().into_iter().find_map(|o| o.act) else { return false };
    sim_core::ai::act::perform(g, p, &act).unwrap()
}

#[test]
fn a_prepared_bolt_names_its_target_as_it_is_cast() {
    let mut g = game();
    let m = prepared(&mut g, P1, "Emeritus of Conflict // Lightning Bolt");
    g.player_mut(P0).life = 3;
    let seen = seen_items(&mut g);
    assert!(ai_copy(&mut g, P1, m), "{}", log(&g));
    assert!(seen.lock().unwrap().iter().any(|c| c.face == Some(P0)), "{}", log(&g));
    assert_eq!(g.player(P0).life, 0, "{}", log(&g));

    // a person's choice is on the item, and a creature gone in response takes the spell's effect with it
    let mut g = game();
    let m = prepared(&mut g, P1, "Emeritus of Conflict // Lightning Bolt");
    let angel = perm(&mut g, P0, "Ragavan, Nimble Pilferer");
    person(&mut g, P1, &["Ragavan"]);
    answer_with(&mut g, "Swords to Plowshares", "Ragavan");
    let life: Vec<i32> = [P0, P1, P2].iter().map(|&q| g.player(q).life).collect();
    let cast = sim_core::human::cards::abilities(&g, P1, m).unwrap().remove(0);
    (cast.act)(&mut g, P1, m).unwrap();
    assert!(!g.perm(angel).on_bf, "{}", log(&g));
    assert!(log(&g).contains("can no longer be targeted"), "{}", log(&g));
    assert_eq!([P1, P2].map(|q| g.player(q).life), [life[1], life[2]], "no other target: {}", log(&g));
}

#[test]
fn a_prepared_recall_names_its_player_as_it_is_cast() {
    for human in [false, true] {
        let mut g = game();
        let m = prepared(&mut g, P1, "Emeritus of Ideation // Ancestral Recall");
        let seen = seen_items(&mut g);
        let (q, held) = if human { (P0, 0) } else { (P1, 0) };
        if human {
            person(&mut g, P1, &["Tymna"]);
            let cast = sim_core::human::cards::abilities(&g, P1, m).unwrap().remove(0);
            (cast.act)(&mut g, P1, m).unwrap();
        } else {
            assert!(ai_copy(&mut g, P1, m), "{}", log(&g));
        }
        assert!(seen.lock().unwrap().iter().any(|c| c.face == Some(q)), "{human}: {}", log(&g));
        assert_eq!(g.player(q).hand.len(), held + 3, "{human}: {}", log(&g));
    }
}

#[test]
fn a_prepared_stanza_and_all_aboard_name_their_creature_as_they_are_cast() {
    for (name, label) in [
        ("Abigale, Poet Laureate // Heroic Stanza", "heroic stanza"),
        ("Skycoach Conductor // All Aboard", "all aboard"),
    ] {
        for human in [false, true] {
            let mut g = game();
            let m = prepared(&mut g, P1, name);
            // (the AI takes the Barrier; a person takes the other)
            perm(&mut g, P1, "Coral Barrier");
            let elf = perm(&mut g, P1, "Elvish Visionary");
            let seen = seen_items(&mut g);
            if human {
                use_ability(&mut g, P1, m, "prepared copy", &["Elvish Visionary"]);
            } else {
                assert!(ai_copy(&mut g, P1, m), "{label}: {}", log(&g));
            }
            let seen = seen.lock().unwrap();
            let on_item: Vec<PermId> = seen.iter().filter_map(|c| c.target).collect();
            assert!(!on_item.is_empty(), "{label} {human}: {}", log(&g));
            if human {
                assert_eq!(on_item[0], elf, "{label}: the person's choice: {}", log(&g));
            }
        }
    }
}

#[test]
fn a_prepared_reanimate_names_its_card_as_it_is_cast() {
    for human in [false, true] {
        let mut g = game();
        let m = prepared(&mut g, P1, "Grave Researcher // Reanimate");
        for name in ["Grave Titan", "Elvish Visionary"] {
            let c = take(&mut g, P0, name);
            g.player_mut(P0).gy.push(c);
        }
        let want = card(&g, if human { "Elvish Visionary" } else { "Grave Titan" });
        let seen = seen_items(&mut g);
        if human {
            use_ability(&mut g, P1, m, "prepared copy", &["Elvish Visionary"]);
        } else {
            assert!(ai_copy(&mut g, P1, m), "{}", log(&g));
        }
        assert!(seen.lock().unwrap().iter().any(|c| c.rean_target == Some(want)), "{human}: {}", log(&g));
        assert!(!g.player(P0).gy.contains(&want), "{human}: {}", log(&g));
    }
}

// ------------------------------------------------------------------ item 12: a walker's targets in graveyards
/// `name` in p's graveyard
fn bury(g: &mut Game, p: PlayerId, name: &str) -> CardId {
    let c = take(g, p, name);
    g.player_mut(p).gy.push(c);
    c
}

/// the AI's option of walker `m` for the ability `delta` (Sorin's -X: the index of the X), taken
fn ai_walker(g: &mut Game, p: PlayerId, m: PermId, delta: &str, want: CardId) -> bool {
    let name = g.perm(m).name.to_string();
    let options = g.registry.get(g.perm(m).card()).unwrap().options.unwrap();
    let act = options(g, m, p, Some(false)).unwrap().into_iter().find(|o| match &o.act {
        Some(Action::Ability { arg, .. }) if name.starts_with("Ral") => *arg == i64::from(want.0),
        Some(Action::Ability { arg, .. }) if name.starts_with("Sorin") => *arg == 3,
        _ => o.label.ends_with(delta),
    });
    let Some(o) = act else { return false };
    sim_core::ai::act::perform(g, p, &o.act.unwrap()).unwrap()
}

/// the graveyard targets of each ability item P2 saw
fn seen_cards(seen: &Arc<Mutex<Vec<Ctx>>>) -> Vec<CardId> {
    let mut out: Vec<CardId> = seen.lock().unwrap().iter().flat_map(|c| c.cards.clone()).collect();
    out.dedup();
    out
}

#[test]
fn a_walkers_graveyard_target_is_on_its_stack_item() {
    // (walker, loyalty ability, the cards in P1's graveyard, those the ability targets)
    let cases: [(&str, &str, &[&str], &[&str]); 5] = [
        ("Wrenn and Six", "+1", &["Command Tower"], &["Command Tower"]),
        ("Lord Windgrace", "-3", &["Command Tower", "Watery Grave"], &["Command Tower", "Watery Grave"]),
        ("Liliana, Death's Majesty", "-3", &["Grave Titan"], &["Grave Titan"]),
        ("Ral Zarek, Guest Lecturer", "-2", &["Elvish Visionary"], &["Elvish Visionary"]),
        ("Sorin, Vengeful Bloodlord", "-2", &["Elvish Visionary"], &["Elvish Visionary"]),
    ];
    for (name, delta, gy, want) in cases {
        for human in [false, true] {
            let mut g = game();
            let m = walker(&mut g, P1, name);
            g.perm_mut(m).loyalty = Some(8);
            for c in gy {
                bury(&mut g, P1, c);
            }
            let mut want: Vec<CardId> = want.iter().map(|x| card(&g, x)).collect();
            let seen = seen_items(&mut g);
            if human {
                if name == "Sorin, Vengeful Bloodlord" {
                    use_ability(&mut g, P1, m, "-X", &["X=2", "Elvish"]);
                } else {
                    use_ability(&mut g, P1, m, delta, gy);
                }
            } else {
                assert!(ai_walker(&mut g, P1, m, delta, want[0]), "{name}: {}", log(&g));
            }
            let mut got = seen_cards(&seen);
            got.sort_by_key(|c| c.0);
            want.sort_by_key(|c| c.0);
            assert_eq!(got, want, "{name} {human}: {}", log(&g));
            assert!(want.iter().all(|c| !g.player(P1).gy.contains(c)), "{name} {human}: {}", log(&g));
        }
    }
}

#[test]
fn bolas_names_the_card_he_takes_as_he_activates() {
    const BOLAS: &str = "Nicol Bolas, the Ravager // Nicol Bolas, the Arisen";
    for human in [false, true] {
        let mut g = game();
        let m = perm(&mut g, P1, BOLAS);
        g.perm_mut(m).loyalty = Some(7);
        bury(&mut g, P0, "Grave Titan");
        bury(&mut g, P0, "Elvish Visionary");
        let want = card(&g, if human { "Elvish Visionary" } else { "Grave Titan" });
        let seen = seen_items(&mut g);
        if human {
            use_ability(&mut g, P1, m, "-4", &["Elvish Visionary"]);
        } else {
            assert!(sim_core::dsl::use_loyalty(&mut g, P1, m, 2).unwrap(), "{}", log(&g));
        }
        assert_eq!(seen_cards(&seen), vec![want], "{human}: {}", log(&g));
        assert!(!g.player(P0).gy.contains(&want), "{human}: {}", log(&g));
        assert!(g.player(P1).perms.iter().any(|&x| g.perm(x).cd == Some(want)), "{human}: {}", log(&g));
    }
    // with no card to target it can't be activated
    let mut g = game();
    let m = perm(&mut g, P1, BOLAS);
    g.perm_mut(m).loyalty = Some(7);
    assert!(!sim_core::dsl::use_loyalty(&mut g, P1, m, 2).unwrap(), "{}", log(&g));
    assert_eq!(g.perm(m).loyalty, Some(7));
}

// ------------------------------------------------------------------ item 12: what "destroy target land" may take
/// p casts `name` at the first of `wants` offered
fn destroy_with(g: &mut Game, p: PlayerId, name: &'static str, wants: &[&'static str]) {
    let card = hand(g, p, &[name])[0];
    pool(g, p, &[('R', 5), ('C', 3)]);
    let i = g.player(p).hand.iter().position(|&c| c == card).unwrap();
    let mut wants: std::collections::VecDeque<&'static str> = wants.iter().copied().collect();
    let mut done = false;
    watch(g, p, move |_, r| {
        if priority(r) {
            let go = !done;
            done = true;
            return Answer::Action(if go { json!({"do":"cast","card":i}) } else { json!({"do":"pass"}) });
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
fn icefall_and_pillage_take_a_land_and_fissure_vent_no_basic_one() {
    for (name, land) in [("Icefall", "Island"), ("Pillage", "Command Tower")] {
        let mut g = game();
        lands(&mut g, P0, land, 1, false);
        let l = *g.player(P0).lands.last().unwrap();
        destroy_with(&mut g, P1, name, &[land]);
        assert!(!g.perm(l).on_bf, "{name}: {}", log(&g));
    }
    // Fissure Vent's land mode: a nonbasic land only
    let mut g = game();
    lands(&mut g, P0, "Island", 1, false);
    let island = *g.player(P0).lands.last().unwrap();
    lands(&mut g, P0, "Command Tower", 1, false);
    let tower = *g.player(P0).lands.last().unwrap();
    perm(&mut g, P0, "Sol Ring");
    destroy_with(&mut g, P1, "Fissure Vent", &["Sol Ring", "Island", "Command Tower"]);
    assert!(g.perm(island).on_bf && !g.perm(tower).on_bf, "{}", log(&g));
}

// ------------------------------------------------------------------ item 12: Thespian's Stage copies any land
#[test]
fn a_persons_stage_copies_the_land_they_name_and_stays_a_stage() {
    let mut g = game();
    lands(&mut g, P1, "Thespian's Stage", 1, false);
    let stage = *g.player(P1).lands.last().unwrap();
    lands(&mut g, P0, "Ancient Tomb", 1, false);
    pool(&mut g, P1, &[('C', 2)]);
    let ab = sim_core::human::abilities::land_abilities(&g, P1, stage)
        .into_iter()
        .find(|a| a.label.contains("becomes a copy"))
        .expect("the copy ability");
    person(&mut g, P1, &["Ancient Tomb"]);
    (ab.act)(&mut g, P1, stage).unwrap();
    assert_eq!(g.perm(stage).name.to_string(), "Ancient Tomb", "{}", log(&g));
    assert!(g.perm(stage).tapped);
    // it keeps the ability, and it is the Stage that goes to the graveyard
    assert!(
        sim_core::human::abilities::land_abilities(&g, P1, stage).iter().any(|a| a.label.contains("becomes a copy")),
        "{}",
        log(&g)
    );
    zones::leave(&mut g, stage).unwrap();
    assert_eq!(g.perm(stage).real_card(), card(&g, "Thespian's Stage"));
}

#[test]
fn the_ais_stage_copies_a_two_mana_land() {
    let mut g = game();
    lands(&mut g, P1, "Thespian's Stage", 1, false);
    let stage = *g.player(P1).lands.last().unwrap();
    lands(&mut g, P1, "Island", 2, false);
    lands(&mut g, P0, "Ancient Tomb", 1, false);
    g.active = Some(P0);
    let options = g.registry.get(g.perm(stage).card()).unwrap().land_options.unwrap();
    let act = options(&mut g, stage, P1, None).unwrap().into_iter().find_map(|o| o.act).expect("an option");
    assert!(sim_core::ai::act::perform(&mut g, P1, &act).unwrap(), "{}", log(&g));
    assert_eq!(g.perm(stage).name.to_string(), "Ancient Tomb", "{}", log(&g));
}

// ------------------------------------------------------------------ item 12: Void Winnower counts X
#[test]
fn under_void_winnower_x_is_held_to_an_odd_mana_value() {
    use sim_core::ai::brain::max_x;
    use sim_core::engine::cast::castable;
    let mut g = game();
    lands(&mut g, P1, "Forest", 6, false);
    let finale = hand(&mut g, P1, &["Finale of Devastation"])[0]; // {X}{G}{G}: 2 + X
    let zenith = hand(&mut g, P1, &["Green Sun's Zenith"])[0]; // {X}{G}: 1 + X
    assert_eq!([finale, zenith].map(|c| max_x(&g, P1, c, 1, false)), [4, 5]);
    perm(&mut g, P0, "Void Winnower");
    assert!(castable(&g, P1, finale, "hand") && castable(&g, P1, zenith, "hand"), "{}", log(&g));
    assert_eq!([finale, zenith].map(|c| max_x(&g, P1, c, 1, false)), [3, 4]);
    // with {G}{G} alone the even base value has no legal X
    let mut g = game();
    lands(&mut g, P1, "Forest", 2, false);
    perm(&mut g, P0, "Void Winnower");
    let finale = hand(&mut g, P1, &["Finale of Devastation"])[0];
    assert!(!castable(&g, P1, finale, "hand"));
}

#[test]
fn a_person_under_void_winnower_is_offered_only_the_legal_x() {
    let mut g = game();
    perm(&mut g, P0, "Void Winnower");
    hand(&mut g, P1, &["Finale of Devastation"]);
    pool(&mut g, P1, &[('G', 7)]);
    let offered: Arc<Mutex<Vec<String>>> = Arc::default();
    let eye = offered.clone();
    let mut done = false;
    watch(&mut g, P1, move |_, r| {
        if priority(r) {
            let go = !done;
            done = true;
            return Answer::Action(if go { json!({"do":"cast","card":0}) } else { json!({"do":"pass"}) });
        }
        eye.lock().unwrap().extend(r.choices.iter().filter(|c| c.starts_with("X = ")).cloned());
        Answer::Pick(0)
    });
    sim_core::human::human::human_main(&mut g, P1, false).unwrap();
    assert_eq!(*offered.lock().unwrap(), ["X = 1", "X = 3", "X = 5"], "{}", log(&g));
}

// ------------------------------------------------------------------ item 12: Garth's Braingeyser can deck an opponent
#[test]
fn garths_braingeyser_draws_an_opponent_out() {
    let mut g = game();
    let garth = perm(&mut g, P1, "Garth One-Eye");
    lands(&mut g, P1, "Island", 8, false);
    g.player_mut(P0).library.truncate(3);
    let options = g.registry.get(g.perm(garth).card()).unwrap().options.unwrap();
    let act = options(&mut g, garth, P1, Some(false))
        .unwrap()
        .into_iter()
        .find(|o| o.label.contains("Braingeyser"))
        .expect("an option");
    assert!(sim_core::ai::act::perform(&mut g, P1, &act.act.unwrap()).unwrap(), "{}", log(&g));
    sim_core::engine::life::check_state(&mut g).unwrap();
    assert!(!g.player(P0).alive, "{}", log(&g));
}

// ------------------------------------------------------------------ item 12: the AI copies with Rings of Brighthearth
#[test]
fn the_ais_rings_copy_its_loyalty_ability() {
    for rings in [false, true] {
        let mut g = game();
        let m = walker(&mut g, P1, "Arzakon");
        if rings {
            perm(&mut g, P1, "Rings of Brighthearth");
            lands(&mut g, P1, "Island", 2, false);
        }
        g.player_mut(P0).life = 3; // +2: 3 damage
        g.player_mut(P2).life = 30;
        let options = g.registry.get(g.perm(m).card()).unwrap().options.unwrap();
        let act = options(&mut g, m, P1, Some(false))
            .unwrap()
            .into_iter()
            .find(|o| o.label.starts_with("Arzakon +2"))
            .expect("the +2");
        assert!(sim_core::ai::act::perform(&mut g, P1, &act.act.unwrap()).unwrap(), "{}", log(&g));
        assert_eq!(log(&g).contains("Rings of Brighthearth copies"), rings, "{}", log(&g));
    }
}

// ------------------------------------------------------------------ item 12: Badgermole Cub's earthbend
#[test]
fn an_earthbent_land_adds_the_cubs_green_and_returns_tapped() {
    for human in [false, true] {
        let mut g = game();
        lands(&mut g, P1, "Forest", 1, false);
        let forest = *g.player(P1).lands.last().unwrap();
        if human {
            person(&mut g, P1, &["Forest"]);
        }
        let cub = take(&mut g, P1, "Badgermole Cub");
        zones::enter(&mut g, P1, cub, Default::default()).unwrap();
        stack::settle_stack(&mut g).unwrap();
        assert!(g.is_creature(forest) && g.perm(forest).plus == 1, "{human}: {}", log(&g));
        let unit = sim_core::engine::mana::mana_units(&g, P1, false)
            .into_iter()
            .find(|u| matches!(u.src, sim_core::engine::mana::Source::Land(l) if l == forest))
            .expect("it still taps for mana");
        // (the Cub's {G} is part of the land's own mana, `mana::adjust_mana`, not a trigger that floats it afterwards)
        assert_eq!(unit.amt, 2, "{human}: {}", log(&g));
        sim_core::engine::mana::spend_unit(&mut g, P1, unit, 1, "G").unwrap();
        sim_core::impls::lands::sac_land(&mut g, P1, forest).unwrap();
        let back = *g.player(P1).lands.last().unwrap();
        assert!(back != forest && g.perm(back).tapped && !g.is_creature(back), "{human}: {}", log(&g));
        assert!(g.player(P1).gy.is_empty(), "{human}: {}", log(&g));
    }
}

// ------------------------------------------------------------------ item 13: cast copies an effect offers a person
#[test]
fn a_person_is_asked_about_a_cipher_copy_and_aims_it() {
    for yes in [false, true] {
        let mut g = game();
        let m = perm(&mut g, P1, "Serra Angel");
        let c = take(&mut g, P1, "Hidden Strings");
        g.player_mut(P1).exile.push(c);
        g.perm_mut(m).data.set(DataKey::Cipher, Val::List(vec![Val::Card(c)]));
        let other = perm(&mut g, P0, "Grave Titan");
        let mut wants: std::collections::VecDeque<&'static str> = ["Grave Titan", "Serra Angel"].into();
        watch(&mut g, P1, move |_, r| {
            if priority(r) {
                Answer::Action(json!({"do":"pass"}))
            } else if r.prompt.starts_with("Cipher") {
                Answer::Pick(usize::from(!yes))
            } else if let Some(a) = wants.front().and_then(|w| choice(r, w)) {
                wants.pop_front();
                a
            } else {
                Answer::Pick(0)
            }
        });
        sim_core::impls::card_models3::cipher_hit(&mut g, P1, m).unwrap();
        stack::settle_stack(&mut g).unwrap();
        assert_eq!(log(&g).contains("Hidden Strings taps"), yes, "{}", log(&g));
        assert_eq!(g.perm(other).tapped, yes, "their targets: {}", log(&g));
        assert!(g.player(P1).exile.contains(&c), "{}", log(&g));
        let held = match g.perm(m).data.get(DataKey::Cipher) {
            Some(Val::List(v)) => v.len(),
            _ => 0,
        };
        assert_eq!(held, 1, "the copy is not encoded again: {}", log(&g));
    }
}

#[test]
fn a_person_is_asked_about_a_rebound_and_a_paradigm_copy() {
    // World at War's rebound is a "may"
    for yes in [false, true] {
        let mut g = game();
        let c = take(&mut g, P1, "World at War");
        g.player_mut(P1).exile.push(c);
        watch(&mut g, P1, move |_, r| {
            if priority(r) { Answer::Action(json!({"do":"pass"})) } else { Answer::Pick(usize::from(!yes)) }
        });
        let rebound = g.registry.get(c).unwrap().rebound.unwrap();
        rebound(&mut g, P1, c).unwrap();
        assert_eq!(g.player(P1).gy.contains(&c), yes, "{}", log(&g));
        assert_eq!(g.player(P1).exile.contains(&c), !yes, "{}", log(&g));
    }
    // Echocasting Symposium's paradigm copy takes the creature the person names, and stays waiting once
    let mut g = game();
    perm(&mut g, P1, "Grave Titan");
    perm(&mut g, P1, "Elvish Visionary");
    let c = take(&mut g, P1, "Echocasting Symposium");
    g.player_mut(P1).exile.push(c);
    person(&mut g, P1, &["Elvish Visionary"]);
    let rebound = g.registry.get(c).unwrap().rebound.unwrap();
    rebound(&mut g, P1, c).unwrap();
    stack::settle_stack(&mut g).unwrap();
    let visionaries = g.player(P1).perms.iter().filter(|&&m| g.perm(m).name == "Elvish Visionary").count();
    assert_eq!(visionaries, 2, "{}", log(&g));
    assert_eq!(g.player(P1).rebound, vec![c], "{}", log(&g));
    assert!(g.player(P1).exile.contains(&c), "{}", log(&g));
}

// ------------------------------------------------------------------ item 13: a card lent through the hand is not fused
#[test]
fn wear_tear_cast_from_exile_is_not_fused() {
    for from in ["hand", "exile"] {
        let mut g = game();
        let ring = perm(&mut g, P0, "Sol Ring");
        let rhystic = perm(&mut g, P0, "Rhystic Study");
        lands(&mut g, P1, "Plateau", 4, false);
        let c = take(&mut g, P1, "Wear // Tear");
        g.player_mut(P1).exile.push(c);
        // (the cost of the first half is the effect's to pay or waive; the fused {W} is what is at stake)
        let aimed = Ctx { target: Some(ring), ..Ctx::default() };
        let _ = cast::cast_held(&mut g, P1, c, "hand", from, aimed, |h| {
            h.player_mut(P1).exile.retain(|&x| x != c);
            h.player_mut(P1).hand.push(c);
            Ok(true)
        })
        .unwrap();
        stack::settle_stack(&mut g).unwrap();
        let gone = [ring, rhystic].iter().filter(|&&m| !g.perm(m).on_bf).count();
        assert_eq!(gone, if from == "hand" { 2 } else { 1 }, "{from}: {}", log(&g));
    }
}

// ------------------------------------------------------------------ B: an overload card cast for nothing needs a target
#[test]
fn a_free_overload_card_with_no_target_is_not_cast() {
    for (name, theirs) in
        [("Cyclonic Rift", false), ("Winds of Abandon", false), ("Vandalblast", false), ("Cyclonic Rift", true)]
    {
        let mut g = game();
        if theirs {
            perm(&mut g, P0, "Sol Ring");
        }
        let c = take(&mut g, P1, name);
        g.player_mut(P1).exile.push(c);
        let out = cast::cast_held(&mut g, P1, c, "hand", "exile", Ctx::default(), |h| {
            h.player_mut(P1).exile.retain(|&x| x != c);
            h.player_mut(P1).hand.push(c);
            Ok(true)
        })
        .unwrap();
        assert_eq!(out.was_cast(), theirs, "{name}: {}", log(&g));
    }
}

// ------------------------------------------------------------------ item 13: Panoptic Mirror, Garth, a copy's kicker
#[test]
fn a_person_chooses_the_mirrors_card_and_its_copys_target() {
    for take_it in [false, true] {
        let mut g = game();
        let mirror = perm(&mut g, P1, "Panoptic Mirror");
        let angel = perm(&mut g, P0, "Serra Angel");
        let titan = perm(&mut g, P0, "Grave Titan");
        for name in ["Counterspell", "Swords to Plowshares"] {
            let c = take(&mut g, P1, name);
            g.player_mut(P1).exile.push(c);
            g.imprint.push((mirror, c));
        }
        mana(&mut g, P1);
        let first = if take_it { "Swords to Plowshares" } else { "none" };
        person(&mut g, P1, &[first, "Serra Angel"]);
        sim_core::impls::mine::mirror_upkeep(&mut g, P1).unwrap();
        stack::settle_stack(&mut g).unwrap();
        assert_eq!(g.perm(angel).on_bf, !take_it, "{}", log(&g));
        assert!(g.perm(titan).on_bf, "{}", log(&g));
        assert_eq!(g.player(P1).exile.len(), 2, "the cards stay under the Mirror: {}", log(&g));
    }
}

#[test]
fn a_person_aims_garths_copy() {
    let mut g = game();
    let garth = perm(&mut g, P1, "Garth One-Eye");
    g.perm_mut(garth).sick = false;
    let ring = perm(&mut g, P0, "Sol Ring");
    let study = perm(&mut g, P0, "Rhystic Study");
    mana(&mut g, P1);
    use_ability(&mut g, P1, garth, "Disenchant", &["cast Disenchant", "Sol Ring"]);
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(ring).on_bf && g.perm(study).on_bf, "{}", log(&g));
}

#[test]
fn a_person_may_kick_a_cast_copy() {
    for kick in [false, true] {
        let mut g = game();
        let c = take(&mut g, P1, "Orim's Chant");
        g.player_mut(P1).exile.push(c);
        mana(&mut g, P1);
        person(&mut g, P1, &["Tymna", if kick { "kick it" } else { "no kicker" }]);
        cast::copy_spell(&mut g, P1, c, None, true).unwrap();
        stack::settle_stack(&mut g).unwrap();
        assert!(log(&g).contains("can't cast spells this turn (Orim's Chant)"), "{}", log(&g));
        assert_eq!(log(&g).contains("kicked Orim's Chant"), kick, "{}", log(&g));
    }
}

// ------------------------------------------------------------------ item 13: Commandeer
/// p answers the first spell on the stack with their card (Commandeer), then takes `wants` in turn; every question asked
/// is kept
fn take_over(g: &mut Game, p: PlayerId, wants: &[&'static str]) -> Arc<Mutex<Vec<String>>> {
    hand(g, p, &["Commandeer"]);
    pool(g, p, &[('U', 7)]);
    let asked: Arc<Mutex<Vec<String>>> = Arc::default();
    let eye = asked.clone();
    let mut wants: std::collections::VecDeque<_> = wants.to_vec().into();
    let mut done = false;
    watch(g, p, move |g, r| {
        if priority(r) {
            let go = !done && !g.stack.is_empty();
            done |= go;
            return Answer::Action(if go { json!({"do":"cast","card":0}) } else { json!({"do":"pass"}) });
        }
        eye.lock().unwrap().push(format!("{} {:?}", r.prompt, r.choices));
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
    asked
}

#[test]
fn a_commandeered_modal_spell_takes_new_targets_for_each_mode() {
    let mut g = game();
    let (ring, angel) = (perm(&mut g, P1, "Sol Ring"), perm(&mut g, P1, "Serra Angel"));
    let (vault, titan) = (perm(&mut g, P2, "Mana Vault"), perm(&mut g, P2, "Grave Titan"));
    let c = take(&mut g, P2, "Casualties of War");
    g.player_mut(P2).hand.push(c); // (the AI aims it at P1's two)
    let asked = take_over(&mut g, P1, &["Mana Vault", "Grave Titan"]);
    cast::cast_card(&mut g, P2, c, "hand", Ctx::default()).unwrap();
    stack::settle_stack(&mut g).unwrap();
    let asked = asked.lock().unwrap().join("\n");
    assert!(g.perm(ring).on_bf && g.perm(angel).on_bf, "{asked}\n{}", log(&g));
    assert!(!g.perm(vault).on_bf && !g.perm(titan).on_bf, "{asked}\n{}", log(&g));
}

#[test]
fn a_commandeered_divided_spell_keeps_off_its_new_controller() {
    let mut g = game();
    let angel = perm(&mut g, P1, "Serra Angel");
    let visionary = perm(&mut g, P1, "Llanowar Elves");
    let elf = perm(&mut g, P2, "Llanowar Elves");
    let c = take(&mut g, P2, "Pyrokinesis");
    g.player_mut(P2).hand.push(c);
    let asked = take_over(&mut g, P1, &["Llanowar Elves (Zirda"]);
    cast::cast_card(&mut g, P2, c, "hand", Ctx { target: Some(angel), ..Ctx::default() }).unwrap();
    stack::settle_stack(&mut g).unwrap();
    let asked = asked.lock().unwrap().join("\n");
    assert!(g.perm(angel).on_bf && g.perm(visionary).on_bf, "{asked}\n{}", log(&g));
    assert!(!g.perm(elf).on_bf, "{asked}\n{}", log(&g));
}

#[test]
fn a_commandeered_reanimation_reads_your_graveyard_as_its_new_controllers() {
    for retarget in [false, true] {
        let mut g = game();
        let angel = take(&mut g, P2, "Serra Angel");
        g.player_mut(P2).gy.push(angel);
        let titan = take(&mut g, P1, "Grave Titan");
        g.player_mut(P1).gy.push(titan);
        let c = take(&mut g, P2, "Zombify");
        g.player_mut(P2).hand.push(c);
        let second = if retarget { "Grave Titan" } else { "keep" };
        let asked = take_over(&mut g, P1, &[second]);
        let ctx = Ctx { rean_target: Some(angel), rean_src: Some(P2), ..Ctx::default() };
        cast::cast_card(&mut g, P2, c, "hand", ctx).unwrap();
        stack::settle_stack(&mut g).unwrap();
        let asked = asked.lock().unwrap().join("\n");
        assert_eq!(has_perm(&g, P1, "Grave Titan"), retarget, "{asked}\n{}", log(&g));
        assert!(!has_perm(&g, P1, "Serra Angel") && !has_perm(&g, P2, "Serra Angel"), "{asked}\n{}", log(&g));
        assert!(g.player(P2).gy.contains(&angel), "{}", log(&g));
    }
}

// ------------------------------------------------------------------ item 13: Settle the Wreckage's land search
/// P1 settles P0's attacking Angel
fn settle(g: &mut Game) -> PermId {
    g.active = Some(P0);
    g.step = Step::Combat;
    let a = perm(g, P0, "Serra Angel");
    g.in_combat = vec![a];
    let c = take(g, P1, "Settle the Wreckage");
    g.player_mut(P1).hand.push(c);
    cast::cast_card(g, P1, c, "hand", Ctx { victim: Some(P0), ..Ctx::default() }).unwrap();
    stack::settle_stack(g).unwrap();
    a
}

#[test]
fn opposition_agent_takes_a_persons_settle_land() {
    for agent in [false, true] {
        let mut g = game();
        if agent {
            perm(&mut g, P1, "Opposition Agent");
        }
        let plains = take(&mut g, P0, "Plains");
        g.player_mut(P0).library.push(plains);
        watch(&mut g, P0, |_, r| {
            if priority(r) {
                Answer::Action(json!({"do":"pass"}))
            } else {
                choice(r, "Plains").unwrap_or(Answer::Pick(0))
            }
        });
        let had = g.player(P0).lands.len();
        let a = settle(&mut g);
        assert!(!g.perm(a).on_bf, "{}", log(&g));
        assert_eq!(g.player(P0).lands.len(), had + usize::from(!agent), "{}", log(&g));
        assert_eq!(g.player(P1).agent_ids.len(), usize::from(agent), "{}", log(&g));
    }
}

#[test]
fn a_person_may_decline_settles_search() {
    let mut g = game();
    watch(&mut g, P0, |_, r| {
        if priority(r) {
            Answer::Action(json!({"do":"pass"}))
        } else {
            choice(r, "find nothing").unwrap_or(Answer::Pick(0))
        }
    });
    let had = (g.player(P0).lands.len(), g.player(P0).library.len());
    let a = settle(&mut g);
    assert!(!g.perm(a).on_bf, "{}", log(&g));
    assert_eq!((g.player(P0).lands.len(), g.player(P0).library.len()), had, "{}", log(&g));
}

#[test]
fn aven_mindcensor_limits_settles_search_to_the_top_four() {
    let mut g = game();
    perm(&mut g, P1, "Aven Mindcensor");
    let filler = g.db.id("Sol Ring").unwrap();
    let plains = take(&mut g, P0, "Plains");
    g.player_mut(P0).library = vec![plains, filler, filler, filler, filler]; // (the top card is the last)
    let had = g.player(P0).lands.len();
    let a = settle(&mut g);
    assert!(!g.perm(a).on_bf, "{}", log(&g));
    assert_eq!(g.player(P0).lands.len(), had, "{}", log(&g));
}

/// the attacker exiled in the declare attackers window deals no combat damage
#[test]
fn settled_attackers_deal_no_combat_damage() {
    for cast_it in [false, true] {
        let mut g = game();
        g.active = Some(P0);
        g.step = Step::Combat;
        let a = perm(&mut g, P0, "Serra Angel");
        g.in_combat = vec![a];
        hand(&mut g, P1, &["Settle the Wreckage"]);
        mana(&mut g, P1);
        let mut done = !cast_it;
        watch(&mut g, P1, move |_, r| {
            if priority(r) {
                let go = !std::mem::replace(&mut done, true);
                Answer::Action(if go { json!({"do":"cast","card":0}) } else { json!({"do":"pass"}) })
            } else {
                choice(r, "Tymna").unwrap_or(Answer::Pick(0))
            }
        });
        let life = g.player(P1).life;
        sim_core::engine::combat::resolve_combat(&mut g, P0, &[a], P1, &[]).unwrap();
        assert_eq!(g.perm(a).on_bf, !cast_it, "{}", log(&g));
        assert_eq!(g.player(P1).life, life - if cast_it { 0 } else { 4 }, "{}", log(&g));
    }
}

// ------------------------------------------------------------------ item 13: regeneration and umbra armor
#[test]
fn umbra_armor_and_a_shield_each_save_once() {
    let mut g = game();
    let m = perm(&mut g, P0, "Serra Angel");
    let a = perm(&mut g, P0, "Hyena Umbra");
    g.perm_mut(a).attached = Some(m);
    g.auras.push(a);
    let turn = Val::Stamp(g.turn_stamp());
    g.perm_mut(m).data.set(DataKey::RegenShield, turn);
    sim_core::human::combos::mark(&mut g, m, 3);
    zones::die(&mut g, m, "destroy").unwrap();
    assert!(g.perm(m).on_bf && !g.perm(a).on_bf, "{}", log(&g));
    assert_eq!(sim_core::human::combos::marked(&g, m), 0, "umbra armor removes its damage: {}", log(&g));
    sim_core::human::combos::mark(&mut g, m, 3);
    zones::die(&mut g, m, "destroy").unwrap();
    assert!(g.perm(m).on_bf && g.perm(m).tapped, "the shield is still there: {}", log(&g));
    assert_eq!(sim_core::human::combos::marked(&g, m), 0, "regeneration removes its damage: {}", log(&g));
    zones::die(&mut g, m, "destroy").unwrap();
    assert!(!g.perm(m).on_bf, "{}", log(&g));
}

#[test]
fn a_free_fused_wear_tear_under_a_tax_costs_no_white() {
    let mut g = game();
    perm(&mut g, P0, "Thalia, Guardian of Thraben");
    let (ring, arena) = (perm(&mut g, P0, "Sol Ring"), perm(&mut g, P0, "Phyrexian Arena"));
    let c = take(&mut g, P1, "Wear // Tear");
    g.player_mut(P1).hand.push(c);
    person(&mut g, P1, &["Phyrexian Arena"]);
    pool(&mut g, P1, &[('W', 1)]);
    let aimed = Ctx { target: Some(ring), ..Ctx::default() };
    let _ = cast::cast_held(&mut g, P1, c, "hand", "hand", aimed, |_| Ok(true)).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(ring).on_bf && !g.perm(arena).on_bf, "{}", log(&g));
    assert_eq!(g.player(P1).pool.total(), 1, "{}", log(&g));
}

// ------------------------------------------------------------------ item 13: the single-target redirects, by a person
/// P0 casts Swords to Plowshares at P1's Angel; p takes `action` once it may, and `wants` in turn
fn redirect_swords(
    g: &mut Game,
    p: PlayerId,
    action: serde_json::Value,
    wants: &[&'static str],
) -> (PermId, Arc<Mutex<Vec<String>>>) {
    let angel = perm(g, P1, "Serra Angel");
    let asked: Arc<Mutex<Vec<String>>> = Arc::default();
    let eye = asked.clone();
    let mut wants: std::collections::VecDeque<_> = wants.to_vec().into();
    let mut done = false;
    watch(g, p, move |g, r| {
        if priority(r) {
            let go = !done && !g.stack.is_empty();
            done |= go;
            return Answer::Action(if go { action.clone() } else { json!({"do":"pass"}) });
        }
        eye.lock().unwrap().push(format!("{} {:?}", r.prompt, r.choices));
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
    let c = take(g, P0, "Swords to Plowshares");
    g.player_mut(P0).hand.push(c);
    cast::cast_card(g, P0, c, "hand", Ctx { target: Some(angel), ..Ctx::default() }).unwrap();
    stack::settle_stack(g).unwrap();
    (angel, asked)
}

#[test]
fn a_person_moves_swords_with_each_redirect_spell() {
    for name in ["Misdirection", "Redirect Lightning", "Bolt Bend"] {
        let mut g = game();
        let titan = perm(&mut g, P2, "Grave Titan");
        let c = take(&mut g, P1, name);
        g.player_mut(P1).hand.push(c);
        mana(&mut g, P1);
        let (angel, asked) = redirect_swords(&mut g, P1, json!({"do":"cast","card":0}), &["Grave Titan"]);
        let asked = asked.lock().unwrap().join("\n");
        assert!(g.perm(angel).on_bf && !g.perm(titan).on_bf, "{name}: {asked}\n{}", log(&g));
    }
}

#[test]
fn a_person_moves_swords_onto_spellskite() {
    let mut g = game();
    let skite = perm(&mut g, P1, "Spellskite");
    mana(&mut g, P1);
    let i = g.player(P1).perms.iter().position(|&x| x == skite).unwrap();
    let (angel, asked) = redirect_swords(&mut g, P1, json!({"do":"use","perm":i}), &["Swords"]);
    let asked = asked.lock().unwrap().join("\n");
    assert!(g.perm(angel).on_bf && !g.perm(skite).on_bf, "{asked}\n{}", log(&g));
}

#[test]
fn a_persons_hydroelectric_specimen_takes_swords() {
    let mut g = game();
    let c = take(&mut g, P1, "Hydroelectric Specimen // Hydroelectric Laboratory");
    g.player_mut(P1).hand.push(c);
    mana(&mut g, P1);
    let (angel, asked) = redirect_swords(&mut g, P1, json!({"do":"cast","card":0}), &["Swords"]);
    let asked = asked.lock().unwrap().join("\n");
    assert!(g.perm(angel).on_bf, "{asked}\n{}", log(&g));
    assert!(!has_perm(&g, P1, "Hydroelectric Specimen"), "{asked}\n{}", log(&g));
}

// ------------------------------------------------------------------ item 13: a shrink after a flicker
#[test]
fn a_flickered_creature_sheds_its_shrink() {
    for name in ["Drown in Ichor", "Phyresis Outbreak"] {
        let mut g = game();
        let titan = perm(&mut g, P0, "Grave Titan");
        let c = take(&mut g, P1, name);
        g.player_mut(P1).hand.push(c);
        let ctx = if name == "Drown in Ichor" { Ctx { target: Some(titan), ..Ctx::default() } } else { Ctx::default() };
        cast::cast_card(&mut g, P1, c, "hand", ctx).unwrap();
        stack::settle_stack(&mut g).unwrap();
        let shrunk = sim_core::engine::values::etgh(&g, titan);
        assert!(shrunk < 6, "{name}: {shrunk}: {}", log(&g));
        let e = take(&mut g, P0, "Ephemerate");
        g.player_mut(P0).hand.push(e);
        cast::cast_card(&mut g, P0, e, "hand", Ctx { target: Some(titan), ..Ctx::default() }).unwrap();
        stack::settle_stack(&mut g).unwrap();
        let now = g.player(P0).perms.iter().copied().find(|&m| g.perm(m).name == "Grave Titan").unwrap();
        assert_eq!(sim_core::engine::values::etgh(&g, now), 6, "{name}: {}", log(&g));
    }
}

// ------------------------------------------------------------------ item 13: only a spell to aim at
#[test]
fn a_person_aims_sink_and_setback_at_a_spell_alone() {
    for name in ["Sink into Stupor // Soporific Springs", "Sudden Setback"] {
        let mut g = game();
        let c = take(&mut g, P1, name);
        g.player_mut(P1).hand.push(c);
        mana(&mut g, P1);
        let (angel, asked) = redirect_swords(&mut g, P1, json!({"do":"cast","card":0}), &["Swords"]);
        let asked = asked.lock().unwrap().join("\n");
        assert!(g.perm(angel).on_bf, "{name}: {asked}\n{}", log(&g));
        assert!(!g.player(P0).gy.iter().any(|&x| &*g.db.get(x).name == "Swords to Plowshares"), "{}", log(&g));
    }
}

// ------------------------------------------------------------------ B: what a spell's words ask for before it is cast
fn may_cast(g: &mut Game, name: &str) -> bool {
    let c = take(g, P1, name);
    g.player_mut(P1).hand.push(c);
    let ok = cast::will_cast(g, P1, c, "hand", "hand", &mut Ctx::default()).unwrap();
    g.player_mut(P1).hand.retain(|&x| x != c);
    ok
}

#[test]
fn second_faces_and_splits_need_their_targets() {
    let mut g = game();
    lands(&mut g, P1, "Plains", 1, false);
    for name in [
        "Fell the Profane // Fell Mire",
        "Malakir Rebirth // Malakir Mire",
        "Razorgrass Ambush // Razorgrass Field",
        "Sink into Stupor // Soporific Springs",
        "Spite // Malice",
        "Wear // Tear",
    ] {
        assert!(!may_cast(&mut g, name), "{name}");
    }
}

#[test]
fn attacking_or_blocking_and_unblocked_are_as_the_words_say() {
    let mut g = game();
    let (a, b) = (perm(&mut g, P0, "Serra Angel"), perm(&mut g, P2, "Grave Titan"));
    assert!(!may_cast(&mut g, "Gideon's Reproach") && !may_cast(&mut g, "Curtain of Light"));
    g.in_combat = vec![a];
    assert!(may_cast(&mut g, "Gideon's Reproach"));
    assert!(!may_cast(&mut g, "Curtain of Light"), "no blockers declared yet");
    g.unblocked = vec![a];
    assert!(may_cast(&mut g, "Curtain of Light"));
    // a blocker alone (the attacker has protection)
    g.unblocked.clear();
    g.perm_mut(a).phased = true;
    g.blocking = vec![b];
    assert!(may_cast(&mut g, "Gideon's Reproach"));
    g.in_combat.clear();
    assert!(!may_cast(&mut g, "Gideon's Reproach"), "a stale blocker record after combat");
}

#[test]
fn a_person_may_cast_curtain_of_light_once_blockers_are_declared() {
    let mut g = game();
    g.active = Some(P0);
    g.step = Step::Combat;
    let a = perm(&mut g, P0, "Serra Angel");
    g.in_combat = vec![a];
    let c = take(&mut g, P1, "Curtain of Light");
    g.player_mut(P1).hand.push(c);
    mana(&mut g, P1);
    let offered: Arc<Mutex<Vec<bool>>> = Arc::default();
    let eye = offered.clone();
    watch(&mut g, P1, move |g, r| {
        if priority(r) {
            let open = !g.unblocked.is_empty();
            let first = eye.lock().unwrap().iter().all(|&x| !x);
            eye.lock().unwrap().push(open);
            Answer::Action(if open && first { json!({"do":"cast","card":0}) } else { json!({"do":"pass"}) })
        } else {
            Answer::Pick(0)
        }
    });
    sim_core::engine::combat::resolve_combat(&mut g, P0, &[a], P1, &[]).unwrap();
    assert!(g.player(P1).gy.contains(&c), "{}", log(&g));
}

#[test]
fn reenact_the_crime_needs_a_card_put_there_this_turn() {
    let mut g = game();
    let angel = take(&mut g, P0, "Serra Angel");
    g.player_mut(P0).gy.push(angel);
    for q in [P0, P1, P2] {
        g.player_mut(q).gy_start = g.player(q).gy.clone();
    }
    assert!(!may_cast(&mut g, "Reenact the Crime"));
    let titan = take(&mut g, P2, "Grave Titan");
    g.player_mut(P2).gy.push(titan);
    assert!(may_cast(&mut g, "Reenact the Crime"));
}

#[test]
fn drown_in_the_loch_and_sink_read_their_limits() {
    let mut g = game();
    perm(&mut g, P0, "Serra Angel");
    assert!(!may_cast(&mut g, "Drown in the Loch"), "an empty graveyard");
    for _ in 0..6 {
        let c = take(&mut g, P0, "Sol Ring");
        g.player_mut(P0).gy.push(c);
    }
    assert!(may_cast(&mut g, "Drown in the Loch"));
}

/// a person's cast-a-copy route asks too: with nothing to aim at, the copy is not cast
#[test]
fn a_persons_copy_with_no_target_is_not_cast() {
    for name in ["Act of Treason", "Swords to Plowshares", "Cyclonic Rift", "Fell the Profane // Fell Mire"] {
        let mut g = game();
        let c = take(&mut g, P1, name);
        g.player_mut(P1).exile.push(c);
        mana(&mut g, P1);
        person(&mut g, P1, &[]);
        cast::copy_spell(&mut g, P1, c, None, true).unwrap();
        stack::settle_stack(&mut g).unwrap();
        assert!(!log(&g).contains(&format!("casts {name}")), "{name}: {}", log(&g));
        assert!(!log(&g).contains("casts a copy of"), "{name}: {}", log(&g));
    }
}

// ------------------------------------------------------------------ C: an Army under a static -X/-X
#[test]
fn an_army_dies_to_a_static_shrink() {
    let mut g = game();
    zones::amass(&mut g, P0, 2).unwrap();
    let army = *g.player(P0).perms.iter().find(|&&m| g.perm(m).army).unwrap();
    sim_core::engine::life::check_state(&mut g).unwrap();
    assert!(g.perm(army).on_bf, "{}", log(&g));
    perm(&mut g, P1, "Elesh Norn, Grand Cenobite");
    sim_core::engine::life::check_state(&mut g).unwrap();
    assert!(!g.perm(army).on_bf, "a 2/2 under -2/-2: {}", log(&g));
}

// ------------------------------------------------------------------ C: a person's target for the eight cards
#[test]
fn a_person_names_the_permanent_agent_of_treachery_takes() {
    let mut g = game();
    perm(&mut g, P0, "Grave Titan");
    let ring = perm(&mut g, P0, "Sol Ring");
    person(&mut g, P1, &["Sol Ring"]);
    let c = take(&mut g, P1, "Agent of Treachery");
    zones::enter(&mut g, P1, c, zones::Enter::default()).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(g.player(P1).perms.contains(&ring), "{}", log(&g));
}

#[test]
fn a_person_names_what_oath_of_teferi_and_frost_titan_take() {
    let mut g = game();
    let angel = perm(&mut g, P1, "Serra Angel");
    let ring = perm(&mut g, P1, "Sol Ring");
    person(&mut g, P1, &["Sol Ring"]);
    let c = take(&mut g, P1, "Oath of Teferi");
    zones::enter(&mut g, P1, c, zones::Enter::default()).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(g.perm(angel).on_bf && !g.perm(ring).on_bf, "{}", log(&g));

    let mut g = game();
    perm(&mut g, P0, "Grave Titan");
    let study = perm(&mut g, P0, "Rhystic Study");
    person(&mut g, P1, &["Rhystic Study"]);
    let c = take(&mut g, P1, "Frost Titan");
    zones::enter(&mut g, P1, c, zones::Enter::default()).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(g.perm(study).tapped, "{}", log(&g));
}

#[test]
fn a_person_names_what_teferis_emblem_exiles() {
    let mut g = game();
    let titan = perm(&mut g, P0, "Grave Titan");
    lands(&mut g, P0, "Plains", 1, false);
    let plains = g.player(P0).lands[0];
    g.player_mut(P1).emblems.push("teferi");
    person(&mut g, P1, &["Plains"]);
    sim_core::impls::rules::emblem_draw(&mut g, P1).unwrap();
    assert!(g.perm(titan).on_bf && !g.perm(plains).on_bf, "{}", log(&g));
}

#[test]
fn a_person_names_what_flash_photography_copies() {
    let mut g = game();
    perm(&mut g, P0, "Grave Titan");
    perm(&mut g, P0, "Sol Ring");
    let c = take(&mut g, P1, "Flash Photography");
    g.player_mut(P1).hand.push(c);
    mana(&mut g, P1);
    let mut done = false;
    watch(&mut g, P1, move |_, r| {
        if priority(r) {
            let go = !std::mem::replace(&mut done, true);
            Answer::Action(if go { json!({"do":"cast","card":0}) } else { json!({"do":"pass"}) })
        } else {
            choice(r, "Sol Ring").unwrap_or(Answer::Pick(0))
        }
    });
    sim_core::human::human::human_main(&mut g, P1, false).unwrap();
    assert!(has_perm(&g, P1, "Sol Ring") && !has_perm(&g, P1, "Grave Titan"), "{}", log(&g));
}

#[test]
fn a_person_uses_koma_and_the_staff() {
    let mut g = game();
    let koma = perm(&mut g, P1, "Koma, Cosmos Serpent");
    let coil = sim_core::engine::zones::make_tokens(
        &mut g,
        P1,
        zones::Tokens { types: vec!["serpent"], ..zones::Tokens::new(1, 3) },
    )
    .unwrap();
    let ring = perm(&mut g, P0, "Sol Ring");
    // Koma does not act on its own for a person
    sim_core::engine::combat::combat(&mut g, P0).unwrap();
    use_ability(&mut g, P1, koma, "tap target", &["Sol Ring", "Serpent"]);
    stack::settle_stack(&mut g).unwrap();
    assert!(g.perm(ring).tapped, "{coil:?}: {}", log(&g));
    assert_eq!(g.player(P1).perms.iter().filter(|&&m| g.perm(m).token).count(), 0, "{}", log(&g));

    let mut g = game();
    let staff = perm(&mut g, P1, "Staff of Compleation");
    let angel = perm(&mut g, P1, "Serra Angel");
    use_ability(&mut g, P1, staff, "destroy target", &["Serra Angel"]);
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(angel).on_bf && g.perm(staff).tapped, "{}", log(&g));
}

#[test]
fn a_person_names_what_forum_familiar_returns() {
    let mut g = game();
    let angel = perm(&mut g, P1, "Serra Angel");
    let ring = perm(&mut g, P1, "Sol Ring");
    mana(&mut g, P1);
    lands(&mut g, P1, "Plains", 1, false);
    let plains = g.player(P1).lands[0];
    let c = take(&mut g, P1, "Forum Familiar");
    let fam = sim_core::impls::galadriel::enter_face_down(&mut g, P1, c).unwrap();
    use_ability(&mut g, P1, fam, "face up", &["Plains"]);
    stack::settle_stack(&mut g).unwrap();
    assert!(g.perm(angel).on_bf && g.perm(ring).on_bf && !g.perm(plains).on_bf, "{}", log(&g));
}

#[test]
fn a_person_copies_a_token_or_a_land() {
    for (name, wants) in [("Flash Photography", "Plains"), ("Heat Shimmer", "Serpent")] {
        let mut g = game();
        perm(&mut g, P0, "Grave Titan");
        lands(&mut g, P0, "Plains", 1, false);
        sim_core::engine::zones::make_tokens(
            &mut g,
            P0,
            zones::Tokens { types: vec!["serpent"], ..zones::Tokens::new(1, 3) },
        )
        .unwrap();
        let c = take(&mut g, P1, name);
        g.player_mut(P1).hand.push(c);
        mana(&mut g, P1);
        let mut done = false;
        watch(&mut g, P1, move |_, r| {
            if priority(r) {
                let go = !std::mem::replace(&mut done, true);
                Answer::Action(if go { json!({"do":"cast","card":0}) } else { json!({"do":"pass"}) })
            } else {
                choice(r, wants).unwrap_or(Answer::Pick(0))
            }
        });
        sim_core::human::human::human_main(&mut g, P1, false).unwrap();
        let mine = g.player(P1).perms.iter().chain(g.player(P1).lands.iter()).copied();
        let made: Vec<_> = mine.filter(|&m| g.perm(m).token).map(|m| g.perm(m).name.to_string()).collect();
        assert!(!made.is_empty() && !made.iter().any(|n| n.contains("Titan")), "{name}: {made:?}\n{}", log(&g));
    }
}

#[test]
fn a_persons_koma_shields_only_when_they_say() {
    for yes in [false, true] {
        let mut g = game();
        let koma = perm(&mut g, P1, "Koma, Cosmos Serpent");
        let coil = zones::Tokens { types: vec!["serpent"], ..zones::Tokens::new(1, 3) };
        zones::make_tokens(&mut g, P1, coil).unwrap();
        watch(&mut g, P1, move |_, r| {
            if priority(r) {
                return Answer::Action(json!({"do":"pass"}));
            }
            choice(r, if yes { "yes" } else { "no" }).unwrap_or(Answer::Pick(0))
        });
        zones::die(&mut g, koma, "destroy").unwrap();
        assert_eq!(g.perm(koma).on_bf, yes, "{yes}: {}", log(&g));
        let tokens = g.player(P1).perms.iter().filter(|&&m| g.perm(m).token).count();
        assert_eq!(tokens, usize::from(!yes), "{yes}: {}", log(&g));
    }

    let mut g = game();
    let koma = perm(&mut g, P1, "Koma, Cosmos Serpent");
    let coil = zones::Tokens { types: vec!["serpent"], ..zones::Tokens::new(1, 3) };
    zones::make_tokens(&mut g, P1, coil).unwrap();
    use_ability(&mut g, P1, koma, "indestructible", &["Serpent"]);
    stack::settle_stack(&mut g).unwrap();
    assert!(g.perm(koma).eot_kw.contains(&"indestructible"), "{}", log(&g));
}

/// the trigger is its own object: it resolves after the Cub has left (CR 113.7a)
#[test]
fn the_cub_earthbends_though_it_left_in_response() {
    let mut g = game();
    lands(&mut g, P1, "Forest", 1, false);
    let forest = g.player(P1).lands[0];
    answer_with(&mut g, "Swords to Plowshares", "Badgermole Cub");
    let c = take(&mut g, P1, "Badgermole Cub");
    let cub = zones::enter(&mut g, P1, c, zones::Enter::default()).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!g.perm(cub).on_bf, "{}", log(&g));
    assert!(g.perm(forest).data.truthy(DataKey::Earthbent), "{}", log(&g));
}
