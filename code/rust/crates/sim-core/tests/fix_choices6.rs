//! fix-choices, round 6: the fourth review's findings closed by their general causes. Oracle source:
//! code/data/scryfall_cache.json.

use sim_core::ai::brain;
use sim_core::control::{Answer, Request};
use sim_core::engine::{cast, stack, zones};
use sim_core::human::script::ScriptHuman;
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::impls::combos;
use sim_core::settings::Profile;
use sim_core::state::{Ctx, Game, Step};
use sim_core::testkit::*;
use std::sync::Arc;

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);
const KRAUM: &str = "kraum-tymna-blue-breach-midrange";
const SISAY: &str = "sisay-legends-toolbox";

/// P's main phase, empty hands, no profile limits
fn game_of(keys: &[&str], seed: u64) -> Game {
    let mut g = table_with(keys, seed, 40);
    let mut s = (*g.settings).clone();
    s.profile = Profile::Loose;
    g.settings = Arc::new(s);
    for p in &mut g.players {
        p.hand.clear();
    }
    g.active = Some(P);
    g.step = Step::Main1;
    g
}

fn ready_perm(g: &mut Game, p: PlayerId, name: &str) -> PermId {
    let m = perm(g, p, name);
    g.perm_mut(m).sick = false;
    m
}

/// the spell `name` of p's on the stack, rated as the cast would rate it
fn on_stack(g: &mut Game, p: PlayerId, name: &str, ctx: Ctx) -> sim_core::state::StackItem {
    let c = card(g, name);
    let (imp, aff) = cast::spell_imp(g, p, c, &ctx);
    let mut it = stack::spell_item(g, p, c, ctx, imp);
    it.aff = aff;
    g.stack.push(it.clone());
    it
}

// ------------------------------------------------------------------ D2: a kill is rated by whom it takes out
/// Q can't lose (Platinum Angel): Q reads the Sanguine Bond that takes R out as ordinary, R reads it as its own death
#[test]
fn a_drain_is_rated_by_whom_it_takes_out() {
    // four players: the loop takes out R; Q and the fourth player can't lose and are both still left against P
    let mut g = game_of(&[SISAY, KRAUM, "yshtola", "arzakon"], 1);
    ready_perm(&mut g, P, "Exquisite Blood");
    perm(&mut g, Q, "Platinum Angel");
    perm(&mut g, PlayerId(3), "Platinum Angel");
    let it = on_stack(&mut g, P, "Sanguine Bond", Ctx::default());
    assert!(stack::imp_seen_by(&g, R, &it) >= cast::WIN_IMP, "R dies to the drain");
    assert!(stack::imp_seen_by(&g, Q, &it) < cast::LIKELY_IMP, "Q can't lose and is not left alone against P");
}

/// with R already gone, Q is the only player left against P: taking everyone else out leaves P the likely winner
#[test]
fn a_protected_player_still_stops_what_leaves_the_caster_alone_with_them() {
    let mut g = game_of(&[SISAY, KRAUM, "yshtola", "arzakon"], 1);
    g.player_mut(PlayerId(3)).alive = false;
    ready_perm(&mut g, P, "Exquisite Blood");
    perm(&mut g, Q, "Platinum Angel");
    let it = on_stack(&mut g, P, "Sanguine Bond", Ctx::default());
    let seen = stack::imp_seen_by(&g, Q, &it);
    assert!((cast::LIKELY_IMP..cast::WIN_IMP).contains(&seen), "Q reads {seen}");
}

/// Grapeshot takes out whom its copies reach: the player at 3 life reads a win, the player at 40 its ordinary value
#[test]
fn grapeshot_is_rated_by_reach() {
    let mut g = game_of(&[SISAY, KRAUM, "yshtola", "arzakon"], 1);
    g.player_mut(R).life = 3;
    let c = card(&g, "Grapeshot");
    g.player_mut(P).turn_casts = Some((g.turn_stamp(), vec![c; 4]));
    assert!(cast::spell_imp(&g, P, c, &Ctx::default()).0 >= cast::WIN_IMP);
    let it = on_stack(&mut g, P, "Grapeshot", Ctx::default());
    assert!(stack::imp_seen_by(&g, R, &it) >= cast::WIN_IMP);
    assert!(stack::imp_seen_by(&g, Q, &it) < cast::LIKELY_IMP);
}

/// every line with its own kill kind is a registered line
#[test]
fn every_kill_kind_names_a_line() {
    for n in combos::kill_by_names() {
        assert!(combos::combo_index(n).is_some(), "{n}");
    }
}

