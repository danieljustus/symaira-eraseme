"""Every line:col anchor in .cargo/mutants.toml still points at its operator.

The exclusions are line-anchored on purpose (a line-free pattern would also
hide sibling mutants that tests catch). An unrelated edit that moves the code
silently disables an exclusion, and the weekly mutation job then reports the
equivalent mutant as missed. This check fails on the edit instead.
"""

import re
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ANCHOR = re.compile(
    r"'(?P<file>[\w]+)\\\.rs:(?P<line>\d+):(?P<col>\d+): "
    r"(?:replace (?P<replaced>\S+) with .*|delete (?P<deleted>\S+)) in (?P<fn>\w+)'"
)


def anchors(text):
    for line in text.splitlines():
        stripped = line.strip()
        if not stripped.startswith("'"):
            continue
        match = ANCHOR.search(stripped)
        if match is None:
            raise AssertionError(f"unparsable exclusion: {stripped}")
        yield match


class MutantsAnchorTest(unittest.TestCase):
    def test_every_anchor_points_at_its_operator(self):
        sources = list((ROOT / "crates").rglob("*.rs"))
        found = list(anchors((ROOT / ".cargo" / "mutants.toml").read_text()))
        self.assertTrue(found)
        for match in found:
            operator = (match["replaced"] or match["deleted"]).replace("\\", "")
            line, col = int(match["line"]), int(match["col"])
            candidates = [path for path in sources if path.name == f"{match['file']}.rs"]
            self.assertTrue(candidates, match.group(0))

            def points_at(path):
                lines = path.read_text().splitlines()
                if line > len(lines):
                    return False
                text = lines[line - 1]
                return text[col - 1:col - 1 + len(operator)] == operator and any(
                    f"fn {match['fn']}" in earlier for earlier in lines[:line]
                )

            self.assertTrue(
                any(points_at(path) for path in candidates),
                f"{match.group(0)} no longer points at `{operator}`; re-derive the anchor",
            )


if __name__ == "__main__":
    sys.dont_write_bytecode = True
    unittest.main()
