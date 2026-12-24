use cardgen::data::Project;
use std::path::PathBuf;

const USAGE: &str = "usage:
  cardgen export [--out DIR] [--offline]        write data/cards.json and data/decks.json; refuses (writes
                                                nothing) a card that runs through two paths, see audit --paths
  cardgen audit [--deck KEY | --cards FILE | --mine | --md FILE | --hooks [--all]]
  cardgen audit --paths [--deck KEY] [--md FILE]
  cardgen audit --unread [--mine] [--deck KEY] [--json]  # offline Oracle coverage candidates; no status changes
  cardgen audit --unread --write-baseline [--from-nothing]
                                                regenerate that check's baseline (tests/fixtures/unread_known.json);
                                                --from-nothing: there is no file, and every review is lost
  cardgen audit --unread --mark CARD read|unread|faulty [--why TEXT]
                                                a person's word on one card (faulty needs --why; read and unread are
                                                refused while the card has a reason left)
  cardgen audit --unread --mark CARD --repaired REASON
                                                take one repaired reason (its whole text) off the card
                                                how faithfully the cards are modeled; what is left to port;
                                                --paths: each card's paths into the sim and its doubles
  cardgen validate                              check every pool deck and each of your decks, under its own format
                                                (size, singleton, colours, bans, Game Changers), and that no guide in
                                                decklists/JD/ holds change history (dates, swaps, former cards)
  cardgen deck KEY LIST|- [--dry-run] [--log TEXT] [--offline]
                                                replace a deck's list (KEY: your deck key, a pool deck key, or a path)
  cardgen bulk-sync [--from-file PATH [--updated-at STAMP]] [--data-dir DIR] [--min-count N]
                                                download Scryfall's Oracle Cards bulk file and write
                                                data/knowledge/oracle.json (+ oracle.prev.json, sync.lock, which
                                                is untracked); prints \"up to date\" when the bulk file has not
                                                changed. --from-file parses a local bulk file (no network, no
                                                up-to-date check); with --updated-at the file stands in for the
                                                remote at that bulk date (up-to-date check, no network); the
                                                directory can also be set with CARDGEN_KNOWLEDGE_DIR
  cardgen roles --rules [--data-dir DIR]        classify the catalog and write roles.json (offline)
  cardgen roles --llm [--limit N] [--ids FILE] [--only-routed] [--batch 10] [--dry-run] [--endpoint URL] [--model ID]
                       [--pending] [--data-dir DIR]
                                                classify routed cards through the local LLM server (llama.cpp,
                                                http://127.0.0.1:8080/v1) into llm_roles.jsonl; needs `llama up`
  cardgen roles --merge [--model ID] [--pending] [--data-dir DIR]
                                                rules + LLM cache + overrides -> roles.json, reports/ (offline;
                                                --pending also reads llm_roles.pending.jsonl)
  cardgen roles --validate [--gold PATH] [--json] [--stage rules|merged] [--data-dir DIR]
  cardgen roles --audit [--seed N] [--n 80] [--rule ID] [--certain] [--data-dir DIR]
  cardgen roles --show NAME | --stats | --lint [--data-dir DIR]
  cardgen find [--name N] [--name-contains S] [--ident WU] [--legal legal|banned|not_legal|any] [--cmc '<=2']
               [--type WORD]... [--text REGEX]... [--role R]... [--gc] [--deck KEY] [--meld]
               [--status LIST] [--in-deck KEY] [--not-in-deck KEY]
               [--sort edhrec|name|cmc|usd] [--limit N|all] [--offset N] [--count] [--json] [--full] [--data-dir DIR]
                                                search the whole Commander catalog (data/knowledge/oracle.json, see
                                                bulk-sync); filters combine with AND. --name is exact (also a face
                                                name, accents and apostrophe style ignored); --ident is a limit
                                                (WU = any card inside W and U, C or empty = colourless only);
                                                --legal defaults to legal; --type and --text repeat (all must match;
                                                --text is a case-insensitive regex over the Oracle text of every
                                                face); --deck KEY limits to that deck's colours (--ident may
                                                only narrow them) and leaves out its cards; a meld result needs
                                                --meld unless --name is given; --sort defaults to edhrec, --limit to
                                                30 (all = no limit); --count prints only the number of matches;
                                                notes about a cut page or a filtered-out name go to stderr
                                                --json rows and --full also show the engine model status, the decks
                                                of mine that play the card and the FINDINGS.md lines that name it;
                                                --status LIST (full, full-auto, approximate, partial, unmodeled,
                                                none = no engine record) and --in-deck / --not-in-deck KEY filter
                                                on them
  cardgen weekly-report [--date YYYY-MM-DD] [--commit TEXT] [--stages FILE] [--roles-before FILE] [--llm-log FILE]
                        [--out PATH] [--keep N] [--stdout] [--data-dir DIR]
                                                the weekly job's report (reports/DATE.md): action needed for the decks
                                                in data/decks.json, the run, new cards, ban and Game Changer changes
                                                (oracle.prev.json against oracle.json), role changes; offline,
                                                writes only the report
  cardgen map [--out PATH] [--stdout] [--data-dir DIR]
                                                write the whole-catalog summary (about 3k tokens, under 32 KB) to
                                                data/knowledge/map.md; needs oracle.json and roles.json; --stdout
                                                also prints it
  cardgen digest (--deck KEY | --ident LETTERS) [--role R | --view roleless|new] [--limit N] [--offset N]
                 [--out PATH] [--budget-tokens N] [--stdout] [--data-dir DIR]
                                                one compact line per card for a deck's colours (or any identity),
                                                always written to data/knowledge/digests/KEY.txt (a page to
                                                KEY.ROLE.txt or KEY.VIEW.txt): sections A the deck's cards (the
                                                commander first), B best per role, C synergy with the commander's
                                                subtypes, D new since the previous sync, E the best-ranked cards
                                                with no role; --role R pages through every card that has R in
                                                any position, --view roleless|new through the complete lists;
                                                --budget-tokens defaults to 42000 (estimated as bytes/4);
                                                --stdout also prints the text
  cardgen ownership --check [--file PATH] [--data-dir DIR] [--json] [--strict]
                                                validate data/ownership.toml (JD's record of which cards of his
                                                decks he has, plays as a proxy or is missing) against the deck
                                                lists of data/decks.json and the catalog; prints every problem
                                                with its deck and card, exits 1 on any ERROR; without an
                                                oracle.json names are compared by spelling (--strict: an error)
  (--root DIR names the repository; by default the one containing the current directory)";

