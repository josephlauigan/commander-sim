//! Independent adversarial positions for eef5c4a2. Assertions follow Oracle, not observed output.
mod play_common;
use play_common::*;
use sim_core::ai::{act, brain};
use sim_core::engine::{cast::cast_card, removal, stack::flush_triggers, zones};
use sim_core::hooks::{Action, Opt};
use sim_core::settings::Profile;
use sim_core::state::{Ctx, Step};
use std::sync::{Arc, Mutex};

const PRAYER: &str = "Prayer of Binding";
const KIRIN: &str = "Sunpearl Kirin";
const NIV: &str = "Niv-Mizzet, Parun";
const UGIN: &str = "Ugin, the Ineffable";

fn position() -> Game {
    let mut g = table(&["trostani_retired", "seph", "seph"]);
    let mut settings = (*g.settings).clone();
    settings.profile = Profile::Loose;
    g.settings = Arc::new(settings);
    g.step = Step::Main1;
    g.active = Some(P0);
    g
}

fn mana(g: &mut Game) {
    lands(g, P0, "Plains", 4, false);
}

fn removal_option(g: &mut Game, name: &str) -> Option<Opt> {
    brain::main_options(g, P0, false)
        .unwrap()
        .into_iter()
        .find(|o| matches!(o.act, Some(Action::Removal { card: c, .. }) if c == card(g, name)))
}

fn person(g: &mut Game, word: &'static str) -> Arc<Mutex<Vec<String>>> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let copy = seen.clone();
    let h = Arc::new(ScriptHuman::from_fn(move |r| {
        if r.kind == "priority" {
            return Answer::Action(json!({"do": "pass"}));
        }
        copy.lock().unwrap().extend(r.choices.iter().map(ToString::to_string));
        r.choices.iter().position(|s| s.contains(word)).map_or(Answer::Decline, Answer::Pick)
    }));
    g.humans.add(P0, h);
    seen
}

#[test]
fn paid_removal_path_exiles_exactly_one_of_two_and_returns_only_that_card() {
    for name in [PRAYER, "Oblivion Ring", "Cast Out"] {
        let mut g = position();
        mana(&mut g);
        let a = perm(&mut g, P1, NIV);
        let b = perm(&mut g, P2, "Archangel of Thune");
        hand(&mut g, P0, &[name]);
        let life = g.player(P0).life;
        let o = removal_option(&mut g, name).expect("worthy removal offered");
        assert!(act::perform(&mut g, P0, o.act.as_ref().unwrap()).unwrap());
        flush_triggers(&mut g).unwrap();
        assert_eq!([a, b].iter().filter(|&&m| !g.perm(m).on_bf).count(), 1, "{name}: no generic double exile");
        assert_eq!(g.player(P0).life - life, if name == PRAYER { 2 } else { 0 });
        let ring = perms_named(&g, P0, name)[0];
        zones::bounce(&mut g, ring).unwrap();
        assert!(has_perm(&g, P1, NIV) && has_perm(&g, P2, "Archangel of Thune"));
    }
}

#[test]
fn land_phased_hexproof_and_protection_targets_are_rejected() {
    for mode in ["land", "phased", "hexproof", "pro_W"] {
        let mut g = position();
        mana(&mut g);
        let target = if mode == "land" { lands(&mut g, P1, "Plains", 1, false)[0] } else { perm(&mut g, P1, NIV) };
        match mode {
            "phased" => g.perm_mut(target).phased = true,
            "hexproof" | "pro_W" => g.perm_mut(target).eot_kw.push(mode.into()),
            _ => (),
        }
        hand(&mut g, P0, &[PRAYER]);
        assert!(removal_option(&mut g, PRAYER).is_none(), "{mode}: no wasted AI cast");
        let life = g.player(P0).life;
        perm(&mut g, P0, PRAYER);
        assert!(g.perm(target).on_bf, "{mode}");
        assert_eq!(g.player(P0).life - life, 2, "zero targets still gains life");
    }
}

