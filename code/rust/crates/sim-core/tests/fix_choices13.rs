//! Choices merge, step 4: main's code that no conflict showed follows the branch's rules.

use sim_core::ai::brain;
use sim_core::engine::{altcost, cast};
use sim_core::ids::PlayerId;
use sim_core::state::{Ctx, DataKey, Game, Step, Val};
use sim_core::testkit::*;
use std::path::{Path, PathBuf};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);

/// the top-level functions of a source file: (name, private, body without comment lines)
fn functions(source: &str) -> Vec<(String, bool, String)> {
    let mut out: Vec<(String, bool, String)> = vec![];
    for line in source.lines() {
        let rest = line.strip_prefix("pub(crate) ").or_else(|| line.strip_prefix("pub(super) "));
        let public = rest.is_some() || line.starts_with("pub ");
        if let Some(head) = rest.or_else(|| line.strip_prefix("pub ")).unwrap_or(line).strip_prefix("fn ") {
            let name = head.split(|c: char| !c.is_alphanumeric() && c != '_').next().unwrap_or("");
            out.push((name.to_string(), !public, String::new()));
        }
        if let Some(f) = out.last_mut() {
            f.2.push_str(line.split("//").next().unwrap_or(""));
            f.2.push('\n');
        }
    }
    out
}

fn sources(dir: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    for e in std::fs::read_dir(dir).unwrap() {
        let path = e.unwrap().path();
        if path.is_dir() {
            out.extend(sources(&path));
        } else if path.extension().is_some_and(|x| x == "rs") {
            out.push(path);
        }
    }
    out
}

/// is `name` called in `body` (not as the end of a longer name)
fn calls(body: &str, name: &str) -> bool {
    let call = format!("{name}(");
    body.match_indices(&call).any(|(i, _)| {
        !body[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_' || c == '.') && !body[..i].ends_with("fn ")
    })
}

/// where the function first asks Opposition Agent's controller: directly, or through one of `helpers` (private
/// functions of its file that ask)
fn asks(body: &str, helpers: &[&str]) -> Option<usize> {
    let calls = ["agent_search", "agent_picks"].iter().chain(helpers);
    calls.filter_map(|a| body.find(&format!("{a}("))).min()
}

/// Opposition Agent: "You control your opponents while they're searching their libraries." Its controller chooses what
/// is found, so a function that takes a found card (`take_found`) asks them before it does; a private helper may leave
/// that to its callers, all of which then ask.
#[test]
fn every_take_found_site_has_a_chooser() {
    let mut missing = vec![];
    let mut sites = 0;
    for path in sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src")) {
        let fns = functions(&std::fs::read_to_string(&path).unwrap());
        let helpers: Vec<&str> =
            fns.iter().filter(|f| f.1 && asks(&f.2, &[]).is_some()).map(|f| f.0.as_str()).collect();
        for (name, private, body) in &fns {
            let Some((at, _)) = body.match_indices("take_found(").find(|(i, _)| !body[..*i].ends_with("fn ")) else {
                continue;
            };
            sites += 1;
            if asks(body, &helpers).is_some_and(|a| a < at) {
                continue;
            }
            let callers: Vec<_> = fns.iter().filter(|f| &f.0 != name && calls(&f.2, name)).collect();
            if !*private || callers.is_empty() || !callers.iter().all(|f| asks(&f.2, &helpers).is_some()) {
                missing.push(format!("{}: {name}", path.display()));
            }
        }
    }
    assert!(sites > 30, "the scan found only {sites} sites");
    assert!(missing.is_empty(), "a card is taken from a search with no chooser:\n{}", missing.join("\n"));
}

/// Invent searches for an instant card and/or a sorcery card: under Opposition Agent its controller finds them, at most
/// one of each, and they are exiled for that player.
#[test]
fn invent_under_opposition_agent_finds_one_of_each_for_its_controller() {
    let mut g = table(&KEYS);
    perm(&mut g, Q, "Opposition Agent");
    lands(&mut g, P, "Command Tower", 10, false);
    let c = hand(&mut g, P, &["Invert // Invent"])[0];
    g.player_mut(P).library =
        ["Opt", "Ponder", "Counterspell", "Demonic Tutor", "Sol Ring"].iter().map(|n| card(&g, n)).collect();
    cast::clear_mana_record(&mut g);
    let _ = cast::cast_card(&mut g, P, c, "hand", Ctx { mode: Some("invent"), ..Ctx::default() }).unwrap();
    let taken = &g.player(Q).agent_ids;
    let kind = |sorcery: bool| taken.iter().filter(|&&x| g.db.get(x).sorcery == sorcery).count();
    assert_eq!((taken.len(), kind(true), kind(false)), (2, 1, 1));
    assert_eq!(g.player(P).library.len(), 3);
}

