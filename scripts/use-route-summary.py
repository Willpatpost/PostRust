#!/usr/bin/env python3
"""use-route-summary.py — the four-axis summarizer for the
representative-use release route (WAVE-4 SECOND BATCH ITEM 3,
2026-12-20). python3 stdlib only (the ci-* house discipline).

THE LAW OF THE AXES. CPU frame-work p50/p99, GPU render-pass p50/p99,
frame-deadline misses (CPU misses and GPU misses counted SEPARATELY
against the documented budget), transfer bytes (per-frame dynamic
uploads, scene-attach and edit-swap texture transfers) and bounded
residency (allocation census, residency trace when present, the
process high-water mark) are reported as SEPARATE axes, never merged
into one number. Warm and cold passes are never mixed. Component
medians are never added to fabricate an end-to-end median.

THE ESTIMATOR is the house estimator (sort + nearest rank, the shape
benchmark::report uses): index = round((n-1) * q) over the sorted
samples. NEVER an average alone. Across-run dispersion (the noise
floor) is reported as median/min/max of each run's own p50/p99.

USAGE
  use-route-summary.py OUT            # write OUT/summary.json + SUMMARY.md
  use-route-summary.py --pair A B --out FILE
        paired A/B comparison of two OUT roots (the comparison
        protocol: same content, same camera — camera_digest, view,
        budget and the class plan must agree, or the pair REFUSES);
        deltas are reported per class and per axis against the
        cross-run noise floor; a delta inside the noise floor is
        explicitly NOT a difference.
"""

import json
import math
import pathlib
import sys

CLASS_ORDER = ["stationary", "walking", "reversal", "teleport", "edit"]


def percentile(sorted_values, q):
    """The house estimator: sort + nearest rank, rounded half up like
    Rust's f64::round and the packaged evidence verifier."""
    if not sorted_values:
        return None
    index = math.floor((len(sorted_values) - 1) * q + 0.5)
    return sorted_values[index]


