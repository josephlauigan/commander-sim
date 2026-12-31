//! compare.py's reports: the strength axes and the per-axis table of a paired run, the verdict, and the deck
//! analysis (--analyze). Same layout and wording as the Python harness.

use crate::play::{GameOut, PlayerOut};
use crate::stats::{Counter, Moments};
use std::collections::{BTreeMap, HashSet};

pub struct Metric {
    pub key: &'static str,
    pub label: &'static str,
    pub axis: &'static str,
    /// is a higher value better?
    pub up: bool,
    /// None: every deck; Some(deck): that deck only
    pub only: Option<&'static str>,
}

const fn m(key: &'static str, label: &'static str, axis: &'static str, up: bool, only: Option<&'static str>) -> Metric {
    Metric { key, label, axis, up, only }
}

/// compare.METRICS: (key, label, axis, which direction is better, applies to)
pub const METRICS: [Metric; 24] = [
    m("win", "Win rate", "Outcome", true, None),
    m("survived", "Rounds survived (or game length)", "Outcome", true, None),
    m("mulls", "Extra mulligans per game", "Mana & consistency", false, None),
    m("land_miss", "Missed land drops, turns 1-5", "Mana & consistency", false, None),
    m("mana_T4", "Mana available on your turn 4", "Mana & consistency", true, None),
    m("mana_T6", "Mana available on your turn 6", "Mana & consistency", true, None),
    m("plan_reached", "Games where the game plan came online", "Speed", true, None),
    m("plan_turn", "Turn the game plan came online", "Speed", false, None),
    m("cmd_turn", "Turn the commander first resolved", "Speed", false, None),
    m("cards_drawn", "Cards drawn per game (incl. draw step)", "Card flow", true, None),
    m("tutored", "Tutors resolved per game", "Card flow", true, None),
    m("spells_cast", "Spells cast per game", "Card flow", true, None),
    m("counters", "Counterspells cast", "Interaction", true, None),
    m("removal", "Spot removal cast", "Interaction", true, None),
    m("wipes", "Board wipes cast", "Interaction", true, None),
    m("protection", "Protection used (HI/sac/Tidebinder/counter-war)", "Resilience", true, None),
    m("threats_lost", "Your key permanents removed by opponents", "Resilience", false, None),
    m("countered", "Your spells countered", "Resilience", false, None),
    m("dmg_dealt", "Damage dealt to opponents per game", "Threat & pressure", true, None),
    m("dmg_combat", "  ...of which combat damage", "Threat & pressure", true, None),
    m("dmg_burn", "  ...of which magecraft / burn", "Threat & pressure", true, None),
    m("dmg_drain", "  ...of which drain triggers", "Threat & pressure", true, None),
    m("dmg_aether", "  ...of which Aetherflux shots", "Threat & pressure", true, None),
    m("dmg_triggers", "  ...of which other triggers", "Threat & pressure", true, None),
];

/// compare.PLAN: what "the game plan came online" means for each deck
pub fn plan_text(deck: &str) -> &'static str {
    match deck {
        "yshtola" => "first drain from Y'shtola's cast trigger",
        "sheoldred" => "first opponent drained by Sheoldred",
        "sephfs" => "Sephiroth flipped (the fourth drain of a turn)",
        "cloud" => "first attack by an equipped Cloud",
        "tymna_esior" => "first combo attempt",
        "thrasios" | "kraum" => "first Tymna draw, or the infinite-mana combo going off",
        "yoshimaru" => "first Tymna draw, or a combo going off",
        "najeela" => "first WUBRG extra combat",
        _ => "",
    }
}

fn axis_note(axis: &str) -> &'static str {
    match axis {
        "Outcome" => "the bottom line; everything else explains why it moved.",
        "Mana & consistency" => {
            "can the deck cast its spells on time? Missed land drops and low mana stall everything else."
        }
        "Speed" => "how fast the deck does the thing it is built to do.",
        "Card flow" => "how many resources the deck sees; more cards seen means more options and fewer dead draws.",
        "Interaction" => "how often the deck answers what opponents do.",
        "Resilience" => "how well the plan survives opposing interaction.",
        "Threat & pressure" => "how much the deck pushes the game toward a win.",
        _ => "",
    }
}

/// compare.plan_turn: the turn the deck's plan came online (None, or 0, if it never did)
pub fn plan_turn(me: &PlayerOut, deck: &str) -> Option<u32> {
    let ms = |k: &str| me.milestone.get(k).copied();
    let t = match deck {
        "najeela" => ms("act"),
        "yshtola" => ms("yshtola"),
        "sheoldred" => ms("sheoldred"),
        "sephfs" => ms("sephfs"),
        "cloud" => ms("cloud"),
        // the Tymna partner decks: Tymna's first draw, or the deck's combo going off, whichever is first
        "thrasios" | "kraum" | "yoshimaru" => {
            match (ms("tymna").filter(|&t| t != 0), ms("combo").filter(|&t| t != 0)) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            }
        }
        _ => ms("combo"),
    };
    t.filter(|&t| t != 0)
}

