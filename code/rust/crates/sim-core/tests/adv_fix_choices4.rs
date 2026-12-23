//! Independent fourth review of fix-choices (the round c7be2598a..1c23978f8). Oracle source: code/data/scryfall_cache.json.
//! Open defects are ignored only after observing the assertion fail.

use sim_core::ai::{brain, t6_table};
use sim_core::control::{Answer, Request};
use sim_core::engine::{altcost, cast, life, stack, zones};
use sim_core::human::{human, script::ScriptHuman};
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::impls::combos;
use sim_core::settings::Profile;
use sim_core::state::{Ctx, DataKey, Game, Step, Val};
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

fn game() -> Game {
    game_of(&[SISAY, KRAUM], 1)
}
fn library(g: &mut Game, p: PlayerId, names: &[&str]) {
    g.player_mut(p).library = names.iter().map(|n| card(g, n)).collect();
}

fn pool(g: &mut Game, p: PlayerId, colors: &str) {
    for ch in colors.chars() {
        g.player_mut(p).pool.add(ch, 1);
    }
}

fn has(g: &Game, p: PlayerId, name: &str) -> bool {
    g.player(p).perms.iter().chain(&g.player(p).lands).any(|&m| g.perm(m).name == name)
}

fn person(g: &mut Game, p: PlayerId, rules: &[(&str, &str)]) -> Arc<ScriptHuman> {
    let rules: Vec<(String, String)> = rules.iter().map(|&(a, b)| (a.into(), b.into())).collect();
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do":"pass"}));
        }
        if let Some((_, want)) = rules.iter().find(|(key, _)| r.prompt.contains(key)) {
            if want == "decline" {
                return Answer::Decline;
            }
            if !r.choices.is_empty() {
                return Answer::Pick(
                    r.choices
                        .iter()
                        .position(|c| c.contains(want))
                        .unwrap_or_else(|| panic!("missing {want} in {} {:?}", r.prompt, r.choices)),
                );
            }
        }
        if r.choices.is_empty() { Answer::Yes } else { Answer::Pick(0) }
    }));
    g.humans.add(p, h.clone());
    h
}

fn play(g: &mut Game, p: PlayerId, c: CardId) -> Option<String> {
    let i = g.player(p).hand.iter().position(|&x| x == c).unwrap();
    human::apply(g, p, &serde_json::json!({"do":"cast","card":i})).unwrap()
}

fn free(g: &mut Game, p: PlayerId, name: &str, ctx: Ctx) -> CardId {
    let c = hand(g, p, &[name])[0];
    cast::clear_mana_record(g);
    g.last_x = 0;
    cast::cast_card(g, p, c, "hand", ctx).unwrap();
    c
}

fn chalice(g: &mut Game, n: i64) {
    let m = perm(g, Q, "Chalice of the Void");
    g.perm_mut(m).data.set(DataKey::Charge, Val::Int(n));
}

fn go(g: &mut Game, p: PlayerId, needle: &str) {
    let opts = brain::main_options(g, p, false).unwrap();
    let o = opts
        .iter()
        .find(|o| o.label.contains(needle))
        .unwrap_or_else(|| panic!("no {needle}: {:?}", opts.iter().map(|o| &o.label).collect::<Vec<_>>()));
    assert!(sim_core::ai::act::perform(g, p, o.act.as_ref().unwrap()).unwrap());
}

/// p's permanent, untapped and not summoning sick
fn ready_perm(g: &mut Game, p: PlayerId, name: &str) -> PermId {
    let m = perm(g, p, name);
    g.perm_mut(m).sick = false;
    m
}

/// take every copy of these cards out of the libraries (a card is known by its name here), for `zone_of`
fn no_copies(g: &mut Game, names: &[&str]) {
    let cs: Vec<CardId> = names.iter().map(|n| card(g, n)).collect();
    for p in &mut g.players {
        p.library.retain(|x| !cs.contains(x));
    }
}

/// every zone card c is in, as "<player><zone>"
fn zone_of(g: &Game, c: CardId) -> Vec<String> {
    let mut v = vec![];
    for pl in &g.players {
        let mut add = |n: usize, z: &str| (0..n).for_each(|_| v.push(format!("{}{z}", pl.id.0)));
        add(pl.hand.iter().filter(|&&x| x == c).count(), "hand");
        add(pl.gy.iter().filter(|&&x| x == c).count(), "gy");
        add(pl.exile.iter().filter(|&&x| x == c).count(), "exile");
        add(pl.library.iter().filter(|&&x| x == c).count(), "library");
        add(pl.perms.iter().chain(&pl.lands).filter(|&&m| g.perm(m).cd == Some(c)).count(), "field");
    }
    v
}

// ------------------------------------------------------------------ 1. winning spells and the table's answers
/// a win that kills the players one by one still kills the ones without a Platinum Angel: they must answer it
#[test]
#[ignore = "adv4: one Platinum Angel hides a lethal spell from the other players, open"]
fn a_lethal_spell_is_a_win_for_the_player_it_kills_beside_a_platinum_angel() {
    let mut wrong = vec![];
    for (name, x, mine) in [
        ("Torment of Hailfire", 60, None),
        ("Grapeshot", 0, None),
        ("Finale of Devastation", 12, Some("Llanowar Elves")),
        ("Sanguine Bond", 0, Some("Exquisite Blood")),
        ("Walking Ballista", 3, Some("Heliod, Sun-Crowned")),
    ] {
        let rate = |angel: bool| {
            let mut g = game_of(&[SISAY, KRAUM, "yshtola"], 1);
            if let Some(m) = mine {
                for _ in 0..3 {
                    ready_perm(&mut g, P, m);
                }
            }
            if name == "Grapeshot" {
                (g.player_mut(Q).life, g.player_mut(R).life) = (0, 1);
            }
            if angel {
                perm(&mut g, Q, "Platinum Angel");
            }
            let c = card(&g, name);
            cast::spell_imp(&g, P, c, &Ctx { x, ..Ctx::default() }).0
        };
        let (plain, angel) = (rate(false), rate(true));
        assert!(plain >= cast::LIKELY_IMP, "{name}: {plain} without the Angel");
        if angel < cast::LIKELY_IMP {
            wrong.push(format!("{name}: {plain} -> {angel}"));
        }
    }
    assert!(wrong.is_empty(), "the third player still dies to these: {wrong:?}");
}

