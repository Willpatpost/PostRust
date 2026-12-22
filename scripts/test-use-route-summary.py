"""Self-contained integrity tests for the representative-use pair reader."""

import importlib.util
import io
import json
from contextlib import redirect_stdout
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest


SCRIPT = Path(__file__).with_name("use-route-summary.py")
SPEC = importlib.util.spec_from_file_location("use_route_summary", SCRIPT)
SUMMARY = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SUMMARY)
CLASSES = SUMMARY.CLASS_ORDER
BUDGET = 16666667
CAMERA = "1" * 64
PRE_EDIT = "2" * 64
POST_EDIT = "3" * 64
LOOK_AWAY = "4" * 64


def nearest(values, q):
    """Independent tiny witness for the ratified sorted nearest-rank rule."""
    ordered = sorted(values)
    return ordered[int((len(ordered) - 1) * q + 0.5)]


def read_json(path):
    return json.loads(path.read_text(encoding="utf-8"))


def write_json(path, value):
    path.write_text(json.dumps(value, indent=1, allow_nan=False) + "\n", encoding="utf-8")


def replace_first_number(path, key, replacement):
    """Replace one JSONL number without introducing a duplicate key."""
    text = path.read_text(encoding="utf-8")
    marker = f'"{key}":'
    before, rest = text.split(marker, 1)
    _number, after = rest.split(",", 1)
    path.write_text(before + marker + replacement + "," + after, encoding="utf-8")


def regenerate(root):
    with redirect_stdout(io.StringIO()):
        result = SUMMARY.summarize(root)
    if result != 0:
        raise AssertionError(f"fixture summarizer refused: {root}")


def all_records(root):
    return sorted(root.glob("*/run-*/evidence/result-use-*.json"))


def mutate_records(root, mutation, include_correctness=True):
    for path in all_records(root):
        if not include_correctness and "correctness" in path.parts:
            continue
        value = read_json(path)
        mutation(value)
        write_json(path, value)


def mutate_summary(root, mutation):
    path = root / "summary.json"
    value = read_json(path)
    mutation(value)
    write_json(path, value)