/// compare.axis_values: one game's value on each strength axis, for player `me` playing `deck`
pub fn axis_values(g: &GameOut, me: usize, deck: &str) -> Vec<(&'static str, f64)> {
    let p = &g.players[me];
    let s = |k: &str| p.stat(k) as f64;
    let tide: i64 = p.stats.iter().filter(|(k, _)| k.starts_with("tide_")).map(|(_, v)| *v).sum();
    let mut v = vec![
        ("win", if g.winner == Some(me) { 1.0 } else { 0.0 }),
        ("survived", p.stats.get("elim_round").map_or(g.round as f64, |&x| x as f64)),
        ("mulls", s("mulls")),
        ("land_miss", s("land_miss")),
        ("cards_drawn", s("cards_drawn")),
        ("tutored", s("tutored")),
        ("spells_cast", s("spells_cast")),
        ("counters", s("counters_cast")),
        ("removal", s("removal_cast")),
        ("wipes", s("wipes_cast")),
        ("protection", (p.stat("hi_used") + p.stat("sac_saves") + p.stat("counterwar_won") + tide) as f64),
        ("threats_lost", s("threats_lost")),
        ("countered", s("spells_countered")),
        ("dmg_dealt", s("dmg_dealt")),
    ];
    if p.stat("had_T4") != 0 {
        v.push(("mana_T4", s("mana_T4")));
    }
    if p.stat("had_T6") != 0 {
        v.push(("mana_T6", s("mana_T6")));
    }
    for (k, src) in [
        ("dmg_combat", "dmgk_combat"),
        ("dmg_burn", "dmgk_burn"),
        ("dmg_drain", "dmgk_drain"),
        ("dmg_aether", "dmgk_aether"),
        ("dmg_triggers", "dmgk_triggers"),
    ] {
        v.push((k, s(src)));
    }
    let plan = plan_turn(p, deck);
    v.push(("plan_reached", if plan.is_some() { 1.0 } else { 0.0 }));
    if let Some(t) = plan {
        v.push(("plan_turn", t as f64));
    }
    if let Some(&t) = p.milestone.get("cmd_cast") {
        v.push(("cmd_turn", t as f64));
    }
    v
}

/// one run's per-axis sums, keyed by metric
pub type Axes = BTreeMap<&'static str, Moments>;

/// compare.verdict: the one-line conclusion of a paired run
pub fn verdict(deltas: &[f64], ses: &[f64], profiles: &[String]) -> String {
    let clear: Vec<bool> = deltas.iter().zip(ses).map(|(d, s)| d.abs() > 2.0 * s).collect();
    if deltas.len() == 1 {
        if !clear[0] {
            return "NO CLEAR EFFECT (within noise)".into();
        }
        let w = if deltas[0] > 0.0 { "BETTER" } else { "WORSE" };
        return format!("{w} under the {} profile (the only one run)", profiles[0]);
    }
    let same_sign = deltas.iter().all(|d| *d > 0.0) || deltas.iter().all(|d| *d <= 0.0);
    if clear.iter().all(|&c| c) && same_sign {
        return if deltas[0] > 0.0 { "BETTER under both profiles" } else { "WORSE under both profiles" }.into();
    }
    if clear.iter().all(|&c| c) {
        return "TABLE-DEPENDENT (clear under both profiles, but in opposite directions)".into();
    }
    if let Some(i) = clear.iter().position(|&c| c) {
        let w = if deltas[i] > 0.0 { "BETTER" } else { "WORSE" };
        return format!("LEANS {w} (clear only under {}; rerun with a larger --n to confirm)", profiles[i]);
    }
    "NO CLEAR EFFECT (within noise)".into()
}

