//! The three cards the Emiel deck needs and the devoid colour fix (data/card_overrides.toml; the enters triggers are
//! compiled, the AI's flash timing is impls/emiel_cards.rs, devoid is cards.rs). Every expected number is derived from the
//! card's Oracle text and the comprehensive rules, not from what the engine printed. Seats are neutral keys (`seph`, a pool
//! deck), never `trostani`, `emiel` or `captain_sisay`.
//!
//! - Village Bell-Ringer {2}{W} 1/4 flash: "When this creature enters, untap all creatures you control."
//! - Eyeless Watcher {3}{G} 1/1 devoid: "When this creature enters, create two 1/1 colorless Eldrazi Scion creature tokens.
//!   They have 'Sacrifice this token: Add {C}.'"
//! - Kozilek's Predator {3}{G} 3/3: the same with two 0/1 Eldrazi Spawn tokens.

mod play_common;
use play_common::*;
use sim_core::ai::planner;
use sim_core::engine::{chars, mana, stack, zones};
use sim_core::ids::CardId;
use sim_core::state::{Ctx, Step};
use sim_core::testkit::parts;

const WATCHER: &str = "Eyeless Watcher";
const PREDATOR: &str = "Kozilek's Predator";
const RINGER: &str = "Village Bell-Ringer";

