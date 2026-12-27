//! Independent attacks on 8ed9f8e72..cdef10355. Open rules defects have executable ignored regressions.
use sim_core::ai::{brain, guards, lethal, search};
use sim_core::control::{Answer, Human, Request};
use sim_core::engine::pool::Kind;
use sim_core::engine::{cast, combat, life, mana, stack, turn};
use sim_core::ids::{CardId, PermId, PlayerId};
use sim_core::state::{Ctx, DataKey, Game, StackItem, StackKind, Step};
use sim_core::testkit::*;
use std::sync::{Arc, Mutex};
const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);

fn board() -> Game {
    let mut g = table(&["cloud", "yshtola", "mikaeus"]);
    g.round = 6;
    for q in [P, Q, R] {
        fill(&mut g, q, 40);
        g.player_mut(q).hand.clear();
    }
    g
}
fn fill(g: &mut Game, p: PlayerId, n: usize) {
    let w = card(g, "Wastes");
    g.player_mut(p).library = vec![w; n];
}
struct Pick {
    words: Vec<&'static str>,
    seen: Mutex<Vec<String>>,
}
impl Human for Pick {
    fn ask(&self, _: &Game, _: PlayerId, r: Request) -> Answer {
        if r.kind == "priority" {
            return Answer::Action(serde_json::json!({"do":"pass"}));
        }
        let labels: Vec<_> = r.choices.iter().map(ToString::to_string).collect();
        self.seen.lock().unwrap().push(format!("{}: {labels:?}", r.prompt));
        if labels.is_empty() {
            return Answer::Yes;
        }
        let i = self.words.iter().find_map(|w| labels.iter().position(|s| s.contains(w))).unwrap_or(0);
        Answer::Pick(i)
    }
    fn tell(&self, _: PlayerId, _: &'static str, _: &str) {}
}
fn human(g: &mut Game, words: Vec<&'static str>) -> Arc<Pick> {
    let h = Arc::new(Pick { words, seen: Mutex::new(vec![]) });
    g.humans.add(P, h.clone());
    h
}
fn on_stack(g: &mut Game, controller: PlayerId, name: &str, ctx: Ctx) -> CardId {
    let c = card(g, name);
    g.stack.push(StackItem {
        id: 77,
        controller,
        card: Some(c),
        ctx,
        zone: "hand",
        imp: 8.0,
        aff: vec![],
        generic: true,
        kind: StackKind::Spell,
        name: name.into(),
        passed: vec![],
        countered: false,
        countered_by: None,
    });
    c
}

#[test]
#[ignore = "advv6: X payability ignores life-paid symbols, open"]
fn x_can_be_paid_with_life_for_the_black_symbols() {
    let mut g = board();
    perm(&mut g, P, "K'rrik, Son of Yawgmoth");
    let c = hand(&mut g, P, &["Damnable Pact"])[0];
    human(&mut g, vec!["X = 4", "4 life"]);
    g.player_mut(P).mana.add(Kind::C, 4);
    let before = g.player(P).library.len();
    assert!(sim_core::human::legal::phyrexian_ways(&g, P, c, 4, "BB").iter().any(|x| x.0 == 4));
    let problem = sim_core::human::human::cast(&mut g, P, c, "hand").unwrap();
    assert!(problem.is_none(), "{problem:?}");
    assert_eq!(before - g.player(P).library.len(), 4, "X=4 is payable with four mana and four life");
    assert_eq!((g.player(P).mana.total() + g.player(P).pool.total()), 0);
}

#[test]
#[ignore = "advv6: reserve memo ignores lore counters, open"]
fn reserve_is_invalidated_when_a_saga_advances_in_the_same_step() {
    let mut g = board();
    let b = perm(&mut g, P, "Summon: Bahamut");
    let before = guards::library_reserve(&g, P);
    sim_core::impls::mine::bahamut_lore(&mut g, P, b).unwrap(); // real proliferate path: I to II
    assert_eq!(g.perm(b).data.int(DataKey::Lore), 2);
    let cached = guards::library_reserve(&g, P);
    let mut fresh = search::copy_of(&g);
    fresh.reserve_memo = Default::default();
    let need = guards::library_reserve(&fresh, P);
    assert!(need > before, "chapter III must draw two cards: {before} to {need}");
    assert_eq!(cached, need, "cached answer ignores the new lore counter");
}

#[test]
#[ignore = "advv6: reserve memo ignores lands, open"]
fn reserve_is_invalidated_when_gitrog_gains_a_land() {
    let mut g = board();
    perm(&mut g, P, "The Gitrog Monster");
    lands(&mut g, P, "Wastes", 3, false);
    let before = guards::library_reserve(&g, P);
    lands(&mut g, P, "Wastes", 1, false);
    let cached = guards::library_reserve(&g, P);
    let mut fresh = search::copy_of(&g);
    fresh.reserve_memo = Default::default();
    let need = guards::library_reserve(&fresh, P);
    assert!(need > before, "sacrificing a land now forces a draw: {before} to {need}");
    assert_eq!(cached, need, "lands are absent from the key");
}

#[test]
#[ignore = "advv6: reserve plays an extra turn from upkeep, open"]
fn an_upkeep_reserve_stops_at_the_immediately_upcoming_main_phase() {
    let mut g = board();
    g.step = Step::Start;
    g.turn_ahead = 2; // upkeep has ended; draw_step has not happened
    assert_eq!(guards::library_reserve(&g, P), 1, "there is only one draw before this main phase");
}

#[test]
fn cloned_reserve_memos_do_not_write_back_to_the_original() {
    let g = board();
    let before = guards::library_reserve(&g, P);
    let mut h = search::copy_of(&g);
    perm(&mut h, P, "Phyrexian Arena");
    assert!(guards::library_reserve(&h, P) > before);
    assert_eq!(guards::library_reserve(&g, P), before);
}

#[test]
#[ignore = "advv6: constant library bound ignores repeated draw sources, open"]
fn a_small_library_shortcut_covers_repeated_permanents() {
    let mut g = board();
    for _ in 0..21 {
        perm(&mut g, P, "Phyrexian Arena");
    }
    fill(&mut g, P, 22);
    assert_eq!(guards::library_reserve(&g, P), 22);
    assert!(!guards::may_draw(&g, P, 1), "21 Arenas and the draw step need all 22 cards");
}

#[test]
fn necropotence_with_and_without_other_forced_draws() {
    for arena in [false, true] {
        let mut g = board();
        perm(&mut g, P, "Necropotence");
        if arena {
            perm(&mut g, P, "Phyrexian Arena");
        }
        fill(&mut g, P, 1);
        assert_eq!(guards::may_draw(&g, P, 1), !arena);
    }
}

#[test]
fn x_counters_are_x_rather_than_the_tax_or_discount() {
    let mut wrong = vec![];
    for name in ["Walking Ballista", "Hangarback Walker", "Chalice of the Void"] {
        for modifier in ["", "Trinisphere", "Foundry Inspector", "Sphere of Resistance"] {
            let mut g = board();
            if !modifier.is_empty() {
                perm(&mut g, P, modifier);
            }
            let c = hand(&mut g, P, &[name])[0];
            human(&mut g, vec!["X = 2"]);
            g.player_mut(P).mana.add(Kind::C, 8);
            let price = cast::price_with(&g, P, c, 4, "");
            assert!(sim_core::human::human::cast(&mut g, P, c, "hand").unwrap().is_none());
            let m = g.player(P).perms.iter().find(|&&m| g.perm(m).cd == Some(c)).copied().unwrap();
            let counters =
                if name == "Chalice of the Void" { g.perm(m).data.int(DataKey::Charge) as i32 } else { g.perm(m).plus };
            if counters != 2 || (g.player(P).mana.total() + g.player(P).pool.total()) != 8 - price.0 {
                wrong.push(format!(
                    "{name}, {modifier}: {counters} counters, pool {} expected {}",
                    (g.player(P).mana.total() + g.player(P).pool.total()),
                    8 - price.0
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn mockingbird_counts_mana_spent_after_tax_and_reduction() {
    for (modifier, spent, can_copy) in [("", 2, false), ("Trinisphere", 3, true), ("Sapphire Medallion", 1, false)] {
        let mut g = board();
        if !modifier.is_empty() {
            perm(&mut g, P, modifier);
        }
        perm(&mut g, Q, "Spellseeker"); // mana value 3
        let c = hand(&mut g, P, &["Mockingbird"])[0];
        let h = human(&mut g, vec!["X = 1", "Spellseeker"]);
        g.player_mut(P).mana.add(Kind::U, 8);
        let problem = sim_core::human::human::cast(&mut g, P, c, "hand").unwrap();
        assert!(problem.is_none(), "{modifier}: {problem:?}");
        assert_eq!((g.player(P).mana.total() + g.player(P).pool.total()), 8 - spent, "{modifier}");
        assert_eq!(h.seen.lock().unwrap().iter().any(|s| s.contains("a copy of Spellseeker")), can_copy, "{modifier}");
    }
}

#[test]
fn sprite_counts_a_changeling_as_a_faerie() {
    let mut g = board();
    perm(&mut g, P, "Mirror Entity");
    let ctr = card(&g, "Spellstutter Sprite");
    on_stack(&mut g, Q, "Counterspell", Ctx::default());
    assert!(stack::counter_aim_ok(&g, P, ctr, &g.stack[0]), "changeling plus the entering Sprite makes two Faeries");
}

#[test]
fn counter_restrictions_use_the_chosen_face() {
    for (ctr, face, allowed) in [
        ("Dispel", "Petty Theft", true),
        ("Negate", "Petty Theft", true),
        ("Essence Scatter", "Petty Theft", false),
        ("Swan Song", "Tear", true),
        ("Dispel", "Invent", true),
        ("Dispel", "Fertile Footsteps", false),
    ] {
        for player in [P, Q] {
            let mut g = board();
            on_stack(&mut g, player, face, Ctx::default());
            let c = card(&g, ctr);
            assert_eq!(stack::counter_ok(&g, c, g.stack[0].card.unwrap()), allowed, "{ctr} at {face}");
        }
    }
}

#[test]
#[ignore = "advv6: Bloodgift targets a hexproof opponent, open"]
fn bloodgift_demon_targets_only_targetable_players() {
    let mut g = board();
    perm(&mut g, P, "Bloodgift Demon");
    perm(&mut g, Q, "Shalai, Voice of Plenty");
    g.player_mut(P).life = 5;
    g.player_mut(Q).life = 1;
    g.player_mut(R).life = 20;
    turn::step_start(&mut g, P).unwrap();
    assert_eq!(g.player(Q).life, 1);
}

#[test]
fn crowded_refusal_still_allows_a_safe_play() {
    let mut g = board();
    for _ in 0..160 {
        token(&mut g, Q, 1);
    }
    perm(&mut g, P, "Elemental Bond");
    lands(&mut g, P, "Swamp", 8, false);
    fill(&mut g, P, 0);
    let cs = hand(&mut g, P, &["Grave Titan", "Sol Ring"]);
    brain::main(&mut g, P, false).unwrap();
    life::check_state(&mut g).unwrap();
    assert!(g.player(P).alive);
    assert!(g.player(P).hand.contains(&cs[0]));
    assert!(!g.player(P).hand.contains(&cs[1]), "safe Sol Ring remains playable: {:?}", g.log);
}

#[test]
fn losing_ctr_tags_does_not_remove_creatures_from_normal_casts() {
    for name in ["Siren Stormtamer", "Kozilek, the Great Distortion"] {
        let mut g = board();
        let c = hand(&mut g, P, &[name])[0];
        assert!(!g.db.get(c).tag(sim_core::tag::Tag::Ctr));
        lands(&mut g, P, "Island", 12, false);
        lands(&mut g, P, "Wastes", 12, false);
        assert!(brain::main_options(&mut g, P, false).unwrap().iter().any(|o| o.label.contains(name)), "{name}");
    }
}

fn body(g: &mut Game, p: PlayerId, power: i32, tough: i32, flags: u64) -> PermId {
    let m = token(g, p, 1);
    let x = g.perm_mut(m);
    (x.pow, x.tgh, x.sick) = (power, tough, false);
    x.dt = flags & 1 != 0;
    for (bit, kw) in [
        (2, "trample"),
        (4, "first strike"),
        (8, "double strike"),
        (16, "indestructible"),
        (32, "menace"),
        (64, "lifelink"),
        (128, "pro_colorless"),
    ] {
        if flags & bit != 0 {
            x.eot_kw.push(sim_core::sym::intern(kw));
        }
    }
    m
}
fn blocks(g: &Game, attackers: &[PermId], blockers: &[PermId]) -> Vec<Vec<(PermId, PermId)>> {
    let Some((&b, rest)) = blockers.split_first() else { return vec![vec![]] };
    let mut out = vec![];
    for tail in blocks(g, attackers, rest) {
        for &a in attackers {
            if combat::can_block(g, b, a) && !tail.iter().any(|x| x.0 == a) {
                let mut next = tail.clone();
                next.push((a, b));
                out.push(next);
            }
        }
        out.push(tail);
    }
    out
}
#[test]
fn random_small_combat_claims_survive_every_engine_block() {
    let base = board();
    let mut rng = sim_core::rng::Rng::from_u64(617);
    let (mut claims, mut missed, mut false_claims) = (0, 0, vec![]);
    let mut outcomes = String::new();
    for case in 0..12000 {
        let mut g = base.clone();
        g.step = Step::Combat;
        let life = 1 + (rng.next_u64() % 16) as i32;
        g.player_mut(Q).life = life;
        match case % 6 {
            0 => {
                perm(&mut g, P, "Fiery Emancipation");
            }
            1 => {
                perm(&mut g, Q, "Gisela, Blade of Goldnight");
            }
            _ => {}
        }
        let mut attackers = vec![];
        let mut desc = vec![];
        for (p, n) in [(P, 1 + (rng.next_u64() % 3)), (Q, rng.next_u64() % 4)] {
            for _ in 0..n {
                let power = 1 + (rng.next_u64() % 8) as i32;
                let tough = 1 + (rng.next_u64() % 8) as i32;
                let flags = rng.next_u64() % 256;
                let m = body(&mut g, p, power, tough, flags);
                desc.push((p, power, tough, flags));
                if p == P {
                    attackers.push(m)
                };
            }
        }
        let blockers: Vec<_> = g.player(Q).perms.iter().copied().filter(|&m| g.is_creature(m)).collect();
        let claim = lethal::finishes_through(&g, P, Q, &attackers, None);
        claims += usize::from(claim);
        let dies = blocks(&g, &attackers, &blockers).into_iter().all(|assignment| {
            let mut h = g.clone();
            combat::resolve_blocks(&mut h, P, attackers.clone(), Q, assignment, &mut 0).unwrap();
            life::check_state(&mut h).unwrap();
            !h.player(Q).alive
        });
        if claim && !dies {
            false_claims.push(format!("case {case}, life {life}, {desc:?}"));
        }
        missed += usize::from(dies && !claim);
        outcomes.push(if claim {
            'C'
        } else if dies {
            'M'
        } else {
            '.'
        });
    }
    eprintln!("12000 combat boards: {claims} claims, {} false claims, {missed} missed engine wins", false_claims.len());
    if let Ok(dir) = std::env::var("ADV_VIVI_REPLAY_DIR") {
        std::fs::write(std::path::Path::new(&dir).join("combat.txt"), outcomes).unwrap();
    }
    assert!(false_claims.is_empty(), "{false_claims:#?}");
}

#[test]
#[ignore = "advv6: last-life guard ignores Phyrexian Unlife, open"]
fn painful_damage_is_safe_through_unlife_and_protection() {
    for shelter in ["Phyrexian Unlife", "Platinum Angel"] {
        for land in ["City of Brass", "Underground River"] {
            let mut g = board();
            g.player_mut(P).life = 1;
            perm(&mut g, P, shelter);
            lands(&mut g, P, land, 1, false);
            g.player_mut(P).ident = sim_core::cards::Colors::from_letters("WUBRG");
            let c = card(&g, "Brainstorm");
            assert!(mana::can_pay_spell(&g, P, c, 0, "U", false), "{shelter}, {land}: the last damage does not lose");
            assert!(mana::pay_spell(&mut g, P, c, 0, "U", false).unwrap());
            life::check_state(&mut g).unwrap();
            assert!(g.player(P).alive);
        }
    }
}

#[test]
#[ignore = "advv6: locked life total still offers horizon mana, open"]
fn a_locked_life_total_does_not_allow_a_horizon_payment() {
    let mut g = board();
    g.player_mut(P).life_locked = true;
    lands(&mut g, P, "Horizon Canopy", 1, false);
    let c = card(&g, "Swords to Plowshares");
    assert!(!mana::can_pay_spell(&g, P, c, 0, "W", false), "paying life is forbidden even when damage is prevented");
}

#[test]
fn face_locks_check_type_and_real_cast_zone() {
    for (lock, face, zone, stopped) in [
        ("Drannith Magistrate", "Petty Theft", "hand", false),
        ("Drannith Magistrate", "Petty Theft", "gy", true),
        ("Soulless Jailer", "Petty Theft", "gy", true),
        ("Soulless Jailer", "Petty Theft", "hand", false),
        ("Lavinia, Azorius Renegade", "Petty Theft", "hand", true),
    ] {
        for (caster, foe) in [(P, Q), (Q, P)] {
            let mut g = board();
            perm(&mut g, foe, lock);
            let c = hand(&mut g, caster, &["Brazen Borrower // Petty Theft"])[0];
            if zone == "gy" {
                g.player_mut(caster).hand.clear();
                g.player_mut(caster).gy.push(c);
            }
            let s = card(&g, face);
            assert_eq!(cast::forbidden(&g, caster, c, s, zone), stopped, "{lock} {face} from {zone}");
        }
    }
}

/// Exact jobs from the author's differing-game table. An optional directory captures logs for the scratch-base replay.
#[test]
fn replay_eight_of_the_authors_differing_games() {
    let resolve = |prefix: &str| {
        decks()
            .iter()
            .find(|d| d.key == prefix)
            .or_else(|| decks().iter().find(|d| d.key.starts_with(prefix)))
            .unwrap()
            .key
            .as_str()
    };
    for (job, seed, keys) in [
        (27, 4, ["captain_sisay", "yuriko", "chulane", "edgar"]),
        (47, 8, ["jin_gitaxias", "yawgmoth", "zur-esper", "kinnan"]),
        (49, 2, ["lurrus", "korvold", "marwyn", "tergrid"]),
        (82, 3, ["molecule_man", "prosper", "yuriko", "chulane"]),
        (115, 4, ["tymna_esior", "zur-esper", "kinnan", "miirym"]),
        (120, 1, ["tymna_esior", "kinnan", "kraum-tymna", "rograkh-silas"]),
        (147, 104, ["anikthea", "captain-america", "giada", "stella"]),
        (299, 104, ["rograkh-thrasios", "sisay", "dack", "kinnan"]),
    ] {
        let keys: Vec<_> = keys
            .iter()
            .map(|s| resolve(if *s == "kinnan" && (job == 120 || job == 299) { "kinnan-bonder" } else { s }))
            .collect();
        let g = play(&keys, seed, true);
        assert!(!g.log.as_ref().unwrap().is_empty(), "job {job} has a trace");
        let log = g.log.as_ref().unwrap().join("\n");
        eprintln!(
            "job {job} seed {seed} {keys:?}: winner {:?}, round {}, lines {}",
            g.winner,
            g.round,
            log.lines().count()
        );
        if let Ok(dir) = std::env::var("ADV_VIVI_REPLAY_DIR") {
            std::fs::write(std::path::Path::new(&dir).join(format!("job-{job}.txt")), log).unwrap();
        }
    }
}

#[test]
fn human_x_prices_match_the_total_in_each_cast_zone() {
    for mode in ["hand", "yawg", "flashback", "citadel", "ex", "miracle"] {
        for modifier in ["", "Trinisphere", "Thalia, Guardian of Thraben", "Jet Medallion"] {
            let mut g = board();
            if !modifier.is_empty() {
                perm(&mut g, P, modifier);
            }
            let c = hand(&mut g, P, &["Damnable Pact"])[0];
            let zone = match mode {
                "yawg" => {
                    g.player_mut(P).hand.clear();
                    g.player_mut(P).gy.push(c);
                    g.player_mut(P).yawg = true;
                    g.player_mut(P).yawg_gy.push(c);
                    "gy"
                }
                "flashback" => {
                    g.player_mut(P).hand.clear();
                    g.player_mut(P).gy.push(c);
                    g.player_mut(P).fb_grant = Some((g.turn_stamp(), vec![c]));
                    "gy"
                }
                "citadel" => {
                    g.player_mut(P).hand.clear();
                    g.player_mut(P).library.push(c);
                    "citadel"
                }
                "ex" => {
                    g.player_mut(P).hand.clear();
                    g.player_mut(P).exile.push(c);
                    "ex"
                }
                "miracle" => {
                    g.player_mut(P).miracle = Some((g.turn_stamp(), c, Some(0)));
                    "hand"
                }
                _ => "hand",
            };
            human(&mut g, vec!["X = 2"]);
            g.player_mut(P).mana.add(Kind::B, 10);
            let locked = matches!(mode, "citadel" | "ex" | "miracle");
            let before = g.player(P).library.len();
            let expect_draws = if locked { 0 } else { 2 };
            let result = sim_core::human::human::cast(&mut g, P, c, zone).unwrap();
            assert!(result.is_none(), "{mode}, {modifier}: {result:?}");
            let popped = usize::from(mode == "citadel");
            assert_eq!(before - g.player(P).library.len() - popped, expect_draws, "{mode}, {modifier}");
        }
    }
}

#[test]
fn rebuff_recognizes_the_controller_of_a_stolen_permanent() {
    let mut g = board();
    let m = perm(&mut g, Q, "Sol Ring");
    sim_core::engine::control::gain_control(&mut g, P, m, sim_core::engine::control::Duration::Permanent);
    let c = card(&g, "Rebuff the Wicked");
    on_stack(&mut g, Q, "Abrade", Ctx { target: Some(m), ..Ctx::default() });
    assert!(stack::counter_aim_ok(&g, P, c, &g.stack[0]));
    assert!(!stack::counter_aim_ok(&g, Q, c, &g.stack[0]));
}

#[test]
fn creature_and_noncreature_locks_read_the_cast_face() {
    use sim_core::state::LockKind;
    for kind in [LockKind::Noncreature, LockKind::CreatureWalker] {
        let mut g = board();
        cast::lock_this_turn(&mut g, P, kind);
        let c = card(&g, "Brazen Borrower // Petty Theft");
        let spell = card(&g, "Petty Theft");
        assert_eq!(cast::forbidden(&g, P, c, spell, "hand"), matches!(kind, LockKind::Noncreature));
    }
}

#[test]
#[ignore = "advv6: counter recheck loses the target stack id, open"]
fn a_legal_lower_spell_is_not_rejected_because_a_copy_is_on_top() {
    let mut g = board();
    let c = hand(&mut g, P, &["Sink into Stupor // Soporific Springs"])[0];
    on_stack(&mut g, Q, "Brainstorm", Ctx::default());
    on_stack(&mut g, P, "Brainstorm", Ctx::default()); // e.g. a copy made with Expansion
    g.stack[1].id = 78;
    g.stack[1].zone = "copy";
    human(&mut g, vec!["Y'shtola"]);
    g.player_mut(P).mana.add(Kind::U, 3);
    assert!(sim_core::human::human::counter_cands(&g, P, c).iter().any(|x| x.id == 77));
    let result = sim_core::human::human::cast_counterspell(&mut g, P, c).unwrap();
    assert!(result.is_none(), "the opponent's lower spell is legal, but payment rechecks our copy: {result:?}");
}

#[test]
#[ignore = "advv6: zero-power deathtouch kills a trampler in engine combat, open"]
fn zero_power_deathtouch_does_not_stop_a_trample_kill() {
    let mut g = board();
    g.step = Step::Combat;
    g.player_mut(Q).life = 1;
    let a = body(&mut g, P, 6, 4, 2 | 8);
    let b = body(&mut g, Q, 0, 2, 1 | 8);
    eprintln!("zero-power deathtouch: kill claimed {}", lethal::finishes_through(&g, P, Q, &[a], None));
    combat::resolve_blocks(&mut g, P, vec![a], Q, vec![(a, b)], &mut 0).unwrap();
    life::check_state(&mut g).unwrap();
    assert!(
        !g.player(Q).alive,
        "a zero-power blocker deals no damage (CR 702.2b); the engine must deliver the claimed trample kill"
    );
}

#[test]
fn every_ctr_card_is_checked_against_its_oracle_restriction() {
    use sim_core::{cards::Types, tag::Tag};
    let base = board();
    let mut n = 0;
    for i in 0..base.db.len() {
        let ctr = CardId(i as u16);
        let d = base.db.get(ctr);
        if !d.tag(Tag::Ctr) {
            continue;
        }
        n += 1;
        for spell in [
            "Brainstorm",
            "Divination",
            "Sol Ring",
            "Grave Titan",
            "Serra Angel",
            "Phyrexian Arena",
            "Courser of Kruphix",
            "Mox Opal",
            "Petty Theft",
            "Invent",
        ] {
            let c = card(&base, spell);
            let s = base.db.get(c);
            // Restrictions read from the cached Oracle texts, not the ctr tag.
            let kind = match &*d.name {
                "Dispel" => s.instant,
                "Flusterstorm" | "Muddle the Mixture" => s.instant || s.sorcery,
                "Warping Wail" => s.sorcery,
                "Swan Song" => s.instant || s.sorcery || s.types.has(Types::ENCHANTMENT),
                "An Offer You Can't Refuse"
                | "Dovin's Veto"
                | "Fierce Guardianship"
                | "Force of Negation"
                | "Louisoix's Sacrifice"
                | "Negate"
                | "Spell Pierce"
                | "Spite // Malice"
                | "Spite" => !s.creature,
                "Essence Scatter" => s.creature,
                "Stern Scolding" => s.creature && (s.pow <= 2 || s.tgh <= 2),
                "Mental Misstep" => s.cmc == 1,
                "Disdainful Stroke" => s.cmc >= 4,
                "Pyroblast" | "Red Elemental Blast" => s.colors.has('U'),
                "Icy Reception" => s.creature || s.tag(Tag::Leg),
                "Precise Redaction" => s.colors.has('W') || s.colors.has('B'),
                _ => true,
            };
            for caster in [P, Q] {
                let mut g = base.clone();
                on_stack(&mut g, caster, spell, Ctx::default());
                let aim = match &*d.name {
                    "Sink into Stupor // Soporific Springs" | "Hope-Ender Coatl" => caster != P,
                    "Rebuff the Wicked" => false, // no permanent is targeted in this matrix
                    "Spellstutter Sprite" => s.cmc <= 1, // the entering Sprite alone
                    _ => true,
                };
                assert_eq!(
                    stack::counter_ok(&g, ctr, c) && stack::counter_aim_ok(&g, P, ctr, &g.stack[0]),
                    kind && aim,
                    "{} at {spell}, caster {caster:?}",
                    d.name
                );
                let person = !sim_core::human::human::counter_cands(&g, P, ctr).is_empty();
                // The human UI omits its sole own spell; the predicate above still checks that controller.
                if caster != P {
                    assert_eq!(person, kind && aim, "person: {} at {spell}", d.name);
                }
            }
        }
    }
    eprintln!("Oracle restriction matrix: {n} ctr cards x 10 spells x 2 controllers");
    assert_eq!(n, 59, "review every newly added ctr card");
}

struct Cancel;
impl Human for Cancel {
    fn ask(&self, _: &Game, _: PlayerId, _: Request) -> Answer {
        Answer::Cancel
    }
    fn tell(&self, _: PlayerId, _: &'static str, _: &str) {}
}
#[test]
fn cancelled_or_unpayable_casts_leave_cards_life_and_mana_alone() {
    for cancel in [false, true] {
        let mut g = board();
        perm(&mut g, Q, "Serra Angel");
        let c = hand(&mut g, P, &["March of Otherworldly Light"])[0];
        if cancel {
            g.humans.add(P, Arc::new(Cancel));
            g.player_mut(P).pool.add('W', 10);
        } else {
            human(&mut g, vec!["Serra Angel"]);
        }
        let life = g.player(P).life;
        let pool = g.player(P).pool.total();
        let _ = sim_core::human::human::cast(&mut g, P, c, "hand");
        assert!(g.player(P).hand.contains(&c));
        assert_eq!(g.player(P).life, life);
        assert_eq!(g.player(P).pool.total(), pool);
    }
}
