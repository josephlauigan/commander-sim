//! Counterspells counter exactly what their Oracle text allows, and a person can use every mode and choice of them
//! (the 2026-12-22 engine audit's counterspell findings).

mod play_common;
use play_common::*;
use sim_core::engine::stack;
use sim_core::hooks::Action;
use sim_core::human::human::counter_cands;
use sim_core::ids::CardId;
use sim_core::state::{Ctx, StackItem, StackKind};
use std::sync::Arc;

/// p's spell `name` (out of the hand or deck) as a stack item with this context
fn item_of(g: &mut Game, p: PlayerId, name: &str, ctx: Ctx) -> StackItem {
    let c = take(g, p, name);
    let id = g.stack_pushes + 1;
    g.stack_pushes = id;
    StackItem {
        id,
        controller: p,
        card: Some(c),
        ctx,
        zone: "hand",
        imp: 9.0,
        aff: vec![],
        generic: true,
        kind: StackKind::Spell,
        name: name.to_string(),
        passed: vec![],
        countered: false,
        countered_by: None,
    }
}

/// a spell of p's on the stack; its item id and card
fn on_stack(g: &mut Game, p: PlayerId, name: &str, ctx: Ctx) -> (u32, CardId) {
    let it = item_of(g, p, name, ctx);
    let out = (it.id, it.card.unwrap());
    g.stack.push(it);
    out
}

fn with_x(x: i32) -> Ctx {
    Ctx { x, ..Ctx::default() }
}

/// P0 holds `ctr` with plenty of mana and P1 has `spell` on the stack with `ctx`: (a person may cast `ctr` at it, the
/// AI would)
fn answers(ctr: &str, spell: &str, ctx: Ctx) -> (bool, bool) {
    let mut g = table(&["tymna_esior", "seph"]);
    g.active = Some(P1);
    let c = hand(&mut g, P0, &[ctr])[0];
    hand(&mut g, P0, &["Brainstorm", "Ponder"]);
    for land in ["Island", "Swamp", "Mountain", "Plains", "Forest", "Wastes"] {
        lands(&mut g, P0, land, 3, false);
    }
    let (id, s) = on_stack(&mut g, P1, spell, ctx);
    let person = counter_cands(&g, P0, c).iter().any(|it| it.id == id);
    let ai = stack::pick_counter(&g, P0, s) == Some(c);
    (person, ai)
}

fn can(ctr: &str, spell: &str) {
    assert_eq!(answers(ctr, spell, Ctx::default()), (true, true), "{ctr} counters {spell} (person, AI)");
}

fn cannot(ctr: &str, spell: &str) {
    assert_eq!(answers(ctr, spell, Ctx::default()), (false, false), "{ctr} must not counter {spell} (person, AI)");
}

// ======================================================== item 1: each card's own restriction

#[test]
fn dispel_counters_instants_only() {
    can("Dispel", "Brainstorm");
    cannot("Dispel", "Demonic Tutor");
    cannot("Dispel", "Rhystic Study");
    cannot("Dispel", "Grave Titan");
}

#[test]
fn flusterstorm_counters_instants_and_sorceries() {
    can("Flusterstorm", "Brainstorm");
    can("Flusterstorm", "Demonic Tutor");
    cannot("Flusterstorm", "Rhystic Study");
    cannot("Flusterstorm", "Grave Titan");
}

#[test]
fn swan_song_counters_enchantments_creature_ones_too() {
    can("Swan Song", "Brainstorm");
    can("Swan Song", "Demonic Tutor");
    can("Swan Song", "Rhystic Study");
    can("Swan Song", "Eidolon of Blossoms"); // an enchantment creature
    cannot("Swan Song", "Grave Titan");
    cannot("Swan Song", "Sol Ring");
}

#[test]
fn warping_wail_counters_sorceries_only() {
    can("Warping Wail", "Demonic Tutor");
    cannot("Warping Wail", "Brainstorm");
    cannot("Warping Wail", "Rhystic Study");
}

#[test]
fn precise_redaction_counters_white_or_black() {
    can("Precise Redaction", "Demonic Tutor");
    can("Precise Redaction", "Swords to Plowshares");
    cannot("Precise Redaction", "Brainstorm");
    cannot("Precise Redaction", "Sol Ring");
}

#[test]
fn rebuff_the_wicked_counters_what_targets_your_permanent() {
    for yours in [true, false] {
        let mut g = table(&["tymna_esior", "seph"]);
        g.active = Some(P1);
        let c = hand(&mut g, P0, &["Rebuff the Wicked"])[0];
        lands(&mut g, P0, "Plains", 2, false);
        let owner = if yours { P0 } else { P1 };
        let t = perm(&mut g, owner, "Llanowar Elves");
        let (id, s) = on_stack(&mut g, P1, "Swords to Plowshares", Ctx { target: Some(t), ..Ctx::default() });
        assert_eq!(counter_cands(&g, P0, c).iter().any(|it| it.id == id), yours, "person, yours: {yours}");
        assert_eq!(stack::pick_counter(&g, P0, s) == Some(c), yours, "AI, yours: {yours}");
    }
    cannot("Rebuff the Wicked", "Demonic Tutor"); // targets nothing
}