#[test]
fn token_exile_never_creates_a_return_link() {
    let mut g = position();
    let t = token(&mut g, P1, 8);
    let pr = perm(&mut g, P0, PRAYER);
    assert!(!g.perm(t).on_bf);
    assert!(g.player(P1).exile.is_empty());
    zones::die(&mut g, pr, "destroy").unwrap();
    assert!(g.player(P1).perms.is_empty());
    perm(&mut g, P0, KIRIN);
    assert!(g.player(P1).perms.is_empty());
}

#[test]
fn commander_only_target_goes_to_command_zone_and_is_not_linked() {
    let mut g = position();
    mana(&mut g);
    let name = g.db.get(g.player(P1).cmd).name.to_string();
    let cmd = perm(&mut g, P1, &name);
    hand(&mut g, P0, &[PRAYER]);
    let o = removal_option(&mut g, PRAYER).expect("commander is a legal nonland target");
    assert!(act::perform(&mut g, P0, o.act.as_ref().unwrap()).unwrap());
    assert!(!g.perm(cmd).on_bf);
    assert!(g.player(P1).cmd_in_zone);
    assert!(g.player(P1).exile.is_empty());
    let pr = perms_named(&g, P0, PRAYER)[0];
    perm(&mut g, P0, KIRIN);
    assert!(!g.perm(pr).on_bf, "no held commander: Kirin may return the empty Prayer");
    assert!(g.player(P1).cmd_in_zone);
}

#[test]
fn returns_reset_creature_counters_and_planeswalker_loyalty() {
    for name in [NIV, UGIN] {
        let mut g = position();
        let target = perm(&mut g, P1, name);
        g.perm_mut(target).plus = 7;
        if name == UGIN {
            g.perm_mut(target).loyalty = Some(1);
        }
        let pr = perm(&mut g, P0, PRAYER);
        zones::die(&mut g, pr, "destroy").unwrap();
        let back = perms_named(&g, P1, name)[0];
        assert_ne!(target, back);
        assert_eq!(g.perm(back).plus, 0);
        if name == UGIN {
            assert_eq!(g.perm(back).loyalty, Some(4));
        }
    }
}

#[test]
fn eliminated_owner_does_not_get_a_permanent_back() {
    let mut g = position();
    perm(&mut g, P1, NIV);
    let pr = perm(&mut g, P0, PRAYER);
    g.player_mut(P1).alive = false;
    zones::die(&mut g, pr, "destroy").unwrap();
    assert!(!has_perm(&g, P1, NIV));
}

#[test]
fn prayer_gives_one_gain_event_and_is_not_a_creature_etb() {
    let mut g = position();
    perm(&mut g, P0, "Trostani, Selesnya's Voice");
    perm(&mut g, P0, "Doubling Season");
    perm(&mut g, P0, "Rhox Faithmender");
    perm(&mut g, P0, "Archangel of Thune");
    perm(&mut g, P0, "Heliod, Sun-Crowned");
    let before: Vec<_> =
        g.player(P0).perms.iter().copied().filter(|&m| g.is_creature(m)).map(|m| (m, g.perm(m).plus)).collect();
    let life = g.player(P0).life;
    perm(&mut g, P0, PRAYER);
    assert_eq!(g.player(P0).life - life, 4, "one gain of two, doubled by Faithmender; no Trostani creature event");
    let gained: i32 = before.iter().map(|&(m, n)| g.perm(m).plus - n).sum();
    assert_eq!(
        gained,
        before.len() as i32 * 2 + 2,
        "one doubled Archangel counter per creature, one doubled Heliod counter"
    );
}

#[test]
fn human_kirin_can_still_release_an_opponents_card() {
    let mut g = position();
    perm(&mut g, P1, NIV);
    let pr = perm(&mut g, P0, PRAYER);
    let seen = person(&mut g, PRAYER);
    perm(&mut g, P0, KIRIN);
    assert!(seen.lock().unwrap().iter().any(|s| s.contains(PRAYER)));
    assert!(!g.perm(pr).on_bf && has_perm(&g, P1, NIV));
}