def make_route(root, revision="a" * 40, cpu_offset=0, gpu_offset=0.0, tree="d" * 40):
    """Create a complete tiny route; no historical/pod files are consulted."""
    root = Path(root)
    (root / "environment").mkdir(parents=True)
    warm_trials, cold_trials = 2, 1
    manifest = [
        "fixture environment",
        f"tree: {revision} dirty=''",
        f"source_tree: {tree}",
        f"profile: release trials: warm={warm_trials} cold={cold_trials}",
        "device policy: self-contained fixture",
        "deviceName: Test GPU",
        "driverName: TestDriver",
        "driverInfo: 1.0",
        "USE_WIDTH=1280",
        "USE_HEIGHT=720",
        "USE_FPS_TARGET=60",
        f"USE_BUDGET_NS={BUDGET}",
        "USE_STILL_WARMUP=1",
        "USE_STILL_SAMPLES=4",
        "USE_WALK_WARMUP=1",
        "USE_WALK_SAMPLES=4",
        "USE_REVERSAL_WARMUP=1",
        "USE_REVERSAL_SAMPLES=4",
        "USE_TELEPORT_WARMUP=1",
        "USE_TELEPORT_SAMPLES=4",
        "USE_EDIT_WARMUP=1",
        "USE_EDIT_SAMPLES=4",
        "USE_COLD_SAMPLES=3",
    ]
    (root / "environment/manifest.txt").write_text("\n".join(manifest) + "\n", encoding="utf-8")

    for pass_name, trials in (("warm", warm_trials), ("cold", cold_trials)):
        pass_dir = root / pass_name
        pass_dir.mkdir()
        ledger = []
        for run_index in range(1, trials + 1):
            run_name = f"run-{run_index:02d}"
            run_dir = pass_dir / run_name
            evidence = run_dir / "evidence"
            evidence.mkdir(parents=True)
            samples = []
            class_records = []
            count = 4 if pass_name == "warm" else 3
            for class_index, name in enumerate(CLASSES):
                cpu = [
                    1000 + class_index * 100 + run_index * 7 + sample_index * 3 + cpu_offset
                    for sample_index in range(count)
                ]
                gpu = [
                    round(0.001 + class_index * 0.0001 + run_index * 0.00002 + sample_index * 0.00001 + gpu_offset, 6)
                    for sample_index in range(count)
                ]
                uploaded = [class_index * 10 + sample_index for sample_index in range(count)]
                for sample_index in range(count):
                    samples.append({
                        "class": name,
                        "seq": sample_index,
                        "cpu_ns": cpu[sample_index],
                        "gpu_ms": gpu[sample_index],
                        "uploaded_bytes": uploaded[sample_index],
                    })
                class_records.append({
                    "class": name,
                    "n": count,
                    "cpu_p50_ns": nearest(cpu, 0.50),
                    "cpu_p99_ns": nearest(cpu, 0.99),
                    "cpu_misses": sum(value > BUDGET for value in cpu),
                    "gpu_samples": count,
                    "gpu_p50_ms": nearest(gpu, 0.50),
                    "gpu_p99_ms": nearest(gpu, 0.99),
                    "gpu_misses": sum(value * 1.0e6 > BUDGET for value in gpu),
                    "transfer_bytes": sum(uploaded),
                    "frame_bytes_max": max(uploaded),
                    "residency_device_memory": 10 + run_index,
                    "residency_texture_bytes": 1000 + class_index,
                })
            record = {
                "workload": "representative-use",
                "pass": pass_name,
                "build": "release",
                "quality": "high",
                "scene": "night-market",
                "source_revision": revision,
                "source_tree": tree,
                "adapter": "Test GPU — discrete",
                "device_note": "non-software device",
                "gpu_timestamps_supported": "true",
                "view": "1280x720",
                "budget_ns": BUDGET,
                "cold_boundary": (
                    "First frame sampled without warmup."
                    if pass_name == "cold"
                    else "Per-class warmup frames precede every sample."
                ),
                "hygiene": "validation OFF + zero captures in timing legs; the correctness leg carries them",
                "class_records": class_records,
                "scene_attach_bytes": 100,
                "edit_swap_bytes": 200,
                "setup_to_present_ms": 10.0 + run_index,
                "edit_to_present_ms": 2.0 + run_index,
                "edit_commit_ms": 1.0 + run_index,
                "edit_swap_ms": 2.0 + run_index,
                "peak_resident_kib": None,
                "residency_trace": None,
                "residency_end": json.dumps({
                    "device_memory": 10 + run_index,
                    "texture_bytes": 1000,
                    "texture_memory": 5,
                    "descriptor_pools": 1,
                    "descriptor_sets": 5,
                    "samplers": 2,
                }),
                "camera_digest": CAMERA,
                "samples": len(samples),
                "samples_file": f"use-samples-{pass_name}.jsonl",
            }
            write_json(evidence / f"result-use-{pass_name}.json", record)
            (evidence / record["samples_file"]).write_text(
                "\n".join(json.dumps(sample, allow_nan=False) for sample in samples) + "\n",
                encoding="utf-8",
            )
            (run_dir / "command.txt").write_text(
                f"cargo test fixture {pass_name} {run_name} exit=0 wall_ms=1\n", encoding="utf-8"
            )
            (run_dir / "stdout.txt").write_text(
                "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured\n", encoding="utf-8"
            )
            ledger.append(f"{pass_name}\t{run_name}\t0\t1")
        (pass_dir / "runs.tsv").write_text("\n".join(ledger) + "\n", encoding="utf-8")

    correctness_dir = root / "correctness/run-01"
    correctness_evidence = correctness_dir / "evidence"
    correctness_evidence.mkdir(parents=True)
    correctness = {
        "workload": "representative-use-correctness",
        "pass": "correctness",
        "scene": "night-market",
        "source_revision": revision,
        "source_tree": tree,
        "quality": "high",
        "adapter": "Test GPU — discrete",
        "device_note": "non-software device",
        "view": "1280x720",
        "timing_evidence": "NO — captures and validation live here, out of the timing legs",
        "edit_survives_reopen": "true",
        "pre_edit_digest": PRE_EDIT,
        "post_edit_digest": POST_EDIT,
        "look_away_digest": LOOK_AWAY,
        "validation_errors": 0,
    }
    write_json(correctness_evidence / "result-use-correctness.json", correctness)
    (correctness_dir / "command.txt").write_text("cargo test fixture correctness exit=0 wall_ms=1\n", encoding="utf-8")
    (correctness_dir / "stdout.txt").write_text(
        "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured\n", encoding="utf-8"
    )
    regenerate(root)
    return root