/// compare.axis_report: per-axis table, baseline -> variant for each profile; * marks a change beyond noise (2 SE).
/// pairs: (profile, baseline axes, variant axes)
pub fn axis_report(deck: &str, pairs: &[(String, Axes, Axes)], lookahead: bool) {
    let profs: Vec<&String> = pairs.iter().map(|p| &p.0).collect();
    println!("\n--- What changed, by strength axis ({deck}) ---");
    println!("  Each cell: current -> new, change, and the noise band (±2 standard errors) for that change.");
    println!("  * = the change is larger than its noise band, so it is unlikely to be luck.");
    println!("  game plan for {deck}: {}", plan_text(deck));
    let heads: Vec<String> = profs.iter().map(|p| format!("{:^39}", format!("[{p}]"))).collect();
    println!("    {:48} {}", "", heads.join("   "));
    // (axis, label, good) -> profiles, in the order found
    let mut moved: Vec<((&str, &str, bool), Vec<String>)> = vec![];
    let mut cur_axis: Option<&str> = None;
    for mt in &METRICS {
        if let Some(o) = mt.only
            && o != deck
        {
            continue;
        }
        let mean0 = |a: &Axes| a.get(mt.key).map_or(0.0, |x| x.mean());
        if mt.key.starts_with("dmg_")
            && mt.key != "dmg_dealt"
            && pairs.iter().all(|(_, b, v)| mean0(b) == 0.0 && mean0(v) == 0.0)
        {
            continue;
        }
        let mut cells = vec![];
        for (prof, b, v) in pairs {
            let (Some(ab), Some(av)) = (b.get(mt.key), v.get(mt.key)) else {
                cells.push(format!("{:>36}", "n/a"));
                continue;
            };
            let d = av.mean() - ab.mean();
            let se = (ab.var() / ab.n as f64 + av.var() / av.n as f64).sqrt();
            let sig = se > 0.0 && d.abs() > 2.0 * se;
            let pctfmt = matches!(mt.key, "win" | "plan_reached");
            let f = |x: f64| if pctfmt { format!("{:5.1}%", 100.0 * x) } else { format!("{x:6.2}") };
            let dd = if pctfmt { format!("{:+.1}pt", 100.0 * d) } else { format!("{d:+.2}") };
            let nz = if pctfmt { format!("±{:.1}", 200.0 * se) } else { format!("±{:.2}", 2.0 * se) };
            cells.push(format!("{} -> {} {dd:>7} {nz:>6}{}", f(ab.mean()), f(av.mean()), if sig { "*" } else { " " }));
            if sig {
                let good = (d > 0.0) == mt.up;
                let key = (mt.axis, mt.label, good);
                match moved.iter_mut().find(|x| x.0 == key) {
                    Some(x) => x.1.push(prof.clone()),
                    None => moved.push((key, vec![prof.clone()])),
                }
            }
        }
        if cur_axis != Some(mt.axis) {
            println!("\n  {}", mt.axis);
            cur_axis = Some(mt.axis);
        }
        println!("    {:48} {}", mt.label, cells.join("   "));
    }
    println!("\n--- Reading it ---");
    if moved.is_empty() {
        let wh = if pairs.len() > 1 {
            "under either profile".to_string()
        } else {
            format!("under the {} profile", pairs[0].0)
        };
        let more = format!(
            "about 4x the games halves the noise{}",
            if lookahead { " (--ai adaptive makes that cheap)" } else { "" }
        );
        println!("  No axis moved beyond noise {wh}: the swap is roughly a like-for-like");
        println!("  trade in this pod, or the new card rarely matters. To resolve smaller effects, {more}.");
        return;
    }
    let mut by_axis: Vec<(&str, Vec<(&str, bool, &Vec<String>)>)> = vec![];
    for ((axis, label, good), ps) in &moved {
        match by_axis.iter_mut().find(|x| x.0 == *axis) {
            Some(x) => x.1.push((label, *good, ps)),
            None => by_axis.push((axis, vec![(label, *good, ps)])),
        }
    }
    for (axis, items) in &by_axis {
        println!("  {axis}: {}", axis_note(axis));
        for (label, good, ps) in items {
            let wh =
                if ps.len() == profs.len() { "both profiles".to_string() } else { format!("{} profile only", ps[0]) };
            println!("    {:6} - {label} ({wh})", if *good { "better" } else { "worse" });
        }
    }
    println!("  With ~40 checks per run, one or two stars can appear by chance; trust the ones that show");
    println!("  up under both profiles, or that line up with the card's job.");
    println!("  Note: per-game counts rise with game length, so check 'Rounds survived' before reading");
    println!("  more cards drawn or more spells cast as a pure gain.");
}

// ------------------------------------------------------------------ deck analysis (--analyze)
pub const KINDS: [&str; 9] =
    ["combat", "burn", "drain", "aether", "triggers", "combo", "commander damage", "decked", "other"];
/// the turn-4 and turn-8 snapshots (stat key, the flag saying the snapshot was taken)
const SNAPS: [(&str, &str); 6] = [
    ("mana_T4", "had_T4"),
    ("mana_T8", "had_T8"),
    ("lands_T4", "had_T4"),
    ("lands_T8", "had_T8"),
    ("hand_T4", "had_T4"),
    ("hand_T8", "had_T8"),
];
const DMG_KINDS: [&str; 5] = ["combat", "burn", "drain", "aether", "triggers"];

/// How a run's games ended, for the "Game ends" line: independent counts. `timeout` is `wintype == "timeout"`
/// (the round-cap tiebreak); `step_cap` is `GameOut.stopped` (the engine ran out of work: such a game usually also
/// ends as a timeout, but is counted on its own); `no_winner` is `winner == None` (a mutual elimination, wintype
/// damage, never a timeout); `draw` is `wintype == "draw"` (CR 104.4b: a mandatory loop, no winner). A game can be in
/// more than one. Read from finished games only: no RNG, no change to any game.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct GameEnds {
    pub n: u64,
    pub timeout: u64,
    pub step_cap: u64,
    pub no_winner: u64,
    pub draw: u64,
}

impl GameEnds {
    pub fn add(&mut self, g: &GameOut) {
        self.n += 1;
        self.timeout += (g.wintype == Some("timeout")) as u64;
        self.step_cap += g.stopped as u64;
        self.no_winner += g.winner.is_none() as u64;
        self.draw += (g.wintype == Some("draw")) as u64;
    }

    pub fn any(&self) -> bool {
        self.timeout + self.step_cap + self.no_winner != 0
    }

    /// The summary line: always for a 2-seat run, for a 4-seat run only when a count is non-zero (so a Commander
    /// report with none reads exactly as before).
    pub fn line(&self, duel: bool) -> Option<String> {
        (duel || self.any()).then(|| format!("Game ends: {}", self.text()))
    }

    /// the counts alone, as `line` and the paired A/B arms print them
    pub fn text(&self) -> String {
        let draw = if self.draw == 0 { String::new() } else { format!(", draws {}", self.draw) };
        format!(
            "timeout {} ({:.1}%), engine step cap {}, no winner {}{draw}",
            self.timeout,
            100.0 * self.timeout as f64 / self.n.max(1) as f64,
            self.step_cap,
            self.no_winner
        )
    }
}

