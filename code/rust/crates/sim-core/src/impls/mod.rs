//! Hand-written card code, one file per Python module in `cards/impl/` (t1.py is `t1.rs`, and so on). Each module
//! has a `register` that fills in the `Registry` by card name, as Python's `@on(name, event)` decorators do at
//! import; the shared functions the engine calls by name are in `cardcode.rs`, which calls into these modules.
//!
//! The modules are ported deck by deck (M5: Tier 1 and Sauron, phase 6: the rest); a card whose code isn't ported
//! yet plays with its tags and compiled abilities alone, as the Python engine would without its hooks.

use crate::cards::CardDb;
use crate::hooks::Registry;

pub(crate) mod aimed;
pub mod alela;
pub mod aragorn; // --- aragorn (2026-11-06): Aragorn, the Uniter's four cast triggers
pub mod arzakon; // --- arzakon (2026-11-23): Arzakon, once the `arzakon` deck's commander (the card is in the retired `arzakon_retired` list)
pub mod bites;
pub mod blue_cards;
pub mod breach_line; // --- aragorn-ai (2026-11-06): the Underworld Breach line, restored for every deck
pub mod bulk_blue;
pub mod bulk_white;
pub mod card_models; // --- card models (JD's Partial cards, 10-30)
pub mod card_models2; // --- card models, part 2 (the pool's Partial cards, 10-31)
pub mod card_models3; // --- card models, part 3 (the pool's last Partial cards, 10-31)
pub mod cc_brago; // --- casual combos (brago)
pub mod cc_teysa; // --- casual combos (teysa)
pub mod cloud;
pub mod colourless; // --- E3a: the {C} pip, Eldrazi Temple, Shrine of the Forsaken Gods, Forsaken Monument
pub mod combos;
pub mod common;
pub mod discard_engine; // --- gix (2026-12-02): the discard engine's cards (the discard payoffs, cycling, Necropotence)
pub mod dockside; // --- arzakon (2026-11-23): Dockside Extortionist's enter trigger (legal in Cali; it left the Ur-Dragon list on 2026-12-12, and has been in the Korvold list since 2026-12-30)
pub mod doomsday;
pub mod draconic_visitor;
pub mod eldrazi_cast; // --- ulamog E2a (2026-12-12): Thought-Knot Seer, Oblivion Sower, Desolation Twin, Matter Reshaper, Ulamog the Ceaseless Hunger
pub mod eldrazi_core; // --- ulamog (2026-12-11): annihilator, the graveyard shuffle, Ulamog/Kozilek/Artisan cast triggers, Crusher, Darksteel
pub mod emiel_cards; // --- emiel (2026-12-07): Village Bell-Ringer's AI timing (the cards' enters triggers are compiled)
pub mod exigent_doom; // --- karn_reforged (2026-12-03): Emrakul, the Exigent Doom
pub mod faces; // split halves and adventure spells on the stack
pub mod fix_shared; // --- engine audit (2026-12-22): cards several of JD's decks share
pub mod fixes;
pub mod fullauto_fixes; // --- T3a (2026-12-11): Stroke of Genius's AI X, Ulamog's Dreadsire's ward
pub mod galadriel;
pub mod garland;
pub mod garland_cards;
pub mod garth; // --- garth (2026-11-04): Garth One-Eye
pub mod generic_paths; // --- generic-paths (2026-11-01): plays only a deleted hand AI offered
pub mod gix_backup; // --- gix (2026-12-02): Doom Whisperer's AI rule, Fell the Profane's land face
pub mod gix_outlets; // --- gix (2026-12-02): the discard outlets (Cryptbreaker's draw, Smuggler's Copter, Bog Witch, Bitter Triumph)
pub mod green_cards;
pub mod grim_servant; // --- marchesa (2026-11-27): Grim Servant's enter trigger
pub mod guiding_hydra; // --- trostani (2026-11-28): Guiding Hydra
pub mod gy_casters; // --- gycast (2026-12-13): Emet-Selch's discount, Lurrus, Noctis, Rona (engine/gycast.rs)
pub mod hall_echoes;
pub mod intervening_if; // --- PR4 (2026-12-06): the hooks with an intervening "if", probed on the no-response path (CR 603.4)
pub mod karn;
pub mod karn_cards;
pub mod karn_engines;
pub mod karn_gilded; // --- karn_gilded (2026-11-24): Karn, Gilded Guardian's enter trigger
pub mod karn_gilded_cards; // --- karn_gilded: the deck's other cards with no record
pub mod karn_gilded_selfdeck; // --- karn_gilded (2026-11-29): the self-deck backup win
pub mod kefka;
pub mod kr_bridge; // --- karn_reforged (2026-12-05): Planar Bridge
pub mod kr_model; // --- karn_reforged (2026-11-26): Wasteland and Umezawa's Jitte, modelled before the deck is registered
pub mod kr_weaponry; // --- karn_reforged (2026-11-29): Thran Weaponry, Galvanic Key and the Weaponry loop
pub mod krrik;
pub mod kuja;
pub mod kyodai; // --- thanos (2026-11-22): Kyodai, Soul of Kamigawa's enter trigger
pub mod lands;
pub mod legends;
pub mod library_out; // --- tymna_thrasios (2026-12-04): Fblthp and Doctor Doom as library-out outlets (scaffold)
pub mod lili_last_hope; // --- marchesa (2026-12-03): Liliana, the Last Hope
pub mod line_check;
pub mod madness; // --- gix (2026-12-03): madness, the general path (Kitchen Imp, Asylum Visitor, Dark Withering, Ichor Slick, Markov Baron)
pub mod marchesa;
pub mod mikaeus_cards; // --- mikaeus: Volrath's Stronghold, Dread Presence, Priest of Yawgmoth
pub mod mikaeus_recursion; // --- mikaeus: Recurring Nightmare, Feign Death
pub mod mikaeus_trisk; // --- Mikaeus + Triskelion in the combo catalogue (Sephiroth's loop 0, read for any deck)
pub mod mine;
pub mod model_gaps_a2; // --- model-gaps-a2: Lotho and the other cards the audit rated below Full
pub mod model_gaps_a4; // --- model-gaps-a4: five pool creatures' activated abilities
pub mod mycosynth_golem;
pub mod near_death; // --- tymna_thrasios: Near-Death Experience, Necropotence on the stack (scaffold)
pub mod newcards_b;
pub mod noncombat_damage; // --- vivi: the damage-to-a-player event and its sources
pub mod opp_discard; // --- gix (2026-12-03): Hypnotic Specter, Aclazotz // Temple of the Dead
pub mod partials;
pub mod power_artifact; // --- power-artifact (2026-11-29): Power Artifact as an Aura with a cast-time target
pub mod push_choice; // --- T-tgt (2a-5): the hooks that choose targets and modes as they go on the stack (CR 601.2c, 603.3c)
pub mod rules;
pub mod rules2;
pub mod self_mill; // --- marchesa (2026-12-02): Liliana the Repentant, Unmarked Grave, Dark Matter Manipulator
pub mod sephfs;
pub mod sephfs_cards;
pub mod sheoldred;
pub mod slotted;
pub mod smaug;
pub mod snapcaster; // --- Snapcaster Mage: flashback until end of turn (Arzakon deck)
pub mod sorin; // --- Sorin, Vengeful Bloodlord: lifelink on your turn, +2 and -X (Yoshimaru/Tymna deck)
pub mod split;
pub mod sweepers;
pub mod t0_anikthea;
pub mod t0_captain;
pub mod t0_giada;
pub mod t0_stella;
pub mod t0_zurgo;
pub mod t1;
pub mod t12_brago_meren; // --- Tiers 1/2 (brago-meren)
pub mod t12_isshin; // --- Tiers 1/2 (isshin)
pub mod t12_kaalia_sythis; // --- Tiers 1/2 (kaalia-sythis)
pub mod t12_lathril;
pub mod t12_lightpaws; // --- Tiers 1/2 (lightpaws)
pub mod t12_tatyova_teysa; // --- Tiers 1/2 (tatyova-teysa)
pub mod t12_windgrace; // --- Tiers 1/2 (windgrace)
pub mod t2;
pub mod t3;
pub mod t3_atraxa;
pub mod t3_aurelia;
pub mod t3_korvold;
pub mod t3_lines; // --- t3 lines
pub mod t3_marwyn;
pub mod t4;
pub mod t45_chulane_kinnan; // --- Tiers 4/5 (chulane-kinnan)
pub mod t45_edgar; // --- Tiers 4/5 (edgar)
pub mod t45_heliod_zur; // --- Tiers 4/5 (heliod-zur)
pub mod t45_krenko; // --- Tiers 4/5 (krenko)
pub mod t45_miirym; // --- Tiers 4/5 (miirym)
pub mod t45_prosper;
pub mod t45_urdragon; // --- Tiers 4/5 (urdragon)
pub mod t45_urdragon_combos;
pub mod t45_urza_yawgmoth; // --- Tiers 4/5 (urza-yawgmoth)
pub mod t45_winota; // --- Tiers 4/5 (winota)
pub mod t45_yuriko;
pub mod t5;
pub mod t6_blue;
pub mod t6_combos_extra;
pub mod t6_combos_godo;
pub mod t6_combos_scion; // --- scion
pub mod t6_combos_t6;
pub mod t6_copies;
pub mod t6_counters;
pub mod t6_dack;
pub mod t6_godo;
pub mod t6_green1;
pub mod t6_green2;
pub mod t6_keep;
pub mod t6_lands;
pub mod t6_legends1;
pub mod t6_legends1b;
pub mod t6_legends2;
pub mod t6_mana;
pub mod t6_pieces;
pub mod t6_plan_godo;
pub mod t6_plan_sisay;
pub mod t6_plans;
pub mod t6_redirects;
pub mod t6_scion; // --- scion
pub mod t6_stax;
pub mod t6_thanos; // --- thanos
pub mod thrax_spells; // --- thraximundar: Exhume, Cornered by Black Mages, Impulse, Phyrexian Metamorph
pub mod thraximundar; // --- marchesa (2026-12-01): Thraximundar, a commander for the thraximundar deck
pub mod threats;
pub mod titania;
pub mod topdeck;
pub mod triskaidekaphile; // --- tymna_thrasios: Triskaidekaphile (scaffold)
pub mod trostani_counters; // --- trostani (2026-11-27): counter cards, batch A
pub mod trostani_life; // --- trostani: life, populate and trigger cards, batch B
pub mod trostani_misc; // --- trostani: combat and AI cards, batch C
pub mod trostani_panther; // --- trostani (2026-11-28): Black Panther, Wakandan King
pub mod tymna_cards;
pub mod tymna_lines; // --- tymna_thrasios: the options-filter dispatcher of the four cards
pub mod tymna_partners;
pub mod urza_loop;
pub mod vivi_cards;
pub mod vivi_lands;
pub mod vivi_spells; // --- vivi: the Vivi Ornitier benchmark list's cards
pub mod vondam_elspeth; // --- yoshimaru: Syr Vondam, Sunstar Exemplar (and, with the emblem and the walker, Elspeth, Knight-Errant)
pub mod yoshimaru_cards; // --- yoshimaru (2026-11-15): cards of the Yoshimaru/Tymna deck, modelled before it is registered
pub mod yoshimaru_p6; // --- yoshimaru P6: Sunpearl Kirin
pub mod yoshimaru_p7; // --- yoshimaru (P7a): the Wandering Emperor's shared effects, Takenuma, Eiganjo's person path
pub mod yshtola;
pub mod zur; // --- urdragon-combos: the Ur-Dragon deck's three infinite combos in the catalogue

