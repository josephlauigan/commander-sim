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
use sim_core::testkit::parts;
use sim_core::testkit::*;
use std::sync::Arc;

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const KORVOLD: &str = "korvold-jund-sacrifice";
const KRENKO: &str = "krenko-mono-red-goblins";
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
    let mut g = game_of(&[SISAY, KRAUM, "yshtola", "arzakon_retired"], 1);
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
    let mut g = game_of(&[SISAY, KRAUM, "yshtola", "arzakon_retired"], 1);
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
    let mut g = game_of(&[SISAY, KRAUM, "yshtola", "arzakon_retired"], 1);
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
        let mut g = game_of(&["arzakon_retired", KRAUM], 1);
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
    let mut g = game_of(&["arzakon_retired", KRAUM], 1);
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
    let _ = cast::cast_card(&mut g, P, c, "hand", Ctx::default()).unwrap();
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
    assert!(parts::pay(&mut g, P, 2, "U", false).unwrap());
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
        let through = sim_core::engine::stack::cast_begin(
            &mut g,
            P,
            c,
            sim_core::sym::intern("hand"),
            Ctx::default(),
            cast::WIN_IMP,
            vec![],
        )
        .unwrap();
        if over {
            g.over = true;
        } else {
            g.player_mut(P).alive = false;
        }
        assert!(sim_core::engine::stack::cast_finish(&mut g, P, through).unwrap().is_none());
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

// ------------------------------------------------------------------ D1, D7: every registered line against every hoser
#[allow(dead_code)]
#[path = "fix_shared5_table.rs"]
mod table;

/// every hoser the rating knows (the brief's list); Angel's Grace as already cast this turn
const HOSERS: [&str; 14] = [
    "Platinum Angel",
    "Herald of Eternal Dawn",
    "Angel's Grace",
    "Hushbringer",
    "Elesh Norn, Mother of Machines",
    "Cursed Totem",
    "Collector Ouphe",
    "Karn, the Great Creator",
    "Solemnity",
    "Pithing Needle",
    "Phyrexian Revoker",
    "Rest in Peace",
    "Narset, Parter of Veils",
    "Opposition Agent",
];

/// the names of the pieces of line i
fn pieces(i: usize) -> Vec<&'static str> {
    combos::all()[i].groups.iter().flat_map(|g| g.iter().copied()).collect()
}

/// row r's board with hoser h on Q's side (`named`: what a Needle or a Revoker names)
fn hosed(r: &table::Row, h: Option<&str>, named: Option<&str>) -> Game {
    let mut g = table::build(r);
    for q in 1..4 {
        g.player_mut(PlayerId(q)).hand.clear();
    }
    let Some(h) = h else { return g };
    if h == "Angel's Grace" {
        let st = g.turn_stamp();
        g.player_mut(Q).flag_turn.insert(sim_core::sym::intern("stax_grace"), st);
        return g;
    }
    let m = perm(&mut g, Q, h);
    if let Some(n) = named {
        let c = card(&g, n);
        g.perm_mut(m).data.set(sim_core::state::DataKey::Imprint, sim_core::state::Val::Card(c));
    }
    g
}

/// the engine would win: the line is offered and, run, takes out an opponent or wins
fn engine_wins(mut g: Game, i: usize) -> bool {
    if !combos::ready_to_go(&g, P, i) {
        return false;
    }
    combos::attempt(&mut g, P, i as i64).unwrap();
    let _ = sim_core::engine::life::check_state(&mut g);
    g.winner == Some(P) || g.lattice_lock == Some(P) || (1..4).any(|q| !g.player(PlayerId(q)).alive)
}