#[test]
fn spellstutter_sprite_counts_your_faeries() {
    // the Sprite itself is one Faerie: mana value 1 or less
    can("Spellstutter Sprite", "Brainstorm");
    cannot("Spellstutter Sprite", "Demonic Tutor");
    let mut g = table(&["tymna_esior", "seph"]);
    g.active = Some(P1);
    let c = hand(&mut g, P0, &["Spellstutter Sprite"])[0];
    lands(&mut g, P0, "Island", 2, false);
    perm(&mut g, P0, "Spellstutter Sprite");
    let (id, _) = on_stack(&mut g, P1, "Demonic Tutor", Ctx::default()); // mana value 2
    assert!(counter_cands(&g, P0, c).iter().any(|it| it.id == id), "two Faeries: mana value 2");
}

#[test]
fn hope_ender_coatl_counters_an_opponents_spell_unless_they_pay_one() {
    can("Hope-Ender Coatl", "Demonic Tutor");
    let mut g = table(&["tymna_esior", "seph"]);
    g.active = Some(P0);
    let c = hand(&mut g, P0, &["Hope-Ender Coatl"])[0];
    on_stack(&mut g, P0, "Demonic Tutor", Ctx::default());
    on_stack(&mut g, P0, "Brainstorm", Ctx::default());
    assert!(counter_cands(&g, P0, c).is_empty(), "not your own spells");
    let d = g.db.get(c);
    assert_eq!(d.tags.int(sim_core::tag::Tag::Soft), Some(1));
}

/// P0's counterspell `ctr` resolves at P1's `spell`; true when the spell was countered
fn resolves_at(g: &mut Game, ctr: &str, spell: &str) -> bool {
    let c = take(g, P0, ctr);
    let (id, _) = on_stack(g, P1, spell, Ctx::default());
    stack::resolve_counter(g, P0, c, id).unwrap();
    g.stack.iter().find(|x| x.id == id).unwrap().countered
}

#[test]
fn perplex_lets_a_person_discard_their_hand_instead() {
    for keep in [true, false] {
        let mut g = table(&["tymna_esior", "seph"]);
        hand(&mut g, P1, &["Brainstorm", "Ponder"]);
        let h = seat(&mut g, P1, vec![if keep { by_text("yes") } else { by_text("no") }]);
        assert_eq!(resolves_at(&mut g, "Perplex", "Demonic Tutor"), !keep, "discard: {keep}");
        assert_eq!(g.player(P1).hand.len(), if keep { 0 } else { 2 });
        assert!(h.asked()[0].prompt.contains("Perplex"));
    }
}

#[test]
fn perplex_never_counters_an_ai_with_no_hand_and_counters_a_full_one() {
    let mut g = table(&["tymna_esior", "seph"]);
    assert!(!resolves_at(&mut g, "Perplex", "Demonic Tutor"), "an empty hand is discarded");
    let mut g = table(&["tymna_esior", "seph"]);
    hand(&mut g, P1, &["Brainstorm", "Ponder", "Sol Ring", "Grave Titan"]);
    assert!(resolves_at(&mut g, "Perplex", "Demonic Tutor"));
    assert_eq!(g.player(P1).hand.len(), 4);
}

#[test]
fn a_card_that_moves_a_spell_may_target_one_that_cant_be_countered() {
    for (ctr, may) in [("Fatehold Charm", true), ("Bilbo's Gambit", true), ("Sudden Setback", true), ("Cancel", false)]
    {
        let mut g = table(&["tymna_esior", "seph"]);
        g.active = Some(P1);
        let c = hand(&mut g, P0, &[ctr])[0];
        let (id, _) = on_stack(&mut g, P1, "Dovin's Veto", Ctx::default());
        assert_eq!(counter_cands(&g, P0, c).iter().any(|it| it.id == id), may, "{ctr}");
    }
}

#[test]
fn swan_song_makes_a_blue_bird() {
    let mut g = table(&["tymna_esior", "seph"]);
    assert!(resolves_at(&mut g, "Swan Song", "Demonic Tutor"));
    let bird = g.player(P1).perms.iter().copied().find(|&m| g.perm(m).token).expect("a Bird");
    assert!(sim_core::engine::values::colors_of(&g, bird).has('U'));
}

// ======================================================== item 2: X counts on the stack

#[test]
fn mental_misstep_counts_x_on_the_stack() {
    assert_eq!(answers("Mental Misstep", "Hangarback Walker", with_x(0)), (false, false), "mana value 0");
    assert_eq!(answers("Mental Misstep", "Walking Ballista", with_x(0)), (false, false));
    // Green Sun's Zenith for X = 0 is a mana value 1 spell; for X = 3 it is 4
    assert_eq!(answers("Mental Misstep", "Green Sun's Zenith", with_x(0)), (true, true));
    assert_eq!(answers("Mental Misstep", "Green Sun's Zenith", with_x(3)), (false, false));
}

#[test]
fn disdainful_stroke_counts_x_on_the_stack() {
    assert_eq!(answers("Disdainful Stroke", "Green Sun's Zenith", with_x(3)), (true, true), "mana value 4");
    assert_eq!(answers("Disdainful Stroke", "Green Sun's Zenith", with_x(2)), (false, false), "mana value 3");
}

#[test]
fn disrupting_shoal_costs_and_pitches_the_mana_value_with_x() {
    let mut g = table(&["tymna_esior", "seph"]);
    g.active = Some(P1);
    let c = hand(&mut g, P0, &["Disrupting Shoal"])[0];
    let (_, s) = on_stack(&mut g, P1, "Green Sun's Zenith", with_x(1)); // mana value 2
    assert_eq!(stack::counter_cost(&g, c, Some(s), Some(P0)), (2, "UU".to_string()));
    let pitch = hand(&mut g, P0, &["Counterspell"])[0]; // mana value 2
    assert_eq!(sim_core::impls::t6_counters::shoal_pitch(&g, P0, c, stack::stack_mv(&g, s)), Some(pitch));
    assert!(sim_core::engine::altcost::available(&g, P0, c, Some(s)));
}

