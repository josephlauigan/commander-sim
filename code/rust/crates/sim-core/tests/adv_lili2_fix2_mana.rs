//! Emrakul's granted {T}: Add {C}{C} beside the land's own ability: the rider, the zero-mana own ability, Damping Sphere and
//! a person's count of a land listed twice (fixes R1-R4 of the final review).
mod play_common;
use play_common::*;
use sim_core::engine::{mana, stack};
use sim_core::human::mana as hm;
use sim_core::ids::CardId;
use sim_core::impls::exigent_doom as ed;
use sim_core::state::{DataKey, Val};
use sim_core::testkit::parts;
use std::sync::Arc;

const EM: &str = "Emrakul, the Exigent Doom";

fn board() -> Game {
    table(&["jin_gitaxias_retired", "sheoldred", "gix"])
}

/// the land gets Emrakul's grant, as the ability's resolution gives it
fn grant(g: &mut Game, p: PlayerId, land: PermId) {
    let c = take(g, p, EM);
    let id = g.player_mut(p).exile.add(c, None);
    ed::grant_resolves(g, p, id, land).unwrap();
}

fn person(g: &mut Game, p: PlayerId) {
    g.humans.add(
        p,
        Arc::new(ScriptHuman::from_fn(|r| {
            if r.kind == "priority" { Answer::Action(json!({"do":"pass"})) } else { Answer::Pick(0) }
        })),
    );
}

#[test]
fn granted_cavern_pays_generic_without_the_riders_uncounterable() {
    let mut g = table(&["scion_dragons_retired", "sheoldred", "gix"]);
    let cavern = lands(&mut g, P0, "Cavern of Souls", 1, false)[0];
    g.perm_mut(cavern).data.set(DataKey::Ctype, Val::Str(sim_core::sym::intern("dragon")));
    grant(&mut g, P0, cavern);
    let dragon = card(&g, "Goldspan Dragon");
    // {2} from one land can only be the grant's {C}{C}: Cavern's own ability makes one mana
    assert!(parts::pay_spell(&mut g, P0, dragon, 2, "", false).unwrap());
    assert!(g.perm(cavern).tapped);
    assert!(!stack::mistrised(&g, dragon), "only Cavern's own coloured mana makes the spell uncounterable");
}

#[test]
fn ungranted_cavern_coloured_mana_still_makes_the_spell_uncounterable() {
    let mut g = table(&["scion_dragons_retired", "sheoldred", "gix"]);
    let cavern = lands(&mut g, P0, "Cavern of Souls", 1, false)[0];
    g.perm_mut(cavern).data.set(DataKey::Ctype, Val::Str(sim_core::sym::intern("dragon")));
    let dragon = card(&g, "Goldspan Dragon");
    assert!(parts::pay_spell(&mut g, P0, dragon, 0, "R", false).unwrap());
    assert!(stack::mistrised(&g, dragon));
}

#[test]
fn granted_mana_confluence_at_one_life_pays_colourless_only_and_costs_no_life() {
    let mut g = table(&["scion_dragons_retired", "sheoldred", "gix"]);
    let land = lands(&mut g, P0, "Mana Confluence", 1, false)[0];
    grant(&mut g, P0, land);
    g.player_mut(P0).life = 1;
    assert!(!mana::can_pay(&g, P0, 0, "G", false), "its own ability makes no mana at 1 life: no coloured pip");
    assert!(mana::can_pay(&g, P0, 0, "CC", false), "the grant still makes {{C}}{{C}}");
    assert!(parts::pay(&mut g, P0, 2, "", false).unwrap());
    assert_eq!(g.player(P0).life, 1, "the grant costs no life");
    assert!(g.player(P0).alive);
}

#[test]
fn granted_forest_under_damping_sphere_still_makes_g() {
    let mut g = board();
    let forest = lands(&mut g, P0, "Forest", 1, false)[0];
    grant(&mut g, P0, forest);
    perm(&mut g, P1, "Damping Sphere");
    assert!(mana::can_pay(&g, P0, 0, "G", false), "Sphere changes only a tap for two or more mana");
    assert!(parts::pay(&mut g, P0, 0, "G", false).unwrap());
    assert!(g.perm(forest).tapped);
}