const KEYS: [&str; 2] = ["sisay-legends-toolbox", "kraum-tymna-blue-breach-midrange"];

/// P's main phase, empty hands
fn bare() -> Game {
    let mut g = table(&KEYS);
    for p in &mut g.players {
        p.hand.clear();
    }
    g.active = Some(P);
    g.step = Step::Main1;
    g
}

/// Rebound casts the card without paying its mana cost (CR 702.88a): the increases are still paid (601.2f), and no
/// mana paid earlier is its own, so Vexing Bauble counters it.
#[test]
fn a_rebound_cast_pays_the_tax_and_nothing_else() {
    for (other, cast) in [("Vexing Bauble", false), ("Thalia, Guardian of Thraben", false), ("Sol Ring", true)] {
        let mut g = bare();
        perm(&mut g, Q, other);
        let c = card(&g, "World at War");
        g.player_mut(P).exile.push(c);
        cast::put_mana_record(&mut g, (5, true));
        let rebound = g.registry.get(c).unwrap().rebound.unwrap();
        rebound(&mut g, P, c).unwrap();
        assert_eq!(g.player(P).extra_combats, u32::from(cast), "{other}");
        // countered, it goes to the graveyard; uncast (the tax unpaid), it stays in exile
        assert_eq!(g.player(P).exile.contains(&c), other.starts_with("Thalia"), "{other}");
    }
}

/// The tax of a cast for free is all the mana spent on it: an earlier payment's record does not stay behind.
#[test]
fn a_free_casts_tax_starts_a_new_record() {
    let mut g = bare();
    let c = card(&g, "Flare of Duplication");
    cast::put_mana_record(&mut g, (5, true));
    assert!(altcost::pay_tax(&mut g, P, c).unwrap().checked());
    assert_eq!(cast::take_mana_record(&mut g, P), (0, false));
}

/// The AI pays {R}{R} and the spree's {1} for the Return the Favor it copies its own spell with (CR 601.2f, 702.172a).
#[test]
fn the_ai_pays_for_return_the_favor() {
    for n in [2usize, 3] {
        let mut g = bare();
        perm(&mut g, P, "Guttersnipe");
        let mountains = lands(&mut g, P, "Mountain", n, false);
        let c = hand(&mut g, P, &["Return the Favor"])[0];
        let spell = card(&g, "Jeska's Will");
        let hook = g.registry.get(c).unwrap().hand_cast.unwrap();
        hook(&mut g, c, P, spell).unwrap();
        assert_eq!(g.player(P).hand.contains(&c), n < 3, "{n} lands");
        assert_eq!(mountains.iter().filter(|&&m| g.perm(m).tapped).count(), if n < 3 { 0 } else { 3 }, "{n} lands");
    }
}

/// The locks judge the face an option casts (CR 715.3b: an adventurer card cast as an Adventure has only the
/// Adventure's characteristics), so a Chalice of the Void on Virtue of Courage's mana value leaves Embereth Blaze open.
#[test]
fn a_chalice_on_the_card_does_not_hold_back_its_adventure() {
    for (charge, offered) in [(5, true), (2, false)] {
        let mut g = bare();
        let chalice = perm(&mut g, Q, "Chalice of the Void");
        g.perm_mut(chalice).data.set(DataKey::Charge, Val::Int(charge));
        g.player_mut(Q).life = 2; // (Blaze is lethal)
        lands(&mut g, P, "Mountain", 2, false);
        hand(&mut g, P, &["Virtue of Courage // Embereth Blaze"]);
        let options = brain::main_options(&mut g, P, false).unwrap();
        assert_eq!(options.iter().any(|o| o.label.starts_with("Blaze")), offered, "Chalice on {charge}");
    }
}
