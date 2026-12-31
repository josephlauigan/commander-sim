//! Fifth round of the counterspell, redirect and priority-stop repairs: the general causes behind the fourth review's
//! findings. Its own examples are in adv_fix_counters4.rs.
mod play_common;

use play_common::*;
use sim_core::engine::{cast, removal, stack, zones};
use sim_core::human::{alt, human};
use sim_core::ids::CardId;
use sim_core::state::{Ctx, StackKind, Step};
use std::sync::Arc;

/// P1's main phase; P0 is Tymna/Esior (white, blue, black)
fn game() -> Game {
    let mut g = table(&["tymna_esior", "seph", "loot_retired"]);
    g.active = Some(P1);
    g.step = Step::Main1;
    g
}

fn push(g: &mut Game, p: PlayerId, name: &str, ctx: Ctx) -> (u32, CardId) {
    let c = take(g, p, name);
    let it = stack::spell_item(g, p, c, ctx, 10.0);
    let id = it.id;
    g.stack.push(it);
    (id, c)
}

/// a person at p who does `act` at the first priority where a spell is on the stack, passes after that, and answers every
/// other question with the first choice that contains `word`, else the first; `asked` counts the priorities
fn person(
    g: &mut Game,
    p: PlayerId,
    act: Option<Value>,
    word: &str,
) -> (Arc<ScriptHuman>, Arc<std::sync::Mutex<usize>>) {
    let (mut act, word) = (act, word.to_string());
    let asked = Arc::new(std::sync::Mutex::new(0));
    let count = asked.clone();
    let mut n = 0;
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        n += 1;
        if n > 200 {
            return Answer::Cancel;
        }
        if r.kind == "priority" {
            *count.lock().unwrap() += 1;
            return Answer::Action(act.take().unwrap_or(json!({"do": "pass"})));
        }
        if r.choices.is_empty() {
            return Answer::Yes;
        }
        Answer::Pick(r.choices.iter().position(|x| !word.is_empty() && x.contains(&word)).unwrap_or(0))
    }));
    h.set_autopass("respond");
    g.humans.add(p, h.clone());
    (h, asked)
}

fn cast_first() -> Option<Value> {
    Some(json!({"do": "cast", "card": 0}))
}

fn free_in_exile(g: &mut Game, p: PlayerId, owner: PlayerId, name: &str) -> CardId {
    let c = take(g, owner, name);
    g.player_mut(owner).exile.push(c);
    g.player_mut(p).free_play.push(c);
    c
}

// ================================================================== uses of a card and their own locks (defect 3)
/// the plays p's menu has for the card in hand
fn offered(g: &mut Game, p: PlayerId, c: CardId) -> usize {
    alt::hand_alts(g, p, c).unwrap().len()
}

#[test]
fn each_use_of_a_card_has_its_own_locks() {
    // a needle stops an activated ability, not a foretell, a plot or a suspend; silence stops casting and suspending
    let cases = [
        ("Barren Moor", "Ability"),
        ("Muddle the Mixture", "SorceryAbility"),
        ("Delayed Blast Fireball", "Foretell"),
        ("Tumbleweed Rising", "Plot"),
        ("Rousing Refrain", "Suspend"),
    ];
    for (name, kind) in cases {
        let mut g = game();
        g.active = Some(P0);
        let c = hand(&mut g, P0, &[name])[0];
        // (the hooks' own judgement offers some plays only with a big creature, or with opponents holding cards)
        perm(&mut g, P0, "Grave Titan");
        hand(&mut g, P1, &["Sol Ring", "Sun Titan", "Swords to Plowshares"]);
        seat(&mut g, P0, vec![]);
        pool(&mut g, P0, &[('W', 9), ('U', 9), ('B', 9), ('R', 9), ('G', 9), ('C', 9)]);
        assert!(offered(&mut g, P0, c) > 0, "{name}");
        // Pithing Needle on the card
        let needle = perm(&mut g, P1, "Pithing Needle");
        g.perm_mut(needle).data.set(sim_core::state::DataKey::Imprint, sim_core::state::Val::Card(c));
        let needled = offered(&mut g, P0, c) == 0;
        assert_eq!(needled, kind.ends_with("Ability"), "{name} under a needle");
        zones::leave(&mut g, needle).unwrap();
        // the sorcery-speed ones wait for their controller's main phase with an empty stack
        push(&mut g, P1, "Demonic Tutor", Ctx::default());
        g.responding = 1;
        let in_response = offered(&mut g, P0, c) > 0;
        assert_eq!(in_response, matches!(kind, "Ability" | "Foretell"), "{name} with a spell on the stack");
    }
}