#[test]
fn kirin_token_draw_and_all_four_artifact_token_choices_survive() {
    for kind in ["creature", "Treasure", "Food", "Clue", "Blood"] {
        let mut g = position();
        let t = if kind == "creature" {
            Some(token(&mut g, P0, 1))
        } else {
            if kind == "Blood" {
                sim_core::impls::sheoldred::make_blood(&mut g, P0, 1).unwrap();
            } else {
                zones::make_artifact_tokens(&mut g, P0, kind, 1).unwrap();
            }
            person(&mut g, kind);
            None
        };
        let c = hand(&mut g, P0, &[KIRIN])[0];
        let library = g.player(P0).library.len();
        assert!(cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap());
        assert_eq!(g.player(P0).library.len(), library - 1, "{kind}: exactly one drawn card");
        if let Some(t) = t {
            assert!(!g.perm(t).on_bf);
        }
        assert_eq!(g.player(P0).treasures + g.player(P0).foods + g.player(P0).clues + g.player(P0).bloods, 0);
    }
}

#[test]
fn kirin_skips_loaded_ring_family_and_static_prison_but_can_replay_empty_ones() {
    for name in [PRAYER, "Oblivion Ring", "Cast Out", "Static Prison"] {
        for loaded in [false, true] {
            let mut g = position();
            if loaded {
                perm(&mut g, P1, NIV);
            }
            let ring = perm(&mut g, P0, name);
            perm(&mut g, P0, KIRIN);
            if loaded {
                assert!(g.perm(ring).on_bf, "{name}");
            } else if name == PRAYER {
                assert!(!g.perm(ring).on_bf);
            }
        }
    }
}

#[test]
fn old_exile_link_cannot_return_a_new_exile_of_the_same_card() {
    let mut g = position();
    perm(&mut g, P1, NIV);
    let pr = perm(&mut g, P0, PRAYER);
    let c = card(&g, NIV);
    g.player_mut(P1).exile.take(c);
    let new = zones::enter(&mut g, P1, c, Default::default()).unwrap();
    zones::exile_perm(&mut g, new).unwrap();
    zones::die(&mut g, pr, "destroy").unwrap();
    assert!(!has_perm(&g, P1, NIV));
    assert!(g.player(P1).exile.contains(&c));
}

#[test]
fn destroyed_prayer_before_its_etb_resolves_must_not_exile_anything() {
    let mut g = position();
    let target = perm(&mut g, P1, NIV);
    let life = g.player(P0).life;
    g.resolving += 1;
    let pr = perm(&mut g, P0, PRAYER);
    zones::die(&mut g, pr, "destroy").unwrap();
    g.resolving -= 1;
    flush_triggers(&mut g).unwrap();
    assert_eq!(g.player(P0).life - life, 2, "the independent gain still happens");
    assert!(g.perm(target).on_bf, "the until duration already ended; do not exile forever");
}

#[test]
#[ignore = "The end-step AI omits native-flash noncreature removal"]
fn ai_uses_flash_prayer_at_opponents_end_step() {
    let mut g = position();
    mana(&mut g);
    let target = perm(&mut g, P1, NIV);
    hand(&mut g, P0, &[PRAYER]);
    g.active = Some(P1);
    g.step = Step::End;
    brain::end_of_turn_window(&mut g, P0).unwrap();
    assert!(!g.perm(target).on_bf, "four untapped lands and a worthy target: flash is usable at end step");
}

#[test]
#[ignore = "The attack-response AI omits native-flash enchantment removal"]
fn ai_uses_flash_prayer_to_stop_a_lethal_attacker() {
    let mut g = position();
    mana(&mut g);
    let target = perm(&mut g, P1, NIV);
    hand(&mut g, P0, &[PRAYER]);
    g.player_mut(P0).life = 1;
    g.active = Some(P1);
    assert!(brain::attack_response(&mut g, P0, P1, &[target]).unwrap());
    assert!(!g.perm(target).on_bf);
}

#[test]
fn kirin_can_replay_prayer_after_its_linked_exile_object_has_gone() {
    let mut g = position();
    perm(&mut g, P1, NIV);
    let pr = perm(&mut g, P0, PRAYER);
    let c = card(&g, NIV);
    // A different effect moved the linked object out of exile. No card can be freed by this bounce.
    g.player_mut(P1).exile.take(c);
    g.player_mut(P1).gy.push(c);
    perm(&mut g, P0, KIRIN);
    assert!(!g.perm(pr).on_bf, "a stale nonempty list must not make an empty Prayer permanently unreturnable");
}

