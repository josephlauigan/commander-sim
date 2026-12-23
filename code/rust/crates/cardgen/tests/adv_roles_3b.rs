//! Independent PR 3b review using verbatim classifier fields from the supplied 2026-12-11 Oracle catalog.
use cardgen::knowledge::Index;
use cardgen::roles::{self, Assignment, RoleMap, RouteReason};
use std::sync::OnceLock;

const ORACLE: &str = include_str!("fixtures/adv_roles_3b_oracle.json");
const NEW_RULES: &[&str] = &[
    "extra-land",
    "mana-double",
    "mana-double-fixing",
    "x-land",
    "dual-land",
    "chosen-colour-land",
    "bounce-land",
    "token-double",
    "counter-double",
];

fn fixture() -> &'static (Index, RoleMap) {
    static FIXTURE: OnceLock<(Index, RoleMap)> = OnceLock::new();
    FIXTURE.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("adv-roles-3b-{}", std::process::id()));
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
    for r in required {
        assert!(a.roles.iter().any(|have| have == r), "{name}: missing {r}; actual={a:?}");
    }
    for r in forbidden {
        assert!(!a.roles.iter().any(|have| have == r), "{name}: unexpected {r}; actual={a:?}");
    }
}

#[test]
fn arboreal_grazer_and_patron_of_the_moon_tapped_hand_lands_are_ramp() {
    for name in [
        "Arboreal Grazer",
        "Patron of the Moon",
        "Worldsoul's Rage",
        "Bonny Pall, Clearcutter",
        "Walking Atlas",
        "Terrain Generator",
    ] {
        check(name, &["ramp"], &[]);
        assert_eq!(assigned(name).evidence["ramp"].rule, "extra-land", "{name}");
    }
}

#[test]
fn storm_cauldron_symmetric_and_journey_of_discovery_multiple_extra_lands_are_ramp() {
    for name in ["Storm Cauldron", "Rites of Flourishing", "Aesi, Tyrant of Gyre Strait", "Journey of Discovery"] {
        check(name, &["ramp"], &[]);
    }
}

#[test]
fn growth_spiral_and_explore_cantrips_are_ramp_without_draw_c19() {
    for name in ["Growth Spiral", "Explore"] {
        check(name, &["ramp"], &["draw"]);
        assert!(!assigned(name).needs_llm, "{name}: {:?}", assigned(name));
    }
}

#[test]
fn crucible_courser_mining_and_creature_or_land_cheats_are_not_extra_land_ramp() {
    for name in [
        "Crucible of Worlds",
        "Courser of Kruphix",
        "Aggressive Mining",
        "Territorial Dispute",
        "Worms of the Earth",
        "Tempting Wurm",
    ] {
        check(name, &[], &["ramp"]);
    }
    // 2026-12-22 standard: a creature-or-land (or permanent) card put into play is cheat and ramp.
    for name in ["Show and Tell", "Braids, Conjurer Adept"] {
        check(name, &["cheat", "ramp"], &[]);
    }
}

#[test]
fn mana_flare_dictate_and_kinnan_repeat_mana_without_fixing() {
    for name in [
        "Mana Flare",
        "Dictate of Karametra",
        "Kinnan, Bonder Prodigy",
        "Mana Reflection",
        "Nyxbloom Ancient",
        "Gauntlet of Power",
        "Extraplanar Lens",
    ] {
        check(name, &["ramp"], &["fixing"]);
    }
    for name in ["Mana Reflection", "Nyxbloom Ancient"] {
        assert!(!assigned(name).needs_llm, "{name}: {:?}", assigned(name));
    }
}

#[test]
fn dawns_reflection_and_market_festival_any_combination_auras_also_fix() {
    for name in ["Dawn's Reflection", "Market Festival"] {
        check(name, &["ramp", "fixing"], &[]);
        assert_eq!(assigned(name).evidence["fixing"].rule, "mana-double-fixing");
    }
    check("Utopia Sprawl", &["ramp"], &["fixing"]);
}

#[test]
fn damping_sphere_spell_stutter_and_rune_snag_taxes_do_not_add_mana() {
    for name in ["Damping Sphere", "Spell Stutter", "Rune Snag"] {
        check(name, &[], &["ramp", "fixing"]);
    }
}

#[test]
fn gaeas_cradle_coffers_and_nykthos_scaling_mana_are_ramp() {
    for name in ["Gaea's Cradle", "Cabal Coffers", "Nykthos, Shrine to Nyx", "City of Shadows", "Cloudpost"] {
        check(name, &["ramp"], &["fixing"]);
        assert_eq!(assigned(name).evidence["ramp"].rule, "x-land", "{name}");
    }
}

