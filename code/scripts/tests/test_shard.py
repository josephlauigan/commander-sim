"""Tests of code/scripts/test-shard: the shares together are the whole suite, each test once."""
import importlib.machinery
import importlib.util
import os
import unittest
from collections import Counter

HERE = os.path.dirname(os.path.realpath(__file__))
CRATES = os.path.join(HERE, "..", "..", "rust", "crates")
loader = importlib.machinery.SourceFileLoader("test_shard_script", os.path.join(HERE, "..", "test-shard"))
spec = importlib.util.spec_from_loader(loader.name, loader)
shard = importlib.util.module_from_spec(spec)
loader.exec_module(shard)


def files():
    """the test names cargo finds by itself: tests/NAME.rs and tests/NAME/main.rs of every crate"""
    out = set()
    for crate in os.listdir(CRATES):
        tests = os.path.join(CRATES, crate, "tests")
        for f in os.listdir(tests) if os.path.isdir(tests) else []:
            if f.endswith(".rs"):
                out.add(f[:-3])
            elif os.path.isfile(os.path.join(tests, f, "main.rs")):
                out.add(f)
    return out


def target(kind, name):
    return {"kind": [kind], "name": name}


class Shares(unittest.TestCase):
    def test_every_test_file_is_in_exactly_one_share(self):
        names = files()
        self.assertGreater(len(names), 500)
        for total in (1, 2, 3, 4, 8):
            with self.subTest(total=total):
                got = Counter()
                for i in range(total):
                    args = shard.cargo_args(names, i, total)
                    self.assertEqual(args[0], "--workspace")
                    self.assertEqual("--lib" in args and "--bins" in args, i == 0)
                    got.update(args[n + 1] for n, a in enumerate(args) if a == "--test")
                self.assertEqual(got, Counter(names))

    def test_the_four_shares_are_even(self):
        cost = [sum(shard.SLOW.get(n, 0) + shard.OTHER_SECONDS for n in s) for s in shard.split(files(), 4)]
        cost[0] += shard.UNIT_SECONDS
        self.assertLess(max(cost) - min(cost), 60, cost)

    def test_the_slow_table_names_real_tests(self):
        self.assertEqual(set(shard.SLOW) - files(), set())

    def test_an_empty_share_is_refused(self):
        with self.assertRaises(ValueError):  # `cargo test --workspace` alone would run everything
            shard.cargo_args({"a"}, 3, 4)

    def test_an_unknown_target_kind_is_refused(self):
        known = {"packages": [{"targets": [target("lib", "x"), target("bin", "y"), target("test", "a"), target("example", "e")]}]}
        self.assertEqual(shard.test_names(known), {"a"})
        known["packages"][0]["targets"].append(target("bench", "b"))
        with self.assertRaises(ValueError):
            shard.test_names(known)

    def test_bad_arguments(self):
        for argv in ([], ["1"], ["4", "4"], ["-1", "4"], ["0", "0"], ["x", "4"]):
            with self.subTest(argv=argv):
                self.assertEqual(shard.main(argv), 2)


if __name__ == "__main__":
    unittest.main()
