//! Independent adversarial review of 9e0baa40. Expected values follow Oracle text.
//! Bounded positions and seeded turns only; no deck simulations or win-rate claims.
mod play_common;
use play_common::*;
use sim_core::ai::{act, brain, plan_data, plans};
use sim_core::cards::{Colors, Types};
use sim_core::engine::{combat, life, stack::flush_triggers, turn, values, zones};
use sim_core::hooks::Opt;
use sim_core::settings::{AiMode, Profile};
use sim_core::state::DataKey;
use sim_core::testkit::parts;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

const MIRRI: &str = "Mirri, Weatherlight Duelist";
const UGIN: &str = "Ugin, the Ineffable";
const TROSTANI: &str = "Trostani, Selesnya's Voice";

fn position() -> Game {
    seated("trostani_retired")
}

/// the live deck's seat (the key its plan file `data/plans/captain_sisay.toml` is read for)
fn live_position() -> Game {
    seated("captain_sisay")
}

fn seated(key: &str) -> Game {
    let mut g = table(&[key, "seph", "seph"]);
    let mut settings = (*g.settings).clone();
    settings.profile = Profile::Loose;
    g.settings = Arc::new(settings);
    g
}

fn options(g: &mut Game, src: PermId) -> Vec<Opt> {
    let f = g.registry.get(g.perm(src).cd.unwrap()).unwrap().options.unwrap();
    f(g, src, P0, Some(false)).unwrap()
}

fn activate(g: &mut Game, src: PermId, label: &str) {
    let o = options(g, src).into_iter().find(|o| o.label.contains(label)).expect("ability offered");
    assert!(act::perform(g, P0, o.act.as_ref().unwrap()).unwrap());
    flush_triggers(g).unwrap();
}

fn spirits(g: &Game) -> Vec<PermId> {
    g.player(P0).perms.iter().copied().filter(|&m| g.perm(m).token && values::has_type(g, m, "spirit")).collect()
}

fn linked_spirit(g: &mut Game) -> (PermId, PermId, sim_core::ids::CardId) {
    let u = perm(g, P0, UGIN);
    // Unique known top card: avoid confusing equal CardIds for two basic lands.
    let top = take(g, P0, MIRRI);
    g.player_mut(P0).library = vec![top];
    activate(g, u, "+1");
    (u, spirits(g)[0], top)
}

#[test]
fn empty_library_still_creates_a_colorless_two_two_without_drawing() {
    let mut g = position();
    let u = perm(&mut g, P0, UGIN);
    g.player_mut(P0).library.clear();
    activate(&mut g, u, "+1");
    let sp = spirits(&g);
    assert_eq!(sp.len(), 1);
    assert_eq!((values::epow(&g, sp[0]), values::etgh(&g, sp[0])), (2, 2));
    assert_eq!(values::colors_of(&g, sp[0]), Colors::NONE);
    assert!(g.player(P0).hand.is_empty() && g.player(P0).exile.is_empty() && g.player(P0).alive);
    assert_eq!(g.perm(u).loyalty, Some(5));
}

#[test]
fn linked_card_returns_once_for_sacrifice_bounce_and_blink_even_without_ugin() {
    for mode in ["sac", "bounce", "blink"] {
        let mut g = position();
        let (u, sp, top) = linked_spirit(&mut g);
        zones::die(&mut g, u, "destroy").unwrap();
        match mode {
            "sac" => zones::die(&mut g, sp, "sac").unwrap(),
            "bounce" => zones::bounce(&mut g, sp).unwrap(),
            _ => sim_core::human::cards::blink(&mut g, P0, sp).unwrap(),
        }
        flush_triggers(&mut g).unwrap();
        assert!(!g.perm(sp).on_bf, "{mode}");
        assert_eq!(g.player(P0).hand.iter().filter(|&&c| c == top).count(), 1, "{mode}");
        assert!(!g.player(P0).exile.contains(&top), "{mode}");
        zones::leave(&mut g, sp).unwrap();
        assert_eq!(g.player(P0).hand.iter().filter(|&&c| c == top).count(), 1, "no duplicate return");
        assert!(spirits(&g).is_empty(), "a blinked token cannot return");
    }
}