#[test]
fn human_prayer_can_target_a_small_creature_token() {
    let mut g = position();
    let t = token(&mut g, P1, 1);
    let seen = person(&mut g, "Token");
    perm(&mut g, P0, PRAYER);
    assert!(
        !g.perm(t).on_bf,
        "a human may target any legal permanent regardless of AI value: {:?}",
        seen.lock().unwrap()
    );
}

#[test]
fn ugin_minus_destroying_opposing_prayer_releases_its_card() {
    let mut g = position();
    perm(&mut g, P0, NIV);
    let pr = perm(&mut g, P1, PRAYER);
    let u = perm(&mut g, P0, UGIN);
    let f = g.registry.get(g.perm(u).cd.unwrap()).unwrap().options.unwrap();
    let o = f(&mut g, u, P0, Some(false)).unwrap().into_iter().find(|o| o.label.contains("-3")).unwrap();
    assert!(act::perform(&mut g, P0, o.act.as_ref().unwrap()).unwrap());
    flush_triggers(&mut g).unwrap();
    assert!(!g.perm(pr).on_bf && has_perm(&g, P0, NIV));
    assert_eq!(g.perm(u).loyalty, Some(1));
}

#[test]
fn heroic_intervention_saves_prayer_but_flawless_maneuver_does_not() {
    for protector in ["Heroic Intervention", "Flawless Maneuver"] {
        let mut g = position();
        perm(&mut g, P1, NIV);
        let pr = perm(&mut g, P0, PRAYER);
        lands(&mut g, P0, "Forest", 2, false);
        lands(&mut g, P0, "Plains", 3, false);
        hand(&mut g, P0, &[protector]);
        let dis = card(&g, "Disenchant");
        let opts = sim_core::ai::pool::protect_options(&g, P0, pr, "destroy", Some(dis), 100);
        if protector == "Heroic Intervention" {
            let (_, i, src) = opts.into_iter().find(|o| o.0.contains(protector)).expect("can save an enchantment");
            assert!(sim_core::ai::pool::protect_play(&mut g, P0, pr, i, src).unwrap());
        } else {
            assert!(opts.iter().all(|o| !o.0.contains(protector)), "creature-only protection cannot save Prayer");
            removal::apply_removal(&mut g, Some(P1), pr, "destroy", Some(dis)).unwrap();
        }
        assert_eq!(g.perm(pr).on_bf, protector == "Heroic Intervention");
        assert_eq!(has_perm(&g, P1, NIV), protector != "Heroic Intervention");
    }
}

