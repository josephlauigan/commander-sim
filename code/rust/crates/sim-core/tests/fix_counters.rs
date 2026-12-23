//! Counterspells counter exactly what their Oracle text allows, and a person can use every mode and choice of them
//! (the 2026-12-22 engine audit's counterspell findings).

mod play_common;
use play_common::*;
use sim_core::engine::stack;
use sim_core::human::human::counter_cands;
use sim_core::ids::CardId;
use sim_core::state::{Ctx, StackItem, StackKind};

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
    for (ctr, may) in [("Fatehold Charm", true), ("Bilbo's Gambit", true), ("Sudden Setback", true), ("Cancel", false)] {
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