// ------------------------------------------------------------------ D3: a cost increase keeps a mode's colours
/// two Mountains under a Sphere pay {R}{R} and the {1} for Vibrance's damage mode; Forests never do
#[test]
fn vibrance_modes_are_paid_in_their_own_colours() {
    for (land, red, green) in [("Mountain", true, false), ("Forest", false, true)] {
        let mut g = game_of(&["rograkh-thrasios-creature-combo", KRAUM], 1);
        lands(&mut g, P, land, 3, false);
        perm(&mut g, Q, "Sphere of Resistance");
        ready_perm(&mut g, Q, "Llanowar Elves");
        ready_perm(&mut g, Q, "Tymna the Weaver");
        hand(&mut g, P, &["Vibrance"]);
        let opts = brain::main_options(&mut g, P, false).unwrap();
        let has = |s: &str| opts.iter().any(|o| o.label.contains("Vibrance") && o.label.contains(s));
        assert_eq!(has("{R}{R}"), red, "{land}");
        assert!(!has("{G}{G}") || green, "{land}: green mode");
    }
}

// ------------------------------------------------------------------ D4: a part q can hit only now
fn line_rating(line_part: &str, counter: &str, resp: &str) -> f64 {
    let mut g = game_of(&[KRAUM, resp], 1);
    lands(&mut g, Q, "Island", 3, false);
    lands(&mut g, Q, "Mountain", 3, false);
    hand(&mut g, Q, &[counter]);
    let it = on_stack(&mut g, P, line_part, Ctx::default());
    stack::imp_seen_by(&g, Q, &it)
}

/// a Blast cannot hit the black exile spell, so the Oracle is what it answers; a Counterspell may wait
#[test]
fn the_oracle_is_stopped_by_an_answer_that_cannot_hit_the_follow_up() {
    let turbo = "rograkh-silas-turbo-breach";
    for blast in ["Red Elemental Blast", "Pyroblast"] {
        assert!(line_rating("Thassa's Oracle", blast, turbo) >= cast::WIN_IMP, "{blast}");
    }
    assert!(line_rating("Thassa's Oracle", "Counterspell", turbo) < cast::WIN_IMP);
}

// ------------------------------------------------------------------ D6: a search that casts
/// Drannith Magistrate forbids the cast from the library: Sunforger's find stays there
#[test]
fn a_sunforger_find_that_may_not_be_cast_stays_in_the_library() {
    let mut g = game_of(&["aurelia-boros-extra-combats", KRAUM], 1);
    lands(&mut g, P, "Plateau", 4, false);
    perm(&mut g, Q, "Drannith Magistrate");
    ready_perm(&mut g, Q, "Elesh Norn, Grand Cenobite");
    let e = ready_perm(&mut g, P, "Sram, Senior Edificer");
    let s = perm(&mut g, P, "Sunforger");
    g.perm_mut(s).attached = Some(e);
    let path = card(&g, "Path to Exile");
    g.player_mut(P).library = vec![path, card(&g, "Forest")];
    let opts = brain::main_options(&mut g, P, false).unwrap();
    assert!(!opts.iter().any(|o| o.label.starts_with("Sunforger: cast")), "offered under a Magistrate");
}

// ------------------------------------------------------------------ D8: Doomsday under Opposition Agent
/// the AI does not cast Doomsday while an opponent's Agent would search for it; without one it may
#[test]
fn the_ai_does_not_cast_doomsday_into_an_agent() {
    for agent in [false, true] {
        let mut g = game_of(&["arzakon", KRAUM], 1);
        if agent {
            perm(&mut g, Q, "Opposition Agent");
        }
        lands(&mut g, P, "Command Tower", 5, false);
        let c = hand(&mut g, P, &["Doomsday"])[0];
        assert_eq!(cast::castable(&g, P, c, "hand"), !agent);
    }
}

/// a person who controls the Agent chooses the five (from library and graveyard); they are exiled for that person, the
/// rest of the caster's library and graveyard is exiled, and half the caster's life goes
#[test]
fn a_persons_agent_chooses_the_doomsday_five() {
    let mut g = game_of(&["arzakon", KRAUM], 1);
    perm(&mut g, Q, "Opposition Agent");
    let names = ["Thassa's Oracle", "Brainstorm", "Island", "Swamp", "Ponder", "Opt", "Plains", "Forest"];
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do":"pass"}));
        }
        if r.prompt.contains("Opposition Agent: you search") {
            let want = ["Thassa's Oracle", "Ponder", "Brainstorm", "Opt", "Island"];
            let i = want.iter().find_map(|w| r.choices.iter().position(|c| c.starts_with(w)));
            return Answer::Pick(i.expect("a wanted card left"));
        }
        if r.choices.is_empty() { Answer::Yes } else { Answer::Pick(0) }
    }));
    g.humans.add(Q, h);
    let lib: Vec<CardId> = names[..6].iter().map(|n| card(&g, n)).collect();
    let gy: Vec<CardId> = names[6..].iter().map(|n| card(&g, n)).collect();
    g.player_mut(P).library = lib;
    g.player_mut(P).gy = gy;
    let life = g.player(P).life;
    let c = hand(&mut g, P, &["Doomsday"])[0];
    cast::clear_mana_record(&mut g);
    cast::cast_card(&mut g, P, c, "hand", Ctx::default()).unwrap();
    let taken: Vec<String> = g.player(Q).agent_ids.iter().map(|&x| g.db.get(x).name.to_string()).collect();
    assert_eq!(taken.len(), 5, "{taken:?}");
    assert!(taken.iter().any(|n| n == "Thassa's Oracle"), "{taken:?}");
    assert!(g.player(P).library.is_empty());
    assert_eq!(g.player(P).life, life - (life + 1) / 2);
    let _ = zones::searchable(&g, P);
}