// ================================================================== batches of copies (defect 4)
fn copy_on_stack(g: &mut Game, name: &str) {
    let c = take(g, P1, name);
    let mut it = stack::spell_item(g, P1, c, Ctx::default(), 10.0);
    it.zone = "copy";
    it.kind = StackKind::Spell;
    g.stack.push(it);
}

#[test]
fn passing_a_copy_passes_the_rest_of_the_batch_until_something_changes() {
    let mut g = game();
    hand(&mut g, P0, &["Counterspell"]);
    lands(&mut g, P0, "Island", 2, false);
    let (_, asked) = person(&mut g, P0, None, "");
    let next = |g: &mut Game| {
        g.stack.clear();
        copy_on_stack(g, "Demonic Tutor");
        human::stack_priority(g, P0).unwrap();
        g.stack.clear();
    };
    next(&mut g);
    assert_eq!(*asked.lock().unwrap(), 1);
    next(&mut g);
    next(&mut g);
    assert_eq!(*asked.lock().unwrap(), 1, "the same copy again");
    perm(&mut g, P0, "Sol Ring");
    next(&mut g);
    assert_eq!(*asked.lock().unwrap(), 2, "their board changed");
    // something else went on the stack in between
    push(&mut g, P1, "Sol Ring", Ctx::default());
    g.stack.clear();
    next(&mut g);
    assert_eq!(*asked.lock().unwrap(), 3, "a new spell");
}

// ================================================================== casting from exile without paying (defect 7)
#[test]
fn a_redirect_from_another_players_exile_ends_with_its_owner() {
    for (name, word) in [("Misdirection", "Sun Titan"), ("Commandeer", "Sun Titan")] {
        let mut g = game();
        let mine = perm(&mut g, P0, "Grave Titan");
        perm(&mut g, P1, "Sun Titan");
        let c = free_in_exile(&mut g, P0, P0, name);
        // the same card held by P0 stays held
        let swords = hand(&mut g, P1, &["Swords to Plowshares"])[0];
        person(&mut g, P0, Some(json!({"do": "cast", "zone": "ex", "card": c.0})), word);
        cast::cast_card(&mut g, P1, swords, "hand", Ctx { target: Some(mine), ..Ctx::default() }).unwrap();
        assert!(g.player(P0).gy.contains(&c) && !g.player(P0).exile.contains(&c), "{name}");
    }
}

#[test]
fn a_redirect_from_exile_with_nothing_to_act_on_stays_in_exile() {
    let mut g = game();
    let c = free_in_exile(&mut g, P0, P0, "Misdirection");
    let tutor = hand(&mut g, P1, &["Demonic Tutor"])[0]; // no single target
    person(&mut g, P0, Some(json!({"do": "cast", "zone": "ex", "card": c.0})), "");
    cast::cast_card(&mut g, P1, tutor, "hand", Ctx::default()).unwrap();
    assert!(g.player(P0).exile.contains(&c) && !g.player(P0).hand.contains(&c));
}