fn main() {
    let mut args: Vec<String> = vec![];
    for (n, arg) in std::env::args_os().skip(1).enumerate() {
        match arg.into_string() {
            Ok(a) => args.push(a),
            Err(bad) => {
                eprintln!("cardgen: argument {} is not valid Unicode ({bad:?})\n{USAGE}", n + 1);
                std::process::exit(1);
            }
        }
    }
    if let Err(e) = run(&args) {
        eprintln!("cardgen: {e}");
        std::process::exit(1);
    }
}

fn flag(args: &mut Vec<String>, name: &str) -> bool {
    match args.iter().position(|a| a == name) {
        Some(i) => {
            args.remove(i);
            true
        }
        None => false,
    }
}

fn opt(args: &mut Vec<String>, name: &str) -> Result<Option<String>, String> {
    match args.iter().position(|a| a == name) {
        Some(i) => {
            args.remove(i);
            if i < args.len() { Ok(Some(args.remove(i))) } else { Err(format!("{name} needs a value")) }
        }
        None => Ok(None),
    }
}

fn run(args: &[String]) -> Result<(), String> {
    let mut args = args.to_vec();
    let root = opt(&mut args, "--root")?;
    let project = match root {
        Some(r) => Project::new(r),
        None => Project::find()?,
    };
    let cmd = if args.is_empty() { String::new() } else { args.remove(0) };
    match cmd.as_str() {
        "export" => {
            let offline = flag(&mut args, "--offline");
            let out = opt(&mut args, "--out")?.map(PathBuf::from).unwrap_or_else(|| project.root.join("data"));
            let (c, d) = cardgen::export::run(&project, &out, offline)?;
            println!("{c} cards, {d} decks -> {}", out.display());
            Ok(())
        }
        "audit" => audit(&project, &mut args),
        "validate" => validate(&project, &args),
        "deck" => deck(&project, &mut args),
        "bulk-sync" => bulk_sync(&project, &mut args),
        "find" => find(&project, &args),
        "map" => map(&project, &args),
        "digest" => digest(&project, &args),
        "weekly-report" => weekly_report(&project, &args),
        "ownership" => {
            let (out, ok) = cardgen::ownership::command(&project, &args)?;
            print_text(&out)?;
            if !ok {
                std::process::exit(1);
            }
            Ok(())
        }
        "roles" => {
            let (out, passed) = cardgen::roles::command(&project, &args)?;
            print!("{out}");
            if passed { Ok(()) } else { Err("role validation thresholds missed".into()) }
        }
        _ => Err(USAGE.into()),
    }
}