/// compare.analysis_record
#[derive(Default)]
pub struct Analysis {
    pub n: i64,
    pub win: i64,
    pub ends: GameEnds,
    pub wintype: Counter<String>,
    pub kills: Counter<&'static str>,
    /// (who eliminated the deck, how)
    pub death: Counter<(String, String)>,
    pub death_round: i64,
    pub survived: i64,
    pub plan: Counter<u32>,
    /// the turn the commander first resolved
    pub cmd: Counter<u32>,
    /// creatures sacrificed (all games) and games in which Sephiroth flipped
    pub sacs: i64,
    pub flips: i64,
    /// the Underworld Breach line: games with the pieces held / dry run tried / passed / executed / won, and the
    /// shortfall of the last failed dry run (index: none, mana, blue, fuel, storm)
    pub bl: [i64; 5],
    pub bl_short: [i64; 5],
    pub seen: Counter<String>,
    pub cast: Counter<String>,
    pub win_seen: Counter<String>,
    pub win_cast: Counter<String>,
    /// sum of the own-turn counts at which each card was first cast (over the games it was cast in)
    pub cast_round: Counter<String>,
    /// (sum, games) of the mana / lands / hand-size snapshots at turns 4 and 8, by stat key
    pub snap: std::collections::BTreeMap<&'static str, (i64, i64)>,
    pub lost: Counter<String>,
    pub dmg: Counter<&'static str>,
    /// the partner decks' `ty_` counters, summed over games
    pub ty: std::collections::BTreeMap<String, i64>,
}

impl Analysis {
    /// compare.analysis_add: one finished game, from `deck`'s point of view
    pub fn add(&mut self, g: &GameOut, deck: &str) {
        let Some(mi) = g.player(deck) else { return };
        let me = &g.players[mi];
        let won = g.winner == Some(mi);
        self.n += 1;
        self.win += won as i64;
        self.ends.add(g);
        if won {
            self.wintype.add(g.wintype_or_damage().to_string(), 1);
        }
        for k in KINDS {
            self.kills.add(k, me.stat(&format!("kills_{k}")));
        }
        for k in DMG_KINDS {
            self.dmg.add(k, me.stat(&format!("dmgk_{k}")));
        }
        for (k, v) in &me.stats {
            if k.starts_with("ty_")
                || k.starts_with("gl_")
                || k.starts_with("jr_garland")
                || k.starts_with("fc_")
                || *k == "jr_tymna_draws"
                || k.starts_with("sf_")
                || *k == "creatures_sacrificed"
                || *k == "rean_resolved"
                || *k == "rean_cast"
            {
                *self.ty.entry(k.to_string()).or_insert(0) += v;
            }
        }
        let elim = me.stats.get("elim_round").copied().unwrap_or(g.round as i64);
        if !me.alive {
            let who = me.killer.map_or("self".to_string(), |k| g.players[k].key.to_string());
            let how = if me.death_kind.is_empty() { "other" } else { me.death_kind };
            self.death.add((who, how.to_string()), 1);
            self.death_round += elim;
        }
        self.survived += elim;
        if let Some(t) = plan_turn(me, deck) {
            self.plan.add(t, 1);
        }
        if let Some(&t) = me.milestone.get("cmd_cast") {
            self.cmd.add(t, 1);
        }
        self.sacs += me.stat("creatures_sacrificed");
        self.flips += (me.stat("seph_flips") != 0) as i64;
        for (i, k) in ["bl_held", "bl_dry", "bl_pass", "breach_line", "bl_won"].into_iter().enumerate() {
            self.bl[i] += (me.stat(k) != 0) as i64;
        }
        self.bl_short[me.stat("bl_short").clamp(0, 4) as usize] += 1;
        let mut seen: HashSet<&str> = me.seen.iter().map(|s| s.as_str()).collect();
        seen.extend(me.cast.iter().map(|s| s.as_str()));
        for n in seen {
            self.seen.add(n.to_string(), 1);
            self.win_seen.add(n.to_string(), won as i64);
        }
        let cast: HashSet<&str> = me.cast.iter().map(|s| s.as_str()).collect();
        for n in cast {
            self.cast.add(n.to_string(), 1);
            self.win_cast.add(n.to_string(), won as i64);
        }
        for (n, t) in &me.cast_turns {
            self.cast_round.add(n.clone(), *t as i64);
        }
        for (k, had) in SNAPS {
            if me.stat(had) != 0 {
                let e = self.snap.entry(k).or_insert((0, 0));
                e.0 += me.stat(k);
                e.1 += 1;
            }
        }
        for (n, k) in &me.lost {
            self.lost.add(n.clone(), *k as i64);
        }
    }
}

/// what the card report needs to know about a card
pub struct CardInfo {
    pub name: String,
    pub land: bool,
    /// a reactive card: counterspell, protection held for a response, Tidebinder-style
    pub held: bool,
}