// ================================================================== a taken spell (defect 9)
#[test]
fn an_ai_that_takes_an_exile_spell_gets_a_card_and_keeps_its_library() {
    for name in ["Demonic Consultation", "Tainted Pact"] {
        let mut g = game();
        let c = take(&mut g, P1, name);
        let (held, lib, theirs) = (g.player(P2).hand.len(), g.player(P2).library.len(), g.player(P1).library.len());
        cast::resolve(&mut g, P2, c, &Ctx { owner: Some(P1), ..Ctx::default() }, "hand").unwrap();
        assert_eq!(g.player(P2).hand.len(), held + 1, "{name}");
        assert!(g.player(P2).library.len() + 30 > lib, "{name}: {lib} -> {}", g.player(P2).library.len());
        assert_eq!(g.player(P1).library.len(), theirs, "{name}");
    }
}

// ================================================================== spells that return spells (defect 10)
#[test]
fn a_person_returns_a_spell_with_each_card_that_can() {
    for name in ["Reprieve", "Sink into Stupor // Soporific Springs", "Venser, Shaper Savant"] {
        for spell in ["Demonic Tutor", "Supreme Verdict"] {
            let mut g = game();
            let c = hand(&mut g, P1, &[spell])[0];
            let mine = hand(&mut g, P0, &[name])[0];
            pool(&mut g, P0, &[('W', 5), ('U', 5)]);
            let cards = g.player(P0).hand.len();
            person(&mut g, P0, cast_first(), "spell");
            cast::cast_card(&mut g, P1, c, "hand", Ctx::default()).unwrap();
            // (Supreme Verdict can't be countered: it is returned all the same)
            assert!(g.player(P1).hand.contains(&c), "{name} at {spell}");
            assert!(!g.player(P0).hand.contains(&mine), "{name} at {spell}");
            let drawn = usize::from(name == "Reprieve");
            assert_eq!(g.player(P0).hand.len(), cards - 1 + drawn, "{name}");
        }
    }
}

#[test]
fn sink_into_stupor_returns_a_permanent_too() {
    let mut g = game();
    let titan = perm(&mut g, P1, "Sun Titan");
    perm(&mut g, P0, "Grave Titan");
    hand(&mut g, P0, &["Sink into Stupor // Soporific Springs"]);
    g.active = Some(P0);
    pool(&mut g, P0, &[('U', 3)]);
    seat(&mut g, P0, vec![by_text("Sun Titan")]);
    let r = human::apply(&mut g, P0, &json!({"do": "cast", "card": 0})).unwrap();
    assert_eq!(r, None);
    assert!(!g.perm(titan).on_bf);
}

#[test]
fn an_ai_returns_a_big_spell() {
    for name in ["Reprieve", "Sink into Stupor // Soporific Springs"] {
        let mut returned = 0;
        for seed in 0..8 {
            let mut g = game();
            g.rng = sim_core::rng::Rng::from_u64(seed);
            g.active = Some(P1);
            // a wipe that can't be countered, with creatures of P0's to lose: returned all the same
            let c = hand(&mut g, P1, &["Supreme Verdict"])[0];
            perm(&mut g, P0, "Grave Titan");
            perm(&mut g, P0, "Sun Titan");
            let mine = hand(&mut g, P0, &[name])[0];
            lands(&mut g, P0, "Island", 3, false);
            lands(&mut g, P0, "Plains", 2, false);
            cast::cast_card(&mut g, P1, c, "hand", Ctx::default()).unwrap();
            returned += usize::from(g.player(P1).hand.contains(&c) && !g.player(P0).hand.contains(&mine));
        }
        assert!(returned > 0, "{name}: never used");
    }
}