// ======================================================== item 4: Kozilek, the Great Distortion

const KOZILEK: &str = "Kozilek, the Great Distortion";

/// P0 has Kozilek on the battlefield and `cards` in hand, a person with these answers (None: the AI); P1 casts `spell`
/// with `x`. True if P1's spell resolved
fn distortion_vs(cards: &[&str], spell: &str, x: i32, answers: Option<Vec<F>>) -> (Game, bool) {
    let mut g = table(&["tymna_esior", "seph"]);
    g.active = Some(P1);
    perm(&mut g, P0, KOZILEK);
    hand(&mut g, P0, cards);
    if let Some(a) = answers {
        seat(&mut g, P0, a);
    }
    let it = item_of(&mut g, P1, spell, with_x(x));
    let ok = stack::stack_window(&mut g, P1, it).unwrap();
    (g, ok)
}

fn activate(card: &'static str) -> Vec<F> {
    vec![act(json!({"do": "use", "perm": 0})), by_text("Discard"), by_text(card), pass()]
}

#[test]
fn kozilek_discards_a_card_of_the_spells_mana_value_to_counter_it_for_a_person() {
    let (g, ok) = distortion_vs(&["Sol Ring", "Counterspell"], "Demonic Tutor", 0, Some(activate("Counterspell")));
    assert!(!ok, "Demonic Tutor (2) is countered by discarding a two-drop");
    assert_eq!(g.player(P0).hand.len(), 1);
    assert_eq!(g.player(P0).gy.len(), 1);
}

#[test]
fn kozilek_counts_x_on_the_stack() {
    // Green Sun's Zenith for 3 has mana value 4
    let (g, ok) = distortion_vs(&["Thought-Knot Seer"], "Green Sun's Zenith", 3, Some(activate("Thought-Knot")));
    assert!(!ok);
    assert!(g.player(P0).hand.is_empty());
    let (g, ok) = distortion_vs(&["Sol Ring"], "Green Sun's Zenith", 3, Some(vec![pass()]));
    assert!(ok, "a one-drop doesn't match mana value 4");
    assert_eq!(g.player(P0).hand.len(), 1);
}

#[test]
fn the_ai_uses_kozileks_ability_only_with_a_matching_card() {
    let (g, ok) = distortion_vs(&["Counterspell", "Grave Titan"], "Demonic Tutor", 0, None);
    assert!(!ok);
    assert_eq!(g.player(P0).hand.len(), 1);
    let (g, ok) = distortion_vs(&["Grave Titan"], "Demonic Tutor", 0, None);
    assert!(ok);
    assert_eq!(g.player(P0).hand.len(), 1);
}

#[test]
fn kozilek_is_a_creature_that_draws_up_to_seven_as_it_is_cast() {
    for (others, drawn) in [(&["Sol Ring", "Ponder"][..], 5), (&["Sol Ring"; 7][..], 0)] {
        let mut g = table(&["molecule_man", "seph"]);
        let mut cards = vec![KOZILEK];
        cards.extend(others);
        let ids = hand(&mut g, P0, &cards);
        assert!(counter_cands(&g, P0, ids[0]).is_empty());
        assert!(!g.db.get(ids[0]).tag(sim_core::tag::Tag::Ctr), "not a counterspell card");
        pool(&mut g, P0, &[('C', 10)]);
        main(&mut g, P0, vec![act(json!({"do": "cast", "card": 0}))]);
        let m = perms_named(&g, P0, KOZILEK);
        assert_eq!(m.len(), 1);
        assert!(sim_core::engine::combat::kw(&g, m[0], "menace"));
        assert_eq!(g.player(P0).hand.len(), others.len() + drawn);
    }
}

// ======================================================== item 5: Commandeer and Misdirection

/// P1 casts `it`; the item as it leaves the stack
fn cast_by_p1(g: &mut Game, it: StackItem) -> StackItem {
    stack::stack_window_item(g, P1, it).unwrap()
}

/// cast card 0 in response, then `rest`, then pass
fn respond_with(mut rest: Vec<F>) -> Vec<F> {
    let mut v = vec![act(json!({"do": "cast", "card": 0}))];
    v.append(&mut rest);
    v.push(pass());
    v
}

#[test]
fn a_person_misdirects_removal_by_exiling_a_blue_card() {
    let mut g = table(&["tymna_esior", "seph"]);
    g.active = Some(P1);
    let mine = perm(&mut g, P0, "Grave Titan");
    let theirs = perm(&mut g, P1, "Sun Titan");
    hand(&mut g, P0, &["Misdirection", "Brainstorm"]);
    seat(&mut g, P0, respond_with(vec![by_text("Sun Titan")]));
    let it = item_of(&mut g, P1, "Swords to Plowshares", Ctx { target: Some(mine), ..Ctx::default() });
    let done = cast_by_p1(&mut g, it);
    assert_eq!(done.ctx.target, Some(theirs));
    assert!(g.player(P0).hand.is_empty(), "Misdirection cast, Brainstorm exiled");
    assert_eq!(g.player(P0).exile.len(), 1);
}

#[test]
fn a_person_misdirects_a_counterspell_to_misdirection_itself() {
    let mut g = table(&["tymna_esior", "seph"]);
    g.active = Some(P0);
    hand(&mut g, P0, &["Misdirection", "Brainstorm"]);
    let (mine, _) = on_stack(&mut g, P0, "Demonic Tutor", Ctx::default());
    seat(&mut g, P0, respond_with(vec![by_text("Misdirection itself")]));
    let it = item_of(&mut g, P1, "Counterspell", Ctx { counter: Some(mine), ..Ctx::default() });
    let done = cast_by_p1(&mut g, it);
    assert_eq!(done.ctx.counter, Some(0), "aimed at a spell that is gone");
}