fn tbl() -> Game {
    let mut g = table(&["seph", "yshtola", "sauron"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g
}

fn settle(g: &mut Game) {
    stack::settle_stack(g).unwrap();
}

/// p's creature tokens with this token type
fn tokens_of(g: &Game, p: PlayerId, ty: &str) -> Vec<PermId> {
    g.player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| g.perm(m).on_bf && g.perm(m).token && g.perm(m).ttypes.iter().any(|t| *t == ty))
        .collect()
}

fn library(g: &mut Game, p: PlayerId, names: &[&str]) {
    let cs: Vec<CardId> = names.iter().map(|n| card(g, n)).collect();
    g.player_mut(p).library = cs;
}

fn on_bf(g: &Game, p: PlayerId, name: &str) -> bool {
    has_perm(g, p, name)
}

// ------------------------------------------------------------------ the records
/// the three cards have records (Full is the audit's verdict, checked by `cardgen find`)
#[test]
fn the_three_cards_have_records_with_their_printed_stats() {
    let g = tbl();
    for (name, pw, th, cmc) in [(RINGER, 1, 4, 3), (WATCHER, 1, 1, 4), (PREDATOR, 3, 3, 4)] {
        let d = g.db.get(card(&g, name));
        assert!(d.creature, "{name}");
        assert_eq!((d.pow, d.tgh, d.cmc), (pw, th, cmc), "{name}");
    }
    assert!(g.db.get(card(&g, RINGER)).has_kw("flash"));
    assert!(g.db.get(card(&g, WATCHER)).has_kw("devoid"));
    assert!(!g.db.get(card(&g, PREDATOR)).has_kw("devoid"));
}

// ------------------------------------------------------------------ 1. devoid in every zone
/// CR 702.114a: a devoid card is colourless in every zone, so its `CardDef` colours are empty; the colour identity stays G
/// (CR 903.4: the colour identity counts the mana symbols in the cost whatever devoid says)
#[test]
fn watcher_is_colourless_in_every_zone_and_keeps_its_identity() {
    let g = tbl();
    let w = g.db.get(card(&g, WATCHER));
    assert!(w.colors.is_empty(), "no colour in the library or hand");
    assert!(w.identity.unwrap().has('G'), "identity G");
    let p = g.db.get(card(&g, PREDATOR));
    assert!(p.colors.has('G') && !p.colors.has('W'), "Predator is green");
    assert!(p.identity.unwrap().has('G'));
}

/// the other devoid cards of the data are colourless too, and a card without devoid keeps its pips' colours
#[test]
fn every_devoid_card_in_the_data_is_colourless_and_nothing_else_changed() {
    let g = tbl();
    let mut n = 0;
    for i in 0..g.db.len() {
        let d = g.db.get(CardId(i as u16));
        if d.has_kw("devoid") {
            n += 1;
            assert!(d.colors.is_empty(), "{} is devoid", d.name);
        }
    }
    assert!(n >= 7, "Watcher and the six devoid cards already in the data: {n}");
    assert!(g.db.get(card(&g, "Llanowar Elves")).colors.has('G'));
    assert!(g.db.get(card(&g, "Craterhoof Behemoth")).colors.has('G'));
}

/// Natural Order: "a green creature card" from the library. Watcher is never offered, Predator is.
#[test]
fn natural_order_never_finds_watcher_and_finds_predator() {
    let no = {
        let g = tbl();
        card(&g, "Natural Order")
    };
    // Watcher alone in the library: nothing to find, the library is untouched
    let mut g = tbl();
    library(&mut g, P0, &[WATCHER, RINGER]);
    let f = g.registry.get(no).unwrap().resolve.unwrap();
    f(&mut g, P0, no, &Ctx::default()).unwrap();
    assert!(!on_bf(&g, P0, WATCHER), "Watcher is colourless: not a green creature card");
    // Predator beside it: Predator is the one that enters
    let mut g = tbl();
    library(&mut g, P0, &[WATCHER, PREDATOR, RINGER]);
    f(&mut g, P0, no, &Ctx::default()).unwrap();
    settle(&mut g);
    assert!(on_bf(&g, P0, PREDATOR), "Predator is green");
    assert!(!on_bf(&g, P0, WATCHER));
}

/// Green Sun's Zenith for X = 10: the same
#[test]
fn green_suns_zenith_never_finds_watcher_and_finds_predator() {
    let gsz = {
        let g = tbl();
        card(&g, "Green Sun's Zenith")
    };
    let f = {
        let g = tbl();
        g.registry.get(gsz).unwrap().resolve.unwrap()
    };
    let ctx = Ctx { x: 10, ..Ctx::default() };
    let mut g = tbl();
    library(&mut g, P0, &[WATCHER, RINGER]);
    f(&mut g, P0, gsz, &ctx).unwrap();
    assert!(!on_bf(&g, P0, WATCHER));
    let mut g = tbl();
    library(&mut g, P0, &[WATCHER, PREDATOR]);
    f(&mut g, P0, gsz, &ctx).unwrap();
    settle(&mut g);
    assert!(on_bf(&g, P0, PREDATOR));
    assert!(!on_bf(&g, P0, WATCHER));
}

/// the GSZ planner's restriction (`xtutor_rule`) reads colours: Watcher out, Predator in, a green creature in
#[test]
fn the_gsz_planner_rule_excludes_watcher() {
    let g = tbl();
    let gsz = card(&g, "Green Sun's Zenith");
    assert!(g.settings.xtutor, "the planner's X tutor rule is on");
    let rule = planner::xtutor_rule(&g, gsz).expect("a rule for Green Sun's Zenith");
    assert!(!rule(card(&g, WATCHER)), "Watcher is colourless");
    assert!(rule(card(&g, PREDATOR)));
    assert!(rule(card(&g, "Llanowar Elves")));
    assert!(!rule(card(&g, RINGER)), "Bell-Ringer is white");
}

/// Natural Order's additional cost, "sacrifice a green creature": Watcher on the battlefield is not green, so it cannot
/// pay it; a Llanowar Elves beside it does
#[test]
fn watcher_cannot_be_sacrificed_to_natural_order() {
    let mut g = tbl();
    let no = hand(&mut g, P0, &["Natural Order"])[0];
    lands(&mut g, P0, "Forest", 4, false);
    perm(&mut g, P0, WATCHER);
    settle(&mut g);
    library(&mut g, P0, &[PREDATOR]);
    assert!(!sim_core::ai::brain::do_cast(&mut g, P0, no, None).unwrap(), "a Watcher alone cannot pay the sacrifice");
    assert!(g.player(P0).hand.contains(&no), "Natural Order stays in hand");
    // with a green creature beside it, that creature is the sacrifice (Scions are colourless too)
    let elf = perm(&mut g, P0, "Llanowar Elves");
    settle(&mut g);
    assert!(sim_core::ai::brain::do_cast(&mut g, P0, no, None).unwrap());
    settle(&mut g);
    assert!(!g.perm(elf).on_bf, "the Elves was sacrificed");
    assert!(on_bf(&g, P0, WATCHER), "the Watcher stayed");
    assert!(on_bf(&g, P0, PREDATOR), "and Predator came in");
}

/// the permanent has no colour: Bloom Tender and Faeburrow Elder count it for nothing
#[test]
fn watcher_on_the_battlefield_adds_no_colour() {
    let mut g = tbl();
    let w = perm(&mut g, P0, WATCHER);
    settle(&mut g);
    assert!(chars::colors(&g, w).is_empty());
    for s in tokens_of(&g, P0, "scion") {
        assert!(chars::colors(&g, s).is_empty(), "the Scions are colourless");
    }
    // Bloom Tender taps for one mana of each colour among permanents you control: Tender is green; the colourless
    // Watcher and Scions add none, so it makes exactly one mana, {G}
    let t = perm(&mut g, P0, "Bloom Tender");
    settle(&mut g);
    let cols = chars::colors(&g, t);
    assert!(cols.has('G') && !cols.has('W'));
    let u = mana::mana_units(&g, P0, false);
    let from_tender: u32 = u.iter().filter(|x| matches!(x.src, mana::Source::Perm(q) if q == t)).map(|x| x.amt).sum();
    assert_eq!(from_tender, 1, "one green: the Watcher adds no second colour");
    // Predator is green, which Bloom Tender already counts: still one colour, still one mana
    perm(&mut g, P0, PREDATOR);
    settle(&mut g);
    let u = mana::mana_units(&g, P0, false);
    let from_tender: u32 = u.iter().filter(|x| matches!(x.src, mana::Source::Perm(q) if q == t)).map(|x| x.amt).sum();
    assert_eq!(from_tender, 1);
}

// ------------------------------------------------------------------ 2. token counts
fn scions(g: &Game) -> usize {
    tokens_of(g, P0, "scion").len()
}
fn spawn(g: &Game) -> usize {
    tokens_of(g, P0, "spawn").len()
}

#[test]
fn watcher_makes_two_scions() {
    let mut g = tbl();
    perm(&mut g, P0, WATCHER);
    settle(&mut g);
    assert_eq!(scions(&g), 2);
    for s in tokens_of(&g, P0, "scion") {
        assert_eq!((g.perm(s).pow, g.perm(s).tgh), (1, 1), "1/1");
        assert!(chars::colors(&g, s).is_empty(), "colourless");
        assert!(g.perm(s).ttypes.iter().any(|t| *t == "eldrazi"));
        assert!(g.perm(s).sick, "a token that just entered is summoning sick");
    }
}

#[test]
fn predator_makes_two_spawn() {
    let mut g = tbl();
    perm(&mut g, P0, PREDATOR);
    settle(&mut g);
    assert_eq!(spawn(&g), 2);
    for s in tokens_of(&g, P0, "spawn") {
        assert_eq!((g.perm(s).pow, g.perm(s).tgh), (0, 1), "0/1");
        assert!(chars::colors(&g, s).is_empty());
    }
}

/// Doubling Season doubles the tokens (4), Parallel Lives does the same (4), both together double twice (8): the same
/// for Spawn. Parallel Lives is Full-auto, not hand-verified: this is its first hand check, and it passes.
#[test]
fn doublers_multiply_the_tokens() {
    for (doublers, want) in [(vec![], 2), (vec!["Doubling Season"], 4), (vec!["Parallel Lives"], 4), (vec!["Doubling Season", "Parallel Lives"], 8)] {
        for (name, count) in [(WATCHER, scions as fn(&Game) -> usize), (PREDATOR, spawn as fn(&Game) -> usize)] {
            let mut g = tbl();
            for d in &doublers {
                perm(&mut g, P0, d);
            }
            perm(&mut g, P0, name);
            settle(&mut g);
            assert_eq!(count(&g), want, "{name} with {doublers:?}");
        }
    }
}

// ------------------------------------------------------------------ 3. sacrifice for {C}
/// summoning-sick tokens can pay (the cost has no {T}); the mana is colourless: it pays Emiel's {3} but not {G/W}, not
/// Craterhoof's {G}{G}{G} and not Gavony Township's {G}{W}
#[test]
fn scions_pay_generic_costs_while_summoning_sick_and_never_coloured_ones() {
    let mut g = tbl();
    perm(&mut g, P0, "Doubling Season");
    perm(&mut g, P0, WATCHER);
    settle(&mut g);
    assert_eq!(scions(&g), 4);
    for s in tokens_of(&g, P0, "scion") {
        assert!(sim_core::engine::combat::tap_sick(&g, s), "the Scions are summoning sick");
    }
    assert!(mana::can_pay(&g, P0, 3, "", false), "four Scions pay {{3}} (Emiel's blink)");
    assert!(mana::can_pay(&g, P0, 4, "", false));
    assert!(!mana::can_pay(&g, P0, 5, "", false), "four {{C}} only");
    assert!(!mana::can_pay(&g, P0, 0, "G", false), "{{C}} is not {{G/W}}");
    assert!(!mana::can_pay(&g, P0, 0, "W", false));
    assert!(!mana::can_pay(&g, P0, 0, "GGG", false), "not Craterhoof's {{G}}{{G}}{{G}}");
    assert!(!mana::can_pay(&g, P0, 0, "GW", false), "not Gavony Township's {{G}}{{W}}");
    // paying {3} sacrifices three of them
    assert!(parts::pay(&mut g, P0, 3, "", false).unwrap());
    assert_eq!(scions(&g), 1);
}

#[test]
fn spawn_pay_the_same() {
    let mut g = tbl();
    perm(&mut g, P0, "Doubling Season");
    perm(&mut g, P0, PREDATOR);
    settle(&mut g);
    assert_eq!(spawn(&g), 4);
    assert!(mana::can_pay(&g, P0, 4, "", false));
    assert!(!mana::can_pay(&g, P0, 0, "G", false));
}

// ------------------------------------------------------------------ 7. Village Bell-Ringer
fn tapped(g: &Game, m: PermId) -> bool {
    g.perm(m).tapped
}

/// "untap all creatures you control": the tapped mana creatures untap, an opponent's creature stays tapped, and a dork
/// that came under your control this turn is still unable to tap (untapping does not end summoning sickness)
#[test]
fn bell_ringer_untaps_your_creatures_only_and_not_summoning_sickness() {
    let mut g = tbl();
    let a = perm(&mut g, P0, "Llanowar Elves");
    let b = perm(&mut g, P0, "Elvish Mystic");
    let theirs = perm(&mut g, P1, "Llanowar Elves");
    for m in [a, b, theirs] {
        g.perm_mut(m).tapped = true;
    }
    // a dork cast this turn: summoning sick and tapped for some reason
    let c = card(&g, "Birds of Paradise");
    g.player_mut(P0).library.retain(|&x| x != c);
    let sick = zones::enter(&mut g, P0, c, zones::Enter { sick: true, ..Default::default() }).unwrap();
    g.perm_mut(sick).tapped = true;
    perm(&mut g, P0, RINGER);
    settle(&mut g);
    assert!(!tapped(&g, a) && !tapped(&g, b), "your mana creatures untapped");
    assert!(tapped(&g, theirs), "an opponent's creature stays tapped");
    assert!(!tapped(&g, sick), "it untapped ...");
    assert!(sim_core::engine::combat::tap_sick(&g, sick), "... but is still summoning sick");
    let units = mana::mana_units(&g, P0, false);
    let before = units.iter().map(|u| u.amt).sum::<u32>();
    assert_eq!(before, 2, "the two Elves make {{G}}{{G}}; the sick Birds makes nothing");
}

/// a phased-out creature is not untapped (it is treated as though it does not exist)
#[test]
fn bell_ringer_leaves_a_phased_out_creature_alone() {
    let mut g = tbl();
    let a = perm(&mut g, P0, "Llanowar Elves");
    g.perm_mut(a).tapped = true;
    g.perm_mut(a).phased = true;
    perm(&mut g, P0, RINGER);
    settle(&mut g);
    assert!(tapped(&g, a), "still tapped");
}

/// flash: it can be cast with the stack empty on an opponent's end step, and its trigger untaps everything
#[test]
fn bell_ringer_cast_with_flash_on_an_opponents_end_step() {
    let mut g = tbl();
    let a = perm(&mut g, P0, "Llanowar Elves");
    g.perm_mut(a).tapped = true;
    g.active = Some(P1);
    g.step = Step::End;
    let c = hand(&mut g, P0, &[RINGER])[0];
    assert!(sim_core::engine::cast::castable(&g, P0, c, "hand"));
    assert!(
        sim_core::engine::cast::cast_card(&mut g, P0, c, "hand", Ctx::default())
            .map(sim_core::engine::cast::CastOutcome::resolved)
            .unwrap()
    );
    settle(&mut g);
    assert!(on_bf(&g, P0, RINGER));
    assert!(!tapped(&g, a));
}

/// with Seedborn Muse out (it untaps your permanents in each other player's untap step) nothing doubles up or breaks
#[test]
fn bell_ringer_with_seedborn_muse_out() {
    let mut g = tbl();
    perm(&mut g, P0, "Seedborn Muse");
    let a = perm(&mut g, P0, "Llanowar Elves");
    g.perm_mut(a).tapped = true;
    perm(&mut g, P0, RINGER);
    settle(&mut g);
    assert!(!tapped(&g, a));
    assert!(on_bf(&g, P0, "Seedborn Muse") && on_bf(&g, P0, RINGER));
}

/// a copy of the Ringer's trigger from an opposing Elesh Norn is blanked (a stack trigger, not a replacement)
#[test]
fn an_opposing_elesh_norn_blanks_the_untap() {
    let mut g = tbl();
    perm(&mut g, P1, "Elesh Norn, Mother of Machines");
    let a = perm(&mut g, P0, "Llanowar Elves");
    g.perm_mut(a).tapped = true;
    perm(&mut g, P0, RINGER);
    settle(&mut g);
    assert!(tapped(&g, a), "the enters trigger was blanked");
}

// ------------------------------------------------------------------ the AI's flash timing for the Ringer
fn ringer_opts(g: &mut Game, c: CardId, post: bool) -> Vec<sim_core::hooks::Opt> {
    let f = g.registry.get(c).unwrap().hand_options.expect("the Ringer has its AI timing");
    f(g, c, P0, Some(post)).unwrap()
}

/// four tapped Elves (four {G}) and three untapped lands: casting the Ringer refunds {4}, more than its {3}: offered in
/// either main phase, not in the end-of-turn window (None: the generic flash path)
#[test]
fn the_ai_casts_the_ringer_in_its_main_phase_when_the_untap_refunds_its_cost() {
    let mut g = tbl();
    let c = hand(&mut g, P0, &[RINGER])[0];
    lands(&mut g, P0, "Plains", 3, false);
    for _ in 0..4 {
        let e = perm(&mut g, P0, "Llanowar Elves");
        g.perm_mut(e).tapped = true;
    }
    assert!(!ringer_opts(&mut g, c, false).is_empty(), "before combat");
    assert!(!ringer_opts(&mut g, c, true).is_empty(), "after combat");
    let f = g.registry.get(c).unwrap().hand_options.unwrap();
    assert!(f(&mut g, c, P0, None).unwrap().is_empty(), "the end-of-turn window is the generic path's");
    // the board is as it was: the probe left the Elves tapped
    assert!(g.player(P0).perms.iter().filter(|&&m| g.perm(m).tapped).count() == 4);
}

/// two tapped Elves refund {2}, less than {3}: no main-phase play before combat; after combat two tapped creatures are
/// worth untapping as blockers
#[test]
fn the_ai_holds_the_ringer_when_the_refund_is_small_and_untaps_attackers_after_combat() {
    let mut g = tbl();
    let c = hand(&mut g, P0, &[RINGER])[0];
    lands(&mut g, P0, "Plains", 3, false);
    for _ in 0..2 {
        let e = perm(&mut g, P0, "Llanowar Elves");
        g.perm_mut(e).tapped = true;
    }
    assert!(ringer_opts(&mut g, c, false).is_empty(), "a refund of {{2}} does not pay for it");
    assert!(!ringer_opts(&mut g, c, true).is_empty(), "two tapped creatures after combat: blockers");
    // nothing tapped: nothing to untap
    let mut g = tbl();
    let c = hand(&mut g, P0, &[RINGER])[0];
    lands(&mut g, P0, "Plains", 3, false);
    perm(&mut g, P0, "Llanowar Elves");
    assert!(ringer_opts(&mut g, c, false).is_empty() && ringer_opts(&mut g, c, true).is_empty());
    // not payable: no option
    let mut g = tbl();
    let c = hand(&mut g, P0, &[RINGER])[0];
    for _ in 0..4 {
        let e = perm(&mut g, P0, "Llanowar Elves");
        g.perm_mut(e).tapped = true;
    }
    assert!(ringer_opts(&mut g, c, false).is_empty(), "no untapped mana to pay {{2}}{{W}}");
}
