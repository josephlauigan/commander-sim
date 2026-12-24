//! How the three new cards (Village Bell-Ringer, Eyeless Watcher, Kozilek's Predator) meet the rest of the Emiel deck:
//! Emiel the Blessed's counter, Trostani, Aura Shards, Dionus, and the library tutors. Positions are built by hand on a
//! neutral seat (`seph`, never `trostani`, `emiel` or `captain_sisay`). Every expected number comes from the Oracle texts.
//!
//! - Emiel the Blessed: "{3}: Exile another target creature you control, then return it to the battlefield under its
//!   owner's control. Whenever another creature you control enters, you may pay {G/W}. If you do, put a +1/+1 counter on it
//!   (two if it is a Unicorn)."
//! - Trostani, Selesnya's Voice: "Whenever another creature you control enters, you gain life equal to its toughness."
//! - Aura Shards: "Whenever a creature enters under your control, you may destroy target artifact or enchantment."

mod play_common;
use play_common::*;
use sim_core::engine::{mana, stack, zones};
use sim_core::ids::CardId;
use sim_core::state::{Ctx, Step};
use sim_core::testkit::parts;

const EMIEL: &str = "Emiel the Blessed";
const WATCHER: &str = "Eyeless Watcher";
const PREDATOR: &str = "Kozilek's Predator";
const RINGER: &str = "Village Bell-Ringer";
const TROSTANI: &str = "Trostani, Selesnya's Voice";
const DIONUS: &str = "Dionus, Elvish Archdruid";

fn tbl() -> Game {
    let mut g = table(&["seph", "yshtola", "sauron"]);
    g.active = Some(P0);
    g.step = Step::Main1;
    g
}

/// artifact creatures with nothing to do when they enter: the AI's Aura Shards destroys a target it values at 1 or more
/// (`pval`), which a plain mana rock is not
const TARGETS: [&str; 6] =
    ["Memnite", "Vault Skirge", "Porcelain Legionnaire", "Steel Overseer", "Wurmcoil Engine", "Blightsteel Colossus"];

fn settle(g: &mut Game) {
    stack::settle_stack(g).unwrap();
}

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

/// Emiel's {3} blink (his only compiled ability) activated for P0, then the stack settled
fn blink(g: &mut Game, emiel: PermId) -> bool {
    let ok = sim_core::dsl::activate(g, P0, emiel, 0).unwrap();
    settle(g);
    ok
}

fn counters_on_tokens(g: &Game, p: PlayerId, ty: &str) -> i32 {
    tokens_of(g, p, ty).iter().map(|&m| g.perm(m).plus).sum()
}

// ------------------------------------------------------------------ 4. Emiel's counter, one per token
/// one {G/W} trigger for the Watcher and one for each Scion; two Plains pay two of the three
#[test]
fn emiel_offers_one_counter_per_creature_entering_tokens_included() {
    let mut g = tbl();
    perm(&mut g, P0, EMIEL);
    lands(&mut g, P0, "Plains", 2, false);
    let w = perm(&mut g, P0, WATCHER);
    settle(&mut g);
    let total = g.perm(w).plus + counters_on_tokens(&g, P0, "scion");
    assert_eq!(total, 2, "three triggers, two Plains: two counters");
    assert_eq!(tokens_of(&g, P0, "scion").len(), 2);
    assert!(g.player(P0).lands.iter().all(|&l| g.perm(l).tapped), "both Plains were paid");
}

/// with plenty of {G/W}, every creature gets its counter: Watcher and two Scions = 3 counters
#[test]
fn emiel_counters_every_token_when_it_can_pay() {
    let mut g = tbl();
    perm(&mut g, P0, EMIEL);
    lands(&mut g, P0, "Plains", 3, false);
    let w = perm(&mut g, P0, WATCHER);
    settle(&mut g);
    assert_eq!(g.perm(w).plus, 1);
    assert_eq!(counters_on_tokens(&g, P0, "scion"), 2, "one on each Scion (1/1 -> 2/2)");
}

/// {C} never pays {G/W}: with only colourless sources no counter is paid and no token is sacrificed for it
#[test]
fn emiel_is_never_paid_with_colourless_mana() {
    let mut g = tbl();
    perm(&mut g, P0, EMIEL);
    perm(&mut g, P0, "Doubling Season");
    lands(&mut g, P0, "Wastes", 4, false);
    let w = perm(&mut g, P0, WATCHER);
    settle(&mut g);
    assert_eq!(g.perm(w).plus, 0);
    assert_eq!(tokens_of(&g, P0, "scion").len(), 4, "no Scion was sacrificed to pay a {{G/W}}");
    assert_eq!(counters_on_tokens(&g, P0, "scion"), 0);
}