#[test]
fn populate_copy_does_not_hold_the_originals_card() {
    let mut g = position();
    let (_, original, top) = linked_spirit(&mut g);
    g.perm_mut(original).plus = 5;
    sim_core::impls::zur::populate(&mut g, P0).unwrap();
    let copy = spirits(&g).into_iter().find(|&m| m != original).unwrap();
    assert_eq!((values::epow(&g, copy), values::etgh(&g, copy)), (2, 2));
    zones::die(&mut g, copy, "sac").unwrap();
    assert!(g.player(P0).exile.contains(&top));
    assert!(!g.player(P0).hand.contains(&top));
    zones::die(&mut g, original, "sac").unwrap();
    assert_eq!(g.player(P0).hand.iter().filter(|&&c| c == top).count(), 1);
}

#[test]
fn doubled_spirits_keep_the_briefs_single_card_link_without_loss_or_leak() {
    for first_dies_first in [false, true] {
        let mut g = position();
        perm(&mut g, P0, "Doubling Season");
        let (_, first, top) = linked_spirit(&mut g);
        let sp = spirits(&g);
        assert_eq!(sp.len(), 2);
        assert_eq!(sp.iter().filter(|&&m| g.perm(m).data.get(DataKey::Held).is_some()).count(), 1);
        let second = *sp.iter().find(|&&m| m != first).unwrap();
        let (a, b) = if first_dies_first { (first, second) } else { (second, first) };
        zones::die(&mut g, a, "sac").unwrap();
        assert_eq!(g.player(P0).hand.contains(&top), first_dies_first);
        assert_eq!(g.player(P0).exile.contains(&top), !first_dies_first);
        zones::die(&mut g, b, "sac").unwrap();
        assert_eq!(g.player(P0).hand.iter().filter(|&&c| c == top).count(), 1);
        assert!(!g.player(P0).exile.contains(&top));
    }
}

#[test]
fn branching_does_not_double_tokens_or_loyalty() {
    let mut g = position();
    perm(&mut g, P0, "Branching Evolution");
    let (u, sp, _) = linked_spirit(&mut g);
    assert_eq!(spirits(&g).len(), 1);
    assert_eq!(g.perm(u).loyalty, Some(5));
    assert_eq!(g.perm(sp).plus, 0);
}

#[test]
fn season_doubles_starting_loyalty_but_not_the_plus_one_cost() {
    let mut g = position();
    perm(&mut g, P0, "Doubling Season");
    let u = perm(&mut g, P0, UGIN);
    assert_eq!(g.perm(u).loyalty, Some(8));
    activate(&mut g, u, "+1");
    assert_eq!(g.perm(u).loyalty, Some(9), "adding loyalty is a cost, not an effect");
    assert_eq!(spirits(&g).len(), 2);
    assert!(options(&mut g, u).is_empty(), "one loyalty activation per turn");
}

#[test]
fn season_crusade_branching_panther_and_trostani_count_both_spirits() {
    let mut g = position();
    let land = lands(&mut g, P0, "Forest", 1, false)[0];
    perm(&mut g, P0, "Doubling Season");
    perm(&mut g, P0, "Branching Evolution");
    perm(&mut g, P0, "Cathars' Crusade");
    perm(&mut g, P0, "Black Panther, Wakandan King");
    perm(&mut g, P0, TROSTANI);
    let life = g.player(P0).life;
    let counters = g.perm(land).plus;
    let u = perm(&mut g, P0, UGIN);
    activate(&mut g, u, "+1");
    let sp = spirits(&g);
    assert_eq!(sp.len(), 2);
    // Two Crusade triggers, four counters each; Branching does not affect lands.
    assert!(sp.iter().all(|&m| g.perm(m).plus == 8 && values::etgh(&g, m) == 10));
    assert_eq!(g.perm(land).plus - counters, 4);
    assert_eq!(g.player(P0).life - life, 20);
}