fn audit(project: &Project, args: &mut Vec<String>) -> Result<(), String> {
    use cardgen::audit as a;
    let mut inp = cardgen::export::Inputs::load(project)?;
    let md = opt(args, "--md")?;
    let paths = flag(args, "--paths");
    let unread = flag(args, "--unread");
    let json = flag(args, "--json");
    let write = flag(args, "--write-baseline");
    let from_nothing = flag(args, "--from-nothing");
    let why = opt(args, "--why")?;
    let repaired = opt(args, "--repaired")?;
    let mark = match opt(args, "--mark")? {
        Some(card) if repaired.is_some() => Some((card, String::new())),
        Some(card) => {
            let at = args.iter().position(|a| matches!(a.as_str(), "read" | "unread" | "faulty"));
            let need = "--mark CARD needs a state (read, unread or faulty) or --repaired REASON";
            Some((card, args.remove(at.ok_or(need)?)))
        }
        None => None,
    };
    if let Some(f) = &md {
        // before anything else: a refused path writes nothing
        if paths { a::check_md_target_for(f, cardgen::paths::MD_HEADER)? } else { a::check_md_target(f)? }
    }
    let deck = opt(args, "--deck")?;
    let cards_file = opt(args, "--cards")?;
    let fetch = flag(args, "--fetch");
    let mine = flag(args, "--mine");
    if unread
        && (fetch
            || paths
            || md.is_some()
            || cards_file.is_some()
            || args.iter().any(|s| s == "--hooks" || s == "--all"))
    {
        return Err("--unread supports only --mine, --deck and --json; it is strictly offline".into());
    }
    if json && !unread {
        return Err("audit --json requires --unread".into());
    }
    if (write || mark.is_some()) && (!unread || json || mine || deck.is_some() || write && mark.is_some()) {
        return Err("--write-baseline and --mark go with --unread alone: the baseline covers every deck".into());
    }
    if from_nothing && !write || (why.is_some() || repaired.is_some()) && mark.is_none() {
        return Err("--from-nothing goes with --write-baseline, --why and --repaired with --mark".into());
    }
    if why.is_some() && repaired.is_some() {
        return Err("--why goes with faulty, not with --repaired".into());
    }
    if unread {
        if !args.is_empty() {
            return Err(format!("audit --unread: unknown arguments: {}", args.join(" ")));
        }
        use cardgen::unread as u;
        let built = inp.build();
        let mut cards = u::collect(&inp, &built.cards, mine, deck.as_deref())?;
        let path = project.root.join(u::BASELINE);
        let mut base = match std::fs::read_to_string(&path) {
            Ok(text) => u::Baseline::parse(&text)?,
            Err(e) if from_nothing && e.kind() == std::io::ErrorKind::NotFound => Default::default(),
            Err(e) => {
                return Err(format!(
                    "{}: {e}. Restore the file from git: writing one from nothing (--write-baseline --from-nothing) \
                     loses every review",
                    path.display()
                ));
            }
        };
        let open = u::open_tests(&project.root)?;
        let save =
            |base: &u::Baseline| std::fs::write(&path, base.render()).map_err(|e| format!("{}: {e}", path.display()));
        if let Some((asked, state)) = &mark {
            let cached = inp.cache.get(asked.trim()).and_then(|r| r.s("name"));
            let card = &u::resolve_name(&cards, &base, asked, cached).ok_or(format!("{asked}: no such card"))?;
            let left = |base: &u::Baseline| base.cards.get(card).map_or_else(Vec::new, |r| r.why.clone());
            if let Some(which) = &repaired {
                let (new, taken) = u::repaired(&cards, &base, &open, card, which)?;
                save(&new)?;
                let why = left(&new);
                println!("{card}: took away: {taken}");
                if why.is_empty() {
                    if cards.iter().any(|c| &c.name == card) {
                        println!(
                            "no reason left, so it is unread: read it, then `{}`",
                            u::settle_command(card, "read")
                        );
                    } else {
                        println!(
                            "no reason left, so it is unread: it is in no deck, so it can't be read until a deck holds it"
                        );
                    }
                } else {
                    println!("left:{}", u::listed(&why));
                }
                return Ok(());
            }
            let state = match state.as_str() {
                "read" => u::State::Read,
                "unread" => u::State::Unread,
                _ => u::State::Faulty,
            };
            let new = u::mark(&cards, &base, &open, card, state, why.as_deref())?;
            save(&new)?;
            println!("{card}: {}{}", state.name(), u::listed(&left(&new)));
            return Ok(());
        }
        if write {
            let changes = u::check(&cards, &base, &open);
            base = u::regenerate(&cards, &base, &open);
            save(&base)?;
            for c in &changes {
                println!("{c}");
            }
            u::annotate(&mut cards, &base);
            println!("{} written ({} change(s))", path.display(), changes.len());
            for line in u::check(&cards, &base, &open) {
                println!("still to settle: {line}");
            }
            print!("{}", u::counts(&cards));
            return Ok(());
        }
        // the check's own lines: for the cards shown, and on a full run for those no deck holds any more
        let selected = mine || deck.is_some();
        let shown: std::collections::BTreeSet<&str> = cards.iter().map(|c| c.name.as_str()).collect();
        let failures: Vec<String> = u::check(&cards, &base, &open)
            .into_iter()
            .filter(|f| !selected || f.split(" | ").next().is_some_and(|n| shown.contains(n)))
            .collect();
        u::annotate(&mut cards, &base);
        // the entries no card of a deck uses: kept reviews, some under names that nothing knows
        let in_use: std::collections::BTreeSet<&String> =
            cards.iter().filter_map(|c| u::entry_key(&base.cards, &c.name, &c.known_as)).collect();
        let undecked: Vec<&String> = base.cards.keys().filter(|n| !in_use.contains(n)).collect();
        let unknown: Vec<&str> = undecked
            .iter()
            .filter(|n| !built.cards.contains_key(n.as_str()) && inp.cache.get(n).is_none())
            .map(|n| n.as_str())
            .collect();
        if json {
            println!("{}", serde_json::to_string_pretty(&cards).map_err(|e| e.to_string())?);
            for line in &failures {
                eprintln!("check: {line}");
            }
        } else {
            print!("{}", u::report(&cards));
            println!("\nCheck against the baseline: {} line(s) to review", failures.len());
            for line in &failures {
                println!("{line}");
            }
            if !selected {
                println!("Entries for cards in no deck: {}", undecked.len());
                println!("  of these, no known card has the name ({}): {}", unknown.len(), unknown.join("; "));
            }
        }
        return Ok(());
    }
    if let (Some(f), true) = (&cards_file, fetch) {
        let text = std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))?;
        let names: Vec<String> =
            text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(String::from).collect();
        let lost = cardgen::scryfall::fetch(&mut inp.cache, &names, true);
        inp.cache.save()?;
        if !lost.is_empty() {
            eprintln!("not found on Scryfall: {}", lost.join(", "));
        }
    }
    let built = inp.build();
    let hooks = flag(args, "--hooks");
    let all = flag(args, "--all");
    if hooks {
        print!("{}", a::hooks_report(&inp, &built.cards, all)?);
        return Ok(());
    }
    let au = a::Audit::new(&inp, &built.cards)?;
    if paths {
        let (db, reg) = a::engine_db(&inp)?;
        let all = cardgen::paths::all_paths(&db, &reg, &au, &inp, &cardgen::paths::paths_ok(&inp));
        let played = inp.wanted().played;
        let d = deck.as_deref().map(|k| cardgen::paths::deck_cards(&inp, k)).transpose()?;
        let lits = cardgen::paths::name_literals(&inp, &db)?;
        if let Some(f) = &md {
            let text = cardgen::paths::report(&all, &played, d.as_ref(), &lits, true);
            std::fs::write(f, text).map_err(|e| format!("{f}: {e}"))?;
        }
        print!("{}", cardgen::paths::report(&all, &played, d.as_ref(), &lits, false));
        return Ok(());
    }
    if let Some(f) = cards_file {
        let text = std::fs::read_to_string(&f).map_err(|e| format!("{f}: {e}"))?;
        for name in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let (s, n) = au.card_status(name, true);
            println!("{s} | {name} | {n}");
        }
        return Ok(());
    }
    if mine {
        print!("{}", a::mine_report(&au));
        return Ok(());
    }
    let rows = a::audit_pool(&au, &inp.pool);
    if let Some(key) = deck {
        print!("{}", a::deck_report(&rows, &key));
        return Ok(());
    }
    if let Some(f) = md {
        std::fs::write(&f, a::markdown(&rows) + "\n").map_err(|e| format!("{f}: {e}"))?;
    }
    print!("{}", a::summary(&rows));
    Ok(())
}