#[test]
fn the_ai_misdirects_a_counterspell_aimed_at_its_spell() {
    let mut g = table(&["tymna_esior", "seph"]);
    g.active = Some(P0);
    hand(&mut g, P0, &["Misdirection", "Brainstorm"]);
    let (mine, _) = on_stack(&mut g, P0, "Demonic Tutor", Ctx::default());
    let it = item_of(&mut g, P1, "Counterspell", Ctx { counter: Some(mine), ..Ctx::default() });
    let done = cast_by_p1(&mut g, it);
    assert_eq!(done.ctx.counter, Some(0));
    assert!(g.player(P0).hand.is_empty());
}

#[test]
fn a_person_commandeers_a_spell() {
    for paid_with_mana in [false, true] {
        let mut g = table(&["tymna_esior", "seph"]);
        g.active = Some(P1);
        hand(&mut g, P0, &["Commandeer", "Brainstorm", "Ponder"]);
        let answers = if paid_with_mana {
            pool(&mut g, P0, &[('U', 7)]);
            vec![by_text("pay")]
        } else {
            vec![by_text("Ponder")] // the first blue card to exile; the second is the only one left
        };
        seat(&mut g, P0, respond_with(answers));
        let it = item_of(&mut g, P1, "Demonic Tutor", Ctx::default());
        let done = cast_by_p1(&mut g, it);
        assert_eq!((done.controller, done.ctx.owner), (P0, Some(P1)), "mana: {paid_with_mana}");
        assert_eq!(g.player(P0).hand.len(), if paid_with_mana { 2 } else { 0 });
    }
}

#[test]
fn a_person_commandeers_a_counterspell_and_turns_it_on_another_spell() {
    let mut g = table(&["tymna_esior", "seph"]);
    g.active = Some(P0);
    hand(&mut g, P0, &["Commandeer"]);
    pool(&mut g, P0, &[('U', 7)]);
    let (theirs, _) = on_stack(&mut g, P1, "Brainstorm", Ctx::default());
    let (mine, _) = on_stack(&mut g, P0, "Demonic Tutor", Ctx::default());
    seat(&mut g, P0, respond_with(vec![by_text("Counterspell"), by_text("Brainstorm")]));
    let ctr = hand(&mut g, P1, &["Counterspell"])[0];
    for land in ["Island", "Island"] {
        lands(&mut g, P1, land, 1, false);
    }
    assert!(stack::cast_counter_spell(&mut g, P1, ctr, mine).unwrap());
    let countered = |id| g.stack.iter().find(|x| x.id == id).unwrap().countered;
    assert!(countered(theirs), "Brainstorm is countered instead");
    assert!(!countered(mine));
    assert!(g.player(P1).gy.contains(&ctr), "the card stays its owner's");
}

#[test]
fn commandeer_and_misdirection_are_refused_with_nothing_to_act_on() {
    for card in ["Commandeer", "Misdirection"] {
        let mut g = table(&["tymna_esior", "seph"]);
        hand(&mut g, P0, &[card, "Brainstorm", "Ponder"]);
        let h = main(&mut g, P0, vec![act(json!({"do": "cast", "card": 0}))]);
        assert!(told_last(&h).contains("in response"), "{card}: {:?}", h.told());
        assert_eq!(g.player(P0).hand.len(), 3);
    }
}

// ======================================================== item 3: every other mode and use

/// P0's main phase: cast card 0 of the hand with the mana `mana`, answering `answers`
fn cast_in_main(cards: &[&str], mana: &[(char, u32)], theirs: &[&str], answers: Vec<F>) -> (Game, Arc<ScriptHuman>) {
    let mut g = table(&["tymna_esior", "seph"]);
    for c in theirs {
        perm(&mut g, P1, c);
    }
    hand(&mut g, P0, cards);
    pool(&mut g, P0, mana);
    let mut v = vec![act(json!({"do": "cast", "card": 0}))];
    v.extend(answers);
    let h = main(&mut g, P0, v);
    (g, h)
}

#[test]
fn a_person_destroys_a_blue_permanent_with_a_blast() {
    for blast in ["Pyroblast", "Red Elemental Blast"] {
        let (g, h) = cast_in_main(&[blast], &[('R', 1)], &["Snapcaster Mage"], vec![by_text("Snapcaster")]);
        assert!(!has_perm(&g, P1, "Snapcaster Mage"), "{blast}: {:?}", h.told());
        assert!(g.player(P0).hand.is_empty());
        assert_eq!(g.player(P0).gy.len(), 1);
    }
}

#[test]
fn pyroblast_may_be_aimed_at_what_is_not_blue_and_does_nothing() {
    let (g, _) = cast_in_main(&["Pyroblast"], &[('R', 1)], &["Grave Titan"], vec![by_text("Grave Titan")]);
    assert!(has_perm(&g, P1, "Grave Titan"));
    assert_eq!(g.player(P0).gy.len(), 1);
    // Red Elemental Blast needs a blue permanent
    let (g, h) = cast_in_main(&["Red Elemental Blast"], &[('R', 1)], &["Grave Titan"], vec![]);
    assert_eq!(g.player(P0).hand.len(), 1, "{:?}", h.told());
    // and at a spell that isn't blue
    let mut g = table(&["tymna_esior", "seph"]);
    assert!(!resolves_at(&mut g, "Pyroblast", "Demonic Tutor"));
    assert!(resolves_at(&mut table(&["tymna_esior", "seph"]), "Pyroblast", "Brainstorm"));
}