/// compare.print_analysis. name_of maps a pool deck's key to its display name; `fmt` is the table's format (its seat
/// count is the baseline).
pub fn print_analysis(
    deck: &str,
    cards: &[CardInfo],
    r: &Analysis,
    profile: &str,
    ai: &str,
    name_of: &dyn Fn(&str) -> String,
    fmt: &sim_core::format::Format,
) {
    let nn = r.n;
    let n = nn as f64;
    let base = r.win as f64 / n;
    let label = crate::duel::ai_label(fmt).map(|l| format!("; {l}")).unwrap_or_default();
    println!("\n=========== {deck} analysis [{profile} profile, {ai} AI, {nn} games{label}] ===========");
    println!(
        "Win rate {:.1}%   ({})   average rounds survived {:.1}",
        100.0 * base,
        crate::duel::baseline_text(fmt.seats),
        r.survived as f64 / n
    );
    if let Some(l) = r.ends.line(crate::duel::is_duel(fmt)) {
        println!("{l}");
    }

    println!("\n-- How it wins --");
    if r.win != 0 {
        for (k, v) in r.wintype.most_common() {
            println!("  {k:10} {:5.1}% of wins", (100 * v) as f64 / r.win as f64);
        }
    }
    let tk = r.kills.total();
    if tk != 0 {
        println!("  Opponents it eliminated: {:.2} per game, by", tk as f64 / n);
        for (k, v) in r.kills.most_common() {
            if v != 0 {
                println!("    {k:17} {:5.1}%", (100 * v) as f64 / tk as f64);
            }
        }
    }
    let td = r.dmg.total();
    if td != 0 {
        println!("  Damage dealt per game: {:.1}, from", td as f64 / n);
        for (k, v) in r.dmg.most_common() {
            if v != 0 {
                println!("    {k:17} {:6.1}  ({:.0}%)", v as f64 / n, (100 * v) as f64 / td as f64);
            }
        }
    }

    if deck_is_garland(r) {
        let get = |k: &str| r.ty.get(k).copied().unwrap_or(0) as f64;
        println!("\n-- Garland --");
        println!(
            "  Garland entries per game {:.2} (cast {:.2}, token copies {:.2})",
            get("gl_entries") / n,
            get("gl_casts") / n,
            get("gl_copies") / n
        );
        println!(
            "  Steals per game {:.2}; a steal lasts {:.2} rounds on average; steals ended by the crown moving {:.2} per game",
            get("jr_garland_steals") / n,
            get("jr_garland_rounds") / get("jr_garland_back").max(1.0),
            get("jr_garland_back") / n
        );
        println!(
            "  Crown changes per game {:.2}; we became the monarch {:.2} times per game",
            get("gl_crown_changes") / n,
            get("gl_we_monarch") / n
        );
        println!(
            "  Damage by stolen creatures per game {:.2} (a stolen creature hit a player {:.2} times per game)",
            get("jr_garland_dmg") / n,
            get("jr_garland_hit") / n
        );
        println!(
            "  steals ended because the creature left: {:.2} per game; took the crown back (ended steals): {:.2} per game",
            get("jr_garland_gone") / n,
            get("jr_garland_back_me") / n
        );
        let mut took: Vec<(&String, &i64)> = r.ty.iter().filter(|x| x.0.starts_with("jr_garland_took:")).collect();
        took.sort_by(|a, b| b.1.cmp(a.1));
        for (k, v) in took.into_iter().take(8) {
            println!("    stole {} {:.2} per game", &k["jr_garland_took:".len()..], *v as f64 / n);
        }
    }

    if deck_is_crystal(r) {
        let get = |k: &str| r.ty.get(k).copied().unwrap_or(0) as f64;
        println!("\n-- The Fire Crystal --");
        println!("  The Crystal was in play in {:.1}% of the games", 100.0 * get("fc_seen") / n);
        println!(
            "  End-of-turn windows with {{4}}{{R}}{{R}} ready per game {:.2}; activations per game {:.2} (end of turn {:.2}, a win {:.2}); turns the hold was offered per game {:.2}",
            get("fc_eot_ready") / n,
            get("fc_acts") / n,
            get("fc_acts_eot") / n,
            get("fc_acts_win") / n,
            get("fc_hold") / n
        );
        println!(
            "  Average worth of an end-of-turn copy {:.2} (`copy_value`, in units of a card kept in hand: 1.5)",
            get("fc_value10") / 10.0 / get("fc_acts_eot").max(1.0)
        );
        let mut copied: Vec<(&String, &i64)> = r.ty.iter().filter(|x| x.0.starts_with("fc_copy:")).collect();
        copied.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        for (k, v) in copied.into_iter().take(8) {
            println!("    copied {} {:.2} per game", &k["fc_copy:".len()..], *v as f64 / n);
        }
    }

    if deck_is_sephfs(r) {
        let get = |k: &str| r.ty.get(k).copied().unwrap_or(0) as f64;
        println!("\n-- Sephiroth --");
        println!(
            "  Flips per game {:.3} (games with a flip {:.1}%); first flip on round {:.2} on average",
            get("sf_flips") / n,
            100.0 * get("sf_first_flips") / n,
            get("sf_first_flip_round") / get("sf_first_flips").max(1.0)
        );
        println!(
            "  Emblem drains per game {:.2}; cards drawn by Sephiroth per game {:.2}; creatures sacrificed per game {:.2}",
            get("sf_emblem_drains") / n,
            get("sf_seph_draws") / n,
            get("creatures_sacrificed") / n
        );
        println!(
            "  Wipes cast per game {:.2} (Extinction Event, Necromantic Selection, Blood on the Snow, Living Death); Pestilence activations {:.2}",
            get("sf_wipes") / n,
            get("sf_pestilence") / n
        );
        println!(
            "  Creatures stolen per game {:.2}: reanimation spells {:.2}, Grave Betrayal {:.2}, Dread Slaver {:.2}, prepared Reanimate {:.2}; Kaya's Ghostform returns {:.2}; Rabid Attack draws {:.2}",
            get("sf_steals") / n,
            get("rean_resolved") / n,
            get("sf_betrayals") / n,
            get("sf_slaver") / n,
            get("sf_reanimate") / n,
            get("sf_ghostform") / n,
            get("sf_rabid_draws") / n
        );
    }

    if r.ty.keys().any(|k| {
        !k.starts_with("sf_") && k != "creatures_sacrificed" && !k.starts_with("rean_") && !k.starts_with("fc_")
    }) && !deck_is_garland(r)
    {
        println!("\n-- Partner decks (Tymna) --");
        let get = |k: &str| r.ty.get(k).copied().unwrap_or(0) as f64;
        println!(
            "  Tymna cards drawn per game {:.2}; Tymna turns per game {:.2}; opponents hit per Tymna turn {:.2}",
            get("jr_tymna_draws") / n,
            get("ty_tymna_turns") / n,
            get("ty_opps_hit") / get("ty_tymna_turns").max(1.0)
        );
        println!("  Thrasios activations per game {:.2}", get("ty_thrasios_acts") / n);
        let worn = ["commander", "flier", "ballista", "other"].map(|k| get(&format!("ty_eq_{k}")));
        if worn.iter().sum::<f64>() > 0.0 {
            // the yoshimaru seat only: who wears each Equipment as an equip or a free attach (Kor Outfitter, Ardenn) resolves;
            // the Swiftfoot Boots equip (pool.rs) and Mithril Coat's own attach are not counted
            println!(
                "  Equipment worn per game (as worn): commander {:.2}, flier {:.2}, Walking Ballista {:.2}, other {:.2}; protection from white on Ballista {:.2}",
                worn[0] / n,
                worn[1] / n,
                worn[2] / n,
                worn[3] / n,
                get("ty_eq_pw_ballista") / n
            );
        }
        let mut th: Vec<(&String, &i64)> = r.ty.iter().filter(|x| x.0.starts_with("ty_th_")).collect();
        th.sort();
        for (k, v) in th {
            println!("    {k} per game {:.2}", *v as f64 / n);
        }
        for who in ["Tymna_the_Weaver", "Thrasios", "Kraum"] {
            let c = get(&format!("ty_tn_{who}"));
            if c > 0.0 {
                println!(
                    "  {who} lands on turn {:.2} (in {:.0}% of games)",
                    get(&format!("ty_tt_{who}")) / c,
                    100.0 * c / n
                );
            }
        }
    }

    println!("\n-- How it loses --");
    let nd = r.death.total();
    if nd != 0 {
        println!(
            "  Eliminated in {:.1}% of games, on average in round {:.1}",
            (100 * nd) as f64 / n,
            r.death_round as f64 / nd as f64
        );
        for ((who, how), v) in r.death.most_common().into_iter().take(8) {
            let who = if !crate::decks::MINE.contains(&who.as_str()) && who != "self" { name_of(&who) } else { who };
            println!("    by {who:8} via {how:17} {:5.1}% of games", (100 * v) as f64 / n);
        }
    }

    println!("\n-- Game plan timing --");
    println!("  Plan: {}", plan_text(deck));
    let mut cum = 0;
    let pn = r.plan.total();
    let mut line = vec![];
    for t in 0..13u32 {
        cum += r.plan.get(&t); // from turn 0, so a turn-1 plan counts
        if t >= 2 {
            line.push(format!("T{t} {:.0}%", (100 * cum) as f64 / n));
        }
    }
    println!("  Online by turn:  {}", line.join("  "));
    println!("  Online at all: {:.1}% of games", (100 * pn) as f64 / n);
    print_speed(r);
    let has = |n: &str| cards.iter().any(|c| c.name == n);
    if has("Underworld Breach") && (has("Brain Freeze") || has("Grapeshot")) {
        let [held, dry, pass, exec, won] = r.bl;
        let pc = |v: i64| (100 * v) as f64 / n;
        println!("  Breach line: Breach and a storm card held on our turn in {:.1}% of games", pc(held));
        println!(
            "    dry run tried in {:.1}%, passed in {:.1}%, executed in {:.1}%, won (table dead or decked) in {:.1}%",
            pc(dry),
            pc(pass),
            pc(exec),
            pc(won)
        );
        let [_, m, b, f, s] = r.bl_short;
        println!(
            "    last failed dry run fell short of: mana {:.1}%, blue mana {:.1}%, graveyard fuel {:.1}%, storm count / other {:.1}% of games",
            pc(m),
            pc(b),
            pc(f),
            pc(s)
        );
    }
    if has("Sephiroth, Fabled SOLDIER // Sephiroth, One-Winged Angel") {
        println!(
            "  Sacrifices: {:.2} creatures per game; Sephiroth flipped to One-Winged Angel in {:.1}% of games",
            r.sacs as f64 / n,
            (100 * r.flips) as f64 / n
        );
    }

    println!("\n-- Card report (correlation, not causation: see notes) --");
    // (name, seen, cast, won when cast, lost, held)
    struct Row<'a> {
        name: &'a str,
        seen: i64,
        cast: i64,
        win_cast: i64,
        lost: i64,
        held: bool,
    }
    let rows: Vec<Row> = cards
        .iter()
        .filter(|c| !c.land)
        .map(|c| Row {
            name: &c.name,
            seen: r.seen.get(&c.name),
            cast: r.cast.get(&c.name),
            win_cast: r.win_cast.get(&c.name),
            lost: r.lost.get(&c.name),
            held: c.held,
        })
        .collect();
    let minn = std::env::var("CARD_REPORT_MIN").ok().and_then(|v| v.parse().ok()).unwrap_or(100.max(nn / 50)); // the env var: a small diagnostic run
    let mut rated: Vec<&Row> = rows.iter().filter(|x| x.cast >= minn).collect();
    let wr = |x: &Row| x.win_cast as f64 / x.cast as f64;
    rated.sort_by(|a, b| (-wr(a)).partial_cmp(&-wr(b)).unwrap());
    let trunc = |s: &str| s.chars().take(42).collect::<String>();
    let fmt = |x: &Row| {
        format!(
            "    {:42} cast in {:5.1}% of games, win rate when cast {:5.1}% ({:+.1})",
            trunc(x.name),
            (100 * x.cast) as f64 / n,
            (100 * x.win_cast) as f64 / x.cast as f64,
            100.0 * (x.win_cast as f64 / x.cast as f64 - base)
        )
    };
    println!("  Highest win rate when cast (cast in at least {minn} games):");
    for x in rated.iter().take(10) {
        println!("{}", fmt(x));
    }
    println!("  Lowest win rate when cast:");
    for x in rated.iter().skip(rated.len().saturating_sub(10)).rev() {
        println!("{}", fmt(x));
    }
    let ratio = |x: &Row| x.cast as f64 / x.seen as f64;
    let mut dead: Vec<&Row> = rows.iter().filter(|x| x.seen >= minn && ratio(x) < 0.5).collect();
    dead.sort_by(|a, b| ratio(a).partial_cmp(&ratio(b)).unwrap());
    println!("  Often stuck in hand (drawn, but cast in under half of those games):");
    for x in dead.iter().take(12) {
        let why = if x.held {
            " [reactive: only cast in response]"
        } else if x.cast == 0 {
            " [never cast by the sim: untagged]"
        } else {
            ""
        };
        println!(
            "    {:42} cast {:5.1}% of the games it was drawn{why}",
            trunc(x.name),
            (100 * x.cast) as f64 / x.seen.max(1) as f64
        );
    }
    let mut lost: Vec<&Row> = rows.iter().filter(|x| x.lost != 0).collect();
    lost.sort_by(|a, b| b.lost.cmp(&a.lost));
    if !lost.is_empty() {
        println!("  Most often removed by opponents (per game):");
        for x in lost.iter().take(8) {
            println!("    {:42} {:.2}", trunc(x.name), x.lost as f64 / n);
        }
    }
    println!("\n  Notes: a high win rate when cast can mean the card helps, or that it only gets cast in");
    println!("  games that were already going well (expensive cards, finishers). Low numbers on cheap cards");
    println!("  that are cast early are the most telling. Use the list to pick swaps, then confirm each one");
    println!("  with a normal paired comparison.");
}

