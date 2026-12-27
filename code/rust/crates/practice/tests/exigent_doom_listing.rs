//! The page lists Emrakul, the Exigent Doom among the exiled cards the person may cast (zone `warp`) once its exile ability
//! has resolved, in a main phase with an empty stack; with no UI change (view.rs `exile_playable` reads
//! `generic_paths::warped_in_exile`).

use practice::view::seam::exile_playable;
use sim_core::ids::PlayerId;
use sim_core::state::Step;
use sim_core::testkit::*;

const P0: PlayerId = PlayerId(0);

#[test]
fn a_flagged_emrakul_is_listed_with_zone_warp_in_a_main_phase_only() {
    let mut g = table(&["jin_gitaxias_retired", "seph"]);
    g.player_mut(P0).hand.clear();
    let land = lands(&mut g, P0, "Wastes", 2, false)[0];
    let c = take(&mut g, P0, "Emrakul, the Exigent Doom");
    let id = g.player_mut(P0).exile.add(c, None);
    g.active = Some(P0);
    g.step = Step::Main1;
    let names = |g: &sim_core::state::Game| -> Vec<(String, String)> {
        exile_playable(g, P0)
            .as_array()
            .unwrap()
            .iter()
            .map(|x| (x["name"].as_str().unwrap().to_string(), x["zone"].as_str().unwrap_or("").to_string()))
            .collect()
    };
    assert!(names(&g).is_empty(), "exiled without the permission: not listed");
    sim_core::impls::exigent_doom::grant_resolves(&mut g, P0, id, land).unwrap();
    assert_eq!(names(&g), vec![("Emrakul, the Exigent Doom".to_string(), "warp".to_string())]);
    g.step = Step::Combat;
    assert!(names(&g).is_empty(), "a creature card: not at instant speed");
}
