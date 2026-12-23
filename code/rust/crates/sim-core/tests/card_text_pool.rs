//! Additional cEDH/pool coverage witnesses. All text comes from the committed Scryfall cache.
use sim_core::engine::{cast, mana, stack, values};
use sim_core::ids::PlayerId;
use sim_core::state::{Ctx, Game};
use sim_core::testkit::*;
use std::sync::OnceLock;

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);

fn game() -> Game {
    let mut g = table(&["arzakon", "kraum-tymna-blue-breach-midrange"]);
    let mut settings = (*g.settings).clone();
    settings.profile = sim_core::settings::Profile::Loose;
    g.settings = std::sync::Arc::new(settings);
    g
}
fn text(name: &str) -> &'static str {
    static C: OnceLock<serde_json::Value> = OnceLock::new();
    C.get_or_init(|| {
        serde_json::from_str(&std::fs::read_to_string(data_dir().join("scryfall_cache.json")).unwrap()).unwrap()
    })[name.to_lowercase()]["oracle_text"]
        .as_str()
        .unwrap()
}
fn resolve(g: &mut Game, name: &str) {
    let c = hand(g, P, &[name])[0];
    cast::cast_card(g, P, c, "hand", Ctx::default()).unwrap();
    stack::settle_stack(g).unwrap();
}
macro_rules! open {
    ($test:ident, $reason:literal, $body:expr) => {
        #[test]
        #[ignore = $reason]
        fn $test() {
            $body
        }
    };
}

fn sacrifice_for_two(name: &str) {
    assert!(text(name).contains("Sacrifice this land: Add"));
    let mut g = game();
    let l = lands(&mut g, P, name, 1, false)[0];
    assert!(mana::pay(&mut g, P, 2, "", false).unwrap(), "two mana are available via sacrifice");
    assert!(!g.player(P).lands.contains(&l), "making two requires sacrificing {name}");
}
open!(
    crystal_vein_sacrifices,
    "card-text: Crystal Vein makes two without sacrifice, open",
    sacrifice_for_two("Crystal Vein")
);
open!(
    ruins_of_trokair_sacrifices,
    "card-text: Ruins of Trokair makes two without sacrifice, open",
    sacrifice_for_two("Ruins of Trokair")
);

open!(remote_farm_depletes, "card-text: Remote Farm never depletes, open", {
    assert!(text("Remote Farm").contains("two depletion counters"));
    let mut g = game();
    let c = hand(&mut g, P, &["Remote Farm"])[0];
    sim_core::engine::turn::play_land_card(&mut g, P, c, "hand").unwrap();
    let l = *g.player(P).lands.last().expect("Remote Farm entered");
    for _ in 0..2 {
        g.perm_mut(l).tapped = false;
        assert!(mana::pay(&mut g, P, 2, "", false).unwrap());
    }
    assert!(!g.player(P).lands.contains(&l), "the last depletion counter sacrifices Remote Farm");
});

open!(nimbus_maze_conditions, "card-text: Nimbus Maze ignores its basic type conditions, open", {
    assert!(text("Nimbus Maze").contains("Activate only if you control an Island"));
    let mut g = game();
    lands(&mut g, P, "Nimbus Maze", 1, false);
    assert!(!mana::can_pay(&g, P, 0, "W", false), "no Island enables white mana");
    assert!(!mana::can_pay(&g, P, 0, "U", false), "no Plains enables blue mana");
});

open!(skycloud_expanse_input, "card-text: Skycloud Expanse ignores its generic input, open", {
    assert!(text("Skycloud Expanse").contains("{1}, {T}: Add {W}{U}"));
    let mut g = game();
    lands(&mut g, P, "Skycloud Expanse", 1, false);
    assert!(!mana::can_pay(&g, P, 2, "", false), "a filter cannot pay its own input");
});

open!(
    cabal_stronghold_plain_mana,
    "card-text: Cabal Stronghold has black in place of its plain colourless ability, open",
    {
        assert!(text("Cabal Stronghold").contains("{T}: Add {C}"));
        let mut g = game();
        lands(&mut g, P, "Cabal Stronghold", 1, false);
        assert!(!mana::can_pay(&g, P, 0, "B", false), "no three mana or basic Swamps for the black ability");
    }
);

open!(dispel_rejects_sorceries, "card-text: Dispel accepts sorceries, open", {
    assert!(text("Dispel").contains("target instant spell"));
    let g = game();
    assert!(!stack::counter_ok(&g, card(&g, "Dispel"), card(&g, "Demonic Tutor")));
});

open!(storm_kiln_power, "card-text: Storm-Kiln Artist lacks its artifact power bonus, open", {
    assert!(text("Storm-Kiln Artist").contains("+1/+0 for each artifact"));
    let mut g = game();
    let artist = perm(&mut g, P, "Storm-Kiln Artist");
    perm(&mut g, P, "Sol Ring");
    g.player_mut(P).treasures = 2;
    assert_eq!(values::epow(&g, artist), 5, "base two plus the three artifacts");
});

open!(extinguish_spares_enchantment_creatures, "card-text: Extinguish All Hope kills enchantment creatures, open", {
    assert!(text("Extinguish All Hope").contains("nonenchantment creatures"));
    let mut g = game();
    let keep = perm(&mut g, Q, "Courser of Kruphix");
    resolve(&mut g, "Extinguish All Hope");
    assert!(g.perm(keep).on_bf);
});

open!(winds_of_rath_spares_enchanted, "card-text: Winds of Rath kills enchanted creatures, open", {
    assert!(text("Winds of Rath").contains("creatures that aren't enchanted"));
    let mut g = game();
    let keep = perm(&mut g, Q, "Serra Angel");
    let aura = perm(&mut g, Q, "Rancor");
    g.perm_mut(aura).attached = Some(keep);
    resolve(&mut g, "Winds of Rath");
    assert!(g.perm(keep).on_bf);
});

open!(brilliant_restoration_returns_enchantments, "card-text: Brilliant Restoration only returns artifacts, open", {
    assert!(text("Brilliant Restoration").contains("artifact and enchantment cards"));
    let mut g = game();
    let c = take(&mut g, P, "Rhystic Study");
    g.player_mut(P).gy.push(c);
    resolve(&mut g, "Brilliant Restoration");
    assert!(g.player(P).perms.iter().any(|&m| g.perm(m).name == "Rhystic Study"));
});

open!(vraskas_fall_poison, "card-text: Vraska's Fall omits poison, open", {
    assert!(text("Vraska's Fall").contains("gets a poison counter"));
    let mut g = game();
    token(&mut g, Q, 2);
    resolve(&mut g, "Vraska's Fall");
    assert_eq!(g.player(Q).poison, 1);
});

open!(harvest_season_battlefield, "card-text: Harvest Season puts one land in hand, open", {
    assert!(text("Harvest Season").contains("onto the battlefield tapped"));
    let mut g = game();
    for _ in 0..2 {
        let m = token(&mut g, P, 1);
        g.perm_mut(m).tapped = true;
    }
    let forest = card(&g, "Forest");
    g.player_mut(P).library = vec![forest; 5];
    resolve(&mut g, "Harvest Season");
    assert_eq!(g.player(P).lands.len(), 2);
    assert!(g.player(P).lands.iter().all(|&m| g.perm(m).tapped));
});