// ================================================================== cards that change a target (defect 10)
#[test]
fn a_person_redirects_with_imps_mischief_and_loses_the_life() {
    let mut g = game();
    let mine = perm(&mut g, P0, "Grave Titan");
    let theirs = perm(&mut g, P1, "Sun Titan");
    let swords = hand(&mut g, P1, &["Swords to Plowshares"])[0];
    hand(&mut g, P0, &["Imp's Mischief"]);
    pool(&mut g, P0, &[('B', 2)]);
    let life = g.player(P0).life;
    person(&mut g, P0, cast_first(), "Sun Titan");
    cast::cast_card(&mut g, P1, swords, "hand", Ctx { target: Some(mine), ..Ctx::default() }).unwrap();
    assert!(g.perm(mine).on_bf && !g.perm(theirs).on_bf);
    assert_eq!(g.player(P0).life, life - 1);
}

#[test]
fn a_persons_specimen_takes_the_spell() {
    let mut g = game();
    let mine = perm(&mut g, P0, "Grave Titan");
    let swords = hand(&mut g, P1, &["Swords to Plowshares"])[0];
    let c = hand(&mut g, P0, &["Hydroelectric Specimen // Hydroelectric Laboratory"])[0];
    pool(&mut g, P0, &[('U', 3)]);
    person(&mut g, P0, cast_first(), "Swords");
    cast::cast_card(&mut g, P1, swords, "hand", Ctx { target: Some(mine), ..Ctx::default() }).unwrap();
    assert!(g.perm(mine).on_bf, "Swords kept its target");
    assert!(g.player(P0).exile.contains(&c), "the Specimen took it");
}

// ================================================================== copy effects a person holds
#[test]
fn a_person_copies_with_twincast_and_flare_of_duplication() {
    for (name, fodder) in [("Twincast", false), ("Flare of Duplication", false), ("Flare of Duplication", true)] {
        let mut g = game();
        let mine = perm(&mut g, P0, "Grave Titan");
        let theirs = perm(&mut g, P1, "Sun Titan");
        let swords = hand(&mut g, P1, &["Swords to Plowshares"])[0];
        hand(&mut g, P0, &[name]);
        let goblin = fodder.then(|| perm(&mut g, P0, "Goblin Guide"));
        if !fodder {
            pool(&mut g, P0, &[('U', 3), ('R', 3)]);
        }
        person(&mut g, P0, cast_first(), "Sun Titan");
        cast::cast_card(&mut g, P1, swords, "hand", Ctx { target: Some(mine), ..Ctx::default() }).unwrap();
        assert!(!g.perm(theirs).on_bf, "{name}: the copy");
        assert!(!g.perm(mine).on_bf, "{name}: the spell itself");
        assert!(goblin.is_none_or(|m| !g.perm(m).on_bf), "{name}: sacrificed");
    }
}

// ================================================================== a token's types (defect 11)
#[test]
fn a_token_has_the_types_it_was_made_with() {
    let mut g = game();
    let spec = zones::Tokens { types: vec!["construct", "artifact"], ..zones::Tokens::new(1, 3) };
    let token = zones::make_tokens(&mut g, P1, spec).unwrap()[0];
    for tgt in ["a", "ae", "ac"] {
        assert!(removal::legal_targets(&g, P0, "destroy", tgt, false, None).contains(&token), "{tgt}");
    }
    assert!(!removal::legal_targets(&g, P0, "destroy", "cna", false, None).contains(&token), "nonartifact");
}

// ================================================================== a taken spell's effect (the review's unsettled rows)
/// `who` resolves a spell P1 cast and lost to them
fn taken(g: &mut Game, who: PlayerId, person: bool, name: &str, ctx: Ctx) {
    let c = take(g, P1, name);
    if person {
        seat(g, who, vec![by_text("Titan"), by_text("Serra"), by_text("Goblin")]);
    }
    cast::resolve(g, who, c, &Ctx { owner: Some(P1), ..ctx }, "hand").unwrap();
}

