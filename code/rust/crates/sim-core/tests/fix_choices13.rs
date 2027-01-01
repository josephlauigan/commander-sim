//! Choices merge, step 4: main's code that no conflict showed follows the branch's rules.

use sim_core::engine::cast;
use sim_core::ids::PlayerId;
use sim_core::state::Ctx;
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
    let mut g = table(&["sisay-legends-toolbox", "kraum-tymna-blue-breach-midrange"]);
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
