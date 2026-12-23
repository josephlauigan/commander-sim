//! Every call of `cast_card`: where a card that is then not cast (the AI would die, or a choice is called off) ends up,
//! and why nothing is paid for it. A new caller fails here until it says which it is; a card an effect holds, or one
//! still to be paid for, is cast with `engine::cast::cast_held` instead, which asks before anything moves.

use std::collections::BTreeSet;
use std::path::Path;

/// An AI play: `act::perform` tries the whole play before anything is paid. From a hand, graveyard or command zone, where
/// `cast_card` itself leaves a refused card
const PLAY: &[&str] = &[
    "ai/pool.rs dispute plain_cast reanimate",
    "engine/gycast.rs ai_cast ai_cast_gyp",
    "human/confluence.rs cast_with",
    "impls/alela.rs emry_go malice_go",
    "impls/blue_cards.rs warp_go",
    "impls/breach_line.rs breach_line line_led",
    "impls/bulk_blue.rs west_go",
    "impls/bulk_white.rs fate_go",
    "impls/card_models3.rs cornucopia_cast",
    "impls/common.rs adventure_go",
    "impls/galadriel.rs genesis_go",
    "impls/garland.rs unsummon_go",
    "impls/generic_paths.rs will_go",
    "impls/green_cards.rs hypothesis_go lifestream_cast_foretold plot_free spider_go",
    "impls/kefka.rs disintegrate_go embrace_go grab_go mayhem_go omens_go stargaze_go twinned_go voidborn_warp",
    "impls/marchesa.rs thief_go",
    "impls/mine.rs breach_escape muldrotha_go",
    "impls/partials.rs conduit_go miracle_go",
    "impls/self_mill.rs unmarked_go",
    "impls/sheoldred.rs pact_plan warp_go",
    "impls/t0_anikthea.rs demon_go rhetoric_go",
    "impls/t0_giada.rs sephara_go",
    "impls/t0_stella.rs experiment_go mastery_go plot_free promise_go radical_go revelation_go swine_go",
    "impls/t1.rs ward_go",
    "impls/t12_brago_meren.rs pay_and_cast",
    "impls/t12_tatyova_teysa.rs footsteps_go",
    "impls/t12_windgrace.rs emblem_retrace_go retrace_go",
    "impls/t3_korvold.rs edict_go flare_go",
    "impls/t3_marwyn.rs kick_go",
    "impls/t45_edgar.rs damn_go",
    "impls/t45_heliod_zur.rs haliya_warp intervention_go",
    "impls/t45_prosper.rs ardent_warp",
    "impls/t45_urdragon.rs rivaz_go",
    "impls/t45_urza_yawgmoth.rs entomb_go",
    "impls/t45_yuriko.rs agadeem_go mastery_go",
    "impls/t6_blue.rs silas_cast",
    "impls/t6_combos_extra.rs escape",
    "impls/t6_combos_scion.rs escape",
    "impls/t6_copies.rs mockingbird_go photo_go",
    "impls/t6_dack.rs stalker_warp",
    "impls/t6_lands.rs smash_go",
    "impls/threats.rs comet_go torment_go",
    "impls/tymna_cards.rs twilight_go",
    "impls/vivi_cards.rs blaze_go invent_go invert_go twisted_go",
    "impls/vivi_spells.rs cave_go harmonize_go ride_go",
    "impls/yshtola.rs x_drain_go",
];

/// Asks (`will_cast`, `kills_caster`) before the card moves or anything is paid
const ASKS: &[&str] = &[
    "ai/act.rs face",
    "ai/act.rs crackle", // (its only cost is its mana, tried by `perform`)
    "ai/brain.rs cast_removal cast_wipe do_cast_with",
    "engine/cast.rs cast_card cast_held will_cast flashback_grant",
    "impls/generic_paths.rs warped_from_exile",
    "impls/legends.rs cascade discover",
    "impls/mine.rs citadel_cast",
    "impls/partials.rs cast_mode insight_go mardu_go protege_cascade rabble_play snoop_go",
    "impls/t12_kaalia_sythis.rs valg_go",
    "impls/t3_aurelia.rs sunforger_go",
    "impls/t4.rs scepter_go",
    "impls/t45_urdragon.rs cube_attack",
    "impls/t6_counters.rs tibalt_after",
];

/// The effect has already put the card where a card not cast stays: exile, the hand it was drawn or held in, or a copy
const STAYS: &[&str] = &[
    "engine/cast.rs resolve_inner", // Rishkar's Expertise: from the hand
    "impls/bulk_blue.rs west_resolve",
    "impls/cc_brago.rs get_agent",
    "impls/garth.rs cast_copy_at",
    "impls/legends.rs suspend_upkeep",
    "impls/mine.rs triad_upkeep", // (hands it back to exile itself)
    "impls/partials.rs gix_go",
    "impls/t45_prosper.rs etali_attack ignite_resolve",
    "impls/vivi_spells.rs oath_played", // a copy of the game
];

/// A person's path: a person is never refused, only called off before anything is paid
const PERSON: &[&str] = &[
    "human/cards.rs embrace_person",
    "human/gaps_c.rs gix",
    "human/gix.rs madness_cast",
    "human/human.rs cast_inner",
    "human/urdragon.rs dualcaster_flash",
];

fn calls(dir: &Path, root: &Path, out: &mut BTreeSet<String>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let path = e.unwrap().path();
        if path.is_dir() {
            calls(&path, root, out);
        } else if path.extension().is_some_and(|x| x == "rs") {
            let file = path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
            let mut current = String::new();
            for line in std::fs::read_to_string(&path).unwrap().lines() {
                let code = line.split("//").next().unwrap();
                let head = code.strip_prefix("pub ").or_else(|| code.strip_prefix("pub(crate) ")).unwrap_or(code);
                if let Some(rest) = head.strip_prefix("fn ") {
                    current = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
                }
                let called = code.match_indices("cast_card(").any(|(i, _)| {
                    !code[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_') && !code[..i].ends_with("fn ")
                });
                if called {
                    out.insert(format!("{file} {current}"));
                }
            }
        }
    }
}

#[test]
fn every_caller_of_cast_card_says_where_a_card_not_cast_ends_up() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = BTreeSet::new();
    calls(&root, &root, &mut found);
    let mut listed = BTreeSet::new();
    for row in [PLAY, ASKS, STAYS, PERSON].into_iter().flatten() {
        let mut words = row.split(' ');
        let file = words.next().unwrap();
        for f in words {
            assert!(listed.insert(format!("{file} {f}")), "listed twice: {file} {f}");
        }
    }
    let new: Vec<&String> = found.difference(&listed).collect();
    let gone: Vec<&String> = listed.difference(&found).collect();
    assert!(new.is_empty(), "NEW CALLER of cast_card (use cast::cast_held, or say which row it is): {new:?}");
    assert!(gone.is_empty(), "NO LONGER FOUND: {gone:?}");
}