#[test]
fn a_taken_dramatic_reversal_untaps_the_takers_nonland_permanents() {
    for person in [false, true] {
        let mut g = game();
        let ring = perm(&mut g, P2, "Sol Ring");
        let theirs = perm(&mut g, P1, "Sol Ring");
        let island = lands(&mut g, P2, "Island", 1, false)[0];
        for m in [ring, theirs, island] {
            g.perm_mut(m).tapped = true;
        }
        taken(&mut g, P2, person, "Dramatic Reversal", Ctx::default());
        assert!(!g.perm(ring).tapped && g.perm(theirs).tapped && g.perm(island).tapped, "person {person}");
    }
}

#[test]
fn a_taken_protection_spell_protects_the_takers_permanents() {
    for name in ["Heroic Intervention", "Flare of Fortitude"] {
        for person in [false, true] {
            let mut g = game();
            let mine = perm(&mut g, P2, "Grave Titan");
            let island = lands(&mut g, P2, "Island", 1, false)[0];
            let theirs = perm(&mut g, P1, "Sun Titan");
            taken(&mut g, P2, person, name, Ctx::default());
            for (m, want) in [(mine, true), (island, true), (theirs, false)] {
                assert_eq!(sim_core::engine::values::indestructible(&g, m), want, "{name}, person {person}");
            }
            assert!(!removal::legal_targets(&g, P1, "destroy", "c", false, None).contains(&mine), "{name}: hexproof");
        }
    }
}

#[test]
fn a_taken_ephemerate_blinks_the_takers_creature() {
    for person in [false, true] {
        let mut g = game();
        let mine = perm(&mut g, P2, "Grave Titan");
        let zombies = |g: &Game| g.player(P2).perms.iter().filter(|&&m| g.perm(m).token).count();
        let before = zombies(&g);
        taken(&mut g, P2, person, "Ephemerate", Ctx { target: Some(mine), ..Ctx::default() });
        assert!(!g.perm(mine).on_bf && has_perm(&g, P2, "Grave Titan"), "person {person}");
        assert_eq!(zombies(&g), before + 2, "person {person}: it entered again");
    }
}

#[test]
fn a_taken_razorgrass_ambush_deals_its_damage() {
    for person in [false, true] {
        let mut g = game();
        let goblin = perm(&mut g, P2, "Goblin Guide");
        g.in_combat = vec![goblin];
        let ctx = Ctx { target: Some(goblin), ..Ctx::default() };
        taken(&mut g, P2, person, "Razorgrass Ambush // Razorgrass Field", ctx);
        assert!(!g.perm(goblin).on_bf, "person {person}");
    }
}

#[test]
fn a_taken_flare_of_duplication_copies_for_its_taker() {
    for name in ["Flare of Duplication", "Twincast"] {
        let mut g = game();
        let theirs = perm(&mut g, P1, "Sun Titan");
        let other = perm(&mut g, P2, "Grave Titan");
        let c = hand(&mut g, P2, &[name])[0];
        lands(&mut g, P2, "Island", 2, false);
        lands(&mut g, P2, "Mountain", 2, false);
        hand(&mut g, P0, &["Commandeer"]);
        pool(&mut g, P0, &[('U', 7)]);
        // P0 takes the copier: the copy of P2's Swords is P0's, who points it at P2's creature
        let mine = name.to_string();
        let mut done = false;
        let h = Arc::new(ScriptHuman::from_fn(move |r| {
            if r.kind == "priority" {
                let up = r.data["stack"].as_array().is_some_and(|s| s.iter().any(|x| x["name"] == mine.as_str()));
                let act = up && !done;
                done |= up;
                return Answer::Action(if act { json!({"do": "cast", "card": 0}) } else { json!({"do": "pass"}) });
            }
            if r.choices.is_empty() {
                return Answer::Yes;
            }
            let word = [mine.as_str(), "Grave Titan"];
            Answer::Pick(r.choices.iter().position(|x| word.iter().any(|w| x.contains(w))).unwrap_or(0))
        }));
        h.set_autopass("respond");
        g.humans.add(P0, h);
        let swords = hand(&mut g, P2, &["Swords to Plowshares"])[0];
        cast::cast_card(&mut g, P2, swords, "hand", Ctx { target: Some(theirs), ..Ctx::default() }).unwrap();
        assert!(!g.player(P2).hand.contains(&c), "{name}: the AI cast it");
        assert!(!g.perm(other).on_bf, "{name}: the copy went to its taker");
    }
}