/// what the rating says of the line on the same board the engine plays, for each of its pieces p holds (out, in hand or
/// the commander): (the piece, rated a win of this line)
fn rated(r: &table::Row, h: Option<&str>, named: Option<&str>, i: usize) -> Vec<(&'static str, bool)> {
    let g = hosed(r, h, named);
    let mut v = vec![];
    for name in pieces(i) {
        let pl = g.player(P);
        let out = pl.perms.iter().chain(&pl.lands).filter_map(|&m| g.perm(m).cd);
        let Some(c) = out.chain(pl.hand.iter().copied()).chain(pl.commanders()).find(|&c| &*g.db.get(c).name == name)
        else {
            continue;
        };
        let x = if g.db.get(c).xcount > 0 { Some(20) } else { Some(0) };
        v.push((name, combos::line_threat(&g, P, c, x, i).is_some()));
    }
    v
}

/// The table: for each line's board and each hoser, would the engine win, and does the rating say it can. They must not
/// disagree: "can't win" only if the engine would not win, and the other way round
#[test]
fn every_line_against_every_hoser_is_rated_as_the_engine_plays_it() {
    let mut bad = vec![];
    for (n, r) in table::rows().iter().enumerate() {
        let i = combos::combo_index(r.line).unwrap();
        if combos::quiet(combos::all()[i]) {
            println!("row {n:2} | {} ({}) | quiet line: its cards are not rated as pieces", r.line, r.deck);
            continue;
        }
        let mut cases: Vec<(Option<&str>, Option<&str>)> = vec![(None, None)];
        for h in HOSERS {
            if h == "Pithing Needle" || h == "Phyrexian Revoker" {
                let base = table::build(r);
                let on: Vec<&str> = pieces(i)
                    .into_iter()
                    .filter(|&p| base.player(P).perms.iter().any(|&m| base.perm(m).name == p))
                    .collect();
                cases.extend(on.into_iter().map(|p| (Some(h), Some(p))));
            } else {
                cases.push((Some(h), None));
            }
        }
        // the pieces the rating reads with nothing out are the ones compared under each hoser. A piece it does not read
        // even then (hidden information, or a card that is on this board only for the engine's sake) is printed
        // a line that takes nobody out at once (Marit Lage still to attack, permanents stolen, an army for the next
        // combat): the engine's verdict is whether it offers the line
        let kills = engine_wins(hosed(r, None, None), i);
        let verdict = |g: Game| if kills { engine_wins(g, i) } else { combos::ready_to_go(&g, P, i) };
        let (base, base_engine) = (rated(r, None, None, i), verdict(hosed(r, None, None)));
        let read: Vec<&str> = base.iter().filter(|x| x.1).map(|x| x.0).collect();
        let unread: Vec<&str> = base.iter().filter(|x| !x.1).map(|x| x.0).collect();
        println!(
            "row {n:2} | {} ({}) | nothing out: engine {}{} | rated a win: {} | not read: {}",
            r.line,
            r.deck,
            if base_engine { "wins" } else { "no" },
            if kills { "" } else { " (offered: no kill at once)" },
            read.join(", "),
            unread.join(", ")
        );
        assert!(base_engine, "row {n}: the board is not ready with nothing out");
        for (h, named) in cases.into_iter().skip(1) {
            let engine = verdict(hosed(r, h, named));
            let says = rated(r, h, named, i);
            let off: Vec<&str> = says.iter().filter(|x| read.contains(&x.0) && x.1 != engine).map(|x| x.0).collect();
            let what = format!(
                "row {n:2} | {} | {}{} | engine {} | rating {}",
                r.line,
                h.unwrap_or("(nothing)"),
                named.map_or(String::new(), |x| format!(" naming {x}")),
                if engine { "wins" } else { "no" },
                match (read.len(), off.len()) {
                    (0, _) => "reads no piece".to_string(),
                    (_, 0) => "agrees".to_string(),
                    _ => format!("disagrees for {}", off.join(", ")),
                }
            );
            println!("{what}");
            if !off.is_empty() {
                bad.push(what);
            }
        }
    }
    assert!(bad.is_empty(), "{} disagreements:\n{}", bad.len(), bad.join("\n"));
}