// ------------------------------------------------------------------ D11: a draw is what the text says
/// whether Laboratory Maniac, cast now into an empty library, reads as a win: `name` out, with what its draw asks for
fn maniac_wins_with(name: &str, set: impl Fn(&mut Game, PermId)) -> bool {
    let mut g = game_of(&[KRAUM, SISAY], 1);
    g.player_mut(P).library.clear();
    let m = ready_perm(&mut g, P, name);
    g.perm_mut(m).loyalty = Some(7);
    set(&mut g, m);
    let c = card(&g, "Laboratory Maniac");
    cast::spell_imp(&g, P, c, &Ctx::default()).0 >= cast::WIN_IMP
}

#[test]
fn a_draw_ability_draws_when_its_condition_is_met() {
    assert!(maniac_wins_with("Vraska, Golgari Queen", |g, _| {
        lands(g, P, "Command Tower", 1, false);
    }));
    assert!(maniac_wins_with("Idol of Oblivion", |g, _| {
        let st = g.turn_stamp();
        g.player_mut(P).tok_made = (Some(st), 1);
    }));
    assert!(maniac_wins_with("Otherworld Atlas", |g, m| {
        g.perm_mut(m).data.set(sim_core::state::DataKey::Charge, sim_core::state::Val::Int(1));
    }));
    assert!(maniac_wins_with("Kaito, Bane of Nightmares", |g, _| {
        let st = g.turn_stamp();
        g.player_mut(Q).lost_turn = Some((st, 1));
    }));
    assert!(maniac_wins_with("Tamiyo, Field Researcher", |_, _| {}), "-7 draws three");
    assert!(!maniac_wins_with("Bonders' Enclave", |g, _| {
        lands(g, P, "Command Tower", 4, false);
    }));
    assert!(!maniac_wins_with("Credit Voucher", |g, _| {
        lands(g, P, "Command Tower", 4, false);
        hand(g, P, &["Forest"]);
    }));
}

/// Vraska +2 gives up a land when the draw wins (empty library, Laboratory Maniac)
#[test]
fn vraska_sacrifices_a_land_for_the_winning_draw() {
    let mut g = game_of(&[KRAUM, SISAY], 1);
    g.player_mut(P).library.clear();
    ready_perm(&mut g, P, "Laboratory Maniac");
    let v = ready_perm(&mut g, P, "Vraska, Golgari Queen");
    g.perm_mut(v).loyalty = Some(4);
    lands(&mut g, P, "Command Tower", 1, false);
    let opts = brain::main_options(&mut g, P, false).unwrap();
    let labels: Vec<&str> = opts.iter().map(|o| o.label.as_str()).collect();
    let o = opts.iter().find(|o| o.label == "Vraska, Golgari Queen +2").unwrap_or_else(|| panic!("{labels:?}"));
    assert!(sim_core::ai::act::perform(&mut g, P, o.act.as_ref().unwrap()).unwrap());
    assert_eq!(g.winner, Some(P));
}

/// Notion Thief takes the extra draw, but from an empty library the player picks Laboratory Maniac first (CR 616.1)
#[test]
fn the_maniac_is_picked_over_notion_thief() {
    let mut g = game_of(&[KRAUM, SISAY], 1);
    g.player_mut(P).library.clear();
    ready_perm(&mut g, P, "Laboratory Maniac");
    perm(&mut g, Q, "Notion Thief");
    zones::draw(&mut g, P, 1, false).unwrap();
    assert_eq!(g.winner, Some(P));
}

