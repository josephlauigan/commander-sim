//! Where the repository's folders are.
//!
//! The checkout `R` holds `code/{data,rust,scripts,ios-shell,tests}`, `decklists/` and `documents/` (the audit folders
//! are `documents/audit/`). Everything that used to treat the checkout root as the folder holding `data/`, `rust/`,
//! `scripts/` and `tests/` now treats the **code root** `C = R/code` as that folder, so paths between those folders
//! need no change. Only the paths that reach `decklists/`, `audit/` and `documents/` go through this module.
//!
//! A flat layout stays supported (the iPad bundle, and the scratch trees the tests build): `data/`, `decklists/`,
//! `audit/` and `documents/` are all siblings of one root `C`. The same rule is written in Python
//! (`code/scripts/layout.py`) and shell (`code/scripts/layout.sh`); keep the three identical.
//!
//! - [`code_root`]: a path `P` (`--root`, `COMMANDER_SIM_ROOT`, a project folder) is canonicalized first, then `C` is
//!   `P/code` when `P/code/data` is a directory, else `P` (so both the checkout root and `code/` are accepted).
//! - [`decklists`]: `C/decklists` if it exists, else `parent(C)/decklists`.
//! - [`audit`]: `C/audit` if the layout is flat (see [`repo_root`]; it need not exist yet), else
//!   `parent(C)/documents/audit`.
//! - [`documents`]: `C/documents` if it exists, else `parent(C)/documents`.
//! - [`repo_root`] (paths shown to people, `strip_prefix`): `C` for a flat layout (any of `decklists/`, `audit/`,
//!   `documents/` exists in `C`), else `parent(C)`.
//! - [`find_code_root`]: from a start folder, the first ancestor `A` with `A/code/data` (giving `A/code`) or `A/data`
//!   (flat, giving `A`) that the caller accepts.
//!
//! The returned paths are clean joins (`parent(C).join("decklists")`, never `C.join("../decklists")`).

use std::path::{Path, PathBuf};

/// `p` as an absolute path: canonical when it exists, else joined to the current directory
fn absolute(p: &Path) -> PathBuf {
    p.canonicalize().unwrap_or_else(|_| {
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            std::env::current_dir().map(|d| d.join(p)).unwrap_or_else(|_| p.to_path_buf())
        }
    })
}

/// the folder holding the code root `code` (the repository root of a split layout); `code` itself when it has none
fn parent_of(code: &Path) -> PathBuf {
    let abs = absolute(code);
    abs.parent().map(Path::to_path_buf).unwrap_or(abs)
}

/// the code root for a path `p`: `p` is canonicalized (symlinks resolved) first, then `p/code` when `p/code/data` is a
/// directory, else `p`
pub fn code_root(p: &Path) -> PathBuf {
    let p = p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    if p.join("code").join("data").is_dir() { p.join("code") } else { p }
}

/// the code root for a `data` folder: the folder holding it (`data/` itself may be a symlink into another tree, and is
/// not resolved)
pub fn code_root_of_data(data: &Path) -> PathBuf {
    let parent = match data.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    };
    absolute(&parent)
}

/// the first code root at or above `start` that `accept` takes: for each ancestor `A` (nearest first), `A/code` when
/// `A/code/data` is a directory, then `A` when `A/data` is a directory (flat)
pub fn find_code_root(start: &Path, accept: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    let start = absolute(start);
    for a in start.ancestors() {
        let split = a.join("code");
        if split.join("data").is_dir() && accept(&split) {
            return Some(split);
        }
        if a.join("data").is_dir() && accept(a) {
            return Some(a.to_path_buf());
        }
    }
    None
}

/// a folder named `code` with `decklists/` beside it is the split checkout's code root; a stray `code/audit`,
/// `code/documents` or `code/decklists` (a run started from `code/`) cannot turn it flat
fn is_split(code: &Path) -> bool {
    code.file_name().is_some_and(|n| n == "code") && parent_of(code).join("decklists").is_dir()
}

