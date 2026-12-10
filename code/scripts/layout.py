"""Resolve split checkouts and flat scratch trees without following data symlinks."""
from pathlib import Path


def code_root(path):
    root = Path(path).resolve()
    return root / "code" if (root / "code/data").is_dir() else root


def repo_root(path):
    root = code_root(path)
    return root if (root / "decklists").is_dir() else root.parent


def sibling(path, name):
    root = code_root(path)
    if (root / name).is_dir():
        return root / name
    return root.parent / ("documents/audit" if name == "audit" else name)


def discover(path):
    start = Path(path).resolve()
    for root in (start, *start.parents):
        if (root / "code/data").is_dir() or (root / "data").is_dir():
            return code_root(root)
    raise FileNotFoundError(f"no project data above {start}")