#[test]
fn guide_fixture_types_packages_and_ownership_agree_with_the_swap() {
    let guide = include_str!("../../../../../decklists/JD/captain_sisay_legends.md");
    let d = deck("captain_sisay");
    let block = guide.split("## Import list").nth(1).unwrap().split("```").nth(1).unwrap();
    let mut imported = Vec::new();
    for line in block.trim().lines() {
        let (n, name) = line.split_once(' ').unwrap();
        imported.extend(std::iter::repeat_n(name.to_string(), n.parse().unwrap()));
    }
    imported.sort();
    let mut exported = d.cards.clone();
    exported.sort();
    assert_eq!(imported.len(), 100);
    assert_eq!(imported, exported);
    let fixture: Value = serde_json::from_str(include_str!("../../../../tests/fixtures/my_decks_parsed.json")).unwrap();
    let mut cards: Vec<_> =
        fixture["captain_sisay"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
    cards.sort();
    assert_eq!(cards, exported);
    // Prayer of Binding left the list with the faster Bracket 4 package (Prayer of Binding => Vedalken Orrery, 2026-12-13); the
    // other tests of this file keep using it as an engine card in the retired seat
    assert!(!exported.iter().any(|n| n == PRAYER));
    assert!(!guide.split("### Matchups").next().unwrap().contains(PRAYER));
    // Teferi's Protection left the list with the Bracket 3 move (Teferi's Protection => Clever Concealment, 2026-12-19): out of
    // the deck (the guide names it only as a card that left). Clever Concealment (its replacement) left on 2026-12-20 for
    // Elspeth, Storm Slayer (Clever Concealment => Elspeth, Storm Slayer, the Captain Sisay list): out of the deck, and the
    // planeswalker is in the deck and the guide
    assert!(!exported.iter().any(|n| n == "Teferi's Protection"));
    assert!(!exported.iter().any(|n| n == "Clever Concealment"));
    assert!(exported.iter().any(|n| n == "Elspeth, Storm Slayer"));
    assert!(guide.split("### Matchups").next().unwrap().contains("Elspeth, Storm Slayer"));
    assert!(guide.contains("**Bracket:** 3"));
    assert!(!guide.contains("Bracket 2"));
    let packages: usize = guide
        .split("### The packages")
        .nth(1)
        .unwrap()
        .split("### How the deck wins")
        .next()
        .unwrap()
        .lines()
        .filter_map(|l| l.strip_prefix("- **"))
        .map(|l| l.split_once(" (").unwrap().1.split(')').next().unwrap().parse::<usize>().unwrap())
        .sum();
    assert_eq!(packages, 64);
    // the three Game Changers of Bracket 3 (Aura Shards, Enlightened Tutor and Teferi's Protection left on 2026-12-19)
    for gc in ["Natural Order", "Seedborn Muse", "Worldly Tutor"] {
        assert!(exported.iter().any(|n| n == gc), "{gc}");
    }
    for gone in ["Aura Shards", "Enlightened Tutor", "Teferi's Protection"] {
        assert!(!exported.iter().any(|n| n == gone), "{gone} left the list");
    }
    let cache: Value =
        serde_json::from_str(&std::fs::read_to_string(data_dir().join("scryfall_cache.json")).unwrap()).unwrap();
    for (heading, ty, count) in [("Enchantments", "Enchantment", 8), ("Instants", "Instant", 7)] {
        assert!(guide.contains(&format!("**{heading} ({count}).**")));
        assert_eq!(
            exported
                .iter()
                .filter(|n| {
                    let types = cache[n.to_lowercase()]["type_line"].as_str().unwrap();
                    types.contains(ty) && !types.contains("Creature")
                })
                .count(),
            count
        );
    }
    let normalize =
        |s: &str| s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    let mut typed = Vec::new();
    let section = guide.split("## Decklist by type").nth(1).unwrap().split("## Import list").next().unwrap();
    for line in section.lines().filter(|l| l.starts_with("**")) {
        let (heading, names) = line.split_once(".** ").unwrap();
        let declared: usize = heading.split('(').nth(1).unwrap().trim_end_matches(')').parse().unwrap();
        // Full card names can contain the same comma used between entries (Boseiju, Who Endures).
        let mut rest = names;
        let mut count = 0;
        while !rest.is_empty() {
            let (n, text) = rest
                .split_once(' ')
                .and_then(|(n, text)| n.parse::<usize>().ok().map(|n| (n, text)))
                .unwrap_or((1, rest));
            let name = exported
                .iter()
                .filter(|name| {
                    text.strip_prefix(name.as_str()).is_some_and(|tail| tail.is_empty() || tail.starts_with(", "))
                })
                .max_by_key(|name| name.len())
                .unwrap_or_else(|| panic!("unknown type-list entry: {text}"));
            typed.extend(std::iter::repeat_n(normalize(name), n));
            count += n;
            rest = text.strip_prefix(name.as_str()).unwrap().trim_start_matches(", ");
        }
        assert_eq!(count, declared, "{heading}");
    }
    typed.sort();
    let mut normalized: Vec<_> = imported.iter().map(|n| normalize(n)).collect();
    normalized.sort();
    assert_eq!(typed, normalized);
    let ownership: toml::Value = toml::from_str(include_str!("../../../../data/ownership.toml")).unwrap();
    // it is no longer in the captain_sisay ownership rows (stale ownership rows are rejected by the cardgen list contract)
    for flag in ["have", "borrow", "proxy", "missing"] {
        let rows = ownership["deck"]["captain_sisay"][flag].as_array().unwrap();
        assert!(
            !rows.iter().any(|v| v.as_str() == Some(PRAYER) || v.get("card").and_then(|c| c.as_str()) == Some(PRAYER)),
            "{flag}"
        );
    }
    // JD's marks of 2026-12-09 (PR #479) and 2026-12-19: Privileged Position and Eternal Witness were proxies (JD's own copies,
    // marked Getting, since JD's tagged list of 2026-12-31); Grand Abolisher
    // and Clever Concealment left the list on 2026-12-20 (the Captain Sisay pairs) and left its ownership rows with it, and the
    // eight incoming cards of that day are proxies (JD's word, 2026-12-20; Emiel the Blessed stays `have`); Natural Order
    // is `have`, and so are Reclamation Sage and Wood Elves (JD's tagged list of 2026-12-19, later)
    let proxy = ownership["deck"]["captain_sisay"]["proxy"].as_array().unwrap();
    let have = ownership["deck"]["captain_sisay"]["have"].as_array().unwrap();
    for incoming in ["Privileged Position", "Eternal Witness"] {
        assert!(
            have.iter()
                .any(|v| v.as_str() == Some(incoming) || v.get("card").and_then(|c| c.as_str()) == Some(incoming)),
            "{incoming} is JD's copy"
        );
    }
    // 2026-12-29 (JD): Mondrak (a proxy) left for Karn, Scion of Urza (JD's copy, from the Noctis deck)
    for incoming in ["Three Tree City", "Elspeth, Storm Slayer"] {
        assert!(proxy.iter().any(|v| v.as_str() == Some(incoming)), "{incoming} is a proxy");
    }
    // 2026-12-31 (JD): four cheap real cards (ordered) for four proxies, which have no row now
    for incoming in ["Fortified Village", "Puppet Strings", "Selvala, Explorer Returned", "She-Hulk, Jade Defender"] {
        assert!(have.iter().any(|v| v.as_str() == Some(incoming)), "{incoming} is ordered");
    }
    // (2027-01-02: Temple Garden came back as JD's own copy, so it is still no proxy)
    for cut in ["Temple Garden", "Patriar's Seal", "Selvala, Heart of the Wilds", "Loran of the Third Path"] {
        assert!(!proxy.iter().any(|v| v.as_str() == Some(cut)), "{cut} is no proxy");
    }
    assert!(
        !ownership["deck"]["captain_sisay"]["have"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v.as_str() == Some("Emiel the Blessed"))
    );
    // 2027-01-01 (JD): Mask of Memory left for Sword of Feast and Famine, which is JD's copy
    assert!(have.iter().any(|v| v.as_str() == Some("Sword of Feast and Famine")), "the Sword is JD's copy");
    assert!(!proxy.iter().any(|v| v.as_str() == Some("Sword of Feast and Famine")), "the Sword is not a proxy");
    for flag in ["have", "borrow", "proxy", "missing"] {
        let rows = ownership["deck"]["captain_sisay"][flag].as_array().unwrap();
        assert!(!rows.iter().any(|v| v.as_str() == Some("Mask of Memory")), "Mask of Memory left {flag}");
    }
    // 2026-12-24 (JD): Master Chef (a proxy) left for Conjurer's Closet (JD's copy)
    // 2026-12-26 (JD): Inspiring Leader (a proxy) left for All-Fates Stalker and Ojer Taq for Meltstrider Eulogist (both JD's copies)
    // 2026-12-28 (JD): Meltstrider Eulogist left for Mother of Runes (JD's copy, from the old Lurrus deck)
    for cut in [
        "Grand Abolisher",
        "Clever Concealment",
        "Master Chef",
        "Inspiring Leader",
        "Ojer Taq, Deepest Foundation // Temple of Civilization",
        "Meltstrider Eulogist",
    ] {
        assert!(!proxy.iter().any(|v| v.as_str() == Some(cut)), "{cut} left the deck");
    }
    for owned in [
        "Natural Order",
        "Reclamation Sage",
        "Captain Sisay",
        "All-Fates Stalker",
        "Mother of Runes",
        "Yoshimaru, Ever Faithful",
        "Minas Tirith",
        "Worldly Tutor",
    ] {
        assert!(
            ownership["deck"]["captain_sisay"]["have"].as_array().unwrap().iter().any(|v| v.as_str() == Some(owned)),
            "{owned} is have"
        );
        assert!(!proxy.iter().any(|v| v.as_str() == Some(owned)), "{owned} is not a proxy");
    }
    // 2026-12-27: the legends package leaves no ownership rows for either cut.
    for cut in ["Wood Elves", "Conjurer's Closet"] {
        for flag in ["have", "borrow", "proxy", "missing"] {
            assert!(
                !ownership["deck"]["captain_sisay"][flag].as_array().unwrap().iter().any(|v| v.as_str() == Some(cut)),
                "{cut} left {flag}"
            );
        }
    }
    // JD owns Badgermole Cub (2026-12-08): `have`, not a proxy
    assert!(
        ownership["deck"]["captain_sisay"]["have"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v.as_str() == Some("Badgermole Cub"))
    );
    assert!(!proxy.iter().any(|v| v.as_str() == Some("Badgermole Cub")));
    // JD owns Song of the Dryads and Ultima (2026-12-08): `have`, not proxies; Path to Exile and Elder Gargaroth left
    let have = ownership["deck"]["captain_sisay"]["have"].as_array().unwrap();
    for owned in ["Song of the Dryads", "Ultima"] {
        assert!(have.iter().any(|v| v.as_str() == Some(owned)), "{owned}");
        assert!(!proxy.iter().any(|v| v.as_str() == Some(owned)), "{owned}");
    }
    for gone in ["Path to Exile", "Elder Gargaroth"] {
        assert!(!proxy.iter().any(|v| v.as_str() == Some(gone)), "{gone}");
    }
}

#[test]
fn prayer_cannot_exile_an_animated_land() {
    let mut g = position();
    let land = lands(&mut g, P1, "Plains", 1, false)[0];
    let animated = sim_core::impls::lands::animate(&mut g, P1, land, 8, 8, &[], false);
    perm(&mut g, P0, PRAYER);
    assert!(g.perm(animated).on_bf, "an 8/8 land creature is still a land");
}

#[test]
#[ignore = "Kirin checks Oring but Detention Sphere stores its linked cards in Held"]
fn kirin_does_not_release_a_card_held_by_detention_sphere() {
    let mut g = position();
    perm(&mut g, P1, NIV);
    let sphere = perm(&mut g, P0, "Detention Sphere");
    assert!(!has_perm(&g, P1, NIV));
    perm(&mut g, P0, KIRIN);
    assert!(g.perm(sphere).on_bf, "a held exile outside DataKey::Oring needs the same guard");
    assert!(!has_perm(&g, P1, NIV));
}

#[test]
fn kirin_skips_an_enchantment_carrying_calixs_exile() {
    let mut g = position();
    // Empty Prayer is normally a replay candidate; Calix makes it a loaded exile holder.
    let pr = perm(&mut g, P0, PRAYER);
    perm(&mut g, P1, NIV);
    let calix = perm(&mut g, P0, "Calix, Destiny's Hand");
    let f = g.registry.get(g.perm(calix).cd.unwrap()).unwrap().options.unwrap();
    let o = f(&mut g, calix, P0, Some(false)).unwrap().into_iter().find(|o| o.label.contains("-3")).unwrap();
    assert!(act::perform(&mut g, P0, o.act.as_ref().unwrap()).unwrap());
    flush_triggers(&mut g).unwrap();
    assert!(!has_perm(&g, P1, NIV));
    perm(&mut g, P0, KIRIN);
    assert!(g.perm(pr).on_bf && !has_perm(&g, P1, NIV));
    zones::bounce(&mut g, pr).unwrap();
    assert_eq!(perms_named(&g, P1, NIV).len(), 1, "two leave callbacks must not return twice");
}

#[test]
fn human_can_cast_prayer_with_zero_targets_and_gain_two() {
    let mut g = position();
    let c = hand(&mut g, P0, &[PRAYER])[0];
    pool(&mut g, P0, &[('W', 4)]);
    person(&mut g, "no target");
    let life = g.player(P0).life;
    let why = sim_core::human::cards::cast_from_hand(&mut g, P0, c).unwrap();
    assert!(why.is_none(), "a permanent spell needs no target: {why:?}");
    assert!(has_perm(&g, P0, PRAYER));
    assert_eq!(g.player(P0).life - life, 2);
}

#[test]
fn equipment_returns_unattached_after_prayer_leaves() {
    let mut g = position();
    let bearer = token(&mut g, P1, 8);
    let equipment = perm(&mut g, P1, "Lightning Greaves");
    g.perm_mut(equipment).attached = Some(bearer);
    person(&mut g, "Lightning Greaves");
    let pr = perm(&mut g, P0, PRAYER);
    assert!(!g.perm(equipment).on_bf && g.perm(bearer).on_bf);
    zones::die(&mut g, pr, "destroy").unwrap();
    let back = perms_named(&g, P1, "Lightning Greaves")[0];
    assert!(g.perm(back).attached.is_none());
}

#[test]
fn creature_blink_engines_cannot_replay_an_enchantment() {
    for engine in ["Restoration Angel", "Ennis, Debate Moderator"] {
        let mut g = position();
        let pr = perm(&mut g, P0, PRAYER);
        let seen = person(&mut g, PRAYER);
        perm(&mut g, P0, engine);
        assert!(g.perm(pr).on_bf);
        assert!(
            !seen.lock().unwrap().iter().any(|s| s.contains(PRAYER)),
            "{engine}: Prayer must not be a blink choice"
        );
    }
    let mut g = position();
    let pr = perm(&mut g, P0, PRAYER);
    mana(&mut g);
    hand(&mut g, P0, &["Ephemerate"]);
    let os = brain::main_options(&mut g, P0, false).unwrap();
    assert!(!os.iter().any(|o| o.label.contains("Ephemerate")), "no creature to blink");
    perm(&mut g, P0, "Emiel the Blessed");
    let os = sim_core::dsl::ability_options(&mut g, P0, false).unwrap();
    assert!(!os.iter().any(|o| o.label.contains(PRAYER)), "the compiled blink requires another creature");
    assert!(g.perm(pr).on_bf);
}

#[test]
fn witch_enchanter_destroying_prayer_releases_its_card() {
    let mut g = position();
    perm(&mut g, P0, NIV);
    let pr = perm(&mut g, P1, PRAYER);
    perm(&mut g, P0, "Witch Enchanter // Witch-Blessed Meadow");
    assert!(!g.perm(pr).on_bf && has_perm(&g, P0, NIV));
}

#[test]
fn austere_command_enchantment_mode_releases_prayers_card() {
    let mut g = position();
    perm(&mut g, P1, NIV);
    let pr = perm(&mut g, P0, PRAYER);
    // Enough enemy enchantment value to make the generic AI select enchantments.
    perm(&mut g, P1, "Doubling Season");
    perm(&mut g, P1, "Branching Evolution");
    let modes = sim_core::ai::decks::wipe_modes(&g, P0, "austere2");
    assert!(modes.contains(&"ench"));
    let c = hand(&mut g, P0, &["Austere Command"])[0];
    assert!(cast_card(&mut g, P0, c, "hand", Ctx::default()).unwrap());
    assert!(!g.perm(pr).on_bf);
    assert!(has_perm(&g, P1, NIV), "returning during enchantment destruction does not add a creature mode");
}

#[test]
fn exiled_aura_returns_attached_to_a_legal_creature() {
    let mut g = position();
    let creature = token(&mut g, P1, 8);
    let aura = perm(&mut g, P1, "Angelic Gift");
    assert_eq!(g.perm(aura).attached, Some(creature));
    person(&mut g, "Angelic Gift");
    let pr = perm(&mut g, P0, PRAYER);
    assert!(!g.perm(aura).on_bf);
    zones::die(&mut g, pr, "destroy").unwrap();
    let back = perms_named(&g, P1, "Angelic Gift")[0];
    assert_ne!(back, aura);
    assert_eq!(g.perm(back).attached, Some(creature));
}