#[test]
fn a_taken_victimize_returns_the_takers_creatures() {
    for person in [false, true] {
        let mut g = game();
        let fodder = perm(&mut g, P2, "Goblin Guide");
        for name in ["Grave Titan", "Serra Angel"] {
            let c = take(&mut g, P2, name);
            g.player_mut(P2).gy.push(c);
        }
        // (P1's choices as they cast it are not P2's)
        let chosen = vec![take(&mut g, P1, "Inferno Titan")];
        g.player_mut(P1).gy.extend(&chosen);
        taken(&mut g, P2, person, "Victimize", Ctx { cards: chosen.clone(), ..Ctx::default() });
        assert!(!g.perm(fodder).on_bf, "person {person}: nothing sacrificed");
        assert!(has_perm(&g, P2, "Grave Titan") && has_perm(&g, P2, "Serra Angel"), "person {person}");
        assert!(g.player(P1).gy.contains(&chosen[0]));
    }
}

#[test]
fn a_person_casting_them_gets_the_effect_too() {
    let names = ["Dramatic Reversal", "Heroic Intervention", "Flare of Fortitude", "Ephemerate"];
    for name in names.into_iter().chain(["Razorgrass Ambush // Razorgrass Field"]) {
        let mut g = game();
        g.active = Some(P0);
        let mine = perm(&mut g, P0, "Grave Titan");
        let attacker = perm(&mut g, P1, "Goblin Guide");
        g.perm_mut(mine).tapped = true;
        hand(&mut g, P0, &[name]);
        pool(&mut g, P0, &[('W', 9), ('U', 9), ('G', 9), ('C', 9)]);
        if name.starts_with("Razorgrass") {
            g.in_combat = vec![attacker];
        }
        let answers = match name {
            "Ephemerate" => vec![by_text("Grave Titan")],
            _ if name.starts_with("Razorgrass") => vec![by_text("cast"), by_text("Goblin")],
            _ => vec![],
        };
        seat(&mut g, P0, answers);
        let r = human::apply(&mut g, P0, &json!({"do": "cast", "card": 0})).unwrap();
        assert_eq!(r, None, "{name}");
        match name {
            "Dramatic Reversal" => assert!(!g.perm(mine).tapped),
            "Ephemerate" => assert!(!g.perm(mine).on_bf && has_perm(&g, P0, "Grave Titan")),
            _ if name.starts_with("Razorgrass") => assert!(!g.perm(attacker).on_bf),
            _ => assert!(sim_core::engine::values::indestructible(&g, mine), "{name}"),
        }
    }
}

// ================================================================== a payment that fails or is refused
#[test]
fn a_failed_or_refused_payment_moves_nothing() {
    // Disrupting Shoal: X is chosen (or refused) with nothing to pay it; a graveyard counterspell and one on top of the
    // library with an empty pool
    for from in ["shoal", "graveyard", "top"] {
        let mut g = game();
        let name = match from {
            "shoal" => "Disrupting Shoal",
            "graveyard" => "Counterspell",
            _ => "Warping Wail",
        };
        let c = take(&mut g, P0, name);
        match from {
            "shoal" => g.player_mut(P0).hand.push(c),
            "graveyard" => {
                g.player_mut(P0).gy.push(c);
                g.player_mut(P0).yawg = true;
            }
            _ => {
                perm(&mut g, P0, "Mystic Forge");
                g.player_mut(P0).library.push(c);
            }
        }
        pool(&mut g, P0, &[('U', 1)]);
        push(&mut g, P1, "Demonic Tutor", Ctx::default());
        let before = (g.player(P0).hand.clone(), g.player(P0).gy.clone(), g.player(P0).library.clone());
        seat(&mut g, P0, vec![cancel()]);
        let zone = match from {
            "shoal" => "hand",
            "graveyard" => "gy",
            _ => "top",
        };
        let r = human::apply(&mut g, P0, &json!({"do": "cast", "zone": zone, "card": 0})).unwrap();
        assert!(r.is_some() || from == "shoal", "{from}: {r:?}");
        let after = (g.player(P0).hand.clone(), g.player(P0).gy.clone(), g.player(P0).library.clone());
        assert_eq!(before, after, "{from}");
        assert_eq!((pool_total(&g, P0), g.aim_x, g.stack.len()), (1, None, 1), "{from}");
    }
}