/// The AI's policy, recorded as a limit and left as it is (JD, 2026-12-07): it pays {G/W} whenever it can, for every
/// token. Craterhoof Behemoth ({5}{G}{G}{G}) in hand and exactly {G}{G}{G} + {5} available: Predator and its two Spawn each
/// ask for {G/W}, the AI pays with its three Forests, and Craterhoof can no longer be cast.
#[test]
fn emiel_policy_spends_the_green_a_finisher_needs() {
    let mut g = tbl();
    perm(&mut g, P0, EMIEL);
    lands(&mut g, P0, "Forest", 3, false);
    lands(&mut g, P0, "Wastes", 5, false);
    let hoof = hand(&mut g, P0, &["Craterhoof Behemoth"])[0];
    let (cg, cp) = parts::cost_of(&g, P0, hoof);
    assert!(parts::can_pay_spell(&g, P0, hoof, cg, &cp, false), "before: Craterhoof is castable");
    let p = perm(&mut g, P0, PREDATOR);
    settle(&mut g);
    let paid = g.perm(p).plus + counters_on_tokens(&g, P0, "spawn");
    assert_eq!(paid, 3, "the AI paid {{G/W}} for the Predator and each Spawn (three Forests)");
    let (cg, cp) = parts::cost_of(&g, P0, hoof);
    assert!(
        !parts::can_pay_spell(&g, P0, hoof, cg, &cp, false),
        "after: the green is gone, Craterhoof is not castable"
    );
}

// ------------------------------------------------------------------ 5. Trostani
fn life(g: &Game) -> i32 {
    g.player(P0).life
}

/// Trostani gains life equal to the toughness of each creature entering: Watcher 1 + two Scions 1 each = 3; Predator 3 +
/// two Spawn (toughness 1) = 5; with Doubling Season the Watcher makes four Scions (5), the Predator four Spawn (7)
#[test]
fn trostani_gains_the_toughness_of_the_creature_and_of_each_token() {
    for (name, doubled, want) in [(WATCHER, false, 3), (PREDATOR, false, 5), (WATCHER, true, 5), (PREDATOR, true, 7)] {
        let mut g = tbl();
        perm(&mut g, P0, TROSTANI);
        if doubled {
            perm(&mut g, P0, "Doubling Season");
        }
        g.player_mut(P0).life = 20;
        perm(&mut g, P0, name);
        settle(&mut g);
        assert_eq!(life(&g) - 20, want, "{name} (Doubling Season: {doubled})");
    }
}

/// a blink with Emiel: the Predator leaves and re-enters, so Trostani gains 3 for it and 1 for each new Spawn (the old
/// Spawn stay): 5 more life; the Spawn tokens now number four
#[test]
fn trostani_gains_again_for_each_reentry() {
    let mut g = tbl();
    let emiel = perm(&mut g, P0, EMIEL);
    perm(&mut g, P0, TROSTANI);
    perm(&mut g, P0, PREDATOR);
    settle(&mut g);
    lands(&mut g, P0, "Wastes", 3, false);
    g.player_mut(P0).life = 20;
    assert!(blink(&mut g, emiel), "the {{3}} blink is paid and resolves");
    assert_eq!(tokens_of(&g, P0, "spawn").len(), 4, "two more Spawn");
    assert_eq!(life(&g) - 20, 5, "Predator 3 + two Spawn");
}

// ------------------------------------------------------------------ 6. Aura Shards
/// one trigger for each creature entering: the Watcher and its two Scions destroy three of the opponent's artifacts, our
/// own permanents are not touched (the AI aims only at its opponents')
#[test]
fn aura_shards_triggers_once_per_creature_entering() {
    let mut g = tbl();
    perm(&mut g, P0, "Aura Shards");
    let theirs: Vec<PermId> = TARGETS[..5]
        .iter()
        .map(|n| perm(&mut g, P1, n))
        .collect();
    let own = perm(&mut g, P0, "Sol Ring");
    perm(&mut g, P0, WATCHER);
    settle(&mut g);
    let gone = theirs.iter().filter(|&&m| !g.perm(m).on_bf).count();
    assert_eq!(gone, 3, "Watcher and two Scions: three triggers, three artifacts");
    assert!(g.perm(own).on_bf, "its own Doubling Season is safe");
}

/// with Doubling Season the Watcher makes four Scions: five creatures, five triggers (we have Doubling Season ourselves,
/// but the AI never targets its own permanents). With no opposing target, nothing of ours is destroyed.
#[test]
fn aura_shards_with_no_opposing_target_destroys_nothing_of_ours() {
    let mut g = tbl();
    perm(&mut g, P0, "Aura Shards");
    let ds = perm(&mut g, P0, "Doubling Season");
    let pl = perm(&mut g, P0, "Parallel Lives");
    let ring = perm(&mut g, P0, "Sol Ring");
    perm(&mut g, P0, WATCHER);
    settle(&mut g);
    for m in [ds, pl, ring] {
        assert!(g.perm(m).on_bf, "{} survives", g.perm(m).name);
    }
    assert_eq!(tokens_of(&g, P0, "scion").len(), 8, "both doublers: eight Scions");
}

