//! Adversarial T3b differential: whole seeded games, every registered deck (JD's eight live decks and the pool decks) plus
//! listener-heavy pods, written as per-game files so the T3a tip and T3b can be compared with `diff -r`.
//!
//! Run on each build with `T3B_ADV_DIR=<dir>`; without it the test only plays the games and prints the digests.
//! (`diff -r dirA dirB`: any difference must be explained by a wipe containing a compiled non-self dies listener.)

mod play_common;
use play_common::*;

fn fnv(h: &mut u64, s: &str) {
    for b in s.bytes() {
        *h ^= b as u64;
        *h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
}

fn fingerprint(g: &Game) -> Vec<String> {
    let mut out = vec![];
    for pl in &g.players {
        let names = |v: &[sim_core::ids::CardId]| {
            let mut n: Vec<String> = v.iter().map(|&c| g.db.get(c).name.to_string()).collect();
            n.sort();
            n
        };
        out.push(format!("P{} alive={} life={} poison={}", pl.id.index(), pl.alive, pl.life, pl.poison));
        out.push(format!("hand={:?} gy={:?} exile={:?}", names(&pl.hand), names(&pl.gy), names(&pl.exile)));
        out.push(format!("library={}:{:?}", pl.library.len(), names(&pl.library)));
        let mut perms: Vec<String> = pl
            .lands
            .iter()
            .chain(pl.perms.iter())
            .map(|&m| format!("{} {} {}/{}", g.perm(m).name, g.perm(m).tapped, g.perm(m).pow, g.perm(m).tgh))
            .collect();
        perms.sort();
        out.push(format!("perms={perms:?}"));
    }
    out
}

fn run(name: &str, keys: &[&str], seed: u64, lines: &mut Vec<String>) {
    eprintln!("GAME {name}-{seed} {keys:?}");
    let g = sim_core::testkit::play(keys, seed, true);
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    let mut text = String::new();
    for l in g.log.as_ref().unwrap() {
        fnv(&mut h, l);
        text.push_str(l);
        text.push('\n');
    }
    for l in fingerprint(&g) {
        fnv(&mut h, &l);
        text.push_str(&l);
        text.push('\n');
    }
    let tail = format!("{:?} round={} work={} winner={:?}", g.rng, g.round, g.work, g.winner);
    fnv(&mut h, &tail);
    text.push_str(&tail);
    text.push('\n');
    lines.push(format!("{name} seed={seed} {:016x} rounds={} log={}", h, g.round, g.log.as_ref().unwrap().len()));
    if let Ok(dir) = std::env::var("T3B_ADV_DIR") {
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(format!("{dir}/{name}-{seed}.log"), text).unwrap();
    }
}

fn all_keys() -> Vec<&'static str> {
    let d = sim_core::testkit::decks();
    d.iter().filter(|d| d.tier.as_deref() != Some("retired")).map(|d| &*d.key).collect()
}

/// every registered deck (mine + pool) seated with the next three decks in the list, two seeds
#[test]
#[ignore = "plays about 200 full games; run on demand"]
fn every_registered_deck_in_a_rotating_pod() {
    let keys = all_keys();
    assert!(keys.len() >= 44, "{} decks", keys.len());
    let n = keys.len();
    let mut lines = vec![];
    // honour a slice of the work so it can run in parallel: T3B_ADV_PART=i/k
    let (part, parts) = match std::env::var("T3B_ADV_PART") {
        Ok(v) => {
            let (a, b) = v.split_once('/').unwrap();
            (a.parse::<usize>().unwrap(), b.parse::<usize>().unwrap())
        }
        _ => (0, 1),
    };
    for i in 0..n {
        if i % parts != part {
            continue;
        }
        let pod: Vec<&str> = (0..4).map(|k| keys[(i + k) % n]).collect();
        for seed in [910_001u64, 910_002] {
            run(&format!("rot{i:02}-{}", pod[0]), &pod, seed, &mut lines);
        }
    }
    println!("{}", lines.join("\n"));
}

/// pods built from decks that hold compiled dies listeners or wipes, many seeds: the games that can differ
#[test]
#[ignore = "plays about 200 full games; run on demand"]
fn listener_and_wipe_heavy_pods() {
    let pods: Vec<(&str, Vec<&str>)> = vec![
        ("jd-listeners", vec!["thraximundar", "bontu", "yawgmoth-mono-black-aristocrats", "korvold-jund-sacrifice"]),
        (
            "vamp-aristo",
            vec![
                "edgar-markov-mardu-vampires",
                "teysa-orzhov-aristocrats",
                "tergrid-mono-black-disruption",
                "meren-golgari-recursion",
            ],
        ),
        (
            "wipes",
            vec![
                "zur-esper-enchantment-control",
                "brago-azorius-blink-control",
                "dack-fayden-white-stax",
                "emet_selch",
            ],
        ),
        (
            "mixed",
            vec![
                "thraximundar",
                "edgar-markov-mardu-vampires",
                "zur-esper-enchantment-control",
                "tergrid-mono-black-disruption",
            ],
        ),
        ("mine", vec!["karn_reforged", "emiel", "scion", "tymna_esior"]),
        ("mine2", vec!["sheoldred_unused_placeholder", "ulamog", "emet_selch", "bontu"]),
    ];
    let mut lines = vec![];
    for (name, keys) in &pods {
        if keys.iter().any(|k| sim_core::testkit::decks().iter().all(|d| &*d.key != *k)) {
            continue;
        }
        for s in 0..8u64 {
            run(&format!("{name}"), keys, 920_000 + s, &mut lines);
        }
    }
    println!("{}", lines.join("\n"));
}

fn lcg(x: &mut u64) -> u64 {
    *x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    *x >> 33
}

/// random pods of four distinct decks drawn from all registered decks (`all`) or from the listener / sacrifice / wipe
/// decks (`heavy`); T3B_ADV_N games each
#[test]
#[ignore = "plays about 200 full games; run on demand"]
fn random_pods() {
    let n_games: usize = std::env::var("T3B_ADV_N").ok().and_then(|v| v.parse().ok()).unwrap_or(40);
    let all = all_keys();
    let heavy: Vec<&str> = [
        "thraximundar",
        "bontu",
        "emet_selch",
        "ulamog",
        "edgar-markov-mardu-vampires",
        "teysa-orzhov-aristocrats",
        "tergrid-mono-black-disruption",
        "yawgmoth-mono-black-aristocrats",
        "korvold-jund-sacrifice",
        "meren-golgari-recursion",
        "zur-esper-enchantment-control",
        "brago-azorius-blink-control",
        "dack-fayden-white-stax",
        "kaalia-mardu-creature-cheat",
        "yuriko-dimir-ninjas",
        "atraxa-infect",
        "miirym-temur-dragons",
        "lathril-golgari-elves",
        "prosper-rakdos-exile-treasure",
        "sythis-selesnya-enchantress",
    ]
    .into_iter()
    .filter(|k| all.contains(k))
    .collect();
    let mut lines = vec![];
    for (label, pool, seed0) in [("all", &all, 930_000u64), ("heavy", &heavy, 940_000u64)] {
        let mut st = seed0;
        for i in 0..n_games {
            let mut pod: Vec<&str> = vec![];
            while pod.len() < 4 {
                let k = pool[(lcg(&mut st) as usize) % pool.len()];
                if !pod.contains(&k) {
                    pod.push(k);
                }
            }
            run(&format!("rnd{label}{i:03}"), &pod, seed0 + i as u64, &mut lines);
        }
    }
    println!("{}", lines.join("\n"));
}