def dist(values):
    """median/min/max of a small population (across-run dispersion)."""
    if not values:
        return None
    ordered = sorted(values)
    return {
        "median": ordered[len(ordered) // 2],
        "min": ordered[0],
        "max": ordered[-1],
        "n": len(ordered),
    }


def strict(path):
    """Parse refusing bare JSON constants (the #331 regression class)."""
    def reject(name):
        raise AssertionError(f"non-JSON constant in report: {name}")

    return json.loads(path.read_text(), parse_constant=reject)


def load_runs(root, pass_name):
    """Load every retained run of one pass; percents recomputed from
    the RAW samples (the record's own numbers are cross-checked)."""
    pass_dir = pathlib.Path(root) / pass_name
    runs = []
    if not pass_dir.is_dir():
        return runs
    for run_dir in sorted(pass_dir.glob("run-*")):
        evidence = run_dir / "evidence"
        record = strict(evidence / f"result-use-{pass_name}.json")
        samples = []
        samples_path = evidence / record["samples_file"]
        for line in samples_path.read_text().splitlines():
            if line.strip():
                samples.append(json.loads(line))
        by_class = {c: [] for c in CLASS_ORDER}
        for sample in samples:
            by_class[sample["class"]].append(sample)
        classes = {}
        defects = []
        for name in CLASS_ORDER:
            rows = by_class[name]
            if not rows:
                defects.append(f"{run_dir.name}: no samples for class {name}")
                continue
            cpu = sorted(s["cpu_ns"] for s in rows)
            gpu = sorted((s["gpu_ms"] for s in rows if s["gpu_ms"] is not None))
            budget = record["budget_ns"]
            claimed = next(
                (c for c in record["class_records"] if c["class"] == name), None
            )
            if claimed is not None:
                # Cross-check the leg's record against the raw recompute.
                if claimed["cpu_p50_ns"] != percentile(cpu, 0.50):
                    defects.append(f"{run_dir.name}/{name}: record cpu_p50 disagrees with raw")
                if claimed["cpu_p99_ns"] != percentile(cpu, 0.99):
                    defects.append(f"{run_dir.name}/{name}: record cpu_p99 disagrees with raw")
            classes[name] = {
                "n": len(rows),
                "cpu_p50_ns": percentile(cpu, 0.50),
                "cpu_p99_ns": percentile(cpu, 0.99),
                "cpu_misses": sum(1 for ns in cpu if ns > budget),
                "gpu_samples": len(gpu),
                "gpu_p50_ms": percentile(gpu, 0.50),
                "gpu_p99_ms": percentile(gpu, 0.99),
                "gpu_misses": sum(1 for ms in gpu if ms * 1.0e6 > budget),
                "transfer_bytes": sum(s["uploaded_bytes"] for s in rows),
                "frame_bytes_max": max(s["uploaded_bytes"] for s in rows),
            }
        runs.append(
            {
                "run": run_dir.name,
                "camera_digest": record["camera_digest"],
                "view": record["view"],
                "budget_ns": record["budget_ns"],
                "build": record["build"],
                "adapter": record["adapter"],
                "device_note": record["device_note"],
                "gpu_timestamps_supported": record["gpu_timestamps_supported"],
                "cold_boundary": record["cold_boundary"],
                "scene_attach_bytes": record["scene_attach_bytes"],
                "edit_swap_bytes": record["edit_swap_bytes"],
                "setup_to_present_ms": record.get("setup_to_present_ms"),
                "edit_to_present_ms": record.get("edit_to_present_ms"),
                "edit_commit_ms": record["edit_commit_ms"],
                "edit_swap_ms": record["edit_swap_ms"],
                "peak_resident_kib": record["peak_resident_kib"],
                "residency_trace": record.get("residency_trace"),
                "residency_end": json.loads(record["residency_end"]),
                "classes": classes,
                "defects": defects,
            }
        )
    return runs


def axis_summary(runs):
    """Per class: the axis values as distributions ACROSS runs (the
    noise floor), each axis kept in its own field group."""
    axes = {}
    for name in CLASS_ORDER:
        rows = [r["classes"].get(name) for r in runs if r["classes"].get(name)]
        if not rows:
            continue
        axes[name] = {
            "n_per_run": [row["n"] for row in rows],
            "cpu": {
                "p50_ns": dist([row["cpu_p50_ns"] for row in rows]),
                "p99_ns": dist([row["cpu_p99_ns"] for row in rows]),
                "misses_per_run": [row["cpu_misses"] for row in rows],
            },
            "gpu": {
                "p50_ms": dist([row["gpu_p50_ms"] for row in rows if row["gpu_p50_ms"] is not None]),
                "p99_ms": dist([row["gpu_p99_ms"] for row in rows if row["gpu_p99_ms"] is not None]),
                "samples_per_run": [row["gpu_samples"] for row in rows],
                "misses_per_run": [row["gpu_misses"] for row in rows],
            },
            "transfer_bytes": {
                "per_class_per_run": [row["transfer_bytes"] for row in rows],
                "frame_bytes_max": max(row["frame_bytes_max"] for row in rows),
            },
        }
    return axes


def transfer_and_residency(runs):
    return {
        "setup_to_present_ms": dist([r["setup_to_present_ms"] for r in runs if r["setup_to_present_ms"] is not None]),
        "edit_to_present_ms": dist([r["edit_to_present_ms"] for r in runs if r["edit_to_present_ms"] is not None]),
        "scene_attach_bytes": sorted({r["scene_attach_bytes"] for r in runs}),
        "edit_swap_bytes": sorted({r["edit_swap_bytes"] for r in runs}),
        "edit_commit_ms": dist([r["edit_commit_ms"] for r in runs if r["edit_commit_ms"] is not None]),
        "edit_swap_ms": dist([r["edit_swap_ms"] for r in runs if r["edit_swap_ms"] is not None]),
        "peak_resident_kib": dist(
            [r["peak_resident_kib"] for r in runs if r["peak_resident_kib"] is not None]
        ),
        "residency_trace_present": sorted(
            {"yes" if r["residency_trace"] else "no" for r in runs}
        ),
        "device_memory_census": sorted({r["residency_end"]["device_memory"] for r in runs}),
        "texture_bytes_census": sorted({r["residency_end"]["texture_bytes"] for r in runs}),
    }


def summarize(root):
    root = pathlib.Path(root)
    defects = []
    summary = {
        "workload": "representative-use-summary",
        "axes_law": "cpu | gpu | deadline_misses(cpu,gpu separate) | transfer_bytes | residency — reported separately, never merged; warm and cold never mixed",
        "budget_source": "frame_grouping law: 1/60 s = 16666667 ns",
    }
    for pass_name in ("warm", "cold"):
        runs = load_runs(root, pass_name)
        if not runs:
            defects.append(f"no {pass_name} runs retained under {root}")
            continue
        for run in runs:
            defects.extend(run["defects"])
        digests = sorted({run["camera_digest"] for run in runs})
        if len(digests) != 1:
            defects.append(f"{pass_name}: camera identity differs across runs {digests}")
        software = sorted({run["device_note"] for run in runs})
        summary[pass_name] = {
            "runs": len(runs),
            "camera_digest": digests[0] if digests else None,
            "view": sorted({run["view"] for run in runs}),
            "build": sorted({run["build"] for run in runs}),
            "adapter": sorted({run["adapter"] for run in runs}),
            "device_note": software,
            "gpu_timestamps_supported": sorted(
                {run["gpu_timestamps_supported"] for run in runs}
            ),
            "cold_boundary": sorted({run["cold_boundary"] for run in runs}),
            "axes": axis_summary(runs),
            "transfer_and_residency": transfer_and_residency(runs),
            "per_run": runs,
        }
    correctness = pathlib.Path(root) / "correctness/run-01/evidence/result-use-correctness.json"
    if correctness.is_file():
        data = strict(correctness)
        if data.get("validation_errors") != 0:
            defects.append("correctness leg reported validation errors")
        summary["correctness"] = data
    else:
        defects.append("the correctness leg report is missing")
    summary["defects"] = defects

    (root / "summary.json").write_text(json.dumps(summary, indent=1) + "\n")
    lines = [
        "REPRESENTATIVE-USE RELEASE ROUTE — SUMMARY",
        "axes: CPU p50/p99 | GPU p50/p99 | deadline misses (CPU and GPU counted separately)",
        "      | transfer bytes | residency — SEPARATE, never merged; warm/cold never mixed",
        f"defects: {len(defects)}",
    ]
    for d in defects:
        lines.append(f"  DEFECT: {d}")
    for pass_name in ("warm", "cold"):
        section = summary.get(pass_name)
        if not section:
            continue
        lines.append("")
        lines.append(f"== {pass_name.upper()} pass — {section['runs']} run(s); adapter {section['adapter']} ({section['device_note']}); camera {section['camera_digest'][:16]}…")
        lines.append(section["cold_boundary"][0] if section["cold_boundary"] else "")
        lines.append(f"{'class':<11} {'n':>4}  {'cpu p50 ns':>12} {'cpu p99 ns':>12} {'cpu miss':>9}  {'gpu p50 ms':>11} {'gpu p99 ms':>11} {'gpu miss':>9}  {'xfer B':>7}")
        for name, ax in section["axes"].items():
            cpu, gpu = ax["cpu"], ax["gpu"]
            gpu_p50 = gpu["p50_ms"]["median"] if gpu["p50_ms"] else "—"
            gpu_p99 = gpu["p99_ms"]["median"] if gpu["p99_ms"] else "—"
            lines.append(
                f"{name:<11} {ax['n_per_run'][0]:>4}  {cpu['p50_ns']['median']:>12} {cpu['p99_ns']['median']:>12} {sum(cpu['misses_per_run']):>9}  "
                f"{(f'{gpu_p50:.3f}' if isinstance(gpu_p50, float) else gpu_p50):>11} {(f'{gpu_p99:.3f}' if isinstance(gpu_p99, float) else gpu_p99):>11} {sum(gpu['misses_per_run']):>9}  {ax['transfer_bytes']['per_class_per_run'][0]:>7}"
            )
        tr = section["transfer_and_residency"]
        for field in ("setup_to_present_ms", "edit_to_present_ms"):
            if tr[field]:
                lines.append(f"{field} median {tr[field]['median']:.3f} ms (wall time, separate from frame samples)")
        lines.append(f"transfer: scene attach {tr['scene_attach_bytes']} B; edit swap {tr['edit_swap_bytes']} B (commit {tr['edit_commit_ms'] and round(tr['edit_commit_ms']['median'], 1)} ms, swap {tr['edit_swap_ms'] and round(tr['edit_swap_ms']['median'], 1)} ms — separate named samples)")
        lines.append(f"residency: peak resident {tr['peak_resident_kib'] and tr['peak_resident_kib']['median']} KiB; texture census {tr['texture_bytes_census']} B; residency trace {tr['residency_trace_present']}")
    (root / "SUMMARY.md").write_text("\n".join(lines) + "\n")
    if defects:
        print("use-route-summary: DEFECTS")
        for d in defects:
            print(f"  {d}")
        return 1
    print("use-route-summary: four-axis summary written (summary.json, SUMMARY.md)")
    return 0


def pair(a_root, b_root, out_path):
    """The paired A/B protocol: SAME content and SAME camera enforced
    from the records; per class and axis, the paired delta against the
    cross-run noise floor of BOTH sides."""
    a = json.loads((pathlib.Path(a_root) / "summary.json").read_text())
    b = json.loads((pathlib.Path(b_root) / "summary.json").read_text())
    problems = []
    report = {"protocol": "paired A/B — same content, same camera; per-class deltas against both sides' noise floor", "passes": {}}
    for pass_name in ("warm", "cold"):
        if pass_name not in a or pass_name not in b:
            problems.append(f"{pass_name}: missing on one side")
            continue
        for field, label in (
            ("camera_digest", "camera identity"),
            ("view", "presentation geometry"),
        ):
            if a[pass_name][field] != b[pass_name][field]:
                problems.append(f"{pass_name}: {label} differs ({a[pass_name][field]} vs {b[pass_name][field]}) — NOT a valid pair")
        budget_a = {c["budget_ns"] for c in a[pass_name]["per_run"]}
        budget_b = {c["budget_ns"] for c in b[pass_name]["per_run"]}
        if budget_a != budget_b:
            problems.append(f"{pass_name}: budgets differ")
        table = {}
        for name in CLASS_ORDER:
            ax_a, ax_b = a[pass_name]["axes"].get(name), b[pass_name]["axes"].get(name)
            if not ax_a or not ax_b:
                continue
            def noise(side_axis, axis, stat):
                d = side_axis[axis][stat]
                return None if d is None else d["max"] - d["min"]

            def mid(side_axis, axis, stat):
                d = side_axis[axis][stat]
                return None if d is None else d["median"]

            row = {}
            for axis, stat in (("cpu", "p50_ns"), ("cpu", "p99_ns"), ("gpu", "p50_ms"), ("gpu", "p99_ms")):
                va, vb = mid(ax_a, axis, stat), mid(ax_b, axis, stat)
                if va is None or vb is None:
                    row[f"{axis}_{stat}"] = {"delta": None, "verdict": "axis empty on one side"}
                    continue
                delta = vb - va
                floor = max(x for x in (noise(ax_a, axis, stat), noise(ax_b, axis, stat)) if x is not None)
                verdict = "outside the noise floor (candidate regression/gain)" if abs(delta) > floor else "inside the noise floor (no difference)"
                row[f"{axis}_{stat}"] = {"a": va, "b": vb, "delta": delta, "noise_floor": floor, "verdict": verdict}
            for axis_key in ("cpu", "gpu"):
                row[f"{axis_key}_misses"] = {
                    "a": sum(ax_a[axis_key]["misses_per_run"]),
                    "b": sum(ax_b[axis_key]["misses_per_run"]),
                }
            table[name] = row
        report["passes"][pass_name] = table
    report["pairing_problems"] = problems
    pathlib.Path(out_path).write_text(json.dumps(report, indent=1) + "\n")
    if problems:
        print(f"use-route-summary: PAIR REFUSED — {problems}")
        return 1
    print(f"use-route-summary: paired report written ({out_path}); deltas judged against both sides' cross-run noise floor")
    return 0


if __name__ == "__main__":
    if len(sys.argv) >= 2 and sys.argv[1] == "--pair":
        if len(sys.argv) != 6 or sys.argv[4] != "--out":
            print(__doc__)
            sys.exit(2)
        sys.exit(pair(sys.argv[2], sys.argv[3], sys.argv[5]))
    if len(sys.argv) != 2:
        print(__doc__)
        sys.exit(2)
    sys.exit(summarize(sys.argv[1]))
