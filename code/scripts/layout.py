"""Resolve split checkouts and flat scratch trees without following data symlinks."""
from pathlib import Path


def code_root(path):
    root = Path(path).resolve()
    return root / "code" if (root / "code/data").is_dir() else root


def is_split(root):
    # a folder named code with decklists/ beside it is the split checkout's code root: a stray code/audit must not flip it
    return root.name == "code" and (root.parent / "decklists").is_dir()


def is_flat(root):
    if is_split(root):
        return False
    return any((root / name).is_dir() for name in ("decklists", "audit", "documents"))


def repo_root(path):
    root = code_root(path)
    return root if is_flat(root) else root.parent


def sibling(path, name):
    root = code_root(path)
    if not is_split(root) and ((root / name).is_dir() or (name == "audit" and is_flat(root))):
        return root / name
    return root.parent / ("documents/audit" if name == "audit" else name)


def discover(path):
    start = Path(path).resolve()
    for root in (start, *start.parents):
        if (root / "code/data").is_dir() or (root / "data").is_dir():
            return code_root(root)
    raise FileNotFoundError(f"no project data above {start}")