// ================================================================== the review's open questions
/// a person who takes the actions in order at their priorities (then passes), and picks the first choice with `word`
fn actor(g: &mut Game, p: PlayerId, acts: Vec<Value>, word: &'static str) -> Arc<ScriptHuman> {
    let mut acts = acts.into_iter();
    let mut n = 0;
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        n += 1;
        if n > 200 {
            return Answer::Cancel;
        }
        if r.kind == "priority" {
            return Answer::Action(acts.next().unwrap_or(json!({"do": "pass"})));
        }
        if r.choices.is_empty() {
            return Answer::Yes;
        }
        Answer::Pick(r.choices.iter().position(|x| x.contains(word)).unwrap_or(0))
    }));
    h.set_autopass("respond");
    g.humans.add(p, h.clone());
    h
}

#[test]
fn a_stop_covers_the_command_zone_and_the_top_of_the_library() {
    let mut g = game();
    hand(&mut g, P0, &[]);
    sim_core::testkit::set_commander(&mut g, P0, "Aven Mindcensor");
    push(&mut g, P1, "Demonic Tutor", Ctx::default());
    person(&mut g, P0, None, "");
    assert!(!human::can_respond(&g, P0), "no mana for it");
    lands(&mut g, P0, "Plains", 4, false);
    assert!(human::can_respond(&g, P0), "a flash commander");

    let mut g = game();
    hand(&mut g, P0, &[]);
    perm(&mut g, P0, "Mystic Forge");
    let wail = take(&mut g, P0, "Warping Wail");
    g.player_mut(P0).library.push(wail);
    lands(&mut g, P0, "Wastes", 2, false);
    push(&mut g, P1, "Demonic Tutor", Ctx::default());
    person(&mut g, P0, None, "");
    assert!(human::can_respond(&g, P0), "a counterspell on top");
}

#[test]
fn each_copy_and_cast_triggers_magecraft_once() {
    // (what P0 has, holds and does, the Treasures Storm-Kiln Artist makes)
    let brainstorm = || json!({"do": "cast", "card": 0});
    for (what, treasures) in [("Jin-Gitaxias", 2), ("Dualcaster Mage", 2), ("Isochron Scepter", 1), ("Twinflame", 1)] {
        let mut g = game();
        g.active = Some(P0);
        perm(&mut g, P0, "Storm-Kiln Artist");
        pool(&mut g, P0, &[('U', 9), ('R', 9), ('C', 9)]);
        let acts = match what {
            "Jin-Gitaxias" => {
                perm(&mut g, P0, "Jin-Gitaxias, Progress Tyrant");
                hand(&mut g, P0, &["Brainstorm"]);
                vec![brainstorm()]
            }
            "Dualcaster Mage" => {
                hand(&mut g, P0, &["Brainstorm", "Dualcaster Mage"]);
                vec![brainstorm(), json!({"do": "cast", "card": 0})]
            }
            "Isochron Scepter" => {
                hand(&mut g, P0, &[]);
                let scepter = perm(&mut g, P0, "Isochron Scepter");
                let c = take(&mut g, P0, "Brainstorm");
                g.player_mut(P0).exile.push(c);
                g.perm_mut(scepter).data.set(sim_core::state::DataKey::Imprint, sim_core::state::Val::Card(c));
                let i = g.player(P0).perms.iter().position(|&m| m == scepter).unwrap();
                vec![json!({"do": "use", "perm": i})]
            }
            _ => {
                perm(&mut g, P0, "Grave Titan");
                hand(&mut g, P0, &["Twinflame"]);
                vec![brainstorm()]
            }
        };
        let h = actor(&mut g, P0, acts.clone(), "");
        let r = human::apply(&mut g, P0, &acts[0]).unwrap();
        assert_eq!(r, None, "{what}: {:?}", h.told());
        stack::settle_stack(&mut g).unwrap();
        assert_eq!(g.player(P0).treasures, treasures, "{what}: {:?}", h.told());
    }
}