#[test]
fn crystal_quarry_and_cascading_cataracts_filters_are_fixing_only_c7() {
    for name in ["Crystal Quarry", "Cascading Cataracts", "Calciform Pools"] {
        check(name, &["fixing"], &["ramp"]);
    }
    for name in ["Fountain of Cho", "Mage-Ring Network"] {
        check(name, &[], &["ramp"]);
    }
}

#[test]
fn barkchannel_and_riverglide_pathways_count_both_land_faces() {
    for name in ["Barkchannel Pathway // Tidechannel Pathway", "Riverglide Pathway // Lavaglide Pathway"] {
        check(name, &["fixing"], &["ramp"]);
        assert_eq!(assigned(name).evidence["fixing"].rule, "dual-land");
        assert!(!assigned(name).needs_llm, "{name}: {:?}", assigned(name));
    }
}

#[test]
fn blazemire_floodfarm_and_nimbus_maze_conditional_taps_still_fix_convention_6() {
    for name in ["Blazemire Verge", "Floodfarm Verge", "Nimbus Maze"] {
        check(name, &["fixing"], &["ramp"]);
        assert_eq!(assigned(name).evidence["fixing"].rule, "dual-land");
    }
}

#[test]
fn revitalizing_repast_and_agadeems_awakening_land_backs_add_no_roles() {
    for name in ["Revitalizing Repast // Old-Growth Grove", "Agadeem's Awakening // Agadeem, the Undercrypt"] {
        check(name, &[], &["fixing", "ramp"]);
    }
}

#[test]
fn coral_atoll_one_coloured_and_one_colourless_mana_is_not_dual_land_fixing() {
    check("Coral Atoll", &[], &["fixing"]);
}

#[test]
fn shimmerdrift_sunken_citadel_and_chosen_plus_coloured_gates_fix_jd_ruling() {
    check("Shimmerdrift Vale", &["fixing"], &["ramp"]);
    check("Sunken Citadel", &["fixing", "ramp"], &[]);
    for name in ["Black Dragon Gate", "Thriving Heath"] {
        check(name, &["fixing"], &["ramp"]);
    }
}

#[test]
fn meteor_crater_conditional_chosen_colour_land_fixes_jd_ruling_and_convention_6() {
    // "Choose a color of a permanent you control. Add one mana of that color."
    check("Meteor Crater", &["fixing"], &["ramp"]);
}

#[test]
fn simic_and_azorius_bounce_lands_ramp_and_fix_but_colourless_ones_do_not_fix() {
    for name in ["Simic Growth Chamber", "Azorius Chancery"] {
        check(name, &["ramp", "fixing"], &[]);
        assert_eq!(assigned(name).evidence["ramp"].rule, "bounce-land");
    }
    for name in ["Guildless Commons", "Arid Archway"] {
        check(name, &["ramp"], &["fixing"]);
        assert_ne!(assigned(name).evidence["ramp"].rule, "extra-land");
    }
}

#[test]
fn doubling_season_and_primal_vigor_each_keep_both_replacement_roles() {
    for name in ["Doubling Season", "Primal Vigor"] {
        check(name, &["tokens", "counters"], &[]);
    }
}

#[test]
fn divine_visitation_chatterfang_and_creature_replacers_are_tokens() {
    for name in [
        "Parallel Lives",
        "Divine Visitation",
        "Chatterfang, Squirrel General",
        "Ojer Taq, Deepest Foundation // Temple of Civilization",
        "Stridehangar Automaton",
        "Mirrormind Crown",
        "Queen Allenal of Ruadach",
        "Jinnie Fay, Jetmir's Second",
        "Draconic Visitor",
        "Fisher's Talent",
    ] {
        check(name, &["tokens"], &[]);
    }
    for name in ["Parallel Lives", "Divine Visitation", "Draconic Visitor"] {
        assert!(!assigned(name).needs_llm, "{name}: {:?}", assigned(name));
    }
}

#[test]
fn peregrin_tippy_toe_case_donatello_and_worldwalker_extra_artifacts_are_not_token_doublers() {
    for name in [
        "Peregrin Took",
        "Tippy-Toe, Terrific Partner",
        "Case of the Pilfered Proof",
        "Donatello, the Brains",
        "Worldwalker Helm",
        "Xorn",
    ] {
        // Some have independent token-making abilities; only the replacement evidence is forbidden.
        assert!(assigned(name).evidence.values().all(|e| e.rule != "token-double"), "{name}");
    }
}

#[test]
fn halving_season_and_dockbreacher_do_not_gain_tokens_for_opponent_replacements_c12() {
    for name in ["Halving Season", "Dockbreacher"] {
        check(name, &[], &["tokens", "ramp", "fixing"]);
    }
}