#[test]
fn the_ai_destroys_a_blue_permanent_with_a_blast() {
    for blast in ["Pyroblast", "Red Elemental Blast"] {
        let mut g = table(&["tymna_esior", "seph"]);
        g.active = Some(P0);
        perm(&mut g, P1, "Consecrated Sphinx");
        let c = hand(&mut g, P0, &[blast])[0];
        lands(&mut g, P0, "Mountain", 1, false);
        let s = sim_core::ai::brain::Situation::new(&g, P0);
        let opts = sim_core::ai::brain::removal_options(&g, P0, &s);
        let a =
            opts.iter().find_map(|o| o.act.clone().filter(|a| matches!(a, Action::Removal { card, .. } if *card == c)));
        assert!(sim_core::ai::act::perform(&mut g, P0, &a.expect(blast)).unwrap(), "{blast}");
        stack::settle_stack(&mut g).unwrap();
        assert!(!has_perm(&g, P1, "Consecrated Sphinx"), "{blast}");
        // nothing blue on the other side: it stays in hand
        let mut g = table(&["tymna_esior", "seph"]);
        g.active = Some(P0);
        perm(&mut g, P1, "Grave Titan");
        hand(&mut g, P0, &[blast]);
        lands(&mut g, P0, "Mountain", 1, false);
        let s = sim_core::ai::brain::Situation::new(&g, P0);
        assert!(sim_core::ai::brain::removal_options(&g, P0, &s).is_empty(), "{blast}");
    }
}

#[test]
fn a_person_casts_ertai_as_a_creature_and_destroys() {
    let (g, h) = cast_in_main(
        &["Ertai Resurrected"],
        &[('U', 2), ('B', 2)],
        &["Grave Titan"],
        vec![by_text("destroy Grave Titan")],
    );
    assert!(has_perm(&g, P0, "Ertai Resurrected"), "{:?}", h.told());
    assert!(!has_perm(&g, P1, "Grave Titan"));
    assert_eq!(g.player(P1).hand.len(), 1, "its controller draws a card");
}

#[test]
fn a_persons_ertai_counters_a_spell_as_it_enters() {
    let mut g = table(&["tymna_esior", "seph"]);
    g.active = Some(P1);
    hand(&mut g, P0, &["Ertai Resurrected"]);
    pool(&mut g, P0, &[('U', 2), ('B', 2)]);
    seat(&mut g, P0, respond_with(vec![by_text("Demonic Tutor")]));
    let it = item_of(&mut g, P1, "Demonic Tutor", Ctx::default());
    assert!(cast_by_p1(&mut g, it).countered);
    assert!(has_perm(&g, P0, "Ertai Resurrected"));
    assert_eq!(g.player(P1).hand.len(), 1);
}

#[test]
fn the_ai_casts_ertai_to_destroy_a_threat() {
    let mut g = table(&["tymna_esior", "seph"]);
    g.active = Some(P0);
    perm(&mut g, P1, "Consecrated Sphinx");
    let c = hand(&mut g, P0, &["Ertai Resurrected"])[0];
    lands(&mut g, P0, "Watery Grave", 4, false);
    let f = g.registry.get(c).and_then(|i| i.hand_options).unwrap();
    let opts = f(&mut g, c, P0, Some(false)).unwrap();
    let Some(Action::Plan { f, arg }) = opts.first().and_then(|o| o.act.clone()) else { panic!("no destroy option") };
    assert!(f(&mut g, P0, arg).unwrap());
    assert!(has_perm(&g, P0, "Ertai Resurrected"));
    assert!(!has_perm(&g, P1, "Consecrated Sphinx"));
}

#[test]
fn creature_counterspells_may_be_cast_with_nothing_to_counter() {
    for name in ["Mystic Snake", "Hope-Ender Coatl", "Spellstutter Sprite"] {
        let (g, h) = cast_in_main(&[name], &[('U', 3), ('G', 2)], &[], vec![]);
        assert!(has_perm(&g, P0, name), "{name}: {:?}", h.told());
    }
}

#[test]
fn a_person_puts_a_permanent_in_the_library_with_sudden_setback() {
    let (g, h) = cast_in_main(&["Sudden Setback"], &[('U', 4)], &["Grave Titan"], vec![by_text("Grave Titan")]);
    assert!(!has_perm(&g, P1, "Grave Titan"), "{:?}", h.told());
    assert!(g.player(P1).library.iter().any(|&c| &*g.db.get(c).name == "Grave Titan"));
}

#[test]
fn a_person_chooses_top_or_bottom_for_their_own_setback_spell() {
    for top in [true, false] {
        let mut g = table(&["tymna_esior", "seph"]);
        let spell = take(&mut g, P0, "Demonic Tutor");
        let by = take(&mut g, P1, "Sudden Setback");
        seat(&mut g, P0, vec![if top { by_text("yes") } else { by_text("no") }]);
        sim_core::engine::cast::countered_to_zone(&mut g, P0, spell, "hand", &Ctx::default(), Some(by)).unwrap();
        let lib = &g.player(P0).library;
        assert_eq!(if top { lib.last() } else { lib.first() }, Some(&spell), "top: {top}");
    }
}