fn validate(project: &Project, _args: &[String]) -> Result<(), String> {
    let cache = cardgen::scryfall::Cache::load(&project.data("scryfall_cache.json"))?;
    let report = cardgen::decks::validate_all(project, &cache)?;
    let mut bad = 0;
    for (d, probs, info) in &report {
        bad += !probs.is_empty() as usize;
        println!(
            "{} {} {:<40} {} [{}] GCs={}",
            if probs.is_empty() { "OK " } else { "ERR" },
            d.tier,
            if d.tier == "mine" { format!("{} ({})", d.key, d.format) } else { d.key.clone() },
            match &d.commander2 {
                Some(c2) => format!("{} + {c2}", d.commander),
                None => d.commander.clone(),
            },
            info.identity,
            info.gcs.len()
        );
        for p in probs {
            println!("      - {p}");
        }
    }
    let guides = cardgen::guides::check(project)?;
    for (path, probs) in &guides {
        println!("ERR guide {path}");
        for p in probs {
            println!("      - {p}");
        }
    }
    let n = report.len();
    if bad > 0 {
        println!("\n{} of {n} decks passed", n - bad);
    }
    if !guides.is_empty() {
        println!("\n{} deck guide(s) hold change history", guides.len());
    }
    if bad > 0 || !guides.is_empty() {
        std::process::exit(1);
    }
    println!("\nall decks passed");
    Ok(())
}