#[test]
fn branch_evolution_mbenga_vorinclex_and_loading_zone_counter_doublers() {
    for name in ["Branching Evolution", "Dr. Joseph M'Benga", "Vorinclex, Monstrous Raider", "Loading Zone"] {
        check(name, &["counters"], &[]);
    }
    assert!(assigned("Lt. Cmdr. Geordi La Forge").evidence.values().all(|e| e.rule != "counter-double"));
}

#[test]
fn seedborn_muse_voltaic_key_twiddle_and_arbor_elf_untappers_are_not_ramp() {
    for name in ["Seedborn Muse", "Voltaic Key", "Twiddle", "Arbor Elf"] {
        check(name, &[], &["ramp"]);
    }
}

#[test]
fn removed_colourless_patches_preserve_every_pre_3b_role() {
    // Final role sets before patch removal, including Azor's retained lifegain removal.
    for (name, before) in [
        ("Baldur's Gate", &["fixing", "ramp"][..]),
        ("City of Shadows", &["ramp"][..]),
        ("Cloudpost", &["ramp"][..]),
        ("Extraplanar Lens", &["ramp"][..]),
        ("Gauntlet of Power", &["ramp"][..]),
        ("Matzalantli, the Great Door // The Core", &["selection", "fixing", "ramp"][..]),
        ("Mirrormind Crown", &["copy", "tokens"][..]),
        ("Nykthos, Shrine to Nyx", &["ramp"][..]),
        ("Starfleet Academy", &["ramp"][..]),
        ("Stridehangar Automaton", &["anthem", "tokens"][..]),
        ("Three Tree City", &["ramp"][..]),
        ("Urza's Workshop", &["ramp"][..]),
        ("Azor's Gateway // Sanctum of the Sun", &["draw", "fixing", "ramp"][..]),
    ] {
        check(name, before, &[]);
    }
    let (index, _) = fixture();
    let patched = roles::generate(
        index,
        "[[patch]]\nname=\"Azor's Gateway // Sanctum of the Sun\"\nremove=['lifegain']\nnote='Retained 3b patch'\n",
    )
    .unwrap();
    let card = &index.cards[index.lookup("Azor's Gateway // Sanctum of the Sun")[0] as usize];
    let a = &patched[&card.raw.oracle_id];
    assert!(!a.roles.iter().any(|r| r == "lifegain"));
    for role in ["draw", "fixing", "ramp"] {
        assert!(a.roles.iter().any(|r| r == role), "{a:?}");
    }
}

#[test]
fn broken_bond_extra_land_does_not_steal_gold_primary_removal() {
    check("Broken Bond", &["removal", "ramp"], &[]);
    assert_eq!(assigned("Broken Bond").primary, "removal");
}

#[test]
fn urban_evolution_and_lessons_from_life_extra_land_preserves_gold_primary_draw() {
    let mut wrong = Vec::new();
    for name in ["Urban Evolution", "Lessons from Life"] {
        check(name, &["draw", "ramp"], &[]);
        if assigned(name).primary != "draw" {
            wrong.push((name, assigned(name).primary.as_str()));
        }
    }
    assert!(wrong.is_empty(), "gold primary must be draw, actual={wrong:?}");
}

#[test]
fn zimone_and_dina_overflow_is_routed_and_keeps_its_main_activated_roles() {
    check("Zimone and Dina", &["sac-outlet", "drain", "draw", "ramp"], &[]);
    assert!(assigned("Zimone and Dina").route.contains(&RouteReason::Overflow));
}

#[test]
fn all_new_rule_evidence_is_non_certain_and_routing_is_consistent() {
    let (_, map) = fixture();
    let mut seen = std::collections::BTreeSet::new();
    for (id, a) in map.iter() {
        assert_eq!(a.primary, a.roles.first().cloned().unwrap_or_default(), "{id}");
        assert_eq!(a.needs_llm, !a.route.is_empty(), "{id}");
        assert!(a.roles.len() <= 4, "{id}");
        assert!(!a.route.contains(&RouteReason::RegexError), "{id}: {a:?}");
        for e in a.evidence.values().filter(|e| NEW_RULES.contains(&e.rule.as_str())) {
            assert!(!e.certain, "{id}: {e:?}");
            seen.insert(e.rule.as_str());
        }
    }
    assert_eq!(seen, NEW_RULES.iter().copied().collect());
}

#[test]
fn fixture_rule_generation_is_byte_deterministic() {
    let (index, before) = fixture();
    let again = roles::generate(index, "").unwrap();
    assert_eq!(roles::bytes(before).unwrap(), roles::bytes(&again).unwrap());
}
