//! Independent PR 3c review against verbatim classifier fields from the supplied 2026-12-11 Oracle catalog.
use cardgen::knowledge::Index;
use cardgen::roles::{self, Assignment, RoleMap, RouteReason};
use std::sync::OnceLock;

const ORACLE: &str = include_str!("fixtures/adv_roles_3c_oracle.json");
const NEW_RULES: &[&str] = &[
    "bite",
    "targeted-damage",
    "multi-target",
    "minus-counters",
    "reveal-discard",
    "hand-exile",
    "graveyard-exile",
    "landwalk-grant",
    "double-strike-grant",
    "impulse",
    "mass-sacrifice",
];

fn fixture() -> &'static (Index, RoleMap) {
    static FIXTURE: OnceLock<(Index, RoleMap)> = OnceLock::new();
    FIXTURE.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("adv-roles-3c-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("oracle.json");
        std::fs::write(&path, ORACLE).unwrap();
        let index = Index::load(&path).unwrap();
        let map = roles::generate(&index, "").unwrap();
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir).unwrap();
        (index, map)
    })
}

fn assigned(name: &str) -> &'static Assignment {
    let (index, map) = fixture();
    let hits = index.lookup(name);
    assert_eq!(hits.len(), 1, "fixture lookup: {name}");
    &map[&index.cards[hits[0] as usize].raw.oracle_id]
}

fn check(name: &str, required: &[&str], forbidden: &[&str]) {
    let a = assigned(name);
    for role in required {
        assert!(a.roles.iter().any(|r| r == role), "{name}: missing {role}; actual={a:?}");
    }
    for role in forbidden {
        assert!(!a.roles.iter().any(|r| r == role), "{name}: unexpected {role}; actual={a:?}");
    }
}

#[test]
fn abyssal_hunter_moonlight_hunt_and_cosmic_hunger_bites_are_removal_convention_8() {
    for name in ["Abyssal Hunter", "Moonlight Hunt", "Cosmic Hunger", "Tandem Takedown"] {
        check(name, &["removal"], &[]);
        assert_eq!(assigned(name).evidence["removal"].rule, "bite", "{name}");
    }
}

#[test]
fn gravitic_punch_and_commando_raid_player_only_or_combat_damage_is_not_removal_convention_8() {
    for name in ["Gravitic Punch", "Commando Raid", "Backlash"] {
        check(name, &[], &["removal"]);
    }
    check("Alpha Brawl", &["wipe"], &["removal"]);
}

#[test]
fn crackle_fall_of_the_titans_and_chainsaw_optional_damage_is_removal_c14() {
    for name in ["Crackle with Power", "Fall of the Titans", "Chainsaw", "Shower of Coals"] {
        check(name, &["removal"], &["wipe"]);
        assert_eq!(assigned(name).evidence["removal"].rule, "targeted-damage", "{name}");
    }
}

#[test]
fn angel_of_salvation_and_boltwave_prevention_or_players_only_is_not_removal_convention_8() {
    for name in ["Angel of Salvation", "Embolden", "Boltwave", "Sizzle"] {
        check(name, &[], &["removal"]);
    }
}

#[test]
fn consign_elderspell_and_angel_of_serenity_multiple_targets_are_removal_convention_8() {
    for name in ["Consign to Dust", "The Elderspell", "Angel of Serenity", "Aurelia's Vindicator"] {
        check(name, &["removal"], &["wipe"]);
        assert_eq!(assigned(name).evidence["removal"].rule, "multi-target", "{name}");
    }
}

#[test]
fn brago_displace_and_chaos_mutation_are_not_multi_target_removal_per_3c_ruling() {
    for name in ["Brago, King Eternal", "Displace", "Eerie Interlude", "Ghostly Flicker"] {
        check(name, &["blink"], &["removal"]);
    }
    check("Chaos Mutation", &[], &["removal"]);
    check("Decompose", &["gy-hate"], &["removal"]);
}

#[test]
fn skinrender_blight_rot_and_ifnir_deadlands_minus_counters_are_removal_per_3c_ruling() {
    for name in ["Skinrender", "Blight Rot", "Ifnir Deadlands", "Torment of Venom"] {
        check(name, &["removal"], &["counters"]);
        assert_eq!(assigned(name).evidence["removal"].rule, "minus-counters", "{name}");
    }
}

#[test]
fn baleful_ammit_plague_belcher_and_channeler_own_minus_counters_are_costs_convention_2() {
    for name in ["Baleful Ammit", "Plague Belcher", "Channeler Initiate", "Ornery Kudu"] {
        check(name, &[], &["removal", "counters"]);
    }
    check("Channeler Initiate", &["ramp", "fixing"], &[]);
    check("Plague Belcher", &["drain"], &[]);
}