#[test]
fn a_person_uses_each_mode_of_fatehold_charm() {
    let mana = [('U', 1), ('W', 1)];
    let (g, _) = cast_in_main(&["Fatehold Charm"], &mana, &[], vec![by_text("Jace")]);
    assert_eq!(g.player(P0).hand.len(), 1);
    assert!(sim_core::impls::alela::jace_token(&g, P0).is_some());
    let answers = vec![by_text("creature to its owner"), by_text("Grave Titan")];
    let (g, _) = cast_in_main(&["Fatehold Charm"], &mana, &["Grave Titan"], answers);
    assert!(!has_perm(&g, P1, "Grave Titan"));
    assert_eq!(g.player(P1).hand.len(), 1);
    let mut g = table(&["tymna_esior", "seph"]);
    let m = perm(&mut g, P0, "Snapcaster Mage");
    hand(&mut g, P0, &["Fatehold Charm"]);
    pool(&mut g, P0, &mana);
    main(&mut g, P0, vec![act(json!({"do": "cast", "card": 0})), by_text("+1/+2")]);
    assert_eq!(g.perm(m).eot_pt, (1, 2));
}

#[test]
fn a_person_chooses_two_with_cryptic_command() {
    let answers = vec![by_text("return target permanent"), by_text("draw"), by_text("Grave Titan")];
    let (g, h) = cast_in_main(&["Cryptic Command"], &[('U', 4)], &["Grave Titan"], answers);
    assert!(!has_perm(&g, P1, "Grave Titan"), "{:?}", h.told());
    assert_eq!(g.player(P0).hand.len(), 1);
    // counter and draw, in response
    let mut g = table(&["tymna_esior", "seph"]);
    g.active = Some(P1);
    hand(&mut g, P0, &["Cryptic Command"]);
    pool(&mut g, P0, &[('U', 4)]);
    seat(&mut g, P0, respond_with(vec![by_text("counter target"), by_text("draw")]));
    let it = item_of(&mut g, P1, "Demonic Tutor", Ctx::default());
    assert!(cast_by_p1(&mut g, it).countered);
    assert_eq!(g.player(P0).hand.len(), 1);
}

#[test]
fn a_person_counters_and_taps_with_amazing_acrobatics() {
    let mut g = table(&["tymna_esior", "seph"]);
    g.active = Some(P1);
    let a = perm(&mut g, P1, "Grave Titan");
    let b = perm(&mut g, P1, "Sun Titan");
    hand(&mut g, P0, &["Amazing Acrobatics"]);
    pool(&mut g, P0, &[('U', 3)]);
    seat(&mut g, P0, respond_with(vec![by_text("both"), by_text("Grave Titan"), by_text("Sun Titan")]));
    let it = item_of(&mut g, P1, "Demonic Tutor", Ctx::default());
    assert!(cast_by_p1(&mut g, it).countered);
    assert!(g.perm(a).tapped && g.perm(b).tapped);
}

#[test]
fn a_person_chooses_phantom_interferences_spree_modes() {
    // the Spirit alone ({3}{U})
    let (g, h) = cast_in_main(&["Phantom Interference"], &[('U', 4)], &[], vec![]);
    assert_eq!(g.player(P0).perms.len(), 1, "{:?}", h.told());
    // the counter alone leaves the mana and makes no Spirit; both cost {4}{U}
    for (mode, spirits, left) in [("+{1}", 0, 3), ("both", 1, 0)] {
        let mut g = table(&["tymna_esior", "seph"]);
        g.active = Some(P1);
        hand(&mut g, P0, &["Phantom Interference"]);
        pool(&mut g, P0, &[('U', 5)]);
        seat(&mut g, P0, respond_with(vec![by_text(mode)]));
        let it = item_of(&mut g, P1, "Demonic Tutor", Ctx::default());
        cast_by_p1(&mut g, it);
        assert_eq!(g.player(P0).perms.len(), spirits, "{mode}");
        assert_eq!(pool_total(&g, P0), left, "{mode}");
    }
}

#[test]
fn a_person_shrinks_an_attacker_with_icy_reception() {
    let (g, h) = cast_in_main(&["Icy Reception"], &[('U', 2)], &["Grave Titan"], vec![by_text("Grave Titan")]);
    let t = perms_named(&g, P1, "Grave Titan")[0];
    assert_eq!(g.perm(t).eot_pt, (-5, 0), "{:?}", h.told());
}

#[test]
fn a_person_uses_warping_wails_modes_and_neither_side_exiles_a_big_creature() {
    let theirs = ["Grave Titan", "Birds of Paradise"];
    let answers = vec![by_text("exile"), by_text("Birds")];
    let (g, h) = cast_in_main(&["Warping Wail"], &[('C', 2)], &theirs, answers);
    assert!(!has_perm(&g, P1, "Birds of Paradise"), "{:?}", h.told());
    let (g, _) = cast_in_main(&["Warping Wail"], &[('C', 2)], &[], vec![]);
    assert_eq!(g.player(P0).perms.len(), 1, "the Scion");
    let mut g = table(&["tymna_esior", "seph"]);
    let big = perm(&mut g, P1, "Grave Titan");
    let c = hand(&mut g, P0, &["Warping Wail"])[0];
    let ai = sim_core::engine::removal::legal_targets(&g, P0, "exile", "c1", false, Some(c));
    assert!(!ai.contains(&big));
}

#[test]
fn a_person_casts_malice() {
    let theirs = ["Grave Titan", "Sun Titan"];
    let answers = vec![by_text("Sun Titan")];
    let (g, h) = cast_in_main(&["Spite // Malice"], &[('B', 4)], &theirs, answers);
    assert!(!has_perm(&g, P1, "Sun Titan"), "{:?}", h.told());
    assert!(has_perm(&g, P1, "Grave Titan"));
}