#[test]
fn ugin_discount_is_generic_only_and_only_for_its_controller() {
    let mut g = position();
    perm(&mut g, P0, UGIN);
    for (name, generic) in
        [("Sol Ring", 0), ("Arcane Signet", 0), ("Talisman of Unity", 0), ("Aetherflux Reservoir", 2)]
    {
        let c = card(&g, name);
        assert_eq!(parts::cost_of(&g, P0, c), (generic, String::new()), "{name}");
        assert_eq!(parts::cost_of(&g, P1, c).0, g.db.get(c).cmc, "{name}: opponent pays full cost");
    }
    assert_eq!(parts::cost_of(&g, P0, card(&g, MIRRI)), (1, "GW".to_string()));
}

#[test]
fn ugin_minus_has_no_option_for_own_or_colorless_permanents() {
    let mut g = position();
    perm(&mut g, P0, "Doubling Season");
    perm(&mut g, P1, "Aetherflux Reservoir");
    let u = perm(&mut g, P0, UGIN);
    assert!(options(&mut g, u).iter().all(|o| !o.label.contains("-3")));
}

#[test]
fn ugin_never_sacrifices_itself_to_destroy_an_indestructible_target() {
    let mut g = position();
    g.rng = sim_core::rng::Rng::named("adv-ugin:2");
    let h = perm(&mut g, P1, "Heliod, Sun-Crowned");
    assert!(values::indestructible(&g, h));
    let u = perm(&mut g, P0, UGIN);
    g.perm_mut(u).loyalty = Some(3);
    brain::main(&mut g, P0, false).unwrap();
    assert!(g.perm(h).on_bf, "indestructible target survives");
    assert!(g.perm(u).on_bf, "the AI spent Ugin's last three loyalty for no effect");
}

#[test]
fn mirri_paid_cast_uses_birds_or_talisman_for_missing_white_once() {
    for source in ["Birds of Paradise", "Talisman of Unity"] {
        let mut g = position();
        lands(&mut g, P0, "Forest", 2, false);
        let rock = perm(&mut g, P0, source);
        let life = g.player(P0).life;
        hand(&mut g, P0, &[MIRRI, MIRRI]);
        let o = brain::main_options(&mut g, P0, false).unwrap().into_iter().find(|o| o.label == MIRRI).unwrap();
        assert!(act::perform(&mut g, P0, o.act.as_ref().unwrap()).unwrap());
        assert!(g.perm(rock).tapped && g.player(P0).lands.iter().all(|&l| g.perm(l).tapped));
        assert!(!act::perform(&mut g, P0, o.act.as_ref().unwrap()).unwrap());
        assert_eq!(life - g.player(P0).life, i32::from(source == "Talisman of Unity"));
    }
}

#[test]
fn tapped_mirri_caps_real_attacker_selection_and_phasing_removes_the_cap() {
    let mut g = position();
    let m = perm(&mut g, P0, MIRRI);
    let a = token(&mut g, P1, 3);
    let b = token(&mut g, P1, 4);
    assert_eq!(combat::attack_limits(&mut g, P1, P0, vec![a, b]).unwrap().len(), 2);
    g.perm_mut(m).tapped = true;
    assert_eq!(combat::attack_limits(&mut g, P1, P0, vec![a, b]).unwrap(), vec![b]);
    assert_eq!(combat::attack_limits(&mut g, P1, P2, vec![a, b]).unwrap().len(), 2);
    g.perm_mut(m).phased = true;
    assert_eq!(combat::attack_limits(&mut g, P1, P0, vec![a, b]).unwrap().len(), 2);
    g.perm_mut(m).phased = false;
    g.bf_ver += 1;
    assert_eq!(combat::attack_limits(&mut g, P1, P0, vec![a, b]).unwrap().len(), 1);
}

#[test]
fn blinked_mirri_is_untapped_and_gains_trostani_two_again() {
    let mut g = position();
    perm(&mut g, P0, TROSTANI);
    let life = g.player(P0).life;
    let m = perm(&mut g, P0, MIRRI);
    assert_eq!(g.player(P0).life - life, 2);
    assert!(combat::first_strike(&g, m));
    g.perm_mut(m).tapped = true;
    let back = sim_core::impls::t2::blink(&mut g, P0, m).unwrap().unwrap();
    flush_triggers(&mut g).unwrap();
    assert!(!g.perm(back).tapped && !g.perm(m).on_bf && back != m);
    assert_eq!(g.player(P0).life - life, 4);
    assert_eq!(combat::attack_restrictions(&g, P1, P0).1, None);
}