/// the layout is flat when `decklists/`, `audit/` or `documents/` sits in `C` (and `C` is not a split code root)
fn is_flat(code: &Path) -> bool {
    !is_split(code) && ["decklists", "audit", "documents"].iter().any(|n| code.join(n).is_dir())
}

/// a folder that sits beside `data/` (flat) or beside `code/` (split)
fn sibling(code: &Path, name: &str) -> PathBuf {
    let flat = code.join(name);
    if !is_split(code) && flat.is_dir() { flat } else { parent_of(code).join(name) }
}

/// the deck lists: `C/decklists` if it exists, else `parent(C)/decklists`
pub fn decklists(code: &Path) -> PathBuf {
    sibling(code, "decklists")
}

/// the audit folders: `C/audit` if it exists or the layout is flat (it need not exist yet), else
/// `parent(C)/documents/audit`
pub fn audit(code: &Path) -> PathBuf {
    if is_flat(code) { code.join("audit") } else { parent_of(code).join("documents").join("audit") }
}

/// the documents: `C/documents` if it exists, else `parent(C)/documents`
pub fn documents(code: &Path) -> PathBuf {
    sibling(code, "documents")
}

/// the repository root, the base of the paths shown to people: `C` when the layout is flat (`decklists/`, `audit/` or
/// `documents/` sits in `C`), else the folder holding `C`
pub fn repo_root(code: &Path) -> PathBuf {
    if is_flat(code) {
        code.to_path_buf()
    } else {
        parent_of(code)
    }
}