#[test]
fn person_granted_karoo_counts_once_in_available_and_cannot_pay_four() {
    let mut g = board();
    let land = lands(&mut g, P0, "Azorius Chancery", 1, false)[0];
    grant(&mut g, P0, land);
    person(&mut g, P0);
    assert_eq!(hm::sources(&g, P0).iter().filter(|s| s.land == Some(0)).count(), 2, "two abilities listed");
    assert_eq!(hm::available(&g, P0), 2, "one land taps once");
    assert!(hm::can_tap_to_pay(&g, P0, 2, ""));
    assert!(!hm::can_tap_to_pay(&g, P0, 4, ""), "the printed pair and the grant are one tap");
}

/// a granted Forest pays {2} with the grant's {C}{C} alone, with no Void Mirror-visible coloured mana
fn mirror_table() -> (Game, PermId, CardId) {
    let mut g = board();
    g.active = Some(P0);
    let forest = lands(&mut g, P0, "Forest", 1, false)[0];
    grant(&mut g, P0, forest);
    perm(&mut g, P1, "Void Mirror");
    let c = hand(&mut g, P0, &["Sol Ring"])[0];
    (g, forest, c)
}

fn countered(g: &Game, c: CardId) -> bool {
    g.player(P0).gy.contains(&c)
}

#[test]
fn spell_paid_only_with_the_grants_colourless_mana_is_seen_as_colourless_by_void_mirror() {
    let (mut g, forest, c) = mirror_table();
    // {2} from one land can only be the grant's {C}{C}: Forest's own ability makes one mana
    assert!(parts::pay_spell(&mut g, P0, c, 2, "", false).unwrap());
    assert!(g.perm(forest).tapped);
    assert!(!g.mana_colored, "the grant's {{C}}{{C}} is not coloured mana, though the land makes coloured mana itself");
    let _ = sim_core::engine::cast::cast_card(&mut g, P0, c, "hand", sim_core::state::Ctx::default()).unwrap();
    assert!(countered(&g, c), "Void Mirror counters a spell cast with no coloured mana");
}

#[test]
fn control_granted_forest_paying_g_is_coloured_and_not_countered() {
    let (mut g, forest, c) = mirror_table();
    assert!(parts::pay_spell(&mut g, P0, c, 0, "G", false).unwrap());
    assert!(g.perm(forest).tapped);
    assert!(g.mana_colored, "the Forest's own {{G}} is coloured mana");
    let _ = sim_core::engine::cast::cast_card(&mut g, P0, c, "hand", sim_core::state::Ctx::default()).unwrap();
    assert!(!countered(&g, c), "coloured mana was spent: Void Mirror does not counter");
}

#[test]
#[ignore = "BUG: LX-D05a"]
fn granted_lotus_field_pays_a_colourless_pip_with_the_grant() {
    let mut g = table(&["scion_dragons_retired", "sheoldred", "gix"]); // a coloured deck: Lotus Field makes {R}{R}{R}, not {C}{C}{C}
    let lotus = lands(&mut g, P0, "Lotus Field", 1, false)[0];
    assert!(!mana::can_pay(&g, P0, 0, "C", false), "ungranted: three coloured mana, no {{C}}");
    grant(&mut g, P0, lotus);
    // the rules: the land has both abilities, and the granted {T}: Add {C}{C} pays {C}
    assert!(mana::can_pay(&g, P0, 0, "C", false), "the grant's {{C}} pays a {{C}} pip");
}

#[test]
#[ignore = "BUG: LX-D05a"]
fn granted_forest_under_damping_sphere_pays_a_colourless_pip_with_the_grant() {
    let mut g = board();
    let forest = lands(&mut g, P0, "Forest", 1, false)[0];
    grant(&mut g, P0, forest);
    perm(&mut g, P1, "Damping Sphere");
    // the rules: Damping Sphere turns the grant's {C}{C} into a single {C}; that {C} pays a {C} pip
    assert!(mana::can_pay(&g, P0, 0, "C", false), "the grant's single {{C}} pays a {{C}} pip");
}