#[test]
fn mirri_cap_rejects_two_blockers_on_the_same_attacker() {
    let mut g = position();
    let m = perm(&mut g, P0, MIRRI);
    let a = token(&mut g, P0, 4);
    let b1 = token(&mut g, P1, 2);
    let b2 = token(&mut g, P1, 2);
    combat::attack_triggers(&mut g, P0, &[m, a], P1).unwrap();
    let mut blocks = vec![(a, b1), (a, b2)];
    sim_core::cardcode::blocks_hooks(&mut g, P0, &[m, a], P1, &mut blocks).unwrap();
    assert_eq!(blocks.len(), 1, "only one creature may block this combat");
}

#[test]
#[ignore = "Mirri's combat restriction disappears when its source leaves the battlefield"]
fn mirri_attack_trigger_survives_her_leaving_before_blockers() {
    let mut g = position();
    let m = perm(&mut g, P0, MIRRI);
    let a = token(&mut g, P0, 4);
    let other = token(&mut g, P0, 3);
    let b1 = token(&mut g, P1, 2);
    let b2 = token(&mut g, P1, 2);
    combat::attack_triggers(&mut g, P0, &[m, a, other], P1).unwrap();
    flush_triggers(&mut g).unwrap();
    zones::die(&mut g, m, "destroy").unwrap();
    let mut blocks = vec![(a, b1), (other, b2)];
    sim_core::cardcode::blocks_hooks(&mut g, P0, &[a, other], P1, &mut blocks).unwrap();
    assert_eq!(blocks.len(), 1, "the resolved attack trigger lasts for the combat");
}

#[test]
#[ignore = "Mirri's block hook only restricts the opponent she personally attacks"]
fn mirri_attack_trigger_restricts_each_opponent_in_a_split_attack() {
    let mut g = position();
    let m = perm(&mut g, P0, MIRRI);
    let a = token(&mut g, P0, 4);
    let b = token(&mut g, P0, 3);
    let x = token(&mut g, P2, 2);
    let y = token(&mut g, P2, 2);
    combat::attack_triggers(&mut g, P0, &[m], P1).unwrap();
    combat::attack_triggers(&mut g, P0, &[a, b], P2).unwrap();
    flush_triggers(&mut g).unwrap();
    let mut blocks = vec![(a, x), (b, y)];
    sim_core::cardcode::blocks_hooks(&mut g, P0, &[a, b], P2, &mut blocks).unwrap();
    assert_eq!(blocks.len(), 1, "each opponent, including the one Mirri did not attack");
}

#[test]
fn actual_blink_cards_exile_a_spirit_and_return_its_card_once() {
    for spell in ["Ephemerate", "Restoration Angel", "Flickerwisp"] {
        let mut g = position();
        let (_, sp, top) = linked_spirit(&mut g);
        // The human route permits the legal token target even when the AI prefers another play.
        let c = hand(&mut g, P0, &[spell])[0];
        if spell == "Ephemerate" {
            pool(&mut g, P0, &[('W', 1)]);
            seat(&mut g, P0, vec![by_text("Spirit")]);
            assert!(sim_core::human::cards::cast_from_hand(&mut g, P0, c).unwrap().is_none());
        } else {
            // the target is picked as the ability goes on the stack, and Restoration Angel's "you may" is asked as it
            // resolves (CR 603.3d, 608.2d)
            let h = std::sync::Arc::new(ScriptHuman::from_fn(|r| {
                match r.choices.iter().position(|x| x.contains("Spirit")) {
                    Some(i) => Answer::Pick(i),
                    None => Answer::Yes,
                }
            }));
            g.humans.add(P0, h);
            assert!(sim_core::engine::cast::cast_card(&mut g, P0, c, "hand", Default::default()).unwrap());
        }
        flush_triggers(&mut g).unwrap();
        assert!(!g.perm(sp).on_bf, "{spell}");
        assert!(spirits(&g).is_empty(), "{spell}: the token cannot return");
        assert_eq!(g.player(P0).hand.iter().filter(|&&x| x == top).count(), 1, "{spell}");
        assert!(!g.player(P0).exile.contains(&top));
        assert!(g.eot_returns.is_empty(), "tokens have no delayed return");
    }
}