// ------------------------------------------------------------------ D9: the record of mana spent
/// Gilded Goose's mana sacrifices a Food, and Trail of Crumbs pays {1} for it in the middle of the payment: that payment
/// is its own, and the {2}{U} being paid stays three mana
#[test]
fn a_payment_inside_a_payment_leaves_the_outer_record() {
    let mut g = game_of(&[SISAY, KRAUM], 1);
    lands(&mut g, P, "Forest", 3, false);
    ready_perm(&mut g, P, "Gilded Goose");
    perm(&mut g, P, "Trail of Crumbs");
    g.player_mut(P).foods = 1;
    assert!(sim_core::engine::mana::pay(&mut g, P, 2, "U", false).unwrap());
    assert_eq!(g.player(P).foods, 0, "the Goose made the blue");
    assert!(g.player(P).lands.iter().all(|&l| g.perm(l).tapped), "Trail paid {{1}} with the third Forest");
    assert_eq!(g.mana_spent, 3);
}

/// Manaform Hellkite: "create an X/X red Dragon Illusion creature token with flying and haste, where X is the amount of
/// mana spent to cast that spell. Exile that token at the beginning of the next end step" (the next one, whoever's)
#[test]
fn manaform_hellkites_dragon_is_as_big_as_the_mana_spent_and_leaves_at_the_next_end_step() {
    let mut g = game_of(&[SISAY, KRAUM], 1);
    lands(&mut g, P, "Command Tower", 2, false);
    ready_perm(&mut g, P, "Manaform Hellkite");
    perm(&mut g, Q, "Sphere of Resistance");
    lands(&mut g, P, "Command Tower", 1, false);
    let c = hand(&mut g, P, &["Night's Whisper"])[0];
    g.active = Some(Q);
    assert!(brain::do_cast(&mut g, P, c, None).unwrap());
    let dragons = |g: &Game| -> Vec<i32> {
        g.player(P).perms.iter().filter(|&&m| g.perm(m).token).map(|&m| g.perm(m).tgh).collect()
    };
    assert_eq!(dragons(&g), [3], "{{1}}{{B}} and the Sphere's {{1}}");
    sim_core::engine::turn::end_step(&mut g, Q).unwrap();
    assert_eq!(dragons(&g), Vec::<i32>::new(), "exiled at the opponent's end step");
}

// ------------------------------------------------------------------ Angel's Grace, and no window after the game
/// Grace cast at a lethal hit is on the stack while its cast triggers happen: Kaervek kills the player at 1 first
#[test]
fn angels_grace_is_cast_before_the_hit_so_its_cast_triggers_come_first() {
    let mut g = game_of(&[KRAUM, "dack-fayden-white-stax"], 1);
    lands(&mut g, Q, "Plains", 1, false);
    let c = hand(&mut g, Q, &["Angel's Grace"])[0];
    ready_perm(&mut g, P, "Kaervek the Merciless");
    g.player_mut(Q).life = 1;
    sim_core::engine::life::lose_life(&mut g, Q, 5, Some(P), sim_core::sym::intern("damage"), None).unwrap();
    sim_core::engine::life::check_state(&mut g).unwrap();
    assert!(!g.player(Q).alive, "Kaervek's 1 damage resolves before Grace does");
    assert!(!g.player(Q).hand.contains(&c), "Grace was cast");
}

/// a cast made by card code after the game is over, or by a caster who has left, opens no window
#[test]
fn no_window_opens_once_the_game_is_over() {
    for over in [true, false] {
        let mut g = game_of(&[SISAY, KRAUM], 1);
        let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let n = asked.clone();
        let h = Arc::new(ScriptHuman::from_fn(move |_: &Request| {
            n.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Answer::Action(serde_json::json!({"do":"pass"}))
        }));
        g.humans.add(Q, h);
        lands(&mut g, Q, "Island", 2, false);
        hand(&mut g, Q, &["Counterspell"]);
        let c = card(&g, "Night's Whisper");
        let mut through = cast::cast_unstacked(&mut g, P, c).unwrap();
        if over {
            g.over = true;
        } else {
            g.player_mut(P).alive = false;
        }
        assert!(!through.window(&mut g, P, c, cast::WIN_IMP, vec![]).unwrap());
        assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 0, "over {over}");
    }
}

// ------------------------------------------------------------------ item 12: a spell card code casts was cast
/// Restoration Angel flashed in was cast with mana: Satoru draws for the creature it blinks, not for the Angel
#[test]
fn a_creature_cast_by_card_code_enters_as_a_cast_creature() {
    let mut g = game_of(&[SISAY, KRAUM], 1);
    lands(&mut g, P, "Plains", 4, false);
    perm(&mut g, P, "Satoru, the Infiltrator");
    let m = ready_perm(&mut g, P, "Llanowar Elves");
    hand(&mut g, P, &["Restoration Angel"]);
    let before = g.player(P).hand.len();
    assert!(sim_core::impls::mine::resto_cast(&mut g, P, m, "test").unwrap(), "the Elves got away");
    assert_eq!(g.player(P).hand.len(), before - 1 + 1, "the Angel left the hand; one draw, for the Elves");
}