/// `path` as shown to people: relative to the repository root, else relative to `code`, else as given
pub fn display_rel(code: &Path, path: &Path) -> String {
    let canon = path.canonicalize().ok();
    for base in [repo_root(code), code.to_path_buf()] {
        if let Ok(r) = path.strip_prefix(&base) {
            return r.to_string_lossy().to_string();
        }
        if let Some(Ok(r)) = canon.as_deref().map(|c| c.strip_prefix(&base)) {
            return r.to_string_lossy().to_string();
        }
    }
    path.to_string_lossy().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("layout-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d.canonicalize().unwrap()
    }

    fn dirs(root: &Path, names: &[&str]) {
        for n in names {
            fs::create_dir_all(root.join(n)).unwrap();
        }
    }

    #[test]
    fn a_split_checkout_resolves_from_the_repository_root_and_from_code() {
        let r = scratch("split");
        dirs(&r, &["code/data", "code/rust", "decklists", "documents/audit"]);
        for p in [r.clone(), r.join("code")] {
            let c = code_root(&p);
            assert_eq!(c, r.join("code"));
            assert_eq!(decklists(&c), r.join("decklists"));
            assert_eq!(audit(&c), r.join("documents").join("audit"));
            assert_eq!(documents(&c), r.join("documents"));
            assert_eq!(repo_root(&c), r);
        }
        assert_eq!(display_rel(&r.join("code"), &r.join("decklists/JD/a.md")), "decklists/JD/a.md");
        assert_eq!(display_rel(&r.join("code"), &r.join("code/data/x.toml")), "code/data/x.toml");
        let _ = fs::remove_dir_all(&r);
    }

    #[test]
    fn a_flat_tree_keeps_every_folder_beside_data() {
        let r = scratch("flat");
        dirs(&r, &["data", "decklists", "audit", "documents"]);
        let c = code_root(&r);
        assert_eq!(c, r);
        assert_eq!(decklists(&c), r.join("decklists"));
        assert_eq!(audit(&c), r.join("audit"));
        assert_eq!(documents(&c), r.join("documents"));
        assert_eq!(repo_root(&c), r);
        assert_eq!(display_rel(&c, &r.join("audit/alpha/FINDINGS.md")), "audit/alpha/FINDINGS.md");
        let _ = fs::remove_dir_all(&r);
    }

    #[test]
    fn a_flat_tree_without_decklists_still_shows_paths_from_its_root() {
        let r = scratch("flat-bare");
        dirs(&r, &["data", "audit"]);
        assert_eq!(repo_root(&r), r);
        assert_eq!(display_rel(&r, &r.join("audit/a/FINDINGS.md")), "audit/a/FINDINGS.md");
        assert_eq!(display_rel(&r, &r.join("deck.md")), "deck.md");
        let _ = fs::remove_dir_all(&r);
    }

    #[test]
    fn a_flat_tree_without_audit_yet_still_puts_audit_inside_itself() {
        let r = scratch("flat-no-audit");
        dirs(&r, &["data", "decklists"]);
        assert_eq!(audit(&r), r.join("audit"));
        let s = scratch("split-no-audit");
        dirs(&s, &["code/data", "decklists"]);
        assert_eq!(audit(&s.join("code")), s.join("documents").join("audit"));
        let _ = fs::remove_dir_all(&r);
        let _ = fs::remove_dir_all(&s);
    }

    #[test]
    fn a_stray_folder_in_code_does_not_turn_a_split_checkout_flat() {
        let r = scratch("split-stray");
        dirs(&r, &["code/data", "decklists", "code/audit", "code/documents"]);
        let c = code_root(&r);
        assert_eq!(repo_root(&c), r);
        assert_eq!(audit(&c), r.join("documents").join("audit"));
        assert_eq!(documents(&c), r.join("documents"));
        let _ = fs::remove_dir_all(&r);
    }

    #[test]
    fn a_split_checkout_without_a_folder_still_names_the_split_place() {
        let r = scratch("split-bare");
        dirs(&r, &["code/data"]);
        let c = code_root(&r);
        assert_eq!(decklists(&c), r.join("decklists"));
        assert_eq!(audit(&c), r.join("documents/audit"));
        assert_eq!(repo_root(&c), r);
        let _ = fs::remove_dir_all(&r);
    }

    #[test]
    fn a_symlink_to_the_code_root_resolves_before_its_parent_is_taken() {
        let r = scratch("link");
        dirs(&r, &["code/data", "decklists"]);
        let other = scratch("link-other");
        std::os::unix::fs::symlink(r.join("code"), other.join("c")).unwrap();
        let c = code_root(&other.join("c"));
        assert_eq!(c, r.join("code"));
        assert_eq!(decklists(&other.join("c")), r.join("decklists"));
        let _ = fs::remove_dir_all(&r);
        let _ = fs::remove_dir_all(&other);
    }

    #[test]
    fn a_scratch_trees_data_symlink_is_not_followed() {
        let main = scratch("main");
        dirs(&main, &["code/data", "decklists"]);
        let r = scratch("scratch-tree");
        dirs(&r, &["decklists"]);
        std::os::unix::fs::symlink(main.join("code/data"), r.join("data")).unwrap();
        assert_eq!(code_root(&r), r);
        assert_eq!(code_root_of_data(&r.join("data")), r);
        assert_eq!(decklists(&r), r.join("decklists"));
        let _ = fs::remove_dir_all(&main);
        let _ = fs::remove_dir_all(&r);
    }

    #[test]
    fn discovery_walks_up_from_a_folder_inside_either_layout() {
        let any = |_: &Path| true;
        let r = scratch("find-split");
        dirs(&r, &["code/data", "code/rust/target/release", "decklists"]);
        for start in [r.clone(), r.join("code"), r.join("code/rust/target/release")] {
            assert_eq!(find_code_root(&start, any), Some(r.join("code")), "{}", start.display());
        }
        let f = scratch("find-flat");
        dirs(&f, &["data", "rust/target/release", "decklists"]);
        assert_eq!(find_code_root(&f.join("rust/target/release"), any), Some(f.clone()));
        assert_eq!(find_code_root(&f.join("rust"), |c| c.join("data").join("none").exists()), None);
        let _ = fs::remove_dir_all(&r);
        let _ = fs::remove_dir_all(&f);
    }

    #[test]
    fn a_code_root_written_with_dotdot_gets_a_clean_parent() {
        let r = scratch("rel");
        dirs(&r, &["code/data", "decklists"]);
        let c = r.join("code/data/..");
        assert_eq!(decklists(&c), r.join("decklists"));
        assert_eq!(repo_root(&c), r);
        let _ = fs::remove_dir_all(&r);
    }
}