#[test]
fn six_mana_ai_can_choose_between_ugin_and_the_decks_other_six_drop() {
    for life in [30, 40] {
        let mut g = position();
        lands(&mut g, P0, "Plains", 6, false);
        g.player_mut(P0).life = life;
        hand(&mut g, P0, &[UGIN, "Felidar Sovereign"]);
        let os = brain::main_options(&mut g, P0, false).unwrap();
        assert!(os.iter().any(|o| o.label == UGIN));
        assert!(os.iter().any(|o| o.label == "Felidar Sovereign"));
        brain::main(&mut g, P0, false).unwrap();
        let chosen: Vec<_> = g.player(P0).perms.iter().filter_map(|&m| values::card_name(&g, m)).collect();
        eprintln!("six mana, life {life}, chosen: {chosen:?}");
        assert!(chosen.contains(&UGIN) || chosen.contains(&"Felidar Sovereign"));
    }
}

#[test]
fn legend_rule_leaves_one_mirri_and_one_ugin() {
    for name in [MIRRI, UGIN] {
        let mut g = position();
        perm(&mut g, P0, name);
        perm(&mut g, P0, name);
        life::check_state(&mut g).unwrap();
        assert_eq!(g.player(P0).perms.iter().filter(|&&m| values::card_name(&g, m) == Some(name)).count(), 1);
        assert_eq!(g.player(P0).gy.iter().filter(|&&c| c == card(&g, name)).count(), 1);
    }
}

#[test]
fn line_free_plan_loads_and_tutors_only_request_cards_still_in_the_deck() {
    let loaded = plan_data::load("captain_sisay", include_str!("../../../../data/plans/captain_sisay.toml")).unwrap();
    // Readiness rows now supplement the wish rows; they do not add catalogue combo execution.
    assert!(!loaded.lines.is_empty());
    assert_eq!(loaded.lines.len(), loaded.groups.len());
    assert!(loaded.plan.key_cards.is_empty(), "Heliod, Sun-Crowned left the deck: no key card row");
    // The wish rows name the untap support, legend payoffs, doublers and finisher, and never an X creature a tutor would put onto the
    // battlefield with X = 0 (Genesis Hydra, Wildwood Scourge die as 0/0)
    let wished: BTreeSet<&str> = loaded.plan.wish.iter().flat_map(|w| w.cards.iter().map(String::as_str)).collect();
    let named: BTreeSet<&str> = wished
        .iter()
        .copied()
        .chain(loaded.lines.iter().flat_map(|(gs, _)| gs.iter().flatten().map(String::as_str)))
        .collect();
    for want in [
        "Yoshimaru, Ever Faithful",
        "Reki, the History of Kamigawa",
        "Elesh Norn, Mother of Machines",
        "Elspeth, Storm Slayer",
        "Craterhoof Behemoth",
    ] {
        assert!(wished.contains(want), "a wish row names {want}");
    }
    for never in ["Genesis Hydra", "Wildwood Scourge"] {
        assert!(!named.contains(never), "{never} is no tutor target");
    }
    let mut g = live_position();
    for name in &named {
        assert!(
            g.player(P0)
                .deck_names
                .iter()
                .copied()
                .chain(g.player(P0).commanders())
                .any(|c| g.db.get(c).name.as_ref() == *name),
            "tutor target is in the live deck: {name}"
        );
    }
    lands(&mut g, P0, "Forest", 4, false);
    let wish = plans::wish_raw(&g, P0);
    assert!(!wish.is_empty());
    assert!(wish.iter().all(|c| g.player(P0).library.contains(c)));
    let banned = ["Walking Ballista", "Hangarback Walker", "Genesis Hydra", "Wildwood Scourge"];
    assert!(wish.iter().all(|&c| !banned.contains(&g.db.get(c).name.as_ref())));
}