#[test]
fn a_persons_ability_counter_answers_each_channel_ability_of_an_ai() {
    // the AI's own channel hook, at P0's permanent; P0 flashes in Tidebinder at the ability
    for (land, victim) in [("Boseiju, Who Endures", "Rhystic Study"), ("Otawara, Soaring City", "Grave Titan")] {
        let mut g = game();
        let mine = perm(&mut g, P0, victim);
        let binder = hand(&mut g, P0, &["Tishana's Tidebinder"])[0];
        pool(&mut g, P0, &[('U', 3)]);
        let c = hand(&mut g, P1, &[land])[0];
        lands(&mut g, P1, "Forest", 2, false);
        lands(&mut g, P1, "Island", 4, false);
        person(&mut g, P0, cast_first(), "");
        let hook = g.registry.get(c).unwrap().hand_options.unwrap();
        let opts = hook(&mut g, c, P1, Some(false)).unwrap();
        let Some(sim_core::hooks::Action::Use { f, arg, .. }) = opts.into_iter().find_map(|o| o.act) else {
            panic!("{land}: no channel offered");
        };
        assert!(f(&mut g, P1, arg).unwrap());
        assert!(!g.player(P0).hand.contains(&binder), "{land}: no window");
        assert!(g.perm(mine).on_bf, "{land}: countered");
    }
}

#[test]
fn a_persons_ability_counter_answers_an_ais_greater_tanuki() {
    let mut g = game();
    let binder = hand(&mut g, P0, &["Tishana's Tidebinder"])[0];
    pool(&mut g, P0, &[('U', 3)]);
    let c = hand(&mut g, P1, &["Greater Tanuki"])[0];
    lands(&mut g, P1, "Forest", 3, false);
    person(&mut g, P0, cast_first(), "");
    let before = g.player(P1).perms.len();
    let hook = g.registry.get(c).unwrap().hand_options.unwrap();
    let opts = hook(&mut g, c, P1, Some(true)).unwrap();
    let Some(sim_core::hooks::Action::Use { f, arg, .. }) = opts.into_iter().find_map(|o| o.act) else {
        panic!("no channel offered");
    };
    assert!(f(&mut g, P1, arg).unwrap());
    assert!(!g.player(P0).hand.contains(&binder), "no window");
    assert_eq!(g.player(P1).perms.len(), before, "countered: no land");
}

#[test]
fn a_stop_in_the_middle_of_nested_casts_loses_no_trigger() {
    let mut g = game();
    perm(&mut g, P0, "Rhystic Study");
    let tutor = hand(&mut g, P1, &["Demonic Tutor"])[0];
    hand(&mut g, P0, &["Counterspell"]);
    pool(&mut g, P0, &[('U', 2)]);
    person(&mut g, P0, cast_first(), "");
    cast::cast_card(&mut g, P1, tutor, "hand", Ctx::default()).unwrap();
    // the Tutor was countered in a cast nested inside it; the Study triggered once, for the one opposing spell
    assert!(g.player(P1).gy.contains(&tutor));
    assert_eq!(g.player(P0).hand.len(), 1);
}