/// seeds in 0..40 in which P wins with the line, the table holding `with` against the hoser board
fn line_wins(line: &str, bf: &[&str], inhand: &[&str], hoser: &str, answer: Option<&str>, resp: &str) -> usize {
    let mut wins = 0;
    for seed in 0..40 {
        let mut g = game_of(&[SISAY, resp], seed);
        lands(&mut g, P, "Command Tower", 14, false);
        lands(&mut g, Q, "Island", 3, false);
        for n in bf {
            ready_perm(&mut g, P, n);
        }
        hand(&mut g, P, inhand);
        if let Some(a) = answer {
            hand(&mut g, Q, &[a]);
        }
        perm(&mut g, Q, hoser);
        let i = combos::combo_index(line).unwrap();
        let _ = combos::attempt(&mut g, P, i as i64);
        let _ = life::check_state(&mut g);
        wins += usize::from(g.winner == Some(P));
    }
    wins
}

/// a line the engine still executes through the hoser must be answered like any winning line (or not be executed)
#[test]
#[ignore = "adv4: the table lets a line resolve that the engine wins through the hoser, open"]
fn a_line_that_wins_through_a_hoser_is_answered_with_the_counterspell_in_hand() {
    let mut wrong = vec![];
    for (line, bf, inhand, hoser) in [
        ("Kiki-Jiki + Zealous", vec!["Kiki-Jiki, Mirror Breaker"], vec!["Zealous Conscripts"], "Hushbringer"),
        (
            "Kiki-Jiki + Zealous",
            vec!["Kiki-Jiki, Mirror Breaker"],
            vec!["Zealous Conscripts"],
            "Elesh Norn, Mother of Machines",
        ),
        ("Sanguine Bond + Exquisite", vec!["Exquisite Blood"], vec!["Sanguine Bond"], "Platinum Angel"),
        ("Heliod, Sun-Crowned + Walking", vec!["Heliod, Sun-Crowned"], vec!["Walking Ballista"], "Cursed Totem"),
        ("Heliod, Sun-Crowned + Walking", vec!["Heliod, Sun-Crowned"], vec!["Walking Ballista"], "Platinum Angel"),
        ("Doctor Doom", vec!["Doctor Doom, Unrivaled"], vec!["Demonic Consultation"], "Platinum Angel"),
        ("Thassa's Oracle + Demonic", vec![], vec!["Thassa's Oracle", "Demonic Consultation"], "Platinum Angel"),
        ("Aluren", vec!["Aluren", "Chulane, Teller of Tales"], vec!["Shrieking Drake"], "Hushbringer"),
    ] {
        for resp in [KRAUM, "yshtola", "arzakon"] {
            let n = line_wins(line, &bf, &inhand, hoser, Some("Counterspell"), resp);
            if n > 0 {
                wrong.push(format!("{line} under {hoser}, {resp}: {n}/40 won with Counterspell unused"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Platinum Angel: "You can't lose the game and your opponents can't win the game"
#[test]
#[ignore = "adv4: combo wins ignore Platinum Angel, open"]
fn no_combo_wins_past_a_platinum_angel() {
    let mut wrong = vec![];
    for (line, bf, inhand) in [
        ("Sanguine Bond + Exquisite", vec!["Exquisite Blood"], vec!["Sanguine Bond"]),
        ("Thassa's Oracle + Demonic", vec![], vec!["Thassa's Oracle", "Demonic Consultation"]),
        ("Doctor Doom", vec!["Doctor Doom, Unrivaled"], vec!["Demonic Consultation"]),
        ("Heliod, Sun-Crowned + Walking", vec!["Heliod, Sun-Crowned"], vec!["Walking Ballista"]),
    ] {
        let n = line_wins(line, &bf, &inhand, "Platinum Angel", None, KRAUM);
        if n > 0 {
            wrong.push(format!("{line}: {n}/40"));
        }
    }
    assert!(wrong.is_empty(), "wins although Q can't lose and P can't win: {wrong:?}");
}

/// the same for single winning cards, no combo code: an Oracle with an empty library, a Maniac's draw
#[test]
#[ignore = "adv4: alternate wins ignore Platinum Angel, open"]
fn no_winning_card_wins_past_a_platinum_angel() {
    let mut wrong = vec![];
    for name in ["Thassa's Oracle", "Jace, Wielder of Mysteries", "Laboratory Maniac"] {
        let mut g = game();
        perm(&mut g, Q, "Platinum Angel");
        g.player_mut(P).library.clear();
        if name == "Thassa's Oracle" {
            free(&mut g, P, name, Ctx::default());
        } else {
            ready_perm(&mut g, P, name);
            let _ = zones::draw(&mut g, P, 1, false);
        }
        let _ = life::check_state(&mut g);
        if g.winner == Some(P) || !g.player(Q).alive {
            wrong.push(name);
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// an answer that can hit only the Oracle (Red Elemental Blast) is spent on it: the black exile spell that follows wins
/// and the Blast cannot touch it. The deck across the table is known to play the line
#[test]
#[ignore = "adv4: an answer that can hit only the Oracle waits for the exile spell, open"]
fn a_blast_that_can_only_hit_the_oracle_is_cast_at_it() {
    let mut wrong = vec![];
    for (resp, blast, land) in [
        ("rograkh-silas-turbo-breach", "Red Elemental Blast", "Mountain"),
        ("rograkh-silas-turbo-breach", "Pyroblast", "Mountain"),
    ] {
        let mut wins = 0;
        for seed in 0..40 {
            let mut g = game_of(&[KRAUM, resp], seed);
            lands(&mut g, P, "Command Tower", 6, false);
            lands(&mut g, Q, land, 2, false);
            hand(&mut g, P, &["Thassa's Oracle", "Demonic Consultation"]);
            hand(&mut g, Q, &[blast]);
            let i = combos::combo_index("Thassa's Oracle + Demonic").unwrap();
            combos::attempt(&mut g, P, i as i64).unwrap();
            wins += usize::from(g.winner == Some(P));
        }
        if wins > 0 {
            wrong.push(format!("{resp} with {blast}: {wins}/40 lost with it in hand"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// a draw engine that draws nothing now makes no Maniac win
#[test]
#[ignore = "adv4: seven DRAWS entries draw nothing now, open"]
fn a_draw_ability_that_cannot_draw_now_is_no_draw_for_a_maniac() {
    let mut wrong = vec![];
    for name in [
        "Idol of Oblivion",
        "Otherworld Atlas",
        "Herd Heirloom",
        "Blitzball Stadium",
        "Tamiyo, Field Researcher",
        "Kaito, Bane of Nightmares",
        "Vraska, Golgari Queen",
    ] {
        let mut g = game();
        lands(&mut g, P, "Command Tower", 6, false);
        g.player_mut(P).library.clear();
        let m = ready_perm(&mut g, P, name);
        g.perm_mut(m).loyalty = Some(5);
        let c = card(&g, "Laboratory Maniac");
        let imp = cast::spell_imp(&g, P, c, &Ctx::default()).0;
        if imp >= cast::WIN_IMP {
            wrong.push(name);
        }
    }
    assert!(wrong.is_empty(), "counted as a draw now, they draw nothing on this board: {wrong:?}");
}

/// nothing the table cannot see changes what it does about a spell: same public board, other hidden cards of the caster
#[test]
fn answers_do_not_depend_on_the_casters_hidden_cards() {
    let mut asked = 0;
    for name in [
        "Thassa's Oracle",
        "Demonic Consultation",
        "Tainted Pact",
        "Underworld Breach",
        "Intuition",
        "Ad Nauseam",
        "Doomsday",
        "Laboratory Maniac",
        "Walking Ballista",
        "Heliod, Sun-Crowned",
        "Dramatic Reversal",
        "Basalt Monolith",
        "Demonic Tutor",
        "Rhystic Study",
        "Sol Ring",
        "Derevi, Empyrial Tactician",
        "Brain Freeze",
        "Finale of Devastation",
    ] {
        for resp in [KRAUM, "yshtola"] {
            for seed in 0..12 {
                let run = |hidden: &[&str]| {
                    let mut g = game_of(&[SISAY, resp], seed);
                    lands(&mut g, P, "Command Tower", 6, false);
                    lands(&mut g, Q, "Island", 4, false);
                    hand(&mut g, Q, &["Counterspell", "Force of Will"]);
                    let n = g.player(P).library.len();
                    let mut lib: Vec<CardId> = hidden.iter().cycle().take(n).map(|x| card(&g, x)).collect();
                    std::mem::swap(&mut g.player_mut(P).library, &mut lib);
                    g.player_mut(P).hand = hidden.iter().map(|x| card(&g, x)).collect();
                    let c = card(&g, name);
                    let imp = cast::spell_imp(&g, P, c, &Ctx { x: 2, ..Ctx::default() }).0;
                    g.player_mut(P).hand.push(c);
                    cast::clear_mana_record(&mut g);
                    let resolved = stack::counter_window(&mut g, P, c, imp, vec![]).unwrap();
                    (imp.to_bits(), resolved, g.player(Q).hand.len())
                };
                let a = run(&["Forest", "Island", "Plains"]);
                let b = run(&["Thassa's Oracle", "Demonic Consultation", "Underworld Breach"]);
                assert_eq!(a, b, "{name} answered by {resp}, seed {seed}");
                asked += usize::from(!a.1);
            }
        }
    }
    assert!(asked > 50, "the responders answered only {asked}");
}

/// every tier answers each spell that wins as it resolves with the counterspell it holds, and Ad Nauseam as often as any
/// other very likely win (the Breach with its Diamond and Freeze in sight)
#[test]
fn every_tier_answers_every_winning_spell() {
    let mut wrong = vec![];
    for resp in [KRAUM, SISAY, "rograkh-silas-turbo-breach", "zur-esper-enchantment-control", "yshtola", "arzakon"] {
        let mut breach = 0;
        for name in ["Thassa's Oracle", "Underworld Breach", "Ad Nauseam", "Demonic Consultation", "Laboratory Maniac"]
        {
            let mut n = 0;
            for seed in 0..20 {
                let mut g = game_of(&[KRAUM, resp], seed);
                lands(&mut g, P, "Command Tower", 8, false);
                lands(&mut g, Q, "Island", 3, false);
                hand(&mut g, Q, &["Counterspell"]);
                match name {
                    "Thassa's Oracle" | "Laboratory Maniac" => g.player_mut(P).library.clear(),
                    "Demonic Consultation" => {
                        let m = perm(&mut g, P, "Thassa's Oracle");
                        g.perm_mut(m).born = g.turn_enter + 1;
                    }
                    "Underworld Breach" => {
                        ready_perm(&mut g, P, "Lion's Eye Diamond");
                        for x in ["Brain Freeze", "Island", "Swamp", "Ponder", "Brainstorm", "Mountain", "Plains"] {
                            let c = card(&g, x);
                            g.player_mut(P).gy.push(c);
                        }
                    }
                    _ => {}
                }
                if name == "Laboratory Maniac" {
                    ready_perm(&mut g, P, "Mind Stone");
                }
                let c = free(&mut g, P, name, Ctx::default());
                n += usize::from(g.player(P).gy.contains(&c) && g.player(Q).hand.is_empty());
            }
            if name == "Underworld Breach" {
                breach = n;
            }
            let least = if matches!(name, "Underworld Breach" | "Ad Nauseam") { breach.max(12) } else { 20 };
            if n < least {
                wrong.push(format!("{resp}: {name} {n}/20"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// a full-library Oracle is no win: a cantrip above it is worth no more counters than the same cantrip alone
#[test]
#[ignore = "adv4: any Oracle on the stack makes every spell above it a win, open"]
fn a_harmless_oracle_on_the_stack_makes_nothing_above_it_a_winning_spell() {
    let spent = |oracle: bool| {
        let mut n = 0;
        for seed in 0..40 {
            let mut g = game_of(&[SISAY, KRAUM], seed);
            lands(&mut g, Q, "Island", 2, false);
            hand(&mut g, Q, &["Counterspell"]);
            let c = card(&g, "Opt");
            if oracle {
                let o = card(&g, "Thassa's Oracle");
                let it = stack::spell_item(&mut g, P, o, Ctx::default(), 4.0);
                g.stack.push(it);
            }
            let imp = cast::spell_imp(&g, P, c, &Ctx::default()).0;
            n += usize::from(!stack::counter_window(&mut g, P, c, imp, vec![]).unwrap());
        }
        n
    };
    let (alone, above) = (spent(false), spent(true));
    assert!(above <= alone + 4, "Opt countered {above}/40 above a 60-card-library Oracle, {alone}/40 alone");
}

// ------------------------------------------------------------------ 3. the record of mana spent
/// a colourless tax on a pitched spell is no coloured mana, whatever was paid for something else before
#[test]
#[ignore = "adv4: pool_colored is not cleared by pay_alt, open"]
fn a_persons_earlier_coloured_payment_does_not_colour_a_pitched_spells_tax() {
    let mut g = game();
    perm(&mut g, Q, "Void Mirror");
    perm(&mut g, Q, "Sphere of Resistance");
    let _h = person(&mut g, P, &[]);
    pool(&mut g, P, "R");
    assert!(sim_core::engine::mana::pay(&mut g, P, 1, "", false).unwrap(), "an ability's {{1}} paid with red");
    let c = hand(&mut g, P, &["Snapback", "Ponder"])[0];
    pool(&mut g, P, "C");
    let at = Some(card(&g, "Opt"));
    assert!(altcost::pay_alt(&mut g, P, c, at).unwrap());
    let (spent, coloured) = cast::take_mana_record(&mut g, P);
    assert_eq!((spent, coloured), (1, false), "one colourless mana was spent on Snapback");
}

/// "if no mana was spent to cast it": tapping creatures for convoke spends no mana (CR 702.51a)
#[test]
#[ignore = "adv4: convoke counts as mana spent, open"]
fn creatures_tapped_for_convoke_are_no_mana_spent() {
    let mut g = game();
    for _ in 0..5 {
        ready_perm(&mut g, P, "Sram, Senior Edificer");
    }
    let c = hand(&mut g, P, &["Triplicate Spirits"])[0];
    assert!(sim_core::engine::mana::pay_spell(&mut g, P, c, 3, "WW", true).unwrap());
    assert_eq!(cast::take_mana_record(&mut g, P).0, 0);
}

/// Exhibition Tidecaller: "if five or more mana was spent to cast that spell"
#[test]
#[ignore = "adv4: Tidecaller counts a pitched spell as paid, open"]
fn a_free_five_drop_is_not_five_mana_spent() {
    let mut g = game();
    perm(&mut g, P, "Exhibition Tidecaller");
    let n = g.player(Q).library.len();
    let c = hand(&mut g, P, &["Misdirection", "Ponder"])[0];
    let at = Some(card(&g, "Opt"));
    assert!(altcost::pay_alt(&mut g, P, c, at).unwrap());
    g.player_mut(P).hand.retain(|&x| x != c);
    let _ = cast::cast_unstacked(&mut g, P, c).unwrap();
    assert_eq!(n - g.player(Q).library.len(), 3, "no mana was spent on the Misdirection");
}

/// every counter-as-cast permanent against every way to pay, AI and person: the record decides each one rightly
#[test]
fn hosers_read_the_record_of_the_payment_that_was_made() {
    // (hoser, countered when nothing is paid, when {1} colourless, when {1} coloured)
    for (h, none, colourless, coloured) in [
        ("Lavinia, Azorius Renegade", true, false, false),
        ("Vexing Bauble", true, false, false),
        ("Boromir, Warden of the Tower", true, false, false),
        ("Void Mirror", true, true, false),
    ] {
        for (paid, want) in [("", none), ("C", colourless), ("R", coloured)] {
            for human in [false, true] {
                let mut g = game();
                no_copies(&mut g, &["Mox Amber"]);
                perm(&mut g, Q, h);
                if human {
                    person(&mut g, P, &[]);
                }
                let c = hand(&mut g, P, &["Mox Amber"])[0];
                cast::clear_mana_record(&mut g);
                if paid != "" {
                    perm(&mut g, Q, "Sphere of Resistance");
                    if human {
                        pool(&mut g, P, paid);
                    } else {
                        lands(&mut g, P, if paid == "C" { "Darksteel Citadel" } else { "Mountain" }, 1, false);
                    }
                    assert!(cast::pay_free(&mut g, P, c).unwrap(), "{h} {paid} human {human}");
                }
                cast::cast_card(&mut g, P, c, "hand", Ctx::default()).unwrap();
                assert_eq!(!has(&g, P, "Mox Amber"), want, "{h}: {{{paid}}} paid, human {human}");
                assert_eq!(zone_of(&g, c).len(), 1, "{h} {paid} {human}: {:?}", zone_of(&g, c));
            }
        }
    }
}

/// a person taps for two spells at once: each spell's record is its own
#[test]
fn a_person_who_floats_mana_for_two_spells_pays_each_its_own() {
    let mut g = game();
    no_copies(&mut g, &["Ragavan, Nimble Pilferer", "Mind Stone", "Mox Amber"]);
    perm(&mut g, Q, "Void Mirror");
    perm(&mut g, Q, "Lavinia, Azorius Renegade");
    person(&mut g, P, &[]);
    lands(&mut g, P, "Forest", 4, true);
    pool(&mut g, P, "RCCC");
    let [a, b, m] = hand(&mut g, P, &["Ragavan, Nimble Pilferer", "Mind Stone", "Mox Amber"])[..] else { panic!() };
    assert_eq!(play(&mut g, P, a), None);
    assert!(has(&g, P, "Ragavan, Nimble Pilferer"), "red mana was spent on it");
    assert_eq!(play(&mut g, P, b), None);
    assert!(!has(&g, P, "Mind Stone"), "only colourless mana was spent on it: Void Mirror");
    assert_eq!(play(&mut g, P, m), None);
    assert!(!has(&g, P, "Mox Amber"), "nothing was spent on it");
    for c in [a, b, m] {
        assert_eq!(zone_of(&g, c).len(), 1, "{:?}", zone_of(&g, c));
    }
}

// ------------------------------------------------------------------ 4. one right zone for every cast by card code
#[test]
fn free_casts_end_in_one_zone_under_every_counter() {
    let mut answered = 0;
    for counter in ["Counterspell", "Memory Lapse", "Dissipate"] {
        for name in ["Sol Ring", "Ponder", "Llanowar Elves", "Rhystic Study"] {
            for human in [false, true] {
                let mut g = game();
                no_copies(&mut g, &[counter, name]);
                if human {
                    person(&mut g, P, &[]);
                }
                lands(&mut g, Q, "Island", 3, false);
                let k = hand(&mut g, Q, &[counter])[0];
                let c = card(&g, name);
                let mut r = cast::cast_unstacked(&mut g, P, c).unwrap();
                let ok = r.window(&mut g, P, c, 9.0, vec![]).unwrap();
                if ok {
                    continue; // not answered here
                }
                answered += 1;
                cast::countered(&mut g, P, c, "hand", &r).unwrap();
                let want = match counter {
                    "Memory Lapse" => "0library",
                    "Dissipate" => "0exile",
                    _ => "0gy",
                };
                assert_eq!(zone_of(&g, c), [want], "{name} countered by {counter}, human {human}");
                assert_eq!(zone_of(&g, k), ["1gy"], "{counter}");
            }
        }
    }
    assert!(answered >= 20, "only {answered} of 24 were answered");
}

/// a person who declines the tax keeps the card and the mana
#[test]
fn declining_a_free_casts_tax_costs_nothing() {
    let mut g = game();
    no_copies(&mut g, &["Sol Ring"]);
    perm(&mut g, Q, "Sphere of Resistance");
    person(&mut g, P, &[("cost increase", "no")]);
    pool(&mut g, P, "RR");
    let c = hand(&mut g, P, &["Sol Ring"])[0];
    assert!(!cast::pay_free(&mut g, P, c).unwrap());
    assert_eq!(g.player(P).pool.total(), 2);
    assert_eq!(zone_of(&g, c), ["0hand"]);
    assert_eq!(cast::take_mana_record(&mut g, P), (0, false));
}

// ------------------------------------------------------------------ 5. Opposition Agent
/// Doomsday is a search ("Search your library and graveyard for five cards"): the Agent's controller makes it and the
/// cards found are exiled for them, so none goes on top of the caster's library
#[test]
#[ignore = "adv4: Doomsday ignores Opposition Agent, open"]
fn doomsday_under_opposition_agent_leaves_the_caster_no_pile() {
    for human in [false, true] {
        let mut g = game_of(&["arzakon", KRAUM], 1);
        perm(&mut g, Q, "Opposition Agent");
        if human {
            person(&mut g, P, &[]);
        }
        free(&mut g, P, "Doomsday", Ctx::default());
        assert!(
            g.player(P).library.is_empty(),
            "human {human}: the caster has {} cards on top",
            g.player(P).library.len()
        );
        assert_eq!(g.player(Q).agent_ids.len(), 5, "human {human}");
    }
}

/// an Opposition Agent without abilities controls no search
#[test]
#[ignore = "adv4: an Agent without abilities still takes searches, open"]
fn a_neutered_opposition_agent_takes_nothing() {
    let mut g = game();
    let m = perm(&mut g, Q, "Opposition Agent");
    g.perm_mut(m).neutered = true;
    free(&mut g, P, "Demonic Tutor", Ctx::default());
    assert!(g.player(Q).agent_ids.is_empty());
}

/// cards in data/cards.json whose cast makes their caster search their library
const SEARCHES: &[&str] = &[
    "Academy Rector",
    "Archaeomancer's Map",
    "Beseech the Mirror",
    "Buried Alive",
    "Chord of Calling",
    "Cloud, Midgar Mercenary",
    "Conduit of Ruin",
    "Crop Rotation",
    "Cruel Tutor",
    "Cultivate",
    "Dark Petition",
    "Demonic Tutor",
    "Diabolic Intent",
    "Diabolic Revelation",
    "Diabolic Tutor",
    "Dune Mover",
    "Eladamri's Call",
    "Eldritch Evolution",
    "Enlightened Tutor",
    "Entish Restoration",
    "Entomb",
    "Entrust the Spark",
    "Environmental Scientist",
    "Fabricate",
    "Farhaven Elf",
    "Farseek",
    "Fblthp, Knows the Way",
    "Fierce Empath",
    "Fighter Class",
    "Finale of Devastation",
    "Formidable Speaker",
    "Gamble",
    "Gifts Ungiven",
    "Goblin Engineer",
    "Goblin Matron",
    "Goblin Recruiter",
    "Godo, Bandit Warlord",
    "Grim Servant",
    "Grim Tutor",
    "Grow from the Ashes",
    "Harrow",
    "Harvest Season",
    "Heliod's Pilgrim",
    "Hoarding Broodlord",
    "Hour of Promise",
    "Idyllic Tutor",
    "Imperial Recruiter",
    "Imperial Seal",
    "Intuition",
    "Kodama's Reach",
    "Kor Cartographer",
    "Legion Conquistador",
    "Many Partings",
    "Merchant Scroll",
    "Moon-Blessed Cleric",
    "Mystical Tutor",
    "Natural Order",
    "Nature's Lore",
    "Nature's Rhythm",
    "Omen of the Hunt",
    "Open the Armory",
    "Personal Tutor",
    "Pia, Aether Ascetic",
    "Pilgrim's Eye",
    "Plea for Guidance",
    "Primeval Titan",
    "Profane Tutor",
    "Rampant Growth",
    "Ranger of Eos",
    "Realms Uncharted",
    "Reckless Handling",
    "Recruiter of the Guard",
    "Reshape",
    "Ringsight",
    "Roiling Regrowth",
    "Rune-Scarred Demon",
    "Scapeshift",
    "Scheming Symmetry",
    "Shared Roots",
    "Silver Deputy",
    "Skyshroud Claim",
    "Solemn Simulacrum",
    "Solve the Equation",
    "Sowing Mycospawn",
    "Spellseeker",
    "Spider-Man, Brooklyn Visionary",
    "Springbloom Druid",
    "Steelshaper's Gift",
    "Stoneforge Mystic",
    "Strixhaven Skycoach",
    "Sylvan Scrying",
    "Taj-Nar Swordsmith",
    "The Seriema",
    "Thirsting Roots",
    "Three Dreams",
    "Three Visits",
    "Tiamat",
    "Tinker",
    "Tithe",
    "Transmute Artifact",
    "Tribute Mage",
    "Trinket Mage",
    "Trophy Mage",
    "Unmarked Grave",
    "Vampiric Tutor",
    "Wargate",
    "Whir of Invention",
    "Wood Elves",
    "Worldly Tutor",
];

/// every search cast into an opponent's Opposition Agent, by an AI and by a person: what leaves the library goes to the
/// Agent's controller and nowhere else
#[test]
fn every_search_spell_gives_its_finds_to_the_agents_controller() {
    const LIB: &[&str] = &[
        "Forest",
        "Island",
        "Plains",
        "Swamp",
        "Mountain",
        "Breeding Pool",
        "Sol Ring",
        "Llanowar Elves",
        "Darksteel Mutation",
        "Rhystic Study",
        "Lightning Greaves",
        "Counterspell",
        "Demonic Tutor",
        "Elesh Norn, Grand Cenobite",
        "Sword of Feast and Famine",
        "Krenko, Mob Boss",
        "Siege-Gang Commander",
        "Ponder",
        "Trinket Mage",
        "Miirym, Sentinel Wyrm",
        "Karn Liberated",
        "Sram, Senior Edificer",
        "Rancor",
        "Darksteel Forge",
        "Mox Opal",
        "Urborg, Tomb of Yawgmoth",
        "Ancient Tomb",
        "Forest",
        "Island",
        "Plains",
        "Swamp",
        "Mountain",
    ];
    for name in SEARCHES {
        for human in [false, true] {
            let mut g = game();
            perm(&mut g, Q, "Opposition Agent");
            perm(&mut g, Q, "Llanowar Elves");
            lands(&mut g, P, "Command Tower", 14, false);
            perm(&mut g, P, "Birds of Paradise");
            perm(&mut g, P, "Mind Stone");
            if human {
                person(&mut g, P, &[]);
                pool(&mut g, P, &"WUBRG".repeat(9));
            }
            let c = hand(&mut g, P, &[name, "Island", "Llanowar Elves", "Forest"])[0];
            library(&mut g, P, LIB);
            g.player_mut(P).library.retain(|&x| x != c);
            let mut lost = g.player(P).library.clone();
            cast::clear_mana_record(&mut g);
            g.last_x = 4;
            let ctx = Ctx { x: 4, ..cast::spell_targets(&g, P, c, None) };
            cast::cast_card(&mut g, P, c, "hand", ctx).unwrap();
            for x in &g.player(P).library {
                lost.remove(lost.iter().position(|y| y == x).unwrap());
            }
            let mut found = g.player(Q).agent_ids.clone();
            lost.sort();
            found.sort();
            assert!(!found.is_empty(), "{name}, human {human}: nothing was found");
            assert_eq!(lost, found, "{name}, human {human}");
        }
    }
}

/// two Agents, one of them the searcher's own: only an opponent's takes the search; the taken card can be cast later
#[test]
fn agents_on_both_sides_take_only_the_other_players_search() {
    for human in [false, true] {
        let mut g = game_of(&[SISAY, KRAUM, "yshtola"], 1);
        perm(&mut g, P, "Opposition Agent");
        let a = perm(&mut g, Q, "Opposition Agent");
        library(&mut g, P, &["Forest", "Llanowar Elves", "Island"]);
        library(&mut g, R, &["Ponder", "Forest", "Sol Ring"]);
        if human {
            person(&mut g, Q, &[("Opposition Agent", "Llanowar Elves")]);
        }
        free(&mut g, P, "Demonic Tutor", Ctx::default());
        assert_eq!(g.player(Q).agent_ids.len(), 1);
        assert!(g.player(P).agent_ids.is_empty());
        assert_eq!(g.player(P).library.len(), 2);
        zones::die(&mut g, a, "destroy").unwrap();
        free(&mut g, R, "Demonic Tutor", Ctx::default());
        assert_eq!(g.player(P).agent_ids.len(), 1, "P's own Agent takes R's search");
        // the Agent's owner plays the found creature with mana of any colour
        let c = g.player(Q).agent_ids[0];
        if human {
            assert_eq!(&*g.db.get(c).name, "Llanowar Elves");
            g.active = Some(Q);
            pool(&mut g, Q, "R");
            assert_eq!(play(&mut g, Q, c), None, "red mana pays {{G}} for it");
            assert!(has(&g, Q, "Llanowar Elves"));
            assert_eq!(zone_of(&g, c), ["1field"]);
        }
    }
}

// ------------------------------------------------------------------ 6. split cards
fn split_card() -> (Game, CardId) {
    let mut g = game();
    perm(&mut g, Q, "Sol Ring");
    perm(&mut g, Q, "Rhystic Study");
    let c = card(&g, "Wear // Tear");
    (g, c)
}

/// fuse: "you may cast one or both halves of this card from your hand" (CR 702.102a)
#[test]
#[ignore = "adv4: fuse is offered from the library, open"]
fn a_split_card_is_fused_only_from_the_hand() {
    let (mut g, c) = split_card();
    let seen = Arc::new(std::sync::Mutex::new(vec![]));
    let s = seen.clone();
    let h = Arc::new(ScriptHuman::from_fn(move |r: &Request| {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do":"pass"}));
        }
        if r.prompt.contains("which half") {
            s.lock().unwrap().extend(r.choices.iter().cloned());
        }
        if r.choices.is_empty() { Answer::Yes } else { Answer::Pick(0) }
    }));
    g.humans.add(P, h);
    perm(&mut g, P, "Bolas's Citadel");
    g.player_mut(P).library.push(c);
    let life0 = g.player(P).life;
    let why = human::cast(&mut g, P, c, "citadel").unwrap();
    let seen = seen.lock().unwrap().clone();
    assert!(!seen.is_empty(), "no choice asked: {why:?}, life {life0} -> {}", g.player(P).life);
    assert!(!seen.iter().any(|x| x.contains("fused")), "offered from the library: {seen:?}");
}

/// Wear destroys "target artifact", Tear "target enchantment": a land can be either
#[test]
#[ignore = "adv4: Wear and Tear cannot target lands, open"]
fn split_halves_can_hit_artifact_and_enchantment_lands() {
    let mut g = game();
    lands(&mut g, Q, "Darksteel Citadel", 1, false);
    lands(&mut g, Q, "Urza's Saga", 1, false);
    let c = hand(&mut g, P, &["Wear // Tear"])[0];
    let open = sim_core::impls::split::open(&g, P, c, &|_, _, _| true);
    let modes: Vec<&str> = open.iter().map(|w| w.mode).collect();
    assert_eq!(modes, ["wear", "tear", "fuse"]);
}

/// the mana value a hoser sees: 2, 1 and 3 on the stack; 3 everywhere else (CR 709.4b)
#[test]
#[ignore = "adv4: a split card off the stack has only its first half's mana value, open"]
fn split_card_values_on_the_stack_and_elsewhere() {
    for (n, half, countered) in [
        (2, "Wear (", true),
        (1, "Tear (", true),
        (3, "fused", true),
        (3, "Wear (", false),
        (3, "Tear (", false),
        (1, "fused", false),
        (2, "fused", false),
    ] {
        let (mut g, _) = split_card();
        chalice(&mut g, n);
        person(&mut g, P, &[("which half", half), ("(wear)", "Sol Ring"), ("(tear)", "Rhystic Study")]);
        pool(&mut g, P, "RRWW");
        let c = hand(&mut g, P, &["Wear // Tear"])[0];
        assert_eq!(play(&mut g, P, c), None);
        let hit = !has(&g, Q, "Sol Ring") || !has(&g, Q, "Rhystic Study");
        assert_eq!(hit, !countered, "Chalice on {n}, {half}");
        assert_eq!(zone_of(&g, c), ["0gy"]);
    }
    let (g, c) = split_card();
    assert_eq!(g.db.get(c).cmc, 3, "in every zone but the stack a split card has both halves' mana value");
}

/// Vibrance, evoke {R/G}{R/G}: "if {R}{R} was spent to cast it, this creature deals 3 damage"
#[test]
#[ignore = "adv4: the {R}{R} mode of Vibrance is paid with green, open"]
fn vibrance_evoked_with_green_mana_deals_no_damage() {
    let mut g = game_of(&["rograkh-thrasios-creature-combo", KRAUM], 1);
    lands(&mut g, P, "Forest", 2, false);
    ready_perm(&mut g, Q, "Llanowar Elves");
    ready_perm(&mut g, Q, "Tymna the Weaver");
    hand(&mut g, P, &["Vibrance"]);
    let opts = brain::main_options(&mut g, P, false).unwrap();
    let red: Vec<&String> = opts.iter().map(|o| &o.label).filter(|l| l.contains("{R}{R}")).collect();
    assert!(red.is_empty(), "two Forests cannot spend {{R}}{{R}}: {red:?}");
}

/// Sunforger: "search ... for a red or white instant card ... and cast that card": not cast, it stays in the library
#[test]
#[ignore = "adv4: an unpaid Sunforger cast becomes a tutor to hand, open"]
fn a_sunforger_card_that_cannot_be_paid_for_is_not_put_into_the_hand() {
    let mut g = game_of(&["aurelia-boros-extra-combats", KRAUM], 1);
    lands(&mut g, P, "Plateau", 2, false);
    perm(&mut g, Q, "Sphere of Resistance");
    ready_perm(&mut g, Q, "Elesh Norn, Grand Cenobite");
    let e = ready_perm(&mut g, P, "Sram, Senior Edificer");
    let s = perm(&mut g, P, "Sunforger");
    g.perm_mut(s).attached = Some(e);
    library(&mut g, P, &["Path to Exile", "Swords to Plowshares", "Forest"]);
    let opts = brain::main_options(&mut g, P, false).unwrap();
    if let Some(o) = opts.iter().find(|o| o.label.starts_with("Sunforger: cast")) {
        let _ = sim_core::ai::act::perform(&mut g, P, o.act.as_ref().unwrap()).unwrap();
    }
    assert!(g.player(P).hand.is_empty(), "a tutor to hand: {:?}", g.db.get(g.player(P).hand[0]).name);
}

/// Bolas's Citadel: "pay life equal to its mana value": the spell cast is Tear, mana value 1
#[test]
#[ignore = "adv4: Citadel charges the first half for either half, open"]
fn a_split_half_from_bolass_citadel_costs_that_halfs_life() {
    let (mut g, c) = split_card();
    person(&mut g, P, &[("which half", "Tear ("), ("(tear)", "Rhystic Study")]);
    perm(&mut g, P, "Bolas's Citadel");
    g.player_mut(P).library.push(c);
    let life0 = g.player(P).life;
    assert_eq!(human::cast(&mut g, P, c, "citadel").unwrap(), None);
    assert!(!has(&g, Q, "Rhystic Study"));
    assert_eq!(life0 - g.player(P).life, 1);
}

// ------------------------------------------------------------------ 7. X
/// X of a spell cast without paying its mana cost is 0 (CR 107.3b)
#[test]
fn a_free_x_spell_has_x_zero() {
    for name in ["Walking Ballista", "Hydroid Krasis", "Astral Cornucopia", "Mikaeus, the Lunarch"] {
        let mut g = game();
        lands(&mut g, P, "Command Tower", 10, false);
        g.last_x = 7;
        let c = hand(&mut g, P, &[name])[0];
        g.player_mut(P).hand.clear();
        g.player_mut(P).library.push(c);
        let urza = ready_perm(&mut g, P, "Urza, Lord High Artificer");
        for _ in 0..60 {
            // his ability shuffles first: again until the card on top is the one
            if g.player(P).perms.iter().any(|&m| g.perm(m).cd == Some(c)) || zone_of(&g, c) == ["0gy"] {
                break;
            }
            g.player_mut(P).library = vec![c];
            g.last_x = 7;
            sim_core::impls::t5::urza_top(&mut g, urza, P).unwrap();
        }
        let _ = life::check_state(&mut g);
        let n = g.player(P).perms.iter().find(|&&m| g.perm(m).cd == Some(c)).map(|&m| g.perm(m).plus);
        assert!(n.unwrap_or(0) == 0, "{name} entered with {n:?} counters");
    }
}

/// the AI pays an X with its taxes and reductions, and Doubling Season doubles what enters
#[test]
fn the_ai_pays_x_after_taxes() {
    for (tax, want) in [(false, 3), (true, 2)] {
        let mut g = game();
        lands(&mut g, P, "Command Tower", 6, false);
        if tax {
            for _ in 0..2 {
                perm(&mut g, Q, "Sphere of Resistance");
            }
        }
        let c = hand(&mut g, P, &["Walking Ballista"])[0];
        assert!(brain::do_cast(&mut g, P, c, None).unwrap());
        let m = *g.player(P).perms.last().unwrap();
        assert_eq!(g.perm(m).plus, want, "tax {tax}");
    }
}

// ------------------------------------------------------------------ 8. Angel's Grace
#[test]
fn angels_grace_saves_from_damage() {
    let mut g = game_of(&[KRAUM, "dack-fayden-white-stax"], 1);
    lands(&mut g, Q, "Plains", 1, false);
    let c = hand(&mut g, Q, &["Angel's Grace"])[0];
    g.player_mut(Q).life = 3;
    life::lose_life(&mut g, Q, 9, Some(P), "damage", None).unwrap();
    life::check_state(&mut g).unwrap();
    assert!(g.player(Q).alive);
    assert_eq!(zone_of(&g, c), ["1gy"]);
}

/// "You can't lose the game this turn and your opponents can't win the game this turn": it stops an Oracle's trigger
#[test]
#[ignore = "adv4: Angel's Grace is not cast at, and does not stop, an alternate win, open"]
fn angels_grace_stops_an_opponents_oracle() {
    let mut g = game_of(&[KRAUM, "dack-fayden-white-stax"], 1);
    lands(&mut g, Q, "Plains", 1, false);
    assert!(hand(&mut g, Q, &["Angel's Grace"]).len() == 1);
    g.player_mut(P).library.clear();
    free(&mut g, P, "Thassa's Oracle", Ctx::default());
    assert!(g.winner != Some(P), "Angel's Grace in hand with {{W}} open: the win is stopped");
}