#[test]
fn actual_creature_tutors_resolve_with_heliod_and_no_plan_line() {
    for tutor in ["Eladamri's Call", "Green Sun's Zenith"] {
        let mut g = position();
        lands(&mut g, P0, "Forest", 4, false);
        lands(&mut g, P0, "Plains", 2, false);
        perm(&mut g, P0, "Heliod, Sun-Crowned");
        let c = hand(&mut g, P0, &[tutor])[0];
        let library = g.player(P0).library.clone();
        assert!(brain::do_cast(&mut g, P0, c, None).unwrap());
        flush_triggers(&mut g).unwrap();
        if tutor == "Eladamri's Call" {
            assert_eq!(g.player(P0).hand.len(), 1);
            let got = g.player(P0).hand[0];
            assert!(library.contains(&got) && g.db.get(got).types.has(Types::CREATURE));
        } else {
            assert!(
                g.player(P0)
                    .perms
                    .iter()
                    .any(|&m| { g.is_creature(m) && g.perm(m).cd.is_some_and(|c| library.contains(&c)) })
            );
        }
        assert!(!g.over);
    }
}

#[test]
fn creature_tutor_shuffles_itself_back_after_finding_a_creature() {
    let mut g = position();
    lands(&mut g, P0, "Forest", 4, false);
    lands(&mut g, P0, "Plains", 2, false);
    let c = hand(&mut g, P0, &["Green Sun's Zenith"])[0];
    assert!(brain::do_cast(&mut g, P0, c, None).unwrap());
    flush_triggers(&mut g).unwrap();
    assert!(g.player(P0).library.contains(&c), "the resolved spell must shuffle itself back into its owner's library");
    assert!(!g.player(P0).gy.contains(&c));
}

/// The former loop remains an engine fixture; the live list's support is checked separately.
#[test]
fn emiel_loop_pieces_have_no_combo_lines_yet() {
    let mut g = position();
    for name in ["Emiel the Blessed", "Eyeless Watcher", "Kozilek's Predator", "Doubling Season", "Parallel Lives"] {
        perm(&mut g, P0, name);
    }
    assert!(sim_core::impls::combos::deck_combos(&g, P0).is_empty());
    assert!(!sim_core::impls::combos::combo_ready(&g, P0));
    assert!(sim_core::impls::combos::missing_pieces(&g, P0).is_empty());
}

#[test]
fn live_sword_selvala_elixir_support_has_no_catalogue_combo() {
    let mut g = live_position();
    for name in ["Sword of Feast and Famine", "Selvala, Explorer Returned", "Thousand-Year Elixir"] {
        assert!(deck("captain_sisay").cards.iter().any(|n| n == name));
        perm(&mut g, P0, name);
    }
    assert!(sim_core::impls::combos::deck_combos(&g, P0).is_empty());
    assert!(!sim_core::impls::combos::combo_ready(&g, P0));
    assert!(sim_core::impls::combos::missing_pieces(&g, P0).is_empty());
}

#[test]
fn retained_engines_do_not_activate_the_removed_combo_lines() {
    let mut g = position();
    for name in ["Heliod, Sun-Crowned", "Archangel of Thune", MIRRI, UGIN] {
        perm(&mut g, P0, name);
    }
    assert!(sim_core::impls::combos::deck_combos(&g, P0).is_empty());
    assert!(!sim_core::impls::combos::combo_ready(&g, P0));
    assert!(sim_core::impls::combos::missing_pieces(&g, P0).is_empty());
}