#[cfg(test)]
#[path = "adv_yoshimaru_report.rs"]
mod adv_yoshimaru_report; // independent reviewer's tests (test-only declaration)

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    fn ended(winner: Option<usize>, wintype: Option<&'static str>, stopped: bool) -> GameOut {
        GameOut { winner, wintype, round: 20, stopped, players: vec![], log: None }
    }

    #[test]
    fn game_ends_line_for_two_seats_and_four_seats() {
        let zero = GameEnds::default();
        let zero_text = "timeout 0 (0.0%), engine step cap 0, no winner 0";
        assert_eq!(zero.text(), zero_text);
        assert_eq!(zero.line(true), Some(format!("Game ends: {zero_text}")));
        assert_eq!(zero.line(false), None);
        // a Commander tally with only ordinary wins prints nothing extra
        let mut plain = GameEnds::default();
        plain.add(&ended(Some(2), Some("damage"), false));
        assert_eq!(plain.line(false), None);

        let mut e = GameEnds::default();
        for g in [
            ended(Some(0), Some("damage"), false),
            // a mutual elimination: no winner, never a timeout
            ended(None, Some("damage"), false),
            // a step-capped game that ended as a timeout: both counts
            ended(Some(1), Some("timeout"), true),
            // a step-capped game that did not end as a timeout: step cap only
            ended(Some(0), Some("damage"), true),
            // a plain round-cap timeout
            ended(Some(1), Some("timeout"), false),
        ] {
            e.add(&g);
        }
        assert_eq!(e, GameEnds { n: 5, timeout: 2, step_cap: 2, no_winner: 1, draw: 0 });
        let want = "timeout 2 (40.0%), engine step cap 2, no winner 1";
        assert_eq!(e.text(), want);
        assert_eq!(e.line(true), Some(format!("Game ends: {want}")));
        assert_eq!(e.line(false), Some(format!("Game ends: {want}")));
        // each count on its own makes a Commander line appear
        for g in [
            ended(None, Some("damage"), false),
            ended(Some(0), Some("damage"), true),
            ended(Some(0), Some("timeout"), false),
        ] {
            let mut one = GameEnds::default();
            one.add(&g);
            assert!(one.line(false).is_some());
        }
        // a drawn game is no timeout: counted on its own, with no winner
        let mut drawn = GameEnds::default();
        drawn.add(&ended(None, Some("draw"), false));
        assert_eq!(drawn, GameEnds { n: 1, timeout: 0, step_cap: 0, no_winner: 1, draw: 1 });
        assert_eq!(drawn.text(), "timeout 0 (0.0%), engine step cap 0, no winner 1, draws 1");
    }

    #[test]
    fn verdicts() {
        let one = s(&["loose"]);
        let two = s(&["conservative", "loose"]);
        assert_eq!(verdict(&[0.01], &[0.01], &one), "NO CLEAR EFFECT (within noise)");
        assert_eq!(verdict(&[0.05], &[0.01], &one), "BETTER under the loose profile (the only one run)");
        assert_eq!(verdict(&[0.05, 0.04], &[0.01, 0.01], &two), "BETTER under both profiles");
        assert_eq!(verdict(&[-0.05, -0.04], &[0.01, 0.01], &two), "WORSE under both profiles");
        assert_eq!(
            verdict(&[0.05, -0.04], &[0.01, 0.01], &two),
            "TABLE-DEPENDENT (clear under both profiles, but in opposite directions)"
        );
        assert_eq!(
            verdict(&[0.01, -0.04], &[0.01, 0.01], &two),
            "LEANS WORSE (clear only under loose; rerun with a larger --n to confirm)"
        );
        assert_eq!(verdict(&[0.0, 0.0], &[0.0, 0.0], &two), "NO CLEAR EFFECT (within noise)");
    }

    #[test]
    fn commander_resolved_by_turn_counts_early_casts() {
        let mut c = crate::stats::Counter::<u32>::default();
        c.add(1, 90); // cast on turn 1 in 90 of 100 games
        c.add(4, 5);
        c.add(7, 3);
        // 2 games never resolve it
        assert_eq!(resolved_by_turn(&c, 100), ["T4 95%", "T5 95%", "T6 95%", "T7 98%", "T8 98%"]);
    }

    #[test]
    fn python_float_formatting() {
        // f'{x:.1f}' and f'{x:+.1f}' in Python: exact decimal value, ties to even
        let xs = [0.25, 0.35, 2.5, -0.04, 1.05, 0.125, 12.345, 100.0 * 0.0125];
        let a: Vec<String> = xs.iter().map(|x| format!("{x:.1}")).collect();
        let b: Vec<String> = xs.iter().map(|x| format!("{x:+.1}")).collect();
        assert_eq!(a, ["0.2", "0.3", "2.5", "-0.0", "1.1", "0.1", "12.3", "1.2"]);
        assert_eq!(b, ["+0.2", "+0.3", "+2.5", "-0.0", "+1.1", "+0.1", "+12.3", "+1.2"]);
        assert_eq!(format!("{:+.1}", -0.0f64), "-0.0");
        assert_eq!((format!("{:.0}", 0.5), format!("{:.0}", 1.5)), ("0".into(), "2".into()));
    }
}