// ------------------------------------------------------------------ D4: a counterspell that hits only one part of a line
/// the decks the check reads: the Tier 6 (cEDH) pool decks and the owned decks
const CEDH_AND_OWNED: [&str; 15] = [
    "dack-fayden-white-stax",
    "kinnan-bonder-mana-combo",
    "kraum-tymna-blue-breach-midrange",
    "rograkh-silas-turbo-breach",
    "rograkh-thrasios-creature-combo",
    "sisay-legends-toolbox",
    "arzakon_retired",
    "captain_sisay",
    "jin_gitaxias_retired",
    "lurrus",
    "mikaeus_retired",
    "molecule_man",
    "noctis",
    "tymna_esior",
    "loot_retired",
];

/// For every two-card line of those decks and every counterspell of theirs that hits only one of its two parts: the part
/// it can hit is rated a threat its holder answers, both when it completes the line and (a permanent) when it goes first
#[test]
fn a_counter_that_hits_one_part_of_a_line_is_used_on_it() {
    let db = table::build(&table::rows()[0]).db.clone();
    let mut lists: Vec<(&str, Vec<CardId>)> = vec![];
    for key in CEDH_AND_OWNED {
        let g = game_of(&[key, KRAUM], 1);
        let pl = g.player(P);
        lists.push((key, pl.deck_names.iter().copied().chain(pl.commanders()).collect()));
    }
    let name = |c: CardId| db.get(c).name.to_string();
    let mut counters: Vec<(CardId, &str)> = vec![];
    for (key, cards) in &lists {
        for &c in cards {
            if db.get(c).tags.str(sim_core::tag::Tag::Ctr).is_some_and(|k| k != "any" && k != "mvx")
                && !counters.iter().any(|x| x.0 == c)
            {
                counters.push((c, key));
            }
        }
    }
    let mut bad = vec![];
    let mut rows = 0;
    for cmb in combos::all() {
        if cmb.groups.len() != 2 {
            continue;
        }
        for (pkey, cards) in &lists {
            let part = |k: usize| cards.iter().copied().find(|&c| cmb.groups[k].iter().any(|n| *n == name(c)));
            let (Some(a), Some(b)) = (part(0), part(1)) else { continue };
            for &(ctr, qkey) in &counters {
                let probe = game_of(&[pkey, qkey], 1);
                let hit = |c: CardId| !db.get(c).land && stack::counter_ok(&probe, ctr, c);
                let (x, y, other) = match (hit(a), hit(b)) {
                    (true, false) => (a, b, 1),
                    (false, true) => (b, a, 0),
                    _ => continue,
                };
                // (with another card of the list for that part that the counter does hit, this is no line it hits in one
                // part only: which of the two `part` found is the list's order)
                if cards.iter().any(|&c| cmb.groups[other].iter().any(|n| *n == name(c)) && hit(c)) {
                    continue;
                }
                let board = |y_out: bool| {
                    let mut g = game_of(&[pkey, qkey], 1);
                    lands(&mut g, Q, "Command Tower", 6, false);
                    let held = g.db.id(&name(ctr)).unwrap();
                    g.player_mut(Q).hand.push(held);
                    if y_out {
                        let m = perm(&mut g, P, &name(y));
                        g.perm_mut(m).sick = false;
                    }
                    g
                };
                let rate = |mut g: Game| {
                    let c = g.db.id(&name(x)).unwrap();
                    let (imp, aff) = cast::spell_imp(&g, P, c, &Ctx::default());
                    let mut it = stack::spell_item(&mut g, P, c, Ctx::default(), imp);
                    it.aff = aff;
                    g.stack.push(it.clone());
                    stack::imp_seen_by(&g, Q, &it) >= cast::LIKELY_IMP
                };
                rows += 1;
                let completes = db.get(y).perm.then(|| rate(board(true)));
                let first = db.get(x).perm.then(|| rate(board(false)));
                let show = |v: Option<bool>| v.map_or("-", |b| if b { "answered" } else { "let through" });
                let line = format!(
                    "{} | {pkey} | {} ({qkey}) hits {} only | completing: {} | going first: {}",
                    cmb.name,
                    name(ctr),
                    name(x),
                    show(completes),
                    show(first)
                );
                println!("{line}");
                if completes == Some(false) || first == Some(false) {
                    bad.push(line);
                }
            }
        }
    }
    assert!(rows > 0);
    assert!(bad.is_empty(), "{} let through:\n{}", bad.len(), bad.join("\n"));
}