#[test]
fn castigate_skullcap_snail_and_cabal_therapy_disrupt_opponents_hand_per_3c_ruling() {
    for name in ["Castigate", "Skullcap Snail", "Cabal Therapy", "Amnesia", "Yarok's Fenlurker"] {
        check(name, &["discard"], &[]);
    }
    assert_eq!(assigned("Castigate").evidence["discard"].rule, "hand-exile");
    assert_eq!(assigned("Cabal Therapy").evidence["discard"].rule, "reveal-discard");
}

#[test]
fn cathartic_reunion_peek_and_minamos_meddling_are_not_opponent_discard_per_3c_ruling() {
    for name in ["Cathartic Reunion", "Thrill of Possibility", "Peek", "Gitaxian Probe", "Minamo's Meddling"] {
        check(name, &[], &["discard"]);
    }
    check("Minamo's Meddling", &["counter"], &[]);
}

#[test]
fn leyline_surgical_hearse_and_crypt_incursion_exile_other_graveyards_per_3c_ruling() {
    for name in ["Leyline of the Void", "Surgical Extraction", "Unlicensed Hearse", "Crypt Incursion"] {
        check(name, &["gy-hate"], &["removal"]);
        assert_eq!(assigned(name).evidence["gy-hate"].rule, "graveyard-exile", "{name}");
    }
}

#[test]
fn treasure_cruise_dig_and_ox_own_graveyard_costs_are_not_hate_convention_2() {
    for name in ["Treasure Cruise", "Dig Through Time", "Ox of Agonas", "Demilich"] {
        check(name, &[], &["gy-hate"]);
    }
}

#[test]
fn nighthaze_boots_and_duelists_heritage_grant_evasion_convention_1() {
    for name in ["Nighthaze", "Trailblazer's Boots", "Duelist's Heritage", "Veteran Cathar", "Manifold Mouse"] {
        check(name, &["evasion"], &[]);
    }
    check("Nighthaze", &[], &["draw"]);
}

#[test]
fn giant_slug_river_boa_quagmire_and_erhnam_do_not_grant_our_evasion_convention_1() {
    for name in ["Giant Slug", "River Boa", "Quagmire", "Undertow", "Erhnam Djinn", "Scourge Wolf"] {
        check(name, &[], &["evasion"]);
    }
}

#[test]
fn jeskas_will_bard_class_and_march_multi_card_impulse_are_draw_convention_3() {
    for name in ["Jeska's Will", "Bard Class", "March of Reckless Joy", "Zenith Festival"] {
        check(name, &["draw"], &[]);
        assert_eq!(assigned(name).evidence["draw"].rule, "impulse", "{name}");
    }
}

#[test]
fn outpost_siege_and_chandra_repeat_one_card_impulse_is_draw_convention_3() {
    for name in ["Outpost Siege", "Chandra, Pyromaster", "The Flux"] {
        check(name, &["draw"], &[]);
    }
}

#[test]
fn abbot_bloodbraid_ragavan_and_brainstealer_are_not_draw_per_3c_ruling() {
    for name in ["Abbot of Keral Keep", "Bloodbraid Elf", "Ragavan, Nimble Pilferer", "Brainstealer Dragon"] {
        check(name, &[], &["draw"]);
    }
    assert!(assigned("Bloodbraid Elf").route.contains(&RouteReason::NoRole));
}

#[test]
fn all_is_dust_tragic_arrogance_and_fraying_omnipotence_mass_sacrifice_is_wipe_c14_analogy() {
    for name in ["All Is Dust", "Tragic Arrogance", "Fraying Omnipotence", "Rakdos the Defiler"] {
        check(name, &["wipe"], &["removal"]);
        assert_eq!(assigned(name).evidence["wipe"].rule, "mass-sacrifice", "{name}");
    }
}

#[test]
fn night_incarnate_nausea_and_cower_in_fear_mass_minus_is_wipe_c14_analogy() {
    for name in ["Night Incarnate", "Nausea", "Cower in Fear", "Golgari Charm"] {
        check(name, &["wipe"], &[]);
    }
}

#[test]
fn diabolic_edict_and_lilianas_triumph_keep_real_edict_removal_convention_8() {
    for name in ["Diabolic Edict", "Liliana's Triumph", "Chainer's Edict", "Vona's Hunger"] {
        check(name, &["removal"], &[]);
    }
    check("Vona's Hunger", &["wipe"], &[]);
}

#[test]
fn path_and_solkanar_added_removal_respects_four_role_cap() {
    assert_eq!(assigned("Path to the World Tree").roles, ["fixing", "draw", "removal", "tokens"]);
    assert_eq!(assigned("Sol'Kanar the Tainted").roles, ["draw", "drain", "removal", "blink"]);
    for name in ["Path to the World Tree", "Sol'Kanar the Tainted"] {
        assert!(assigned(name).route.contains(&RouteReason::Overflow));
    }
}