#[test]
fn a_person_transmutes_muddle_and_perplex() {
    // Muddle's mana value is 2, Perplex's 3
    for (name, second, find) in [("Muddle the Mixture", 'U', "Counterspell"), ("Perplex", 'B', "Rhystic Study")] {
        let mut g = table(&["tymna_esior", "seph"]);
        let want = take(&mut g, P0, find);
        g.player_mut(P0).library.push(want);
        hand(&mut g, P0, &[name]);
        pool(&mut g, P0, &[('U', 2), (second, 1)]);
        main(&mut g, P0, vec![act(json!({"do": "cast", "card": 0})), by_text(find)]);
        assert_eq!(g.player(P0).hand, vec![want], "{name}");
    }
}

/// an activated ability of P1's on the stack
fn ability_of_p1(g: &mut Game) -> u32 {
    let mut it = item_of(g, P1, "Sun Titan", Ctx::default());
    it.kind = StackKind::Ability;
    it.name = "Sun Titan: ability".into();
    let id = it.id;
    g.stack.push(it);
    id
}

#[test]
fn a_person_counters_an_ability_with_louisoixs_sacrifice_and_picks_the_cost() {
    for sacrifice in [true, false] {
        let mut g = table(&["tymna_esior", "seph"]);
        g.active = Some(P1);
        perm(&mut g, P0, "Kinnan, Bonder Prodigy");
        hand(&mut g, P0, &["Louisoix's Sacrifice"]);
        pool(&mut g, P0, &[('U', 3)]);
        let id = ability_of_p1(&mut g);
        let cost = if sacrifice { by_text("sacrifice Kinnan") } else { by_text("pay") };
        main(&mut g, P0, vec![act(json!({"do": "cast", "card": 0})), cost]);
        assert!(g.stack.iter().any(|x| x.id == id && x.countered), "sacrifice: {sacrifice}");
        assert_eq!(has_perm(&g, P0, "Kinnan, Bonder Prodigy"), !sacrifice);
        assert_eq!(pool_total(&g, P0), if sacrifice { 2 } else { 0 });
    }
}

#[test]
fn a_person_may_promise_bilbos_gift() {
    let mut g = table(&["tymna_esior", "seph"]);
    g.active = Some(P1);
    hand(&mut g, P0, &["Bilbo's Gambit"]);
    pool(&mut g, P0, &[('W', 2)]);
    seat(&mut g, P0, respond_with(vec![by_text("gift Seph")]));
    let it = item_of(&mut g, P1, "Demonic Tutor", Ctx::default());
    assert!(cast_by_p1(&mut g, it).countered);
    assert_eq!(g.player(P1).treasures, 1);
    let c = take(&mut g, P0, "Brainstorm");
    assert!(sim_core::engine::cast::spell_locked(&g, P0, c), "nobody can cast spells this turn");
}

#[test]
fn a_person_chooses_what_flare_of_denial_sacrifices() {
    let mut g = table(&["tymna_esior", "seph"]);
    g.active = Some(P1);
    perm(&mut g, P0, "Snapcaster Mage");
    perm(&mut g, P0, "Consecrated Sphinx");
    hand(&mut g, P0, &["Flare of Denial"]);
    seat(&mut g, P0, respond_with(vec![by_text("Consecrated Sphinx")]));
    let it = item_of(&mut g, P1, "Demonic Tutor", Ctx::default());
    assert!(cast_by_p1(&mut g, it).countered);
    assert!(has_perm(&g, P0, "Snapcaster Mage"));
    assert!(!has_perm(&g, P0, "Consecrated Sphinx"));
}

#[test]
fn a_person_uses_siren_stormtamers_ability() {
    let mut g = table(&["tymna_esior", "seph"]);
    g.active = Some(P1);
    perm(&mut g, P0, "Siren Stormtamer");
    let mine = perm(&mut g, P0, "Snapcaster Mage");
    pool(&mut g, P0, &[('U', 1)]);
    let answers = vec![act(json!({"do": "use", "perm": 0})), by_text("sacrifice"), pass()];
    seat(&mut g, P0, answers);
    let it = item_of(&mut g, P1, "Swords to Plowshares", Ctx { target: Some(mine), ..Ctx::default() });
    assert!(cast_by_p1(&mut g, it).countered);
    assert!(!has_perm(&g, P0, "Siren Stormtamer"));
}

#[test]
fn a_person_chooses_which_island_daze_returns() {
    let mut g = table(&["tymna_esior", "seph"]);
    g.active = Some(P1);
    lands(&mut g, P0, "Island", 1, false);
    lands(&mut g, P0, "Watery Grave", 1, false);
    hand(&mut g, P0, &["Daze"]);
    seat(&mut g, P0, respond_with(vec![by_text("Watery Grave")]));
    let it = item_of(&mut g, P1, "Demonic Tutor", Ctx::default());
    cast_by_p1(&mut g, it);
    let names: Vec<&str> = g.player(P0).hand.iter().map(|&c| &*g.db.get(c).name).collect();
    assert_eq!(names, vec!["Watery Grave"]);
}

#[test]
fn a_person_chooses_what_disrupting_shoal_pitches() {
    let mut g = table(&["tymna_esior", "seph"]);
    g.active = Some(P1);
    hand(&mut g, P0, &["Disrupting Shoal", "Counterspell", "Mana Drain"]);
    seat(&mut g, P0, respond_with(vec![by_text("Mana Drain")]));
    let it = item_of(&mut g, P1, "Demonic Tutor", Ctx::default()); // mana value 2
    assert!(cast_by_p1(&mut g, it).countered);
    let names: Vec<&str> = g.player(P0).hand.iter().map(|&c| &*g.db.get(c).name).collect();
    assert_eq!(names, vec!["Counterspell"]);
}