fn deck(project: &Project, args: &mut Vec<String>) -> Result<(), String> {
    let dry = flag(args, "--dry-run");
    let offline = flag(args, "--offline");
    let log = opt(args, "--log")?;
    if args.len() != 2 {
        return Err(USAGE.into());
    }
    let list = if args[1] == "-" {
        let mut s = String::new();
        std::io::Read::read_to_string(&mut std::io::stdin(), &mut s).map_err(|e| e.to_string())?;
        s
    } else {
        std::fs::read_to_string(&args[1]).map_err(|e| format!("{}: {e}", args[1]))?
    };
    let o = cardgen::update_deck::run(project, &args[0], &list, &cardgen::update_deck::Options { dry, log, offline })?;
    print!("{}", o.text);
    if !o.ok {
        std::process::exit(1);
    }
    Ok(())
}

fn find(project: &Project, args: &[String]) -> Result<(), String> {
    use cardgen::knowledge::FindError;
    use std::io::Write;
    let o = match cardgen::knowledge::find_with_notes(project, args) {
        Ok(o) => o,
        Err(FindError::Usage(m)) => return Err(format!("{m}\n{USAGE}")),
        Err(FindError::Failed(m)) => return Err(m),
    };
    let wrote = std::io::stdout().write_all(o.stdout().as_bytes()).and_then(|_| std::io::stdout().flush());
    match wrote {
        Ok(()) => {}
        // a closed pipe (`| head`) is not an error
        Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => return Ok(()),
        Err(e) => return Err(format!("cannot write the result: {e}")),
    }
    let _ = std::io::stderr().write_all(o.stderr().as_bytes());
    Ok(())
}