#[test]
fn every_new_rule_is_exercised_and_its_evidence_is_non_certain() {
    let (_, map) = fixture();
    for rule in NEW_RULES {
        let evidence: Vec<_> = map.values().flat_map(|a| a.evidence.values()).filter(|e| e.rule == *rule).collect();
        assert!(!evidence.is_empty(), "unexercised rule: {rule}");
        assert!(evidence.iter().all(|e| !e.certain), "certain evidence from {rule}");
    }
    assert!(map.values().all(|a| !a.route.contains(&RouteReason::RegexError)));
}

#[test]
fn oracle_fixture_rule_generation_is_byte_deterministic() {
    let (index, first) = fixture();
    let second = roles::generate(index, "").unwrap();
    assert_eq!(serde_json::to_vec(first).unwrap(), serde_json::to_vec(&second).unwrap());
}

#[test]
#[ignore = "BUG: choose up to X loses the repeating trigger context and removes real impulse draw"]
fn riku_modal_repeatable_impulse_keeps_draw_convention_3() {
    check("Riku of Many Paths", &["draw", "counters", "tokens"], &[]);
    assert_eq!(assigned("Riku of Many Paths").primary, "draw");
}

#[test]
#[ignore = "BUG: removing opponent impulse also leaves Gix without its real repeatable draw role"]
fn gix_real_repeatable_draw_survives_opponent_impulse_removal_convention_3() {
    check("Gix, Yawgmoth Praetor", &["draw"], &[]);
    assert!(!assigned("Gix, Yawgmoth Praetor").route.contains(&RouteReason::NoRole));
}

#[test]
#[ignore = "BUG: one-card impulse filter ignores for-each-target multiplicity and wrongly routes NoRole"]
fn soulfire_eruption_exiles_one_card_per_target_for_net_draw_convention_3() {
    check("Soulfire Eruption", &["draw"], &[]);
    assert!(!assigned("Soulfire Eruption").route.contains(&RouteReason::NoRole));
}

#[test]
#[ignore = "BUG: one-card impulse filter ignores for-each-vote multiplicity"]
fn fateful_tempest_exiles_one_card_per_vote_for_net_draw_convention_3() {
    check("Fateful Tempest", &["draw"], &[]);
}

#[test]
#[ignore = "BUG: double-strike-grant misses attacks alone and loses the trigger subject"]
fn rafiq_and_seifer_attack_alone_grant_other_creatures_double_strike_convention_1() {
    for name in ["Rafiq of the Many", "Seifer Almasy"] {
        check(name, &["evasion"], &[]);
    }
}

#[test]
#[ignore = "BUG: double-strike-grant is re-matched after the triggering creature is stripped"]
fn reyav_attack_trigger_grants_another_creature_double_strike_convention_1() {
    check("Reyav, Master Smith", &["evasion"], &[]);
}

#[test]
#[ignore = "BUG: double-strike-grant loses the target across linked sentences"]
fn violent_urge_linked_sentences_retain_target_context_convention_1() {
    check("Violent Urge", &["evasion"], &[]);
}

#[test]
#[ignore = "BUG: bite does not read to the creature an opponent controls after target choice"]
fn beastie_beatdown_bites_the_previously_targeted_opposing_creature_convention_8() {
    check("Beastie Beatdown", &["removal"], &[]);
}

#[test]
#[ignore = "BUG: bite and targeted-damage both miss power-based damage to each of up to X targets"]
fn batroc_damage_equal_to_power_hits_each_of_up_to_x_targets_c14() {
    check("Batroc the Leaper", &["removal"], &[]);
}

#[test]
#[ignore = "BUG: graveyard-exile accepts up to two and X but not two target cards"]
fn deadeye_tracker_exiles_two_target_cards_from_opponents_graveyard_per_3c_ruling() {
    check("Deadeye Tracker", &["gy-hate"], &[]);
}

#[test]
#[ignore = "BUG: graveyard-exile same-name search support is limited to the Surgical Extraction template"]
fn cranial_extraction_same_name_search_exiles_opponents_graveyard_per_3c_ruling() {
    for name in ["Cranial Extraction", "Slaughter Games", "Reap Intellect"] {
        check(name, &["gy-hate"], &[]);
    }
}

#[test]
#[ignore = "BUG: hand-exile omits exile them after revealing and choosing cards"]
fn reap_intellect_reveal_choose_and_exile_them_is_discard_per_3c_ruling() {
    check("Reap Intellect", &["discard"], &[]);
}

#[test]
#[ignore = "BUG: hand-exile misses explicit graveyard-or-hand choices and conditional exile"]
fn memory_leak_and_severance_priest_reveal_choose_exile_is_discard_per_3c_ruling() {
    for name in ["Memory Leak", "Severance Priest"] {
        check(name, &["discard"], &[]);
    }
}
