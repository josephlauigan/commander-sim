//! Differential for E3a: whole seeded games of decks that carry no {C} pip, Temple, Shrine or Monument must play exactly as
//! they did on the T1 tip (same RNG draws, same decisions, same end state). `digest` hashes the end state of each game
//! (every seat: life, hand, library, graveyard, permanents, lands, treasures; the round; the winner). The expected values in
//! `EXPECT` were produced on the T1 tip (8c1908cc) with this same file; a change in any of them is a behaviour change in
//! shared mana code. Run with `-- --nocapture` and the env var `E3A_PRINT=1` to print the table instead of asserting.
mod play_common;
use play_common::*;

fn fnv(h: &mut u64, x: u64) {
    *h ^= x;
    *h = h.wrapping_mul(0x100000001b3);
}

fn digest(g: &Game) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    fnv(&mut h, g.round as u64);
    fnv(&mut h, g.winner.map_or(99, |w| w.0 as u64));
    for p in g.players.iter() {
        fnv(&mut h, p.life as u64);
        fnv(&mut h, p.treasures as u64);
        for c in p.hand.iter() {
            fnv(&mut h, c.0 as u64);
        }
        fnv(&mut h, 6);
        for c in p.library.iter() {
            fnv(&mut h, c.0 as u64);
        }
        fnv(&mut h, 7);
        for c in p.gy.iter() {
            fnv(&mut h, c.0 as u64);
        }
        fnv(&mut h, 8);
        for &m in &p.perms {
            for b in g.perm(m).name.bytes() {
                fnv(&mut h, b as u64);
            }
            fnv(&mut h, g.perm(m).tapped as u64);
        }
        for &l in &p.lands {
            fnv(&mut h, g.perm(l).card().0 as u64);
            fnv(&mut h, g.perm(l).tapped as u64);
        }
    }
    h
}

const GAMES: &[(&[&str], u64)] = &[
    (&["emet_selch_retired", "captain_sisay"], 1),
    (&["emet_selch_retired", "captain_sisay"], 2),
    (&["mikaeus_retired", "scion_dragons_retired"], 1),
    (&["mikaeus_retired", "scion_dragons_retired"], 2),
    (&["noctis_retired", "tymna_esior"], 1),
    (&["noctis_retired", "tymna_esior"], 2),
    (&["tymna_esior", "emet_selch_retired", "captain_sisay", "scion_dragons_retired"], 3),
    (&["kinnan-simic-mana-combo", "kinnan-bonder-mana-combo"], 1),
    (&["kinnan-simic-mana-combo", "chulane-bant-value-combo"], 2),
    (&["urza-mono-blue-artifacts", "krenko-mono-red-goblins"], 1),
    (&["urza-mono-blue-artifacts", "krenko-mono-red-goblins"], 2),
    (&["kraum-tymna-blue-breach-midrange", "rograkh-silas-turbo-breach"], 1),
    (&["rograkh-thrasios-creature-combo", "sisay-legends-toolbox"], 1),
    (&["marwyn-mono-green-elves", "yawgmoth-mono-black-aristocrats"], 1),
    (&["prosper-rakdos-exile-treasure", "zur-esper-enchantment-control"], 1),
    (&["atraxa-infect", "miirym-temur-dragons"], 1),
    (&["captain-america-avengers-assemble", "edgar-markov-mardu-vampires"], 1),
    (&["jin_gitaxias_retired", "mikaeus_retired"], 1),
    (&["jin_gitaxias_retired", "captain_sisay"], 2),
    (&["jin_gitaxias_retired", "urza-mono-blue-artifacts"], 3),
    (&["dack-fayden-white-stax", "emet_selch_retired"], 1),
    (&["dack-fayden-white-stax", "kinnan-simic-mana-combo"], 2),
];

fn expect() -> Vec<Option<u64>> {
    include_str!("adv_e3a_diff.expect")
        .lines()
        .map(|l| l.split_whitespace().next().and_then(|x| u64::from_str_radix(x, 16).ok()))
        .collect()
}

/// Review-time differential for E3a (22 whole games against the T1 tip 8c1908cc: identical). Not a regression test: any
/// later legitimate behaviour change in those decks moves a digest. Re-pin with `E3A_PRINT=1` (and `--ignored --nocapture`) or delete.
#[test]
#[ignore = "review-time differential pinned to the T1 tip 8c1908cc; re-pin with E3A_PRINT=1 or delete"]
fn ordinary_games_play_as_on_the_t1_tip() {
    let want = expect();
    let mut bad = vec![];
    for (i, (keys, seed)) in GAMES.iter().enumerate() {
        let g = play(keys, *seed, false);
        let d = digest(&g);
        if std::env::var("E3A_PRINT").is_ok() {
            println!(
                "DIGEST {d:016x} {} {seed} round={} perms={}",
                keys.join(","),
                g.round,
                g.players.iter().map(|p| p.perms.len() + p.lands.len()).sum::<usize>()
            );
        } else if want.get(i).copied().flatten() != Some(d) {
            bad.push(format!("{} seed {seed}: {d:016x} != {:?}", keys.join(","), want.get(i)));
        }
    }
    assert!(bad.is_empty(), "games that no longer play as on the T1 tip:\n{}", bad.join("\n"));
}