/// Ad Nauseam is "very likely to win", like Doomsday, for every tier and no higher (JD, 2026-12-23): a board on which
/// the drawn cards would finish does not raise it
#[test]
fn ad_nauseam_is_rated_very_likely_and_no_higher() {
    let mut g = game_of(&[KRAUM, SISAY], 1);
    lands(&mut g, P, "Underground Sea", 8, false);
    hand(&mut g, P, &["Ad Nauseam", "Thassa's Oracle", "Demonic Consultation"]);
    let c = g.db.id("Ad Nauseam").unwrap();
    assert_eq!(cast::spell_imp(&g, P, c, &Ctx::default()).0, cast::LIKELY_IMP);
}

/// an alternative cost that is mana is one cost: Trinisphere raises Baleful Mastery's {1}{B} to three mana, not to five
#[test]
fn trinisphere_raises_an_alternative_mana_cost_to_three_in_all() {
    let mut g = game_of(&[KORVOLD, SISAY], 1);
    lands(&mut g, P, "Swamp", 3, false);
    perm(&mut g, Q, "Trinisphere");
    hand(&mut g, P, &["Baleful Mastery"]);
    let c = g.db.id("Baleful Mastery").unwrap();
    assert!(sim_core::engine::altcost::available(&g, P, c, None));
    assert!(sim_core::engine::altcost::pay_alt(&mut g, P, c, None).unwrap().ok());
    let open = g.player(P).lands.iter().filter(|&&l| !g.perm(l).tapped).count();
    assert_eq!(open, 0, "three mana in all");
}

/// with two Swamps the {1}{B} alone is payable but not the three mana it costs under Trinisphere: not offered, and
/// nothing is half paid
#[test]
fn an_alternative_mana_cost_is_offered_only_when_all_of_it_can_be_paid() {
    let mut g = game_of(&[KORVOLD, SISAY], 1);
    lands(&mut g, P, "Swamp", 2, false);
    perm(&mut g, Q, "Trinisphere");
    hand(&mut g, P, &["Baleful Mastery"]);
    let c = g.db.id("Baleful Mastery").unwrap();
    assert!(!sim_core::engine::altcost::available(&g, P, c, None));
}

/// D9 for counterspells: what was spent on the counterspell is its own record, not what an earlier payment left behind,
/// and a creature counterspell enters with it
#[test]
fn a_counterspell_records_the_mana_spent_on_it() {
    let mut g = game_of(&[KRAUM, SISAY], 1);
    lands(&mut g, Q, "Island", 4, false);
    hand(&mut g, Q, &["Mystic Snake"]);
    lands(&mut g, Q, "Forest", 2, false);
    hand(&mut g, P, &["Ad Nauseam"]);
    g.mana_spent = 9; // an earlier payment's
    let c = g.db.id("Ad Nauseam").unwrap();
    let mut it = stack::spell_item(&mut g, P, c, Ctx::default(), 8.0);
    it.aff = vec![];
    let id = it.id;
    g.stack.push(it);
    let ctr = g.db.id("Mystic Snake").unwrap();
    assert!(stack::cast_counter_spell(&mut g, Q, ctr, id).unwrap());
    assert_eq!(g.entering_spent, 4);
}

// ------------------------------------------------------------------ the review's "not covered" list
/// lines whose board does not end the game at once: a lock, an army or a token that attacks next turn, everything
/// stolen, one player burned, or a line that is never offered
const NO_WIN_AT_ONCE: [&str; 9] = [
    "Karn, the Great Creator +",
    "Mirage Mirror",
    "Dark Depths",
    "Peregrine Drake + Deadeye",
    "Peregrine Drake + Archaeomancer",
    "Wrathful Red Dragon",
    "Displacer Kitten",
    "Miirym + Astral",
    "Doctor Doom + Necro",
];