class PairIntegrityTests(unittest.TestCase):
    def make_pair(self, temporary):
        root = Path(temporary)
        a = make_route(root / "a")
        b = make_route(root / "b", revision="b" * 40, cpu_offset=11, gpu_offset=0.0001)
        return a, b

    def run_pair(self, a, b, out):
        result = subprocess.run(
            [sys.executable, "-X", "utf8", "-B", str(SCRIPT), "--pair", str(a), str(b), "--out", str(out)],
            capture_output=True,
            text=True,
        )
        report = read_json(out) if out.exists() else None
        return result, report

    def assert_refusal(self, mutation, needle):
        with tempfile.TemporaryDirectory() as temporary:
            a, b = self.make_pair(temporary)
            mutation(b)
            out = Path(temporary) / "pair.json"
            result, report = self.run_pair(a, b, out)
            self.assertEqual(result.returncode, 1, result.stderr + result.stdout)
            self.assertIsNotNone(report)
            self.assertEqual(report["status"], "refused")
            self.assertEqual(report["passes"], {})
            self.assertTrue(
                any(needle.lower() in problem.lower() for problem in report["pairing_problems"]),
                report["pairing_problems"],
            )
            self.assertNotIn("paired report written", result.stdout)

    def test_summary_only_directory_is_not_raw_evidence(self):
        with tempfile.TemporaryDirectory() as temporary:
            a, b = self.make_pair(temporary)
            incomplete = Path(temporary) / "summary-only"
            incomplete.mkdir()
            shutil.copy(b / "summary.json", incomplete / "summary.json")
            result, report = self.run_pair(a, incomplete, Path(temporary) / "pair.json")
            self.assertEqual(result.returncode, 1, result.stderr + result.stdout)
            self.assertEqual(report["status"], "refused")
            self.assertEqual(report["passes"], {})
            self.assertTrue(any("manifest" in problem for problem in report["pairing_problems"]))

    def test_known_good_pair_round_trips_and_swaps_arms(self):
        with tempfile.TemporaryDirectory() as temporary:
            a, b = self.make_pair(temporary)
            first_out = Path(temporary) / "ab.json"
            second_out = Path(temporary) / "ba.json"
            first, first_report = self.run_pair(a, b, first_out)
            second, second_report = self.run_pair(b, a, second_out)
            self.assertEqual(first.returncode, 0, first.stderr + first.stdout)
            self.assertEqual(second.returncode, 0, second.stderr + second.stdout)
            self.assertEqual(first_report["status"], "paired")
            self.assertEqual(first_report["pairing_problems"], [])
            self.assertEqual(first_report["evidence"], {"a": "route-raw-v2", "b": "route-raw-v2"})
            self.assertNotEqual(first_report["source"]["a"]["revision"], first_report["source"]["b"]["revision"])
            self.assertEqual(set(first_report["passes"]), {"warm", "cold"})
            for pass_name in ("warm", "cold"):
                self.assertEqual(set(first_report["passes"][pass_name]), set(CLASSES))
            axis = first_report["passes"]["warm"]["stationary"]["cpu_p50_ns"]
            reverse = second_report["passes"]["warm"]["stationary"]["cpu_p50_ns"]
            self.assertEqual(axis["delta"], -reverse["delta"])

    def test_current_raw_source_identity_is_required(self):
        def missing_revision(root):
            mutate_records(
                root,
                lambda value: [value.pop(key, None) for key in ("source_revision", "revision", "commit", "commit_sha")],
            )

        def missing_tree(root):
            mutate_records(root, lambda value: value.pop("source_tree", None))

        self.assert_refusal(missing_revision, "source revision")
        self.assert_refusal(missing_tree, "source tree")

    def test_current_tree_alias_must_be_manifest_tree(self):
        def alias(root):
            mutate_records(
                root,
                lambda value: value.__setitem__("tree", value["source_revision"]),
            )

        self.assert_refusal(alias, "source tree")

    def test_estimator_witness_is_manual_nearest_rank_not_pooled(self):
        # n=4: p50 index=floor(3*.50+.5)=2 -> 30; p99 index=floor(3*.99+.5)=3 -> 40.
        self.assertEqual(SUMMARY.percentile([10, 20, 30, 40], 0.50), 30)
        self.assertEqual(SUMMARY.percentile([10, 20, 30, 40], 0.99), 40)
        # n=2: p50 index=floor(1*.50+.5)=1 -> 20 (half up, not an average).
        self.assertEqual(SUMMARY.percentile([10, 20], 0.50), 20)
        with tempfile.TemporaryDirectory() as temporary:
            a, b = self.make_pair(temporary)
            out = Path(temporary) / "pair.json"
            result, report = self.run_pair(a, b, out)
            self.assertEqual(result.returncode, 0, result.stderr + result.stdout)
            per_run = []
            pooled_rows = []
            for run_dir in sorted((a / "warm").glob("run-*")):
                record = read_json(run_dir / "evidence/result-use-warm.json")
                rows = [json.loads(line) for line in (run_dir / "evidence" / record["samples_file"]).read_text().splitlines()]
                class_rows = [row for row in rows if row["class"] == "stationary"]
                per_run.append(nearest([row["cpu_ns"] for row in class_rows], 0.50))
                pooled_rows.extend(row["cpu_ns"] for row in class_rows)
            expected = sorted(per_run)[len(per_run) // 2]
            self.assertEqual(report["passes"]["warm"]["stationary"]["cpu_p50_ns"]["a"], expected)
            self.assertNotEqual(nearest(pooled_rows, 0.50), expected)

    def test_missing_and_repeated_trials_refuse_independently(self):
        def missing(root):
            shutil.rmtree(root / "warm/run-02")

        def repeated(root):
            shutil.copytree(root / "warm/run-02", root / "warm/run-03")

        self.assert_refusal(missing, "trials")
        self.assert_refusal(repeated, "trials")

    def test_incomplete_arm_and_class_coverage_refuse_independently(self):
        def missing_arm(root):
            shutil.rmtree(root / "cold")

        def missing_class(root):
            path = root / "warm/run-01/evidence/use-samples-warm.jsonl"
            rows = [json.loads(line) for line in path.read_text().splitlines()]
            path.write_text("\n".join(json.dumps(row) for row in rows if row["class"] != "edit") + "\n")

        self.assert_refusal(missing_arm, "cold")
        self.assert_refusal(missing_class, "class")

    def test_wrong_driver_device_scene_quality_and_workload_refuse(self):
        def wrong_driver(root):
            manifest = root / "environment/manifest.txt"
            manifest.write_text(manifest.read_text().replace("driverName: TestDriver", "driverName: OtherDriver"))
            mutate_summary(root, lambda value: value.__setitem__("driver", "OtherDriver"))

        def wrong_device(root):
            def change(record):
                record["adapter"] = "Other GPU — discrete"
            mutate_records(root, change)
            manifest = root / "environment/manifest.txt"
            manifest.write_text(manifest.read_text().replace("deviceName: Test GPU", "deviceName: Other GPU"))
            regenerate(root)

        def wrong_scene(root):
            mutate_records(root, lambda record: record.__setitem__("scene", "other-scene"))
            regenerate(root)

        def wrong_quality(root):
            mutate_records(root, lambda record: record.__setitem__("quality", "low"))
            regenerate(root)

        def wrong_workload(root):
            mutate_summary(root, lambda value: value.__setitem__("workload", "other-workload"))

        for mutation, needle in (
            (wrong_driver, "driver"),
            (wrong_device, "device"),
            (wrong_scene, "scene"),
            (wrong_quality, "quality"),
            (wrong_workload, "workload"),
        ):
            with self.subTest(needle=needle):
                self.assert_refusal(mutation, needle)

    def test_stale_tree_camera_budget_and_sequence_refuse(self):
        def stale_tree(root):
            mutate_summary(root, lambda value: value.__setitem__("source_revision", "c" * 40))

        def wrong_camera(root):
            mutate_summary(root, lambda value: value["warm"].__setitem__("camera_digest", "5" * 64))

        def wrong_budget(root):
            def change(record):
                record["budget_ns"] += 1
            mutate_records(root, change, include_correctness=False)
            manifest = root / "environment/manifest.txt"
            manifest.write_text(manifest.read_text().replace(f"USE_BUDGET_NS={BUDGET}", f"USE_BUDGET_NS={BUDGET + 1}"))
            regenerate(root)

        def wrong_sequence(root):
            path = root / "warm/run-01/evidence/use-samples-warm.jsonl"
            rows = [json.loads(line) for line in path.read_text().splitlines()]
            rows[0]["seq"] = 1
            path.write_text("\n".join(json.dumps(row) for row in rows) + "\n")

        for mutation, needle in (
            (stale_tree, "revision"),
            (wrong_camera, "camera"),
            (wrong_budget, "budget"),
            (wrong_sequence, "sequence"),
        ):
            with self.subTest(needle=needle):
                self.assert_refusal(mutation, needle)

    def test_missing_gpu_counters_and_unsupported_timestamps_refuse(self):
        def missing_counter(root):
            path = root / "warm/run-01/evidence/use-samples-warm.jsonl"
            rows = [json.loads(line) for line in path.read_text().splitlines()]
            rows[0]["gpu_ms"] = None
            path.write_text("\n".join(json.dumps(row) for row in rows) + "\n")

        def unsupported(root):
            mutate_records(root, lambda record: record.__setitem__("gpu_timestamps_supported", "false"), include_correctness=False)
            regenerate(root)

        self.assert_refusal(missing_counter, "GPU counter")
        self.assert_refusal(unsupported, "timestamps")

    def test_malformed_nonfinite_and_duplicate_json_refuse(self):
        def malformed(root):
            path = root / "warm/run-01/evidence/use-samples-warm.jsonl"
            rows = [json.loads(line) for line in path.read_text().splitlines()]
            rows[0]["cpu_ns"] = "not-a-number"
            path.write_text("\n".join(json.dumps(row) for row in rows) + "\n")

        def nonfinite(root):
            replace_first_number(root / "warm/run-01/evidence/use-samples-warm.jsonl", "cpu_ns", "NaN")

        def overflow(root):
            replace_first_number(root / "warm/run-01/evidence/use-samples-warm.jsonl", "gpu_ms", "1e999")

        def boolean_counter(root):
            def change(value):
                value["warm"]["per_run"][0]["residency_end"]["descriptor_pools"] = True
            mutate_summary(root, change)

        def duplicate_summary(root):
            path = root / "summary.json"
            text = path.read_text()
            path.write_text(text.replace('"workload":', '"workload":"other", "workload":', 1))

        def duplicate_raw(root):
            path = root / "warm/run-01/evidence/use-samples-warm.jsonl"
            text = path.read_text()
            path.write_text(text.replace('"cpu_ns":', '"cpu_ns":1, "cpu_ns":', 1))

        for case, mutation, needle in (
            ("malformed", malformed, "integer"),
            ("nonfinite", nonfinite, "constant"),
            ("overflow", overflow, "number"),
            ("boolean-counter", boolean_counter, "per_run"),
            ("duplicate-summary", duplicate_summary, "duplicate"),
            ("duplicate-raw", duplicate_raw, "duplicate"),
        ):
            with self.subTest(case=case):
                self.assert_refusal(mutation, needle)

    def test_inconsistent_correctness_and_reported_defects_refuse(self):
        def bad_correctness(root):
            path = root / "correctness/run-01/evidence/result-use-correctness.json"
            value = read_json(path)
            value["validation_errors"] = 1
            write_json(path, value)

        def wrong_content(root):
            mutate_summary(root, lambda value: value["correctness"].__setitem__("post_edit_digest", "5" * 64))

        def defects(root):
            mutate_summary(root, lambda value: value.__setitem__("defects", ["injected defect"]))

        for mutation, needle in (
            (bad_correctness, "validation"),
            (wrong_content, "correctness"),
            (defects, "defects"),
        ):
            with self.subTest(needle=needle):
                self.assert_refusal(mutation, needle)


if __name__ == "__main__":
    unittest.main()