/// the text of a generated view to stdout (a closed pipe is not an error)
fn print_text(text: &str) -> Result<(), String> {
    use std::io::Write;
    match std::io::stdout().write_all(text.as_bytes()).and_then(|_| std::io::stdout().flush()) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
        Err(e) => Err(format!("cannot write the result: {e}")),
    }
}

fn map(project: &Project, args: &[String]) -> Result<(), String> {
    let (o, stdout) = cardgen::map::command(project, args)?;
    if stdout {
        print_text(&o.text)?;
        eprintln!("{}", o.summary());
    } else {
        println!("{}", o.summary());
    }
    Ok(())
}

fn digest(project: &Project, args: &[String]) -> Result<(), String> {
    use cardgen::knowledge::FindError;
    let wants_text = args.iter().any(|a| a == "--stdout");
    let o = match cardgen::digest::command(project, args) {
        Ok(o) => o,
        Err(FindError::Usage(m)) => return Err(format!("{m}\n{}", cardgen::digest::USAGE)),
        Err(FindError::Failed(m)) => return Err(m),
    };
    if wants_text {
        print_text(&o.digest.text)?;
        eprintln!("{}", o.summary());
    } else {
        println!("{}", o.summary());
    }
    Ok(())
}

fn bulk_sync(project: &Project, args: &mut Vec<String>) -> Result<(), String> {
    use cardgen::bulk;
    let from_file = opt(args, "--from-file")?.map(PathBuf::from);
    let updated_at = opt(args, "--updated-at")?;
    if updated_at.is_some() && from_file.is_none() {
        return Err("--updated-at needs --from-file".into());
    }
    let (dir, explicit_dir) = match opt(args, "--data-dir")? {
        Some(d) => (PathBuf::from(d), true),
        None => match std::env::var_os("CARDGEN_KNOWLEDGE_DIR") {
            Some(d) if !d.is_empty() => (PathBuf::from(d), true),
            _ => (project.data("knowledge"), false),
        },
    };
    let min_count = match opt(args, "--min-count")? {
        Some(n) => n.parse::<usize>().map_err(|_| format!("--min-count needs a number, got {n}"))?,
        None => bulk::MIN_COUNT,
    };
    if !args.is_empty() {
        return Err(USAGE.into());
    }
    if from_file.is_some() && updated_at.is_none() && !explicit_dir {
        eprintln!(
            "warning: --from-file writes bulk_updated_at=from-file into {}/sync.lock; pass --data-dir for a scratch \
             directory",
            dir.display()
        );
    }
    let synced = bulk::now_utc();
    let out = match (from_file, updated_at) {
        (Some(path), Some(updated_at)) => {
            let opts = bulk::Options { dir, from_file: None, min_count, synced };
            bulk::run(&opts, &mut bulk::LocalRemote { updated_at, path })?
        }
        (from_file, _) => bulk::run(&bulk::Options { dir, from_file, min_count, synced }, &mut bulk::Http)?,
    };
    print!("{}", out.text);
    Ok(())
}

fn weekly_report(project: &Project, args: &[String]) -> Result<(), String> {
    let o = cardgen::weekly::command(project, args)?;
    if o.stdout {
        print_text(&o.text)?;
    }
    println!("{}", o.summary());
    Ok(())
}