/// every module's card code, registered in Python's import order (cardimpl.load: common, t1, t2, t3, t4, t5, combos,
/// topdeck, fixes, lands, partials, rules, rules2, mine, marchesa, zur, galadriel, yshtola, alela, legends): a later module's slot
/// replaces an earlier one's for the same card and event, as a later `@on(name, event)` does in Python (partials' and
/// rules' Druid Class and Ezuri options replace t1's, rules2's Goblin Rabblemaster and Legion Warboss upkeeps replace
/// t1's ...)
pub fn registry(db: &CardDb) -> Result<Registry, String> {
    let mut r = Registry::new(db);
    common::register(&mut r, db)?;
    faces::register(&mut r, db)?;
    hall_echoes::register(&mut r, db)?;
    mycosynth_golem::register(&mut r, db)?;
    t1::register(&mut r, db)?;
    t2::register(&mut r, db)?;
    t3::register(&mut r, db)?;
    t4::register(&mut r, db)?;
    t5::register(&mut r, db)?;
    combos::register(&mut r, db)?;
    topdeck::register(&mut r, db)?;
    fixes::register(&mut r, db)?;
    fullauto_fixes::register(&mut r, db)?;
    lands::register(&mut r, db)?;
    partials::register(&mut r, db)?;
    rules::register(&mut r, db)?;
    rules2::register(&mut r, db)?;
    mine::register(&mut r, db)?;
    marchesa::register(&mut r, db)?;
    zur::register(&mut r, db)?;
    galadriel::register(&mut r, db)?;
    yshtola::register(&mut r, db)?;
    alela::register(&mut r, db)?;
    aragorn::register(&mut r, db)?;
    fix_shared::register(&mut r, db)?;
    legends::register(&mut r, db)?;
    kefka::register(&mut r, db)?;
    bites::register(&mut r, db)?;
    green_cards::register(&mut r, db)?;
    titania::register(&mut r, db)?;
    sheoldred::register(&mut r, db)?;
    krrik::register(&mut r, db)?;
    blue_cards::register(&mut r, db)?;
    cloud::register(&mut r, db)?;
    sweepers::register(&mut r, db)?;
    slotted::register(&mut r, db)?;
    bulk_blue::register(&mut r, db)?;
    bulk_white::register(&mut r, db)?;
    t0_zurgo::register(&mut r, db)?;
    t0_stella::register(&mut r, db)?;
    t0_captain::register(&mut r, db)?;
    t0_giada::register(&mut r, db)?;
    t0_anikthea::register(&mut r, db)?;
    threats::register(&mut r, db)?;
    tymna_cards::register(&mut r, db)?;
    newcards_b::register(&mut r, db)?;
    kuja::register(&mut r, db)?;
    garland::register(&mut r, db)?;
    garland_cards::register(&mut r, db)?;
    garland_cards::register_more(&mut r, db)?;
    karn_cards::register(&mut r, db)?;
    emiel_cards::register(&mut r, db)?; // --- emiel (2026-12-07)
    sephfs_cards::register(&mut r, db)?;
    sephfs::register(&mut r, db)?;
    t6_counters::register(&mut r, db)?;
    t6_copies::register(&mut r, db)?;
    t6_green1::register(&mut r, db)?;
    t6_mana::register(&mut r, db)?;
    t6_redirects::register(&mut r, db)?;
    t6_legends1b::register(&mut r, db)?;
    t6_legends2::register(&mut r, db)?;
    t6_dack::register(&mut r, db)?;
    t6_lands::register(&mut r, db)?;
    t6_godo::register(&mut r, db)?;
    t6_green2::register(&mut r, db)?;
    t6_stax::register(&mut r, db)?;
    t6_legends1::register(&mut r, db)?;
    t6_blue::register(&mut r, db)?;
    doomsday::register(&mut r, db)?;
    smaug::register(&mut r, db)?;
    karn::register(&mut r, db)?;
    karn_engines::register(&mut r, db)?;
    t3_atraxa::register(&mut r, db)?;
    t3_aurelia::register(&mut r, db)?;
    t3_korvold::register(&mut r, db)?;
    t3_marwyn::register(&mut r, db)?;
    t45_yuriko::register(&mut r, db)?;
    t45_krenko::register(&mut r, db)?; // --- Tiers 4/5 (krenko)
    t45_prosper::register(&mut r, db)?; // --- Tiers 4/5 (prosper)
    t45_chulane_kinnan::register(&mut r, db)?; // --- Tiers 4/5 (chulane-kinnan)
    t45_winota::register(&mut r, db)?; // --- Tiers 4/5 (winota)
    t45_heliod_zur::register(&mut r, db)?; // --- Tiers 4/5 (heliod-zur)
    t45_urza_yawgmoth::register(&mut r, db)?; // --- Tiers 4/5 (urza-yawgmoth)
    t45_edgar::register(&mut r, db)?; // --- Tiers 4/5 (edgar)
    t45_urdragon::register(&mut r, db)?; // --- Tiers 4/5 (urdragon)
    t6_scion::register(&mut r, db)?; // --- scion: Prismari's storm
    t6_thanos::register(&mut r, db)?; // --- thanos: the power-up
    t12_isshin::register(&mut r, db)?; // --- Tiers 1/2 (isshin)
    t12_lathril::register(&mut r, db)?; // --- Tiers 1/2 (lathril)
    t12_lightpaws::register(&mut r, db)?; // --- Tiers 1/2 (lightpaws)
    t12_windgrace::register(&mut r, db)?; // --- Tiers 1/2 (windgrace)
    t12_tatyova_teysa::register(&mut r, db)?; // --- Tiers 1/2 (tatyova-teysa)
    t12_kaalia_sythis::register(&mut r, db)?; // --- Tiers 1/2 (kaalia-sythis)
    t12_brago_meren::register(&mut r, db)?; // --- Tiers 1/2 (brago-meren)
    t45_miirym::register(&mut r, db)?; // --- Tiers 4/5 (miirym)
    t3_lines::register(&mut r, db)?; // --- t3 lines
    card_models::register(&mut r, db)?; // --- card models
    card_models2::register(&mut r, db)?; // --- card models, part 2
    card_models3::register(&mut r, db)?; // --- card models, part 3
    generic_paths::register(&mut r, db)?; // --- generic-paths
    garth::register(&mut r, db)?; // --- garth
    model_gaps_a2::register(&mut r, db)?; // --- model-gaps-a2
    model_gaps_a4::register(&mut r, db)?; // --- model-gaps-a4
    yoshimaru_cards::register(&mut r, db)?; // --- yoshimaru
    yoshimaru_p6::register(&mut r, db)?; // --- yoshimaru P6
    sorin::register(&mut r, db)?; // --- yoshimaru: Sorin, Vengeful Bloodlord
    vondam_elspeth::register(&mut r, db)?; // --- yoshimaru: Syr Vondam, Sunstar Exemplar
    yoshimaru_p7::register(&mut r, db)?; // --- yoshimaru (P7a): Takenuma's channel
    kyodai::register(&mut r, db)?; // --- thanos: Kyodai's enter trigger
    arzakon::register(&mut r, db)?; // --- arzakon: Arzakon
    dockside::register(&mut r, db)?; // --- arzakon: Dockside Extortionist
    snapcaster::register(&mut r, db)?; // --- arzakon: Snapcaster Mage
    gy_casters::register(&mut r, db)?; // --- gycast: Emet-Selch's cost reduction, Lurrus, Noctis, Rona
    karn_gilded::register(&mut r, db)?; // --- karn_gilded: Karn, Gilded Guardian
    karn_gilded_cards::register(&mut r, db)?; // --- karn_gilded: the deck's other cards
    karn_gilded_selfdeck::register(&mut r, db)?; // --- karn_gilded: Demonic Consultation, Tainted Pact
    kr_model::register(&mut r, db)?; // --- karn_reforged: Wasteland, Umezawa's Jitte
    kr_weaponry::register(&mut r, db)?; // --- karn_reforged: Thran Weaponry
    kr_bridge::register(&mut r, db)?; // --- karn_reforged: Planar Bridge
    grim_servant::register(&mut r, db)?; // --- marchesa: Grim Servant
    thraximundar::register(&mut r, db)?; // --- marchesa: Thraximundar
    self_mill::register(&mut r, db)?; // --- marchesa: Liliana the Repentant, Unmarked Grave, Dark Matter Manipulator
    lili_last_hope::register(&mut r, db)?; // --- marchesa: Liliana, the Last Hope
    exigent_doom::register(&mut r, db)?; // --- karn_reforged: Emrakul, the Exigent Doom
    eldrazi_core::register(&mut r, db)?; // --- ulamog: annihilator, the graveyard shuffle, the cast triggers, Crusher
    eldrazi_cast::register(&mut r, db)?; // --- ulamog E2a: before push_choice::register, which marks Thought-Knot Seer's hooks
    trostani_counters::register(&mut r, db)?; // --- trostani: batch A
    trostani_life::register(&mut r, db)?; // --- trostani: batch B
    trostani_misc::register(&mut r, db)?; // --- trostani: batch C
    trostani_panther::register(&mut r, db)?; // --- trostani: Black Panther
    guiding_hydra::register(&mut r, db)?; // --- trostani: Guiding Hydra
    discard_engine::register(&mut r, db)?; // --- gix: the discard payoffs, cycling, Necropotence
    gix_outlets::register(&mut r, db)?; // --- gix: Cryptbreaker, Smuggler's Copter, Bog Witch
    madness::register(&mut r, db)?; // --- gix: Dark Withering, Asylum Visitor
    opp_discard::register(&mut r, db)?; // --- gix: Hypnotic Specter, Aclazotz
    gix_backup::register(&mut r, db)?; // --- gix: Doom Whisperer, Fell the Profane
    library_out::register(&mut r, db)?; // --- tymna_thrasios: Fblthp, Doctor Doom (scaffold)
    near_death::register(&mut r, db)?; // --- tymna_thrasios: Near-Death Experience (scaffold)
    triskaidekaphile::register(&mut r, db)?; // --- tymna_thrasios: Triskaidekaphile (scaffold)
    mikaeus_cards::register(&mut r, db)?; // --- mikaeus: Volrath's Stronghold, Dread Presence
    mikaeus_recursion::register(&mut r, db)?; // --- mikaeus: Recurring Nightmare, Feign Death
    thrax_spells::register(&mut r, db)?; // --- thraximundar: Exhume, Cornered by Black Mages, Impulse, Phyrexian Metamorph
    colourless::register(&mut r, db)?; // --- E3a: Forsaken Monument
    vivi_cards::register(&mut r, db)?; // --- vivi: the Vivi Ornitier benchmark list's cards
    intervening_if::register(&mut r, db)?; // --- PR4: last, so every hook it marks exists
    push_choice::register(&mut r, db)?; // --- T-tgt: after every hook it marks exists
    Ok(r)
}