/// five creatures entering destroy five artifacts when there are that many
#[test]
fn aura_shards_five_creatures_five_triggers() {
    let mut g = tbl();
    perm(&mut g, P0, "Aura Shards");
    perm(&mut g, P0, "Doubling Season");
    let theirs: Vec<PermId> = TARGETS
        .iter()
        .map(|n| perm(&mut g, P1, n))
        .collect();
    perm(&mut g, P0, WATCHER);
    settle(&mut g);
    let gone = theirs.iter().filter(|&&m| !g.perm(m).on_bf).count();
    assert_eq!(gone, 5, "the Watcher and four Scions");
}

/// An opposing Treasure is a counter on the player in this engine, not a permanent: the AI's Shards cannot hit it (a limit,
/// recorded in documents/engine-limits.md)
#[test]
fn aura_shards_cannot_hit_an_opposing_treasure() {
    let mut g = tbl();
    perm(&mut g, P0, "Aura Shards");
    g.player_mut(P1).treasures = 2;
    perm(&mut g, P0, WATCHER);
    settle(&mut g);
    assert_eq!(g.player(P1).treasures, 2, "the Treasures are untouched");
}

/// Practice mode asks for each trigger: three creatures entering, three questions (here the person says no to each)
#[test]
fn practice_mode_is_asked_for_each_aura_shards_trigger() {
    let mut g = tbl();
    perm(&mut g, P0, "Aura Shards");
    for n in &TARGETS[..4] {
        perm(&mut g, P1, n);
    }
    let h = seat(&mut g, P0, vec![by_text("Memnite"), by_text("Vault Skirge"), by_text("Porcelain"), cancel(), cancel()]);
    perm(&mut g, P0, WATCHER);
    settle(&mut g);
    let asked = h.asked().iter().filter(|r| r.prompt.contains("Aura Shards")).count();
    assert_eq!(asked, 3, "one question for the Watcher and one for each Scion");
    let left = TARGETS[..4].iter().filter(|n| has_perm(&g, P1, n)).count();
    assert_eq!(left, 1, "the person destroyed three of the four");
}

// ------------------------------------------------------------------ 9. Dionus (the ruling is JD's: this documents the engine)
/// "Whenever this creature becomes tapped during your turn, untap it and put a +1/+1 counter on it. This ability triggers
/// only once each turn" is keyed per Elf in the engine (`once_per_turn("dionus_{elf}")`), not per Dionus: blinking Dionus
/// with Emiel does not give the Elf a second untap. Whether the rules allow the reset is an open question for JD; this test
/// pins the current behaviour.
#[test]
fn blinking_dionus_does_not_give_an_elf_a_second_untap() {
    let mut g = tbl();
    let d = perm(&mut g, P0, DIONUS);
    let elf = perm(&mut g, P0, "Llanowar Elves");
    perm(&mut g, P0, EMIEL); // after the Elf: Emiel's {G/W} offer would otherwise tap the Elf itself
    settle(&mut g);
    // the Elf taps for mana: the first tap this turn untaps it and puts a counter on it
    assert!(parts::pay(&mut g, P0, 0, "G", false).unwrap());
    assert!(!g.perm(elf).tapped, "untapped by Dionus's trigger");
    assert_eq!(g.perm(elf).plus, 1);
    // blink Dionus (Emiel's {3}: exile it and return it, a new object)
    let c = g.perm(d).cd.unwrap();
    zones::leave(&mut g, d).unwrap();
    zones::enter(&mut g, P0, c, zones::Enter { sick: false, ..Default::default() }).unwrap();
    settle(&mut g);
    // tapped again: no second untap (the engine keys the once-a-turn limit by the Elf)
    g.perm_mut(elf).tapped = false;
    assert!(parts::pay(&mut g, P0, 0, "G", false).unwrap());
    assert!(g.perm(elf).tapped, "no second untap after the blink");
    assert_eq!(g.perm(elf).plus, 1, "and no second counter");
}

// ------------------------------------------------------------------ 10. Natural Order and Green Sun's Zenith
/// Genesis Hydra and Wildwood Scourge enter with X = 0 when put onto the battlefield and die as 0/0s. With a real creature
/// in the library, neither tutor chooses them: Natural Order and Green Sun's Zenith (X = 10) take Kozilek's Predator
#[test]
fn natural_order_and_gsz_take_a_real_creature_over_genesis_hydra_and_wildwood_scourge() {
    let (no, gsz) = {
        let g = tbl();
        (card(&g, "Natural Order"), card(&g, "Green Sun's Zenith"))
    };
    for (spell, x) in [(no, 0), (gsz, 10)] {
        let f = {
            let g = tbl();
            g.registry.get(spell).unwrap().resolve.unwrap()
        };
        let mut g = tbl();
        library(&mut g, P0, &["Genesis Hydra", "Wildwood Scourge", PREDATOR]);
        f(&mut g, P0, spell, &Ctx { x, ..Ctx::default() }).unwrap();
        settle(&mut g);
        assert!(has_perm(&g, P0, PREDATOR), "Predator came in");
        assert!(!has_perm(&g, P0, "Genesis Hydra") && !has_perm(&g, P0, "Wildwood Scourge"));
    }
}

#[allow(dead_code)]
fn _unused(_: &Game) -> Option<PermId> {
    let _ = RINGER;
    None
}