#[test]
fn a_person_may_decline_the_spell_tibalts_trickery_finds() {
    for cast in [true, false] {
        let mut g = table(&["tymna_esior", "seph"]);
        let spell = take(&mut g, P0, "Demonic Tutor");
        // (one to three cards are milled first)
        let found: Vec<_> = (0..4).map(|_| take(&mut g, P0, "Island")).collect();
        let hit = take(&mut g, P0, "Grave Titan");
        let lib = &mut g.player_mut(P0).library;
        lib.clear();
        lib.push(hit);
        lib.extend(found);
        seat(&mut g, P0, vec![by_text(if cast { "yes" } else { "no" })]);
        let got = sim_core::impls::t6_counters::tibalt_after(&mut g, P1, P0, spell).unwrap();
        assert_eq!(got, cast.then_some(hit), "cast: {cast}");
        assert_eq!(has_perm(&g, P0, "Grave Titan"), cast);
    }
}

// ======================================================== costs and riders

#[test]
fn deprive_returns_a_land_as_an_additional_cost() {
    // no land to return: it can't be cast, by the AI or a person
    let mut g = table(&["tymna_esior", "seph"]);
    let c = hand(&mut g, P0, &["Deprive"])[0];
    pool(&mut g, P0, &[('U', 2)]);
    let (_, tutor) = on_stack(&mut g, P1, "Demonic Tutor", Ctx::default());
    assert_ne!(stack::pick_counter_only(&g, P0, tutor, None), Some(c));
    assert!(sim_core::human::legal::check_counter(&g, P0, c, tutor).is_some());
    // the person picks the land
    let mut g = table(&["tymna_esior", "seph"]);
    g.active = Some(P1);
    lands(&mut g, P0, "Island", 1, false);
    lands(&mut g, P0, "Watery Grave", 1, false);
    hand(&mut g, P0, &["Deprive"]);
    pool(&mut g, P0, &[('U', 2)]);
    seat(&mut g, P0, respond_with(vec![by_text("Watery Grave")]));
    let it = item_of(&mut g, P1, "Demonic Tutor", Ctx::default());
    assert!(cast_by_p1(&mut g, it).countered);
    let names: Vec<&str> = g.player(P0).hand.iter().map(|&c| &*g.db.get(c).name).collect();
    assert_eq!(names, vec!["Watery Grave"]);
    // the AI
    let mut g = table(&["tymna_esior", "seph"]);
    lands(&mut g, P0, "Island", 3, false);
    let c = hand(&mut g, P0, &["Deprive"])[0];
    let (s, _) = on_stack(&mut g, P1, "Demonic Tutor", Ctx::default());
    assert!(stack::cast_counter_spell(&mut g, P0, c, s).unwrap());
    assert_eq!(g.player(P0).lands.len(), 2);
    assert_eq!(g.player(P0).hand.len(), 1, "the Island is in hand");
}

#[test]
fn arcane_denials_victim_may_draw_up_to_two() {
    for (pick, drawn) in [("2", 2), ("1", 1), ("0", 0)] {
        let mut g = table(&["tymna_esior", "seph"]);
        let denial = hand(&mut g, P1, &["Arcane Denial"])[0];
        lands(&mut g, P1, "Island", 2, false);
        let (s, _) = on_stack(&mut g, P0, "Demonic Tutor", Ctx::default());
        seat(&mut g, P0, vec![pass(), by_text(pick)]);
        assert!(stack::cast_counter_spell(&mut g, P1, denial, s).unwrap());
        stack::settle_stack(&mut g).unwrap();
        let before = g.player(P0).hand.len();
        sim_core::cardcode::turn_start(&mut g, P1).unwrap();
        assert_eq!(g.player(P0).hand.len(), before + drawn, "{pick}");
    }
    // the AI takes both, and the caster's own card is not a "may"
    let mut g = table(&["tymna_esior", "seph"]);
    let denial = hand(&mut g, P1, &["Arcane Denial"])[0];
    lands(&mut g, P1, "Island", 2, false);
    let (s, _) = on_stack(&mut g, P0, "Demonic Tutor", Ctx::default());
    assert!(stack::cast_counter_spell(&mut g, P1, denial, s).unwrap());
    stack::settle_stack(&mut g).unwrap();
    let (a, b) = (g.player(P0).hand.len(), g.player(P1).hand.len());
    sim_core::cardcode::turn_start(&mut g, P0).unwrap();
    assert_eq!((g.player(P0).hand.len(), g.player(P1).hand.len()), (a + 2, b + 1));
}

#[test]
fn a_counterspell_still_does_the_rest_when_the_spell_cant_be_countered() {
    let mut g = table(&["tymna_esior", "seph"]);
    let offer = hand(&mut g, P0, &["An Offer You Can't Refuse"])[0];
    lands(&mut g, P0, "Island", 1, false);
    let (s, _) = on_stack(&mut g, P1, "Demonic Tutor", Ctx::default());
    g.player_mut(P1).veil_turn = Some(g.turn_stamp());
    assert!(stack::cast_counter_spell(&mut g, P0, offer, s).unwrap());
    assert!(g.stack.iter().any(|x| x.id == s && !x.countered), "the spell is not countered");
    assert_eq!(g.player(P1).treasures, 2);
}