/// the median of a sorted list (mean of the middle two for an even length)
fn median(v: &[u32]) -> f64 {
    match v.len() {
        0 => 0.0,
        n if n % 2 == 1 => v[n / 2] as f64,
        n => (v[n / 2 - 1] + v[n / 2]) as f64 / 2.0,
    }
}

/// the "Commander resolved by turn" entries (T4..T8): the share of all `n` games in which the commander resolved on
/// that turn or earlier. The running total starts at turn 0, so a turn-1 cast counts.
fn resolved_by_turn(cmd: &crate::stats::Counter<u32>, n: i64) -> Vec<String> {
    let mut cum = 0;
    let mut line = vec![];
    for t in 0..9u32 {
        cum += cmd.get(&t);
        if t >= 4 {
            line.push(format!("T{t} {:.0}%", (100 * cum) as f64 / n as f64));
        }
    }
    line
}

/// the commander timing lines (every deck) and the Army growth lines (Sauron)
fn print_speed(r: &Analysis) {
    let n = r.n as f64;
    let resolved = r.cmd.total();
    if resolved != 0 {
        let mut ts: Vec<u32> =
            r.cmd.most_common().into_iter().flat_map(|(t, k)| std::iter::repeat_n(t, k as usize)).collect();
        ts.sort_unstable();
        let mean = ts.iter().sum::<u32>() as f64 / ts.len() as f64;
        println!(
            "  Commander resolves on turn: median {:.1}, mean {:.1} (over the {:.1}% of games it resolves)",
            median(&ts),
            mean,
            (100 * resolved) as f64 / n
        );
        println!("  Commander resolved by turn:  {}", resolved_by_turn(&r.cmd, r.n).join("  "));
    } else {
        println!("  Commander never resolved");
    }
}

/// does this analysis hold Garland counters (the deck's own `gl_` stats)?
fn deck_is_garland(r: &Analysis) -> bool {
    r.ty.keys().any(|k| k.starts_with("gl_"))
}

/// does this analysis hold The Fire Crystal's counters (the AI's copies, `fc_`)?
fn deck_is_crystal(r: &Analysis) -> bool {
    r.ty.keys().any(|k| k.starts_with("fc_"))
}

/// does this analysis hold the Sephiroth FS deck's counters?
fn deck_is_sephfs(r: &Analysis) -> bool {
    r.ty.keys().any(|k| k.starts_with("sf_"))
}
