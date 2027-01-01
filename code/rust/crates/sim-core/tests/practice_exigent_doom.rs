//! Practice mode: Emrakul, the Exigent Doom's "{3}, Exile this card from your hand: Target land gains '{T}: Add {C}{C}'
//! until this card is cast from exile" is an activated ability of a card in the hand: a person is offered it at instant
//! speed whenever they hold {3} (`alt::hand_alts`), asked for the land before anything is paid, and the exiled card is
//! then castable from exile (zone `warp`, listed by the page). `practice_ability_probe` skips "Exile this card from your
//! hand" costs, so this is its own check (the pattern of the Reassembling Skeleton test there).

use sim_core::human::script::ScriptHuman;
use sim_core::human::{alt, human, legal};
use sim_core::ids::PlayerId;
use sim_core::state::{Game, Step};
use sim_core::testkit::*;
use std::sync::Arc;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const EM: &str = "Emrakul, the Exigent Doom";

fn seat() -> (Game, sim_core::ids::CardId) {
    let mut g: Game = table(&["jin_gitaxias_retired", "seph"]);
    g.player_mut(P0).hand.clear();
    lands(&mut g, P0, "Wastes", 3, false);
    let c = hand(&mut g, P0, &[EM])[0];
    g.humans.add(P0, Arc::new(ScriptHuman::new(vec![])));
    (g, c)
}

#[test]
fn exigent_doom_hand_ability_offered_to_person_at_instant_speed() {
    let (mut g, c) = seat();
    // on an opponent's turn, in combat: a creature card could not be cast, but the activated ability can be used
    g.active = Some(P1);
    g.step = Step::Combat;
    assert!(alt::hand_alts(&mut g, P0, c).unwrap().is_empty(), "no mana in the pool yet: {{3}} first");
    g.player_mut(P0).pool.add('C', 3);
    let alts = alt::hand_alts(&mut g, P0, c).unwrap();
    let labels: Vec<String> = alts.into_iter().map(|a| a.0).collect();
    assert_eq!(labels.len(), 1, "{labels:?}");
    assert!(labels[0].starts_with(EM) && labels[0].contains("exile this card"), "{labels:?}");
    // the page's menu for the card knows it has a hand hook
    assert!(alt::hand_hook(&g, c));
    // and in the person's own main phase too
    g.active = Some(P0);
    g.step = Step::Main1;
    assert_eq!(alt::hand_alts(&mut g, P0, c).unwrap().len(), 1);
    let _ = human::abilities_of;
}

#[test]
fn exigent_doom_listed_for_cast_from_exile() {
    let (mut g, c) = seat();
    g.active = Some(P0);
    g.step = Step::Main1;
    let land = g.player(P0).lands[0];
    g.player_mut(P0).hand.retain(|&x| x != c);
    let id = g.player_mut(P0).exile.add(c, None);
    sim_core::impls::exigent_doom::grant_resolves(&mut g, P0, id, land).unwrap();
    // what the page lists (view.rs `exile_playable`: zone `warp`) and what the cast checks
    assert!(sim_core::impls::generic_paths::warped_in_exile(&g, P0).contains(&c));
    g.player_mut(P0).pool.add('C', 10);
    assert_eq!(legal::check_cast_warp(&g, P0, c), None, "main phase, ten mana");
    // a creature at sorcery speed: on the opponent's turn it is not castable
    g.active = Some(P1);
    assert!(legal::check_cast_warp(&g, P0, c).is_some());
}
