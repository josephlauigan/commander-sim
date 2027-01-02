//! The sixth review of the counterspell, redirect and priority-stop set: the casts and effects beyond its own tests.
mod play_common;

use play_common::*;
use sim_core::ai::brain;
use sim_core::engine::cast::{self, CastOutcome};
use sim_core::engine::stack;
use sim_core::engine::zones::{self, Enter};
use sim_core::hooks::Action;
use sim_core::state::{CastLock, Ctx, DataKey, LockEnd, LockKind, Step, Val};
use std::sync::{Arc, Mutex};

fn game() -> Game {
    let mut g = table(&["tymna_esior", "seph", "loot_retired"]);
    g.active = Some(P1);
    g.step = Step::Main1;
    for p in [P0, P1, P2] {
        g.player_mut(p).hand.clear();
    }
    g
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

fn is_priority(r: &Request) -> bool {
    r.kind == "priority" || r.kind == "respond"
}

fn silence(g: &mut Game, p: PlayerId) {
    let end = LockEnd::Turn(g.turn_stamp());
    g.player_mut(p).cast_locks.push(CastLock { kind: LockKind::AllSpells, end });
    g.locks_used = true;
}

/// what permanent (or land) `m` offers its controller p, at each window
fn options(g: &mut Game, p: PlayerId, m: PermId) -> Vec<sim_core::hooks::Opt> {
    let imp = g.registry.get(g.perm(m).card()).copied().unwrap();
    let f = imp.options.or(imp.land_options).expect("it has abilities");
    [Some(false), Some(true), None].into_iter().flat_map(|post| f(g, m, p, post).unwrap()).collect()
}

/// the action of the first of them whose label holds `want`
fn option_of(g: &mut Game, p: PlayerId, m: PermId, want: &str) -> Action {
    let all = options(g, p, m);
    let labels: Vec<String> = all.iter().map(|o| o.label.clone()).collect();
    all.into_iter().find(|o| o.label.contains(want)).unwrap_or_else(|| panic!("no {want:?}: {labels:?}")).act.unwrap()
}

fn perform(g: &mut Game, p: PlayerId, a: &Action) {
    sim_core::ai::act::perform(g, p, a).unwrap();
    stack::settle_stack(g).unwrap();
}

fn untapped_lands(g: &Game, p: PlayerId) -> usize {
    g.player(p).lands.iter().filter(|&&m| !g.perm(m).tapped).count()
}

/// a refused cast takes nothing and pays nothing
#[test]
fn a_forbidden_held_cast_takes_nothing() {
    let mut g = game();
    silence(&mut g, P1);
    let c = hand(&mut g, P1, &["Night's Whisper"])[0];
    let took = std::cell::Cell::new(false);
    let r = cast::cast_held(&mut g, P1, c, "hand", "hand", Ctx::default(), |_| {
        took.set(true);
        Ok(true)
    })
    .unwrap();
    assert_eq!(r, CastOutcome::NotCast);
    assert!(!took.get(), "the card was taken or paid for");
    assert!(g.player(P1).hand.contains(&c));
}

/// a card its caller already took out of its zone stays exiled, and what was spent on it is not the next spell's
#[test]
fn a_refused_cast_of_a_taken_card_exiles_it_and_forgets_the_payment() {
    let mut g = game();
    silence(&mut g, P1);
    let c = take(&mut g, P1, "Night's Whisper");
    g.mana_spent = 2;
    g.treasure_paid = 1;
    assert!(!cast::cast_card(&mut g, P1, c, "lib", Ctx::default()).unwrap());
    assert!(g.player(P1).exile.contains(&c), "the card is gone");
    assert_eq!((g.mana_spent, g.treasure_paid), (0, 0));
}

/// an ability that casts from the graveyard: a lock that arrives after it was offered costs nothing
#[test]
fn a_locked_graveyard_ability_pays_nothing() {
    let mut bad = vec![];
    for (src, card, mana) in
        [("Emry, Lurker of the Loch", "Mox Amber", "Island"), ("Conduit of Worlds", "Sol Ring", "Island")]
    {
        let mut g = game();
        let m = perm(&mut g, P1, src);
        g.perm_mut(m).sick = false;
        lands(&mut g, P1, mana, 3, false);
        let c = take(&mut g, P1, card);
        g.player_mut(P1).gy = vec![c];
        let a = option_of(&mut g, P1, m, "");
        silence(&mut g, P1);
        perform(&mut g, P1, &a);
        if !g.player(P1).gy.contains(&c) || untapped_lands(&g, P1) != 3 {
            bad.push(format!(
                "{src}: in graveyard {}, untapped lands {}",
                g.player(P1).gy.contains(&c),
                untapped_lands(&g, P1)
            ));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// Bolas's Citadel: no life for a spell that is not cast, and it stays on top
#[test]
fn a_locked_citadel_cast_costs_no_life() {
    let mut g = game();
    perm(&mut g, P1, "Bolas's Citadel");
    let c = take(&mut g, P1, "Night's Whisper");
    g.player_mut(P1).library.push(c); // the top card
    g.player_mut(P1).life = 40;
    let a = sim_core::impls::mine::breach_gc_options(&mut g, P1)
        .unwrap()
        .into_iter()
        .find(|o| o.label.contains("Citadel: cast"))
        .expect("the top card is offered")
        .act
        .unwrap();
    silence(&mut g, P1);
    perform(&mut g, P1, &a);
    assert_eq!((g.player(P1).life, g.player(P1).library.last()), (40, Some(&c)));
}

/// the mana flashback would take is not spent for a card a lock keeps in the graveyard
#[test]
fn flashback_grant_asks_the_lock_before_paying() {
    let mut g = game();
    perm(&mut g, P0, "Drannith Magistrate");
    lands(&mut g, P1, "Swamp", 3, false);
    let c = take(&mut g, P1, "Night's Whisper");
    g.player_mut(P1).gy = vec![c];
    cast::flashback_grant(&mut g, P1).unwrap();
    assert_eq!((untapped_lands(&g, P1), g.player(P1).gy.contains(&c)), (3, true));
}

/// hideaway: a spell that would not be cast stays hidden, and nothing is paid
#[test]
fn a_hidden_spell_stays_hidden_under_a_lock() {
    let mut bad = vec![];
    for (land, pip) in [("Mosswort Bridge", "Forest"), ("Windbrisk Heights", "Plains")] {
        let mut g = game();
        let l = lands(&mut g, P1, land, 1, false)[0];
        lands(&mut g, P1, pip, 2, false);
        let c = take(&mut g, P1, "Night's Whisper");
        g.perm_mut(l).data.set(DataKey::Hidden, Val::Card(c));
        for _ in 0..3 {
            let m = perm(&mut g, P1, "Grave Titan");
            g.perm_mut(m).sick = false;
        }
        g.player_mut(P1).atk_count = (Some(g.turn_stamp()), 3);
        let acts: Vec<Action> = options(&mut g, P1, l).into_iter().filter_map(|o| o.act).collect();
        assert!(!acts.is_empty(), "{land}: no option to play the hidden card");
        silence(&mut g, P1);
        for a in &acts {
            let mut sim = g.clone();
            perform(&mut sim, P1, a);
            let hidden = matches!(sim.perm(l).data.get(DataKey::Hidden), Some(&Val::Card(x)) if x == c);
            if !hidden || untapped_lands(&sim, P1) != 3 {
                bad.push(format!("{land}: hidden {hidden}, untapped lands {}", untapped_lands(&sim, P1)));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// Sunforger: the instant it finds under a lock stays in the library
#[test]
fn sunforger_under_drannith_loses_no_card() {
    let mut g = game();
    perm(&mut g, P0, "Drannith Magistrate");
    let m = perm(&mut g, P1, "Sunforger");
    let host = perm(&mut g, P1, "Grave Titan");
    g.perm_mut(m).attached = Some(host);
    lands(&mut g, P1, "Mountain", 3, false);
    lands(&mut g, P1, "Plains", 3, false);
    let c = take(&mut g, P1, "Swords to Plowshares");
    g.player_mut(P1).library = vec![c];
    perm(&mut g, P0, "Grave Titan");
    for o in options(&mut g, P1, m) {
        let mut sim = g.clone();
        perform(&mut sim, P1, &o.act.unwrap());
        let held = sim.player(P1).library.contains(&c) || sim.player(P1).hand.contains(&c);
        assert!(held, "{}: the card is gone", o.label);
    }
}

// ------------------------------------------------------------------ costs first, then the responses

/// the sacrifice is a cost: the Expedition is gone before anyone responds to the search
#[test]
fn khalni_heart_is_sacrificed_before_the_responses() {
    let mut g = game();
    let m = perm(&mut g, P1, "Khalni Heart Expedition");
    g.perm_mut(m).data.set(DataKey::Counters, Val::Int(3));
    let a = option_of(&mut g, P1, m, "two basic lands");
    hand(&mut g, P0, &["Tishana's Tidebinder"]);
    lands(&mut g, P0, "Island", 3, false);
    let seen = Arc::new(Mutex::new(vec![]));
    let s = seen.clone();
    watch(&mut g, P0, move |g, r| {
        if is_priority(r) {
            s.lock().unwrap().push(has_perm(g, P1, "Khalni Heart Expedition"));
        }
        Answer::Action(json!({"do":"pass"}))
    });
    perform(&mut g, P1, &a);
    let seen = seen.lock().unwrap();
    assert!(!seen.is_empty() && seen.iter().all(|&there| !there), "{seen:?}");
}

// ------------------------------------------------------------------ a blink gives a borrowed permanent back

/// every valuation of exiling and returning a permanent finds nothing in one another player owns
#[test]
fn no_blink_valuation_wants_a_stolen_permanent() {
    use sim_core::impls::{bulk_white, mine, t2};
    let mut g = game();
    let c = take(&mut g, P0, "Wall of Omens");
    zones::enter(&mut g, P1, c, Enter { orig: Some(P0), sick: false, ..Default::default() }).unwrap();
    let stolen = perms_named(&g, P1, "Wall of Omens")[0];
    let own = perm(&mut g, P1, "Wall of Omens");
    let worth = |m| (t2::blink_value(&g, P1, m), mine::blink_worth(&g, P1, m), bulk_white::reenter_value(&g, P1, m));
    assert_eq!(worth(stolen), (0, 0.0, 0.0));
    let (a, b, c) = worth(own);
    assert!(a > 0 && b > 0.0 && c > 0.0);
}

// ------------------------------------------------------------------ a modal trigger's target goes with its mode

/// a person who picks mode `mode`, targets what holds `prey`, and passes otherwise
fn picks_mode(g: &mut Game, p: PlayerId, mode: usize, prey: &'static str) {
    watch(g, p, move |_, r| {
        if is_priority(r) {
            Answer::Action(json!({"do":"pass"}))
        } else if r.prompt.contains("choose a mode") {
            Answer::Pick(mode)
        } else {
            Answer::Pick(r.choices.iter().position(|c| c.contains(prey)).unwrap_or(0))
        }
    });
}

#[test]
fn a_persons_modal_enters_triggers_hit_the_target_of_the_mode() {
    let mut bad = vec![];
    for (name, mode, prey) in [
        ("Aether Channeler", 1, "Dark Confidant"),
        ("Craftwork Crusher", 0, "Dark Confidant"),
        ("Divining Duelist", 0, "Dark Confidant"),
        ("Knight of Autumn", 1, "Sol Ring"),
    ] {
        let mut g = game();
        let t = perm(&mut g, P0, prey);
        picks_mode(&mut g, P1, mode, prey);
        let c = take(&mut g, P1, name);
        zones::enter(&mut g, P1, c, Enter::default()).unwrap();
        stack::settle_stack(&mut g).unwrap();
        if g.perm(t).on_bf && !g.perm(t).tapped {
            bad.push(name);
        }
    }
    assert!(bad.is_empty(), "nothing happened to the target: {bad:?}");
}

#[test]
fn a_persons_glissa_trigger_destroys_the_enchantment() {
    let mut g = game();
    g.step = Step::Combat;
    perm(&mut g, P0, "Rule of Law");
    let glissa = perm(&mut g, P1, "Glissa Sunslayer");
    picks_mode(&mut g, P1, 1, "Rule of Law");
    sim_core::engine::combat::resolve_combat(&mut g, P1, &[glissa], P0, &[]).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(!has_perm(&g, P0, "Rule of Law"));
}

// ------------------------------------------------------------------ two waiting effects, one target

#[test]
fn only_effects_that_are_wasted_twice_claim_their_target() {
    use sim_core::engine::choice::{REMOVAL, claim_of};
    for name in ["exile a creature", "destroy target permanent", "gain control of target creature"] {
        assert_eq!(claim_of(name).as_deref(), Some(REMOVAL), "{name}");
    }
    assert!(claim_of("tap or untap target permanent").is_some_and(|k| k != REMOVAL));
    for name in ["a -1/-1 counter on target creature", "target creature gets +1/+1", "damage equal to your Treasures"] {
        assert_eq!(claim_of(name), None, "{name}");
    }
}

/// The second of an AI's waiting removal triggers is aimed while the first one's target is still there: when that is
/// Shalai, the creatures she gives hexproof stay illegal, so it takes the best creature it may target (CR 702.11b)
#[test]
fn a_second_trigger_heeds_the_hexproof_a_claimed_creature_gives() {
    let mut bad = vec![];
    let names = [
        "Solitude",
        "Ravenous Chupacabra",
        "Fiend Hunter",
        "All-Fates Stalker",
        "Loki's Scepter",
        "Meteor Golem",
        "Zealous Conscripts",
    ];
    for name in names {
        let mut g = game();
        g.player_mut(P0).hand.clear();
        let shalai = perm(&mut g, P0, "Shalai, Voice of Plenty");
        let titan = perm(&mut g, P0, "Grave Titan");
        let angel = perm(&mut g, P2, "Serra Angel");
        perm(&mut g, P1, "Panharmonicon");
        let c = take(&mut g, P1, name);
        g.force_stack_path = true; // both triggers wait together, as with a person at the table
        g.probe_audit = Some(Default::default());
        zones::enter(&mut g, P1, c, Default::default()).unwrap();
        stack::settle_stack(&mut g).unwrap();
        let illegal = g.probe_audit.take().unwrap().chooser_illegal;
        let stays = |p: PlayerId, m| g.player(p).perms.contains(&m);
        let got = (stays(P0, shalai), stays(P0, titan), stays(P2, angel));
        if got != (false, true, false) || !illegal.is_empty() {
            bad.push(format!("{name}: Shalai, Titan, Angel left {got:?}, illegal {illegal:?}"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// an ability whose target gains hexproof while it waits does nothing
#[test]
fn an_ability_does_nothing_to_a_target_that_gained_hexproof() {
    let mut g = game();
    let src = perm(&mut g, P1, "Azorius Guildmage");
    let t = perm(&mut g, P0, "Grave Titan");
    hand(&mut g, P0, &["Heroic Intervention"]);
    pool(&mut g, P0, &[('G', 2)]);
    let mut done = false;
    watch(&mut g, P0, move |_, r| {
        let go = !done && is_priority(r);
        done |= go;
        Answer::Action(if go { json!({"do":"cast","card":0}) } else { json!({"do":"pass"}) })
    });
    let mut at = t;
    let aim = stack::aim(&mut at, stack::rule::permanent);
    let resolves = stack::ability_window(&mut g, P1, Some(src), "tap it", None, aim).unwrap();
    assert!(g.player(P0).hand.is_empty(), "the response was cast");
    assert!(!resolves);
}

/// CR 707.10: a copy of a permanent spell has its X; the original, still on the stack, keeps its own
#[test]
fn a_copy_of_an_x_creature_spell_has_its_x_and_leaves_the_originals() {
    for name in ["Walking Ballista", "Genesis Hydra"] {
        let mut g = game();
        perm(&mut g, P1, "Jin-Gitaxias, Progress Tyrant");
        g.player_mut(P1).library.clear();
        let c = hand(&mut g, P1, &[name])[0];
        let ctx = Ctx { x: 3, ..Ctx::default() };
        if name == "Genesis Hydra" {
            cast::copy_spell(&mut g, P1, c, Some(&ctx), false).unwrap(); // (no artifact, so Jin-Gitaxias does not)
        }
        cast::cast_card(&mut g, P1, c, "hand", ctx).unwrap();
        stack::settle_stack(&mut g).unwrap();
        let v: Vec<i32> = perms_named(&g, P1, name).iter().map(|&m| g.perm(m).plus).collect();
        assert_eq!(v, [3, 3], "{name}");
    }
}

/// what is an artifact is read in one place (`values`, from `chars::card_types`): no file reads the marks itself or adds
/// up the permanents and the token counters its own way
#[test]
fn artifacts_are_counted_in_one_place() {
    fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = vec![];
    walk(&src, &mut files);
    assert!(files.len() > 100);
    let mut bad = vec![];
    for f in files {
        let name = f.strip_prefix(&src).unwrap().to_string_lossy().into_owned();
        let text = std::fs::read_to_string(&f).unwrap();
        let code: Vec<&str> = text.lines().filter(|l| !l.trim_start().starts_with("//")).collect();
        if name != "engine/chars.rs" {
            // (zones.rs makes and copies the tokens that carry the mark)
            for l in &code {
                let mark = l.contains("DataKey::Artifact") && name != "engine/zones.rs" && !l.contains(".set(");
                if mark || l.contains("ttypes.contains(&\"artifact\")") {
                    bad.push(format!("{name}: reads the artifact mark: {}", l.trim()));
                }
            }
        }
        if name == "engine/values.rs" {
            continue;
        }
        // statement by statement, never across a function's end
        for st in code.join("\n").split(';').flat_map(|x| x.split("\n}\n")) {
            let has = |w: &str| st.contains(w);
            // Zurgo counts the kinds of token; Korvold's spare artifacts are the ones worth giving up
            if has("treasures")
                && has("clues")
                && has("+")
                && !matches!(&*name, "impls/t0_zurgo.rs" | "impls/t3_korvold.rs")
            {
                bad.push(format!("{name}: adds up the token counters: {}", st.trim()));
            }
            let art = has("ARTIFACT") || has("is_artifact(") || has("is_art(");
            // (the two allowed: Korvold's spare artifacts, and the plan's edict depth of creatures and artifacts)
            if art && has(".count()") && has(".perms") && !matches!(&*name, "impls/t3_korvold.rs" | "ai/plans.rs") {
                bad.push(format!("{name}: counts artifact permanents: {}", st.trim()));
            }
        }
    }
    assert!(bad.is_empty(), "use values::artifact_count / artifact_perms: {bad:#?}");
}

/// Mycosynth Lattice: a land is an artifact, so artifact removal reaches it and Collector Ouphe stops its mana
#[test]
fn under_the_lattice_lands_are_artifacts() {
    let mut g = game();
    let island = lands(&mut g, P0, "Island", 1, false)[0];
    let reaches =
        |g: &Game| sim_core::engine::removal::legal_targets(g, P1, "destroy", "a", false, None).contains(&island);
    assert!(!reaches(&g));
    perm(&mut g, P1, "Mycosynth Lattice");
    assert!(reaches(&g));
    let claim = take(&mut g, P1, "Nature's Claim");
    let t = sim_core::human::legal::spell_targets(&g, P1, claim).unwrap();
    assert!(t.contains(&sim_core::human::Target::Perm(island)), "a person is offered the land too");
    assert!(sim_core::engine::mana::can_pay(&g, P0, 0, "U", false));
    perm(&mut g, P1, "Collector Ouphe");
    assert!(!sim_core::engine::mana::can_pay(&g, P0, 0, "U", false), "no mana ability of an artifact works");
    sim_core::engine::removal::apply_removal(&mut g, Some(P1), island, "destroy", None).unwrap();
    assert!(!g.player(P0).lands.contains(&island) && g.player(P0).gy.len() == 1, "the land is destroyed");
}

/// an enters trigger with no "may" must take a target, the creature that entered included where its text allows it
#[test]
fn a_mandatory_enters_trigger_takes_itself_when_it_is_the_only_target() {
    let mut g = game();
    seat(&mut g, P0, vec![]);
    let c = take(&mut g, P0, "Man-o'-War");
    zones::enter(&mut g, P0, c, Default::default()).unwrap();
    stack::settle_stack(&mut g).unwrap();
    assert!(g.player(P0).hand.contains(&c), "\"return target creature\": it is the only one");
}

// ------------------------------------------------------------------ redirected abilities reach the card code

/// seat p: at its first priority with an ability on top it takes `action`; every choice takes the label holding `want`
fn responds(g: &mut Game, p: PlayerId, action: Value, want: &'static str) {
    let mut done = false;
    watch(g, p, move |g, r| {
        if is_priority(r) {
            let go = !done && g.stack.last().is_some_and(|x| x.kind == sim_core::state::StackKind::Ability);
            done |= go;
            Answer::Action(if go { action.clone() } else { json!({"do":"pass"}) })
        } else if r.choices.is_empty() {
            Answer::Yes
        } else {
            Answer::Pick(r.choices.iter().position(|c| c.contains(want)).unwrap_or(0))
        }
    });
}

/// Spellskite takes the target of an ability a card's own code carries out: the code acts on Spellskite
#[test]
fn spellskite_moves_what_the_abilitys_own_code_acts_on() {
    let mut g = game();
    let titan = perm(&mut g, P0, "Grave Titan");
    let skite = perm(&mut g, P0, "Spellskite");
    let src = perm(&mut g, P1, "Walking Ballista");
    pool(&mut g, P0, &[('U', 1)]);
    let i = g.player(P0).perms.iter().position(|&m| m == skite).unwrap();
    responds(&mut g, P0, json!({"do":"use","perm":i}), "Grave Titan");
    let mut at = titan;
    let aim = stack::aim(&mut at, stack::rule::creature_or_walker);
    assert!(stack::ability_window(&mut g, P1, Some(src), "1 damage", Some(5.0), aim).unwrap());
    assert_eq!(at, skite, "the ping now hits Spellskite");
}

/// Return the Favor moves it the same way, and only to what the ability's card allows
#[test]
fn return_the_favor_moves_an_ability_only_where_its_card_allows() {
    let mut g = game();
    let titan = perm(&mut g, P0, "Grave Titan");
    let other = perm(&mut g, P2, "Sun Titan");
    let ring = perm(&mut g, P2, "Sol Ring");
    let src = perm(&mut g, P1, "Walking Ballista");
    let c = take(&mut g, P0, "Return the Favor");
    g.player_mut(P0).hand.push(c);
    pool(&mut g, P0, &[('R', 4)]);
    let offered = Arc::new(Mutex::new(vec![]));
    let seen = offered.clone();
    let mut done = false;
    watch(&mut g, P0, move |g, r| {
        if is_priority(r) {
            let go = !done && g.stack.last().is_some_and(|x| x.kind == sim_core::state::StackKind::Ability);
            done |= go;
            Answer::Action(if go { json!({"do":"cast","card":0}) } else { json!({"do":"pass"}) })
        } else if r.choices.is_empty() {
            Answer::Yes
        } else {
            seen.lock().unwrap().extend(r.choices.iter().cloned());
            Answer::Pick(r.choices.iter().position(|c| c.contains("Sun Titan")).unwrap_or(0))
        }
    });
    let mut at = titan;
    let aim = stack::aim(&mut at, stack::rule::creature_or_walker);
    assert!(stack::ability_window(&mut g, P1, Some(src), "1 damage", Some(5.0), aim).unwrap());
    let offered = offered.lock().unwrap().clone();
    assert_eq!(at, other, "{offered:?}");
    assert!(!offered.iter().any(|c| c.contains("Sol Ring")), "\"any target\" is no artifact: {offered:?}");
    assert!(g.perm(ring).on_bf);
}

/// the same for an ability whose effect is a closure (`ability_run_w`: Rogue's Passage)
#[test]
fn a_redirected_rogues_passage_lets_spellskite_through() {
    let mut g = game();
    let titan = perm(&mut g, P1, "Grave Titan");
    let skite = perm(&mut g, P0, "Spellskite");
    let l = lands(&mut g, P1, "Rogue's Passage", 1, false)[0];
    watch(&mut g, P1, |_, r| {
        if is_priority(r) {
            return Answer::Action(json!({"do":"pass"}));
        }
        Answer::Pick(r.choices.iter().position(|c| c.contains("Grave Titan")).unwrap_or(0))
    });
    pool(&mut g, P0, &[('U', 1)]);
    pool(&mut g, P1, &[('C', 4)]);
    let i = g.player(P0).perms.iter().position(|&m| m == skite).unwrap();
    responds(&mut g, P0, json!({"do":"use","perm":i}), "Grave Titan");
    let i = g.player(P1).lands.iter().position(|&m| m == l).unwrap();
    let why = sim_core::human::human::apply(&mut g, P1, &json!({"do":"use","land":i})).unwrap();
    let marked = |g: &Game, m| g.perm(m).data.get(DataKey::Unbl).is_some();
    assert!(marked(&g, skite) && !marked(&g, titan), "{why:?} {:?}", g.log);
}

// ------------------------------------------------------------------ uses a person is offered, and what the log says

/// p's ways to use card c besides casting it
fn alts(g: &mut Game, p: PlayerId, c: sim_core::ids::CardId) -> Vec<String> {
    sim_core::human::alt::hand_alts(g, p, c).unwrap().into_iter().map(|x| x.0).collect()
}

/// no creature to make X, no card in an opponent's hand, lands already in play and in hand: nothing the AI would do, and
/// every one of these uses is still the person's to take
#[test]
fn a_person_is_offered_every_legal_use() {
    let mut bad = vec![];
    for (card, want) in [
        ("Rousing Refrain", "suspend"),
        ("Tumbleweed Rising", "plot"),
        ("Lifestream's Blessing", "foretell"),
        ("Shatterskull Smashing // Shatterskull, the Hammer Pass", "as a land"),
        ("Razorgrass Ambush // Razorgrass Field", "as a land"),
        ("Strength of the Harvest // Haven of the Harvest", "as a land"),
        ("Locust Spray", "cycling"),
    ] {
        let mut g = game();
        g.active = Some(P0);
        seat(&mut g, P0, vec![]);
        lands(&mut g, P0, "Island", 6, false);
        let c = take(&mut g, P0, card);
        g.player_mut(P0).hand.push(c);
        let other = take(&mut g, P0, "Swamp");
        g.player_mut(P0).hand.push(other);
        pool(&mut g, P0, &[('R', 3), ('G', 3), ('W', 3), ('B', 3)]);
        let got = alts(&mut g, P0, c);
        if !got.iter().any(|x| x.contains(want)) {
            bad.push(format!("{card}: {got:?}"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn a_person_cycles_locust_spray() {
    let mut g = game();
    g.active = Some(P0);
    seat(&mut g, P0, vec![]);
    let c = take(&mut g, P0, "Locust Spray");
    g.player_mut(P0).hand.push(c);
    pool(&mut g, P0, &[('B', 1)]);
    let (_, o) = sim_core::human::alt::hand_alts(&mut g, P0, c).unwrap().remove(0);
    let n = g.player(P0).hand.len();
    assert!(sim_core::human::alt::run(&mut g, P0, c, &o).unwrap().is_none());
    assert!(g.player(P0).gy.contains(&c) && g.player(P0).hand.len() == n, "discarded and drew a card");
}

/// a spell returned to hand was not countered, and the log doesn't say it was
#[test]
fn the_log_says_what_happened_to_a_spell_taken_off_the_stack() {
    for (ctr, want) in
        [("Reprieve", "returns Grave Titan to its owner's hand"), ("Counterspell", "counters Grave Titan")]
    {
        let mut g = game();
        g.log = Some(vec![]);
        let c = take(&mut g, P1, "Grave Titan");
        let it = stack::spell_item(&mut g, P1, c, Ctx::default(), 3.0);
        let id = stack::push_item(&mut g, it);
        let ctr = g.db.id(ctr).unwrap();
        stack::resolve_counter(&mut g, P0, ctr, id).unwrap();
        let log = g.log.clone().unwrap();
        assert!(log.iter().any(|l| l.contains(want)), "{log:?}");
    }
}

/// Hydroelectric Specimen's trigger says which spell it moves while it is on the stack
#[test]
fn the_specimen_names_its_target_on_the_stack() {
    let mut g = game();
    let titan = perm(&mut g, P0, "Grave Titan");
    let m = perm(&mut g, P0, "Hydroelectric Specimen // Hydroelectric Laboratory");
    seat(&mut g, P0, vec![pick(0)]);
    let bolt = take(&mut g, P1, "Lightning Bolt");
    let it = stack::spell_item(&mut g, P1, bolt, Ctx { target: Some(titan), ..Ctx::default() }, 3.0);
    stack::push_item(&mut g, it);
    let seen = Arc::new(Mutex::new(vec![]));
    let log = seen.clone();
    watch(&mut g, P2, move |g, r| {
        log.lock().unwrap().extend(g.stack.iter().map(|x| x.name.clone()));
        if is_priority(r) { Answer::Action(json!({"do":"pass"})) } else { Answer::Pick(0) }
    });
    sim_core::human::redirect::specimen(&mut g, P0, m).unwrap();
    let names = seen.lock().unwrap().clone();
    assert!(names.iter().any(|n| n.contains("Lightning Bolt") && n.contains("Specimen")), "{names:?}");
}

// ------------------------------------------------------------------ face-down permanents

const ANGEL: &str = "Exalted Angel";

/// p's face-down Exalted Angel
fn face_down_angel(g: &mut Game, p: PlayerId) -> PermId {
    let c = take(g, p, ANGEL);
    sim_core::impls::galadriel::enter_face_down(g, p, c).unwrap()
}

/// a face-down permanent is a 2/2 creature with no colour, types or abilities
fn assert_blank(g: &Game, m: PermId) {
    assert_eq!((g.perm(m).pow, g.perm(m).tgh), (2, 2), "2/2");
    assert!(g.is_creature(m));
    assert!(sim_core::engine::values::subtypes(g, m).is_empty(), "{:?}", sim_core::engine::values::subtypes(g, m));
    assert_eq!(sim_core::engine::values::colors_of(g, m), sim_core::cards::Colors::NONE);
    assert!(!sim_core::engine::chars::has_keyword(g, m, "flying"));
}

#[test]
fn a_face_down_permanent_has_no_colour_type_or_ability() {
    let mut g = game();
    let m = face_down_angel(&mut g, P0);
    assert_blank(&g, m);
}

/// turned face up it is the card again; blinked, it comes back face up; stolen, it stays face down for its new
/// controller
#[test]
fn a_face_down_permanent_turned_up_blinked_and_stolen() {
    let mut g = game();
    let m = face_down_angel(&mut g, P0);
    sim_core::impls::galadriel::turn_face_up(&mut g, P0, m);
    assert_eq!((g.perm(m).pow, g.perm(m).tgh), (4, 5));
    assert!(sim_core::engine::values::subtypes(&g, m).contains(&"angel"));

    let m = face_down_angel(&mut g, P0);
    let back = sim_core::impls::t2::blink(&mut g, P0, m).unwrap().unwrap();
    assert_eq!((g.perm(back).pow, g.perm(back).tgh), (4, 5), "a new object, face up");

    let m = face_down_angel(&mut g, P1);
    assert!(sim_core::engine::control::gain_control(&mut g, P0, m, sim_core::engine::control::Duration::Permanent));
    assert_blank(&g, m);
}

/// an effect that turns the face-down creature into something with no abilities outlasts turning it face up
#[test]
fn turning_face_up_keeps_a_transformation() {
    let mut g = game();
    let m = face_down_angel(&mut g, P0);
    sim_core::cardcode::transform_away(&mut g, m, "elk").unwrap();
    assert_eq!((g.perm(m).pow, g.perm(m).tgh), (3, 3));
    sim_core::impls::galadriel::turn_face_up(&mut g, P0, m);
    assert!((g.perm(m).pow, g.perm(m).tgh) == (3, 3) && g.perm(m).neutered);
}

/// a copy of a face-down permanent copies the blank 2/2, not the card (CR 707.2, 708.2), and nothing turns it up:
/// token copies of the card and clones
#[test]
fn a_copy_of_a_face_down_permanent_is_blank() {
    let mut g = game();
    let m = face_down_angel(&mut g, P0);
    let t = sim_core::engine::zones::enter_copy_of(&mut g, P0, m, None).unwrap().unwrap();
    assert_blank(&g, t);
    assert!(!sim_core::impls::galadriel::face_down(g.perm(t)), "the copy is not face down");
    // a copy of the copy is blank too
    let u = sim_core::engine::zones::enter_copy_of(&mut g, P0, t, None).unwrap().unwrap();
    assert_blank(&g, u);
    for v in sim_core::engine::zones::token_copy_of(&mut g, P0, m, &[]).unwrap() {
        assert_blank(&g, v);
    }
}

#[test]
fn a_clone_of_a_face_down_permanent_is_blank() {
    let mut g = game();
    face_down_angel(&mut g, P1);
    let c = take(&mut g, P0, "Clever Impersonator");
    seat(&mut g, P0, vec![pick(0)]);
    let m = sim_core::engine::zones::enter(&mut g, P0, c, Default::default()).unwrap();
    assert_blank(&g, m);
}

/// turning a face-down permanent up is a special action: split second leaves it, for every card that can be cast face
/// down
#[test]
fn every_face_down_card_is_turned_up_under_split_second() {
    let mut bad = vec![];
    for card in [ANGEL, "Whipcorder", "Greenbelt Radical"] {
        let mut g = game();
        g.active = Some(P0);
        seat(&mut g, P0, vec![]);
        let c = take(&mut g, P0, card);
        let m = sim_core::impls::galadriel::enter_face_down(&mut g, P0, c).unwrap();
        let grip = take(&mut g, P1, "Krosan Grip");
        let it = stack::spell_item(&mut g, P1, grip, Ctx::default(), 3.0);
        stack::push_item(&mut g, it);
        assert!(sim_core::engine::cast::split_second_up(&g));
        pool(&mut g, P0, &[('W', 6), ('G', 6)]);
        lands(&mut g, P0, "Plains", 4, false);
        lands(&mut g, P0, "Forest", 4, false);
        let offered = sim_core::human::cards::abilities(&mut g, P0, m).unwrap_or_default();
        let Some(a) = offered.iter().find(|a| a.label.contains("face up")) else {
            bad.push(format!("{card}: not offered"));
            continue;
        };
        (a.act)(&mut g, P0, m).unwrap();
        if sim_core::impls::galadriel::face_down(g.perm(m)) {
            bad.push(format!("{card}: still face down"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

// ------------------------------------------------------------------ Conqueror's Flail stops casting only

/// P1's turn with Conqueror's Flail on P1's Titan
fn flail_game() -> Game {
    let mut g = game();
    g.active = Some(P1);
    let titan = perm(&mut g, P1, "Grave Titan");
    let flail = perm(&mut g, P1, "Conqueror's Flail");
    g.perm_mut(flail).attached = Some(titan);
    assert!(sim_core::engine::values::silenced(&g, P0));
    g
}

#[test]
fn under_the_flail_abilities_and_cycling_are_still_offered() {
    let mut g = flail_game();
    seat(&mut g, P0, vec![]);
    let c = take(&mut g, P0, "Locust Spray");
    g.player_mut(P0).hand.push(c);
    pool(&mut g, P0, &[('B', 1), ('W', 1)]);
    let got = alts(&mut g, P0, c);
    assert!(got.iter().any(|x| x.contains("cycling")), "{got:?}");
    let bolt = take(&mut g, P0, "Lightning Bolt");
    assert!(!sim_core::engine::cast::castable(&g, P0, bolt, "hand"), "but no spell is cast");
    // a land card's channel is an ability, and a land's own abilities are used, under the Flail
    lands(&mut g, P0, "Island", 6, false);
    let otawara = take(&mut g, P0, "Otawara, Soaring City");
    g.player_mut(P0).hand.push(otawara);
    assert!(sim_core::human::cards::hand_override(&g, otawara));
    seat(&mut g, P0, vec![pick(0), pick(0), pick(0)]);
    pool(&mut g, P0, &[('U', 4)]);
    let titans = g.player(P1).perms.len();
    let why = sim_core::human::cards::cast_from_hand(&mut g, P0, otawara).unwrap();
    assert!(why.is_none() && g.player(P0).gy.contains(&otawara), "channelled: {why:?}");
    assert!(g.player(P1).perms.len() < titans, "one of P1's permanents went back");
    lands(&mut g, P0, "Strip Mine", 1, false);
    let w = *g.player(P0).lands.last().unwrap();
    lands(&mut g, P1, "Otawara, Soaring City", 1, false);
    let got = sim_core::human::abilities::land_abilities(&g, P0, w);
    assert!(!got.is_empty(), "Strip Mine under the Flail");
    // a face-down creature is turned up
    let angel = face_down_angel(&mut g, P0);
    let up = sim_core::human::cards::abilities(&mut g, P0, angel).unwrap_or_default();
    assert!(up.iter().any(|a| a.label.contains("face up")));
}

/// the Flail's lock reaches the face-down cast and the back face of an adventure, like every cast
#[test]
fn under_a_lock_no_face_or_back_face_is_cast() {
    let mut bad = vec![];
    for card in [ANGEL, "Brazen Borrower // Petty Theft", "Sink into Stupor // Soporific Springs"] {
        let mut g = flail_game();
        seat(&mut g, P0, vec![pick(0), pick(0), pick(0)]);
        lands(&mut g, P0, "Island", 6, false);
        lands(&mut g, P0, "Mountain", 4, false);
        let Some(c) = g.db.id(card) else { continue };
        g.player_mut(P0).hand.push(c);
        pool(&mut g, P0, &[('U', 6), ('R', 4), ('W', 4)]);
        let n = g.stack.len();
        eprintln!("{card}: {:?}", alts(&mut g, P0, c));
        for (label, o) in sim_core::human::alt::hand_alts(&mut g, P0, c).unwrap() {
            if label.contains("land") {
                continue;
            }
            let why = sim_core::human::alt::run(&mut g, P0, c, &o).unwrap();
            if g.stack.len() > n || !g.player(P0).hand.contains(&c) {
                bad.push(format!("{card}: {label} was cast ({why:?})"));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

// ------------------------------------------------------------------ prepared copies are spells

/// the back faces of the prepared cards with a copy the AI casts
const PREPARED_COPIES: [(&str, &str); 4] = [
    ("Leech Collector // Bloodletting", "Bloodletting"),
    ("Studious First-Year", "Rampant Growth"),
    ("Skycoach Conductor // All Aboard", "All Aboard"),
    ("Abigale, Poet Laureate // Heroic Stanza", "Heroic Stanza"),
];

/// P0's main phase with `card` prepared and every kind of mana
fn prepared(card: &str) -> (Game, PermId) {
    let mut g = game();
    g.active = Some(P0);
    let m = perm(&mut g, P0, card);
    g.perm_mut(m).data.set(DataKey::Prepared, Val::Bool(true));
    for land in ["Plains", "Island", "Swamp", "Forest"] {
        lands(&mut g, P0, land, 2, false);
    }
    (g, m)
}

/// Silence forbids a prepared copy as it forbids any cast: none is offered, so nothing is paid and none unprepares
#[test]
fn no_prepared_copy_is_offered_under_a_lock() {
    let mut bad = vec![];
    for (card, spell) in PREPARED_COPIES {
        let (mut g, _) = prepared(card);
        let end = LockEnd::Turn(g.turn_stamp());
        g.player_mut(P0).cast_locks.push(CastLock { kind: LockKind::AllSpells, end });
        g.locks_used = true;
        let s = brain::Situation::new(&g, P0);
        for post in [Some(false), Some(true), None] {
            let opts = brain::hook_options(&mut g, P0, &s, post).unwrap();
            if opts.iter().any(|o| o.label.contains("prepared copy")) {
                bad.push(format!("{spell}: {opts:?}"));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// a cast copy is a spell on the stack, where it can be answered
#[test]
fn a_prepared_copy_goes_on_the_stack() {
    let (mut g, _) = prepared("Leech Collector // Bloodletting");
    let seen = Arc::new(Mutex::new(vec![]));
    let log = seen.clone();
    watch(&mut g, P1, move |g, r| {
        log.lock().unwrap().extend(g.stack.iter().map(|x| x.name.clone()));
        if is_priority(r) { Answer::Action(json!({"do":"pass"})) } else { Answer::Pick(0) }
    });
    let s = brain::Situation::new(&g, P0);
    let opts = brain::hook_options(&mut g, P0, &s, Some(false)).unwrap();
    let o = opts.into_iter().find(|o| o.label.contains("Bloodletting")).expect("offered");
    let before = g.player(P1).life;
    sim_core::ai::act::perform(&mut g, P0, &o.act.unwrap()).unwrap();
    assert_eq!(g.player(P1).life, before - 2);
    let names = seen.lock().unwrap().clone();
    assert!(names.iter().any(|n| n.contains("Bloodletting")), "{names:?}");
}

// ------------------------------------------------------------------ copies of Auras, counterspells and permanent spells

/// P1's Grave Titan cast and on the stack
fn titan_on_stack(g: &mut Game) -> (sim_core::ids::CardId, u32) {
    let c = take(g, P1, "Grave Titan");
    let it = stack::spell_item(g, P1, c, Ctx::default(), 8.0);
    (c, stack::push_item(g, it))
}

/// a copy of a counterspell does what the card does: once, and no card moves to a zone for it
#[test]
fn a_counterspell_copy_counters_and_is_no_card() {
    for ctr in ["Counterspell", "Reprieve", "Mana Drain", "Force of Will"] {
        let mut g = game();
        let (titan, id) = titan_on_stack(&mut g);
        let c = take(&mut g, P0, ctr);
        let before = (g.player(P0).gy.len(), g.player(P0).hand.len(), g.player(P0).exile.len());
        let ctx = Ctx { counter: Some(id), ..Ctx::default() };
        cast::copy_spell(&mut g, P0, c, Some(&ctx), false).unwrap();
        assert!(g.stack.iter().all(|x| x.id != id || x.countered), "{ctr}: the Titan is countered");
        let drew = usize::from(ctr == "Reprieve");
        let after = (g.player(P0).gy.len(), g.player(P0).hand.len(), g.player(P0).exile.len());
        assert_eq!(after, (before.0, before.1 + drew, before.2), "{ctr}");
        let _ = titan;
    }
}

/// an Aura copy enters attached to its target as a token; with the target gone or protected it ceases to exist
#[test]
fn an_aura_copy_needs_its_target() {
    for (hexproof, want) in [(false, 1), (true, 0)] {
        let mut g = game();
        let titan = perm(&mut g, P1, "Grave Titan");
        if hexproof {
            g.perm_mut(titan).eot_kw.push("hexproof");
        }
        let aura = take(&mut g, P0, "Kenrith's Transformation");
        let ctx = Ctx { target: Some(titan), ..Ctx::default() };
        cast::copy_spell(&mut g, P0, aura, Some(&ctx), false).unwrap();
        let tokens = g.player(P0).perms.iter().filter(|&&m| g.perm(m).token).count();
        assert_eq!(tokens, want, "hexproof {hexproof}");
        assert!(!g.player(P0).gy.contains(&aura), "a copy goes to no zone");
    }
}

/// many copies of a permanent spell, each a spell on the stack: each resolves into its own token, or is answered
#[test]
fn a_storm_of_permanent_spell_copies() {
    let mut g = game();
    seat(&mut g, P1, (0..200).map(|_| pass()).collect());
    let c = take(&mut g, P0, "Grave Titan");
    for _ in 0..20 {
        cast::copy_spell(&mut g, P0, c, None, false).unwrap();
    }
    let titans = g.player(P0).perms.iter().filter(|&&m| g.perm(m).name == "Grave Titan").count();
    assert_eq!(titans, 20);
    assert!(g.stack.is_empty() && !g.player(P0).gy.contains(&c));
}

/// an Aura spell whose one target became illegal does not resolve: it takes no other permanent (CR 608.2b)
#[test]
fn an_aura_spell_takes_no_other_target() {
    for (hexproof, elk) in [(false, true), (true, false)] {
        let mut g = game();
        let titan = perm(&mut g, P1, "Grave Titan");
        let other = perm(&mut g, P2, "Grave Titan");
        let aura = take(&mut g, P0, "Kenrith's Transformation");
        if hexproof {
            g.perm_mut(titan).eot_kw.push("hexproof");
        }
        let ctx = Ctx { target: Some(titan), ..Ctx::default() };
        cast::resolve(&mut g, P0, aura, &ctx, sim_core::sym::intern("hand")).unwrap();
        assert_eq!(g.perm(titan).neutered, elk);
        assert!(!g.perm(other).neutered, "another permanent was taken");
        assert_eq!(g.player(P0).gy.contains(&aura), !elk, "it did not resolve");
    }
}

/// Crackle with Power is cast by the AI's own payment of {X}: under a lock it is not offered and nothing is paid
#[test]
fn a_locked_crackle_pays_nothing() {
    let mut g = game();
    lands(&mut g, P1, "Mountain", 8, false);
    let c = take(&mut g, P1, "Crackle with Power");
    g.player_mut(P1).hand = vec![c];
    let offered = |g: &mut Game| {
        let s = brain::Situation::new(g, P1);
        brain::extra_options(g, P1, &s, false, true)
            .into_iter()
            .filter_map(|o| o.act)
            .find(|a| matches!(a, Action::Crackle { .. }))
    };
    let a = offered(&mut g).expect("offered with no lock");
    silence(&mut g, P1);
    assert!(offered(&mut g).is_none(), "offered under a lock");
    perform(&mut g, P1, &a);
    assert!(g.player(P1).hand.contains(&c));
    assert_eq!(untapped_lands(&g, P1), 8);
}