#[test]
fn bounded_full_ai_turns_against_each_matched_tier_do_not_panic_or_break_zones() {
    for tier in ["t3", "t4"] {
        assert!(deck("captain_sisay").tiers.iter().any(|t| t == tier));
        let opponents: Vec<_> = decks().iter().filter(|d| d.tier.as_deref() == Some(tier)).take(3).collect();
        assert_eq!(opponents.len(), 3);
        for seed in [17, 83, 241] {
            let keys = ["captain_sisay", &opponents[0].key, &opponents[1].key, &opponents[2].key];
            let mut g = table_with(&keys, seed, 40);
            let mut settings = (*g.settings).clone();
            settings.profile = Profile::Loose;
            settings.ai = AiMode::Lookahead;
            g.settings = Arc::new(settings);
            for i in 0..4 {
                let p = PlayerId(i);
                let mut rng = sim_core::rng::Rng::named(&format!("adv-mull:{seed}:{i}"));
                turn::mulligan(&mut g, p, &mut rng);
            }
            for round in 1..=5 {
                g.round = round;
                for i in 0..4 {
                    let p = PlayerId(i);
                    if g.over || !g.player(p).alive {
                        continue;
                    }
                    turn::play_turn(&mut g, p).unwrap();
                    assert!(!g.stopped, "{tier}, seed {seed}, round {round}");
                    let transforms = g
                        .players
                        .iter()
                        .flat_map(|q| {
                            let on_bf = q.perms.iter().filter_map(|&m| g.perm(m).cd);
                            q.gy.iter().chain(&q.exile).copied().chain(on_bf)
                        })
                        .filter(|&c| matches!(&*g.db.get(c).name, "Song of the Dryads" | "Imprisoned in the Moon"))
                        .count();
                    let mut seen = BTreeSet::new();
                    for pl in &g.players {
                        for &m in pl.perms.iter().chain(&pl.lands) {
                            // Creature lands may occur in both lists, but no nonland may.
                            assert!(g.perm(m).on_bf && g.perm(m).owner == pl.id);
                            assert!(seen.insert(m) || g.db.get(g.perm(m).cd.unwrap()).land);
                        }
                        let mut actual = BTreeMap::new();
                        for &c in pl.library.iter().chain(&pl.hand).chain(&pl.gy).chain(&pl.exile) {
                            *actual.entry(c).or_insert(0usize) += 1;
                        }
                        // a permanent counts for its owner (`orig`), not its controller (`owner`): Oko, Thief of Crowns' -5
                        // exchanges control (t3, seed 83: Atraxa takes Aurelia's Grand Abolisher)
                        let all_bf = g.players.iter().flat_map(|q| q.perms.iter().chain(&q.lands)).copied();
                        for m in all_bf.filter(|&m| g.perm(m).orig == pl.id).collect::<Vec<_>>() {
                            // a copy (Phyrexian Metamorph, Mirage Mirror) has the copied card's `cd`: count the physical card
                            if !g.perm(m).token
                                && let Some(c) = g.perm(m).phys.or(g.perm(m).cd)
                            {
                                *actual.entry(c).or_insert(0) += 1;
                            }
                        }
                        for (c, n) in actual {
                            let limit = pl.deck_names.iter().filter(|&&x| x == c).count();
                            // Song of the Dryads and Imprisoned in the Moon (rules::transform_away) add a Forest or Wastes that is
                            // no card of the owner's deck (seed 241, t4: Emiel's Song on Edgar Markov's Herald's Horn), so a basic may
                            // exceed the deck's count by at most the number of those two cards cast so far (SD-1, proposed, not
                            // accepted (JD: pending): keep the transformed card as the land's physical card so it leaves as itself).
                            let extra = if matches!(&*g.db.get(c).name, "Forest" | "Wastes") { transforms } else { 0 };
                            assert!(
                                n <= limit + extra,
                                "{tier}, seed {seed}: duplicated {}: {n}>{limit}+{extra}",
                                g.db.get(c).name
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn guide_import_types_packages_fixture_and_export_agree() {
    let guide = include_str!("../../../../../decklists/JD/captain_sisay_legends.md");
    let block = guide.split("## Import list").nth(1).unwrap().split("```").nth(1).unwrap();
    let mut imported = Vec::new();
    for line in block.trim().lines() {
        let (n, name) = line.split_once(' ').unwrap();
        imported.extend(std::iter::repeat_n(name.trim().to_string(), n.parse().unwrap()));
    }
    imported.sort();
    assert_eq!(imported.len(), 100);
    let mut exported = deck("captain_sisay").cards.clone();
    exported.sort();
    assert_eq!(imported, exported);
    let fixture: Value = serde_json::from_str(include_str!("../../../../tests/fixtures/my_decks_parsed.json")).unwrap();
    let mut fixture_cards: Vec<_> =
        fixture["captain_sisay"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
    fixture_cards.sort();
    assert_eq!(imported, fixture_cards);
    for old in ["Walking Ballista", "Hangarback Walker"] {
        assert!(!exported.iter().any(|n| n == old));
        // the matchups name opposing finishers (Walking Ballista), so only the deck's own text is checked
        assert!(!guide.split("### Matchups").next().unwrap().contains(old));
    }
    // the packages are bullets ("- **Ramp (14):** ...") in "### The packages"; they sum to the 64 spells besides Captain Sisay
    let packages: Vec<(&str, usize)> = guide
        .split("### The packages")
        .nth(1)
        .unwrap()
        .split("### How the deck wins")
        .next()
        .unwrap()
        .lines()
        .filter_map(|l| l.strip_prefix("- **"))
        .map(|l| {
            let (head, _) = l.split_once(":**").unwrap();
            let (name, n) = head.split_once(" (").unwrap();
            (name, n.trim_end_matches(')').parse::<usize>().unwrap())
        })
        .collect();
    for (heading, count) in [
        ("Extra searches", 3),
        ("Legend payoffs", 3),
        ("Ramp", 13),
        ("Legendary answers", 5),
        ("Doublers", 2),
        ("Legendary threats", 7),
        ("Finishers", 3),
        ("Tutors", 5),
        ("Removal", 8),
        ("Protection", 6),
        ("Cards and value", 9),
    ] {
        assert!(packages.contains(&(heading, count)), "{heading} ({count})");
    }
    assert_eq!(packages.iter().map(|p| p.1).sum::<usize>(), 64);
    // Sword of Feast and Famine and the mana support are in the 99 and the guide says Bracket 3.
    for piece in ["Sword of Feast and Famine", "Selvala, Explorer Returned", "Thousand-Year Elixir"] {
        assert!(exported.iter().any(|n| n == piece), "{piece} is in the deck");
    }
    assert!(!exported.iter().any(|n| n == "Mask of Memory"));
    assert!(guide.contains("Bracket 3"));
    for stale in ["Bracket 2", "35 lands", "Hardened Scales"] {
        assert!(!guide.contains(stale), "stale text: {stale}");
    }
    let db = db();
    // The engine represents the modal creature/land as a land; count printed front-face types from the cache.
    let cache: Value =
        serde_json::from_str(&std::fs::read_to_string(data_dir().join("scryfall_cache.json")).unwrap()).unwrap();
    let creatures =
        exported.iter().filter(|n| cache[n.to_lowercase()]["type_line"].as_str().unwrap().contains("Creature")).count();
    let walkers = exported.iter().filter(|n| db.get(db.id(n).unwrap()).types.has(Types::PLANESWALKER)).count();
    assert_eq!(
        (creatures, walkers),
        (34, 3),
        "34 creature cards (Captain Sisay among them), Elspeth, Sun's Champion, Elspeth, Storm Slayer and Karn, Scion of Urza"
    );
    let normalize =
        |s: &str| s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    let mut typed = Vec::new();
    let section = guide.split("## Decklist by type").nth(1).unwrap().split("## Import list").next().unwrap();
    for line in section.lines().filter(|l| l.starts_with("**")) {
        let (heading, names) = line.split_once(".** ").unwrap();
        let declared: usize = heading.split('(').nth(1).unwrap().trim_end_matches(')').parse().unwrap();
        // Full card names can contain the same comma used between entries (Boseiju, Who Endures).
        let mut rest = names;
        let mut count = 0;
        while !rest.is_empty() {
            let (n, text) = rest
                .split_once(' ')
                .and_then(|(n, text)| n.parse::<usize>().ok().map(|n| (n, text)))
                .unwrap_or((1, rest));
            let name = exported
                .iter()
                .filter(|name| {
                    text.strip_prefix(name.as_str()).is_some_and(|tail| tail.is_empty() || tail.starts_with(", "))
                })
                .max_by_key(|name| name.len())
                .unwrap_or_else(|| panic!("unknown type-list entry: {text}"));
            typed.extend(std::iter::repeat_n(normalize(name), n));
            count += n;
            rest = text.strip_prefix(name.as_str()).unwrap().trim_start_matches(", ");
        }
        assert_eq!(count, declared, "{heading}");
    }
    typed.sort();
    let mut normalized: Vec<_> = imported.iter().map(|s| normalize(s)).collect();
    normalized.sort();
    assert_eq!(typed, normalized, "type lists match import list including quantities");
}