/// every registered line, played out from a board that holds what it needs, wins
#[test]
fn every_line_played_out_wins() {
    let mut bad = vec![];
    for (n, r) in table::rows().iter().enumerate() {
        if NO_WIN_AT_ONCE.contains(&r.line) {
            continue;
        }
        let i = combos::combo_index(r.line).unwrap();
        let mut g = table::build(r);
        for q in 1..4 {
            g.player_mut(PlayerId(q)).hand.clear();
        }
        let ran = combos::attempt(&mut g, P, i as i64).unwrap();
        let _ = sim_core::engine::life::check_state(&mut g);
        if !ran || g.winner != Some(P) {
            bad.push(format!("row {n} {} ({})", r.line, r.deck));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// a caster who loses the game while casting (Kambal's trigger takes the last 2 life): the spell leaves with them
#[test]
fn a_caster_who_leaves_mid_cast_resolves_nothing() {
    let mut g = game_of(&[KRAUM, SISAY, KRENKO], 1);
    perm(&mut g, Q, "Kambal, Consul of Allocation");
    g.player_mut(P).life = 2;
    lands(&mut g, P, "Island", 2, false);
    let c = hand(&mut g, P, &["Brainstorm"])[0];
    let hand_before = g.player(P).library.len();
    assert!(parts::pay_spell(&mut g, P, c, 0, "U", false).unwrap());
    // (the AI would not make a cast that kills it: this one is made for it)
    g.cleared = Some(c);
    let _ = cast::cast_card(&mut g, P, c, "hand", Ctx::default()).unwrap();
    assert!(!g.player(P).alive);
    assert!(g.stack.is_empty());
    assert_eq!(g.player(P).library.len(), hand_before, "nothing was drawn");
}

/// a counter doubler acts on the counters a spell enters with, not on the X paid or the spell's mana value
#[test]
fn x_with_a_counter_doubler_enters_with_twice_the_counters() {
    let mut g = game_of(&[KRAUM, SISAY], 1);
    perm(&mut g, P, "Doubling Season");
    let c = hand(&mut g, P, &["Walking Ballista"])[0];
    let _ = cast::cast_card(&mut g, P, c, "hand", Ctx { x: 3, ..Ctx::default() }).unwrap();
    let m = g.player(P).perms.iter().copied().find(|&m| g.perm(m).name == "Walking Ballista").unwrap();
    assert_eq!(g.perm(m).plus, 6);
}

/// Angel's Grace has split second: no spell can be cast to copy it while it is on the stack
#[test]
fn angels_grace_on_the_stack_cannot_be_copied_by_a_spell() {
    let mut g = game_of(&[KRAUM, SISAY], 1);
    let grace = card(&g, "Angel's Grace");
    let it = stack::spell_item(&mut g, P, grace, Ctx::default(), 9.0);
    g.stack.push(it);
    g.locks_used = true;
    let twincast = hand(&mut g, Q, &["Twincast"])[0];
    assert!(!cast::cast_card(&mut g, Q, twincast, "hand", Ctx::default()).unwrap());
    let brainstorm = card(&g, "Brainstorm");
    g.stack.clear();
    let it = stack::spell_item(&mut g, P, brainstorm, Ctx::default(), 5.0);
    g.stack.push(it);
    assert!(
        cast::cast_card(&mut g, Q, twincast, "hand", Ctx::default()).unwrap(),
        "the control: Brainstorm can be copied"
    );
}

/// cascade reads a split card's whole mana value off the stack (CR 709.4b): from a mana value of 4, Expansion //
/// Explosion (6) is passed over
#[test]
fn cascade_reads_both_halves_of_a_split_card() {
    let mut g = game_of(&[KRAUM, SISAY], 1);
    let (split, ring) = (card(&g, "Expansion // Explosion"), card(&g, "Sol Ring"));
    g.player_mut(P).library = vec![ring, split];
    assert!(sim_core::impls::legends::cascade(&mut g, P, 4, "Maelstrom Nexus").unwrap());
    assert!(g.player(P).perms.iter().any(|&m| g.perm(m).name == "Sol Ring"));
}

/// a cost reduction applies to the half that is cast: Goblin Electromancer takes {1} off Wear
#[test]
fn a_split_half_is_reduced_like_any_instant() {
    let mut g = game_of(&[KRAUM, SISAY], 1);
    let c = card(&g, "Wear // Tear");
    let wear = &sim_core::impls::split::ways(&g, c)[0];
    assert_eq!(sim_core::impls::split::cost(&g, P, c, wear), (1, "R".to_string()));
    perm(&mut g, P, "Goblin Electromancer");
    assert_eq!(sim_core::impls::split::cost(&g, P, c, wear), (0, "R".to_string()));
}

/// how often, over 40 games, a player of this deck with two Islands and a Counterspell counters p's spell; `near`: p
/// has a piece of a two-card line out
fn countered(key: &str, spell: &str, near: bool) -> usize {
    (0..40)
        .filter(|&seed| {
            let mut g = game_of(&[KRAUM, key, SISAY], seed);
            lands(&mut g, Q, "Island", 2, false);
            hand(&mut g, Q, &["Counterspell"]);
            if near {
                perm(&mut g, P, "Thassa's Oracle");
            }
            if spell == "Thassa's Oracle" {
                g.player_mut(P).library.clear();
            }
            let c = card(&g, spell);
            let v = cast::spell_imp(&g, P, c, &Ctx::default()).0;
            let it = stack::spell_item(&mut g, P, c, Ctx::default(), v);
            g.stack.push(it);
            stack::ai_respond(&mut g, Q).unwrap();
            g.player(Q).hand.is_empty()
        })
        .count()
}

/// every deck that runs counterspells, whatever its tier, counters the winning spell, and Ad Nauseam more often than a
/// value spell; with a line near, a deck below cEDH keeps its last counterspell for it
#[test]
fn every_tier_keeps_its_counterspells_for_the_wins() {
    let db = db();
    let mut bad = vec![];
    for d in decks() {
        let key: &str = &d.key;
        let has = d.cards.iter().any(|n| db.id(n).is_some_and(|c| db.get(c).tag(sim_core::tag::Tag::Ctr)));
        if !has || key == KRAUM || key == SISAY {
            continue;
        }
        let value = countered(key, "Phyrexian Arena", false);
        let waiting = countered(key, "Phyrexian Arena", true);
        let adnaus = countered(key, "Ad Nauseam", false);
        let win = countered(key, "Thassa's Oracle", false);
        println!("TIER | {:?} | {key} | {value}/40 | {waiting}/40 | {adnaus}/40 | {win}/40 |", d.tier);
        let t6 = sim_core::impls::t6_plans::is_t6(&game_of(&[KRAUM, key, SISAY], 0), Q);
        if win != 40 || adnaus <= value || adnaus < 29 || (!t6 && waiting != 0) || waiting > value {
            bad.push(format!("{key}: value {value}, near {waiting}, Ad Nauseam {adnaus}, win {win}"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// Doctor Doom + Necropotence needs more life than cards left; the table's board has a full library, so here it is small
#[test]
fn doom_and_necropotence_wins_with_a_small_library() {
    let r = table::rows().into_iter().find(|r| r.line == "Doctor Doom + Necro").unwrap();
    let i = combos::combo_index(r.line).unwrap();
    let mut g = table::build(&r);
    g.player_mut(P).library.truncate(10);
    for q in 1..4 {
        g.player_mut(PlayerId(q)).hand.clear();
    }
    assert!(combos::ready_to_go(&g, P, i));
    assert!(combos::attempt(&mut g, P, i as i64).unwrap());
    let _ = sim_core::engine::life::check_state(&mut g);
    assert_eq!(g.winner, Some(P));
}
