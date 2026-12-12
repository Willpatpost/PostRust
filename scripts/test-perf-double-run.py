"""Drive the real CLI and require honest completion counts for double runs."""

import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest


class DoubleRunEvidence(unittest.TestCase):
    def check_route(self, route, first, second, verdict, passed):
        with TemporaryDirectory() as root:
            folder = Path(root) / route
            folder.mkdir()
            rows = ["label\tfile\texit\twall_ms\tpeak_rss_kib\tvmhwm_kib"]
            for i, raw in enumerate((first, second), 1):
                label = f"run-{i:02}"
                file = label + ".stdout.txt"
                (folder / file).write_bytes(raw)
                rows.append(f"{label}\t{file}\t0\t1\t0\t0")
            (folder / "runs.tsv").write_text("\n".join(rows) + "\n", encoding="utf8")
            (folder / "correctness.txt").write_text(verdict, encoding="utf8")
            script = Path(__file__).with_name("perf-baseline-summary.py")
            run = subprocess.run([sys.executable, "-X", "utf8", script, root, "3", route],
                                 capture_output=True)
            index = json.loads((Path(root) / "index.json").read_text(encoding="utf8"))
            self.assertEqual(run.returncode == 0, passed, run.stderr)
            self.assertEqual(not index["defects"], passed)
            self.assertEqual(index["route_coverage"]["protocol_complete"], int(passed))

    def test_oracles_compare_raw_bytes_even_with_positive_verdict(self):
        verdict = "double-run outputs BYTE-IDENTICAL (the pins are stable across processes)"
        for route, raw in [
            ("oracle-save", b"save-len=1209\nsave-fnv=c6c1b46c7d21843b\n"),
            ("oracle-fingerprint", b"engine=6504123a47cab66f\nstate=937bd3b6f56f07e0\n"),
        ]:
            self.check_route(route, raw, raw, verdict, True)
            self.check_route(route, raw, raw[:-2] + b"9\n", verdict, False)
            self.check_route(route, raw, raw + b"\n", verdict, False)
            self.check_route(route, raw, raw, "", False)

    def test_logical_routes_require_evidence_and_an_affirmative_verdict(self):
        for route, raw, verdict in [
            ("w1-sim-double", b"  fingerprints: 123\n",
             "sim double-run logical digest lines IDENTICAL across the two runs"),
            ("w5-persist-demo", b"  closed at tick 150\n",
             "persist-demo double-run logical outcome lines IDENTICAL"),
        ]:
            self.check_route(route, raw, b"timing noise\n" + raw, verdict, True)
            self.check_route(route, b"", b"", "", False)
            self.check_route(route, b"noise", b"noise", verdict, False)
            self.check_route(route, raw, raw, "unknown", False)
            self.check_route(route, raw, raw + raw, verdict, False)


if __name__ == "__main__":
    unittest.main()
