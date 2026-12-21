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
        budget and the class plan must agree, or the pair REFUSES).
        Both roots need complete raw runs, samples, environment and
        correctness evidence plus a consistent summary; summary-only
        or incomplete evidence is refused before any delta is emitted.
        Deltas are reported per class and per axis against the
        cross-run noise floor; a delta inside the noise floor is
        explicitly NOT a difference. Evidence classes are labelled.
"""

import json
import math
import pathlib
import re
import sys

CLASS_ORDER = ["stationary", "walking", "reversal", "teleport", "edit"]
PASS_ORDER = ("warm", "cold")
ROUTE_WORKLOAD = "representative-use"
SUMMARY_WORKLOAD = "representative-use-summary"
CORRECTNESS_WORKLOAD = "representative-use-correctness"
AXES_LAW = "cpu | gpu | deadline_misses(cpu,gpu separate) | transfer_bytes | residency — reported separately, never merged; warm and cold never mixed"
BUDGET_SOURCE = "frame_grouping law: 1/60 s = 16666667 ns"
FRAME_BUDGET_NS = 16666667
ESTIMATOR_LABEL = (
    "per-run raw samples; sorted nearest-rank index=floor((n-1)*q+0.5); "
    "across-run median/min/max"
)


class EvidenceError(ValueError):
    """An evidence file is absent, malformed, or internally inconsistent."""


def _object_without_duplicates(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise EvidenceError(f"duplicate JSON key: {key!r}")
        result[key] = value
    return result


def _finite_float(text):
    value = float(text)
    if not math.isfinite(value):
        raise EvidenceError(f"non-finite JSON number: {text}")
    return value


def _reject_constant(name):
    raise EvidenceError(f"non-JSON constant in report: {name}")


def loads_strict(text, source="JSON"):
    """Parse JSON without duplicate keys, NaN, Infinity, or overflowed floats."""
    try:
        return json.loads(
            text,
            object_pairs_hook=_object_without_duplicates,
            parse_constant=_reject_constant,
            parse_float=_finite_float,
        )
    except EvidenceError as exc:
        raise EvidenceError(f"{source}: {exc}") from exc
    except (json.JSONDecodeError, UnicodeError, ValueError, TypeError, OverflowError) as exc:
        raise EvidenceError(f"{source}: malformed JSON: {exc}") from exc


def strict_jsonl(path):
    """Read nonblank JSONL records with the same strictness as JSON reports."""
    rows = []
    for line_number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        if line.strip():
            rows.append(loads_strict(line, f"{path}:{line_number}"))
    return rows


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
    """Parse one strict JSON evidence file."""
    return loads_strict(path.read_text(encoding="utf-8"), str(path))


def decode_json_field(value, source):
    """Decode the route's nested JSON strings, also accepting a JSON object."""
    if isinstance(value, dict):
        return value
    if not isinstance(value, str):
        raise EvidenceError(f"{source}: expected a JSON string or object")
    return loads_strict(value, source)


def read_run_evidence(run_dir, pass_name):
    evidence = run_dir / "evidence"
    record = strict(evidence / f"result-use-{pass_name}.json")
    if not isinstance(record, dict):
        raise EvidenceError(f"{run_dir}: run record is not an object")
    samples_name = record.get("samples_file")
    if not isinstance(samples_name, str) or not samples_name:
        raise EvidenceError(f"{run_dir}: samples_file is missing")
    relative = pathlib.Path(samples_name)
    if relative.is_absolute() or ".." in relative.parts:
        raise EvidenceError(f"{run_dir}: samples_file escapes the evidence directory")
    samples = strict_jsonl(evidence / relative)
    return record, samples


def run_from_record(run_dir, record, samples):
    """Recompute one run from raw samples, retaining the report's schema."""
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
    return {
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
        "residency_end": decode_json_field(record["residency_end"], f"{run_dir}: residency_end"),
        "classes": classes,
        "defects": defects,
    }


def load_runs(root, pass_name):
    """Load every retained run of one pass; percents recomputed from
    the RAW samples (the record's own numbers are cross-checked)."""
    pass_dir = pathlib.Path(root) / pass_name
    runs = []
    if not pass_dir.is_dir():
        return runs
    for run_dir in sorted(pass_dir.glob("run-*")):
        record, samples = read_run_evidence(run_dir, pass_name)
        runs.append(run_from_record(run_dir, record, samples))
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


def pass_summary(runs):
    """Build the pass-level view without mixing warm and cold evidence."""
    digests = sorted({run["camera_digest"] for run in runs})
    return {
        "runs": len(runs),
        "camera_digest": digests[0] if digests else None,
        "view": sorted({run["view"] for run in runs}),
        "build": sorted({run["build"] for run in runs}),
        "adapter": sorted({run["adapter"] for run in runs}),
        "device_note": sorted({run["device_note"] for run in runs}),
        "gpu_timestamps_supported": sorted(
            {run["gpu_timestamps_supported"] for run in runs}
        ),
        "cold_boundary": sorted({run["cold_boundary"] for run in runs}),
        "axes": axis_summary(runs),
        "transfer_and_residency": transfer_and_residency(runs),
        "per_run": runs,
    }


def summarize(root):
    root = pathlib.Path(root)
    defects = []
    summary = {
        "workload": SUMMARY_WORKLOAD,
        "axes_law": AXES_LAW,
        "budget_source": BUDGET_SOURCE,
        "estimator": ESTIMATOR_LABEL,
    }
    # A manifest enriches new summaries with provenance. Pair mode requires it;
    # summarization of older raw-only directories remains usable on its own.
    try:
        manifest = read_manifest(root)
    except EvidenceError:
        manifest = None
    if manifest is not None:
        summary["evidence_class"] = manifest["evidence_class"]
        if manifest.get("revision"):
            summary["source_revision"] = manifest["revision"]
        if manifest.get("tree"):
            summary["source_tree"] = manifest["tree"]
        if manifest.get("trials"):
            summary["trial_plan"] = manifest["trials"]
        if manifest.get("deviceName"):
            summary["device"] = manifest["deviceName"]
        if manifest.get("driverName"):
            summary["driver"] = manifest["driverName"]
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
        summary[pass_name] = pass_summary(runs)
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


# ---------------------------------------------------------------------------
# Pair evidence validation.  A summary is a derived view, never proof that the
# raw runs happened.  These readers validate both sides before pair() computes
# a single delta.
# ---------------------------------------------------------------------------


def _require(condition, message):
    if not condition:
        raise EvidenceError(message)


def _integer(value, label, minimum=0):
    _require(isinstance(value, int) and not isinstance(value, bool), f"{label}: expected an integer")
    _require(value >= minimum, f"{label}: expected >= {minimum}")
    return value


def _number(value, label, minimum=0.0):
    _require(
        (isinstance(value, int) and not isinstance(value, bool))
        or (isinstance(value, float) and math.isfinite(value)),
        f"{label}: expected a finite number",
    )
    _require(value >= minimum, f"{label}: expected >= {minimum}")
    return value


def _string(value, label):
    _require(isinstance(value, str) and bool(value), f"{label}: expected a nonempty string")
    return value


def _json_equal(left, right):
    """JSON equality without Python's bool/int and int/float conflations."""
    if type(left) is not type(right):
        return False
    if isinstance(left, dict):
        return left.keys() == right.keys() and all(_json_equal(left[key], right[key]) for key in left)
    if isinstance(left, list):
        return len(left) == len(right) and all(_json_equal(a, b) for a, b in zip(left, right))
    return left == right


def _flag(value, label):
    if isinstance(value, bool):
        return value
    _require(value in ("true", "false"), f"{label}: expected true or false")
    return value == "true"


def _digest(value, label):
    _string(value, label)
    _require(re.fullmatch(r"[0-9a-fA-F]{64}", value) is not None, f"{label}: expected a SHA-256 digest")
    return value.lower()


def _view(value, label):
    _string(value, label)
    _require(re.fullmatch(r"[1-9][0-9]*x[1-9][0-9]*", value) is not None, f"{label}: malformed view")
    return value


def _check_command(run_dir):
    command = run_dir / "command.txt"
    stdout = run_dir / "stdout.txt"
    _require(command.is_file(), f"{run_dir}: command.txt is missing")
    _require(stdout.is_file(), f"{run_dir}: stdout.txt is missing")
    command_text = command.read_text(encoding="utf-8")
    exits = re.findall(r"\bexit=(-?[0-9]+)\b", command_text)
    _require(bool(exits) and all(int(value) == 0 for value in exits), f"{run_dir}: command did not exit zero")
    _require(
        re.search(r"(?m)^test result: ok\.", stdout.read_text(encoding="utf-8")) is not None,
        f"{run_dir}: stdout does not contain a successful test result",
    )


def read_manifest(root):
    """Read current and historical environment manifests without trusting them
    as a substitute for the raw run records."""
    path = pathlib.Path(root) / "environment/manifest.txt"
    _require(path.is_file(), f"{path}: environment manifest is missing")
    info = {
        "revision": None,
        "tree": None,
        "trials": {},
        "profile": None,
        "config": {},
        "current": False,
        "evidence_class": "historical-raw-v1",
    }
    bare_hashes = []
    for line in path.read_text(encoding="utf-8").splitlines():
        stripped = line.strip()
        if re.fullmatch(r"[0-9a-fA-F]{40,64}", stripped):
            bare_hashes.append(stripped.lower())
            continue
        match = re.fullmatch(
            r"tree:\s*([0-9a-fA-F]{40,64})(?:\s+dirty='(.*)')?", stripped
        )
        if match:
            info["current"] = True
            revision = match.group(1).lower()
            _require(info["revision"] in (None, revision), f"{path}: conflicting source revisions")
            info["revision"] = revision
            dirty = match.group(2)
            _require(dirty in (None, "", "no", "false"), f"{path}: dirty tree is not valid pair evidence")
            continue
        match = re.fullmatch(
            r"profile:\s*(\S+)\s+trials:\s*warm=([0-9]+)\s+cold=([0-9]+)", stripped
        )
        if match:
            info["current"] = True
            _require(info["profile"] is None, f"{path}: repeated profile/trial declaration")
            info["profile"] = match.group(1)
            info["trials"] = {"warm": int(match.group(2)), "cold": int(match.group(3))}
            continue
        if stripped.startswith("device policy:"):
            info["current"] = True
            continue
        match = re.fullmatch(r"(tree_sha|source_tree):\s*(\S+)", stripped)
        if match:
            value = match.group(2).lower()
            _require(re.fullmatch(r"[0-9a-f]{40,64}", value) is not None, f"{path}: malformed tree SHA")
            _require(info["tree"] in (None, value), f"{path}: conflicting tree SHAs")
            info["tree"] = value
            continue
        match = re.fullmatch(r"(revision|source_revision|commit|commit_sha):\s*(\S+)", stripped)
        if match:
            value = match.group(2).lower()
            _require(re.fullmatch(r"[0-9a-f]{40,64}", value) is not None, f"{path}: malformed source revision")
            _require(info["revision"] in (None, value), f"{path}: conflicting source revisions")
            info["revision"] = value
            continue
        match = re.fullmatch(r"([A-Za-z][A-Za-z0-9_]*)\s*=\s*(.*)", stripped)
        if match:
            key, value = match.group(1), match.group(2).strip()
            if key in ("deviceName", "driverName", "driverInfo", "deviceType"):
                _require(bool(value), f"{path}: empty {key}")
                _require(info.get(key) is None, f"{path}: repeated or conflicting {key}")
                info[key] = value
            elif key.startswith("USE_"):
                _require(key not in info["config"], f"{path}: repeated {key}")
                info["config"][key] = value
            continue
        if ":" in stripped:
            key, value = stripped.split(":", 1)
            key = key.strip()
            value = value.strip()
            if key in ("deviceName", "driverName", "driverInfo", "deviceType"):
                _require(bool(value), f"{path}: empty {key}")
                _require(info.get(key) is None, f"{path}: repeated or conflicting {key}")
                info[key] = value
            elif key.startswith("USE_"):
                _require(key not in info["config"], f"{path}: repeated {key}")
                info["config"][key] = value
    _require(len(bare_hashes) <= 2, f"{path}: ambiguous bare object IDs")
    if bare_hashes:
        _require(info["revision"] in (None, bare_hashes[0]), f"{path}: conflicting commit ID")
        info["revision"] = info["revision"] or bare_hashes[0]
    if len(bare_hashes) == 2:
        _require(info["tree"] in (None, bare_hashes[1]), f"{path}: conflicting tree ID")
        info["tree"] = info["tree"] or bare_hashes[1]
    _require(info["revision"] is not None or info["tree"] is not None, f"{path}: no source tree identity")
    if info["current"]:
        _require(info["revision"] is not None, f"{path}: current manifest lacks its source revision")
        _require(info["profile"] in ("release", "debug"), f"{path}: current manifest lacks a valid profile")
        _require(set(info["trials"]) == {"warm", "cold"}, f"{path}: current manifest lacks a complete trial plan")
        for key in ("warm", "cold"):
            _integer(info["trials"][key], f"{path}: {key} trials", 1)
        required_config = (
            "USE_WIDTH", "USE_HEIGHT", "USE_FPS_TARGET", "USE_BUDGET_NS",
            "USE_STILL_WARMUP", "USE_WALK_WARMUP", "USE_REVERSAL_WARMUP",
            "USE_TELEPORT_WARMUP", "USE_EDIT_WARMUP", "USE_STILL_SAMPLES",
            "USE_WALK_SAMPLES", "USE_REVERSAL_SAMPLES", "USE_TELEPORT_SAMPLES",
            "USE_EDIT_SAMPLES", "USE_COLD_SAMPLES",
        )
        for key in required_config:
            _require(key in info["config"], f"{path}: pinned numeric knob {key} is missing")
            try:
                value = int(info["config"][key])
            except (TypeError, ValueError) as exc:
                raise EvidenceError(f"{path}: {key} is not an integer") from exc
            _integer(value, f"{path}: {key}", 0 if key.endswith("_WARMUP") else 1)
        _require(info["config"]["USE_FPS_TARGET"] == "60", f"{path}: unsupported FPS target")
        info["evidence_class"] = "route-raw-v2"
    return info


def _check_runs_tsv(root, pass_name, labels, current):
    path = pathlib.Path(root) / pass_name / "runs.tsv"
    if not path.is_file():
        _require(not current, f"{path}: current route trial ledger is missing")
        return
    rows = [line.split("\t") for line in path.read_text(encoding="utf-8").splitlines() if line.strip()]
    _require(len(rows) == len(labels), f"{path}: trial ledger has the wrong row count")
    for row, label in zip(rows, labels):
        _require(len(row) == 4 and row[0] == pass_name and row[1] == label, f"{path}: malformed or repeated trial row")
        _require(row[2] == "0", f"{path}: trial {label} did not exit zero")
        _integer(int(row[3]) if row[3].isdigit() else -1, f"{path}: wall time")


def _validate_nested_counters(value, label):
    _require(isinstance(value, dict), f"{label}: expected a counter object")
    for key, item in value.items():
        _string(key, f"{label} key")
        if isinstance(item, (int, float)) and not isinstance(item, bool):
            _number(item, f"{label}.{key}")
        elif isinstance(item, (dict, list)):
            _validate_nested_counters(item, f"{label}.{key}")
        else:
            _require(item is None or isinstance(item, str), f"{label}.{key}: malformed counter")


def _validate_run_record(run_dir, pass_name, record, samples, manifest):
    label = f"{run_dir.name}"
    _require(record.get("workload") == ROUTE_WORKLOAD, f"{label}: wrong workload ID")
    _require(record.get("pass") == pass_name, f"{label}: pass identity differs")
    _require(record.get("build") in ("release", "debug"), f"{label}: wrong build/quality")
    if "quality" in record:
        _string(record["quality"], f"{label}/quality")
    _view(record.get("view"), f"{label}/view")
    budget = _integer(record.get("budget_ns"), f"{label}/budget_ns", 1)
    _require(budget == FRAME_BUDGET_NS, f"{label}: budget differs from the documented frame budget")
    _digest(record.get("camera_digest"), f"{label}/camera_digest")
    _string(record.get("adapter"), f"{label}/adapter")
    _string(record.get("device_note"), f"{label}/device_note")
    _string(record.get("cold_boundary"), f"{label}/cold_boundary")
    if "hygiene" in record:
        _string(record["hygiene"], f"{label}/hygiene")
        _require("validation OFF" in record["hygiene"] and "zero captures" in record["hygiene"], f"{label}: timing hygiene declaration is inconsistent")
    _require(_flag(record.get("gpu_timestamps_supported"), f"{label}/gpu_timestamps_supported"), f"{label}: unsupported GPU timestamps")
    _integer(record.get("samples"), f"{label}/samples", 1)
    _require(isinstance(record.get("class_records"), list), f"{label}: class_records is missing")
    _require(len(record["class_records"]) == len(CLASS_ORDER), f"{label}: incomplete class plan")
    _require([c.get("class") for c in record["class_records"]] == CLASS_ORDER, f"{label}: repeated, unknown, or reordered classes")
    for key in ("scene_attach_bytes", "edit_swap_bytes"):
        _integer(record.get(key), f"{label}/{key}")
    for key in ("setup_to_present_ms", "edit_to_present_ms", "edit_commit_ms", "edit_swap_ms"):
        if record.get(key) is not None:
            _number(record[key], f"{label}/{key}")
    if record.get("peak_resident_kib") is not None:
        _integer(record["peak_resident_kib"], f"{label}/peak_resident_kib")
    residency_end = decode_json_field(record.get("residency_end"), f"{label}/residency_end")
    _validate_nested_counters(residency_end, f"{label}/residency_end")
    for key in ("device_memory", "texture_bytes", "texture_memory", "descriptor_pools", "descriptor_sets", "samplers"):
        _integer(residency_end.get(key), f"{label}/residency_end/{key}")
    if record.get("residency_trace") is not None:
        _validate_nested_counters(
            decode_json_field(record["residency_trace"], f"{label}/residency_trace"),
            f"{label}/residency_trace",
        )
    for key in ("source_revision", "revision", "commit", "commit_sha"):
        if key in record:
            _string(record[key], f"{label}/{key}")
            _require(
                manifest.get("revision") is not None
                and record[key].lower() == manifest["revision"],
                f"{label}/{key}: stale source revision",
            )
    for key in ("source_tree", "tree_sha"):
        if key in record:
            _string(record[key], f"{label}/{key}")
            _require(
                manifest.get("tree") is not None
                and record[key].lower() == manifest["tree"],
                f"{label}/{key}: stale source tree",
            )
    if "tree" in record:
        _string(record["tree"], f"{label}/tree")
        _require(
            record["tree"].lower() in {value for value in (manifest.get("revision"), manifest.get("tree")) if value},
            f"{label}/tree: stale source identity",
        )
    for key in ("scene", "scene_id", "quality", "driver", "driver_name", "driver_info", "driverVersion", "driver_version", "driverInfo", "device", "device_name"):
        if key in record:
            _string(record[key], f"{label}/{key}")
    if "defects" in record:
        _require(record["defects"] == [], f"{label}: raw record reports defects")
    if "classes" in record:
        _string(record["classes"], f"{label}/classes")
        for name in CLASS_ORDER:
            _require(f"{name}:" in record["classes"], f"{label}: classes string omits {name}")

    config = manifest["config"]
    if manifest["profile"] is not None:
        _require(record["build"] == manifest["profile"], f"{label}: profile differs from manifest")
    if "USE_WIDTH" in config and "USE_HEIGHT" in config:
        _require(record["view"] == f"{config['USE_WIDTH']}x{config['USE_HEIGHT']}", f"{label}: view differs from pinned config")
    if "USE_BUDGET_NS" in config:
        _require(str(budget) == config["USE_BUDGET_NS"], f"{label}: budget differs from pinned config")

    by_class = {name: [] for name in CLASS_ORDER}
    seen_sequences = set()
    for index, sample in enumerate(samples, 1):
        _require(isinstance(sample, dict), f"{label}: sample {index} is not an object")
        for key in ("class", "seq", "cpu_ns", "gpu_ms", "uploaded_bytes"):
            _require(key in sample, f"{label}: sample {index} lacks {key}")
        name = sample["class"]
        _require(name in by_class, f"{label}: unknown sample class {name!r}")
        _integer(sample["seq"], f"{label}/{name}/seq")
        _integer(sample["cpu_ns"], f"{label}/{name}/cpu_ns")
        _integer(sample["uploaded_bytes"], f"{label}/{name}/uploaded_bytes")
        if sample["gpu_ms"] is None:
            _require(False, f"{label}/{name}/seq {sample['seq']}: missing GPU counter on a capable GPU")
        _number(sample["gpu_ms"], f"{label}/{name}/gpu_ms")
        identity = (name, sample["seq"])
        _require(identity not in seen_sequences, f"{label}: repeated camera sequence {identity}")
        seen_sequences.add(identity)
        by_class[name].append(sample)

    expected_order = []
    sequences = {}
    for claimed in record["class_records"]:
        name = claimed["class"]
        rows = by_class[name]
        count = _integer(claimed.get("n"), f"{label}/{name}/n", 1)
        _require(len(rows) == count, f"{label}/{name}: incomplete class coverage")
        _require([row["seq"] for row in rows] == list(range(count)), f"{label}/{name}: unpaired or repeated camera sequence")
        expected_order.extend((name, seq) for seq in range(count))
        sequences[name] = [row["seq"] for row in rows]
        sample_key = "USE_COLD_SAMPLES" if pass_name == "cold" else {
            "stationary": "USE_STILL_SAMPLES",
            "walking": "USE_WALK_SAMPLES",
            "reversal": "USE_REVERSAL_SAMPLES",
            "teleport": "USE_TELEPORT_SAMPLES",
            "edit": "USE_EDIT_SAMPLES",
        }[name]
        if sample_key in config:
            _require(str(count) == config[sample_key], f"{label}/{name}: sample count differs from pinned config")
        cpu = sorted(row["cpu_ns"] for row in rows)
        gpu = sorted(row["gpu_ms"] for row in rows)
        expected = {
            "n": count,
            "cpu_p50_ns": percentile(cpu, 0.50),
            "cpu_p99_ns": percentile(cpu, 0.99),
            "cpu_misses": sum(1 for ns in cpu if ns > budget),
            "gpu_samples": len(gpu),
            "gpu_p50_ms": percentile(gpu, 0.50),
            "gpu_p99_ms": percentile(gpu, 0.99),
            "gpu_misses": sum(1 for ms in gpu if ms * 1.0e6 > budget),
            "transfer_bytes": sum(row["uploaded_bytes"] for row in rows),
            "frame_bytes_max": max(row["uploaded_bytes"] for row in rows),
        }
        for key, value in expected.items():
            if key in ("gpu_p50_ms", "gpu_p99_ms"):
                _number(claimed.get(key), f"{label}/{name}/{key}")
            else:
                _integer(claimed.get(key), f"{label}/{name}/{key}")
            _require(claimed[key] == value, f"{label}/{name}: record {key} disagrees with raw samples")
        for key in ("residency_device_memory", "residency_texture_bytes"):
            if key in claimed:
                _integer(claimed[key], f"{label}/{name}/{key}")
    _require([(sample["class"], sample["seq"]) for sample in samples] == expected_order, f"{label}: camera/class sequence is not in route order")
    _require(record["samples"] == len(samples), f"{label}: sample count disagrees with JSONL")
    return sequences


def _validate_correctness(root, manifest):
    correctness_dir = root / "correctness"
    _require(correctness_dir.is_dir(), f"{correctness_dir}: correctness leg is missing")
    labels = sorted(path.name for path in correctness_dir.glob("run-*"))
    _require(labels == ["run-01"], f"{correctness_dir}: missing or repeated correctness trials")
    run_dir = correctness_dir / "run-01"
    _check_command(run_dir)
    record = strict(run_dir / "evidence/result-use-correctness.json")
    _require(isinstance(record, dict), f"{run_dir}: correctness record is not an object")
    for key in ("source_revision", "revision", "commit", "commit_sha"):
        if key in record:
            _string(record[key], f"{run_dir}/{key}")
            _require(
                manifest.get("revision") is not None and record[key].lower() == manifest["revision"],
                f"{run_dir}/{key}: stale source revision",
            )
    for key in ("source_tree", "tree_sha"):
        if key in record:
            _string(record[key], f"{run_dir}/{key}")
            _require(
                manifest.get("tree") is not None and record[key].lower() == manifest["tree"],
                f"{run_dir}/{key}: stale source tree",
            )
    if "tree" in record:
        _string(record["tree"], f"{run_dir}/tree")
        _require(
            record["tree"].lower() in {value for value in (manifest.get("revision"), manifest.get("tree")) if value},
            f"{run_dir}/tree: stale source identity",
        )
    if "quality" in record:
        _string(record["quality"], f"{run_dir}/quality")
    _require(record.get("workload") == CORRECTNESS_WORKLOAD, f"{run_dir}: wrong correctness workload ID")
    _require(record.get("pass") == "correctness", f"{run_dir}: wrong correctness pass")
    _string(record.get("adapter"), f"{run_dir}/adapter")
    _string(record.get("device_note"), f"{run_dir}/device_note")
    _view(record.get("view"), f"{run_dir}/view")
    _string(record.get("timing_evidence"), f"{run_dir}/timing_evidence")
    _require(record["timing_evidence"].upper().startswith("NO"), f"{run_dir}: timing evidence is not separated from correctness captures")
    _require(_flag(record.get("edit_survives_reopen"), f"{run_dir}/edit_survives_reopen"), f"{run_dir}: edit did not survive reopen")
    _integer(record.get("validation_errors"), f"{run_dir}/validation_errors")
    _require(record["validation_errors"] == 0, f"{run_dir}: validation errors reported")
    for key in ("pre_edit_digest", "post_edit_digest", "look_away_digest"):
        _digest(record.get(key), f"{run_dir}/{key}")
    _require(record["pre_edit_digest"].lower() != record["post_edit_digest"].lower(), f"{run_dir}: edit content did not change")
    if "defects" in record:
        _require(record["defects"] == [], f"{run_dir}: correctness reports defects")
    return record


def _compare_stored_section(stored, canonical, label):
    _require(isinstance(stored, dict), f"{label}: summary section is not an object")
    for key in (
        "runs", "camera_digest", "view", "build", "adapter", "device_note",
        "gpu_timestamps_supported", "cold_boundary", "axes",
        "transfer_and_residency", "per_run",
    ):
        _require(key in stored, f"{label}: summary lacks {key}")
        _require(_json_equal(stored[key], canonical[key]), f"{label}: stored {key} disagrees with raw evidence")


def _check_summary_provenance(summary, manifest):
    evidence_class = manifest["evidence_class"]
    if "estimator" in summary:
        _require(summary["estimator"] == ESTIMATOR_LABEL, "wrong or pooled estimator declaration")
    elif manifest["current"]:
        raise EvidenceError("current summary lacks its estimator declaration")
    if "evidence_class" in summary:
        _require(summary["evidence_class"] == evidence_class, "summary evidence class is stale")
    elif manifest["current"]:
        raise EvidenceError("current summary lacks its evidence class")
    if manifest["current"]:
        _require(summary.get("source_revision") == manifest["revision"], "summary source revision is stale or missing")
        if manifest.get("tree"):
            _require(summary.get("source_tree") == manifest["tree"], "summary source tree is stale or missing")
        if manifest.get("trials"):
            _require(_json_equal(summary.get("trial_plan"), manifest["trials"]), "summary trial plan is stale or missing")
        for key, manifest_key in (("device", "deviceName"), ("driver", "driverName")):
            if manifest.get(manifest_key):
                _require(summary.get(key) == manifest[manifest_key], f"summary {key} is stale or missing")
    else:
        # Historical summaries predate these fields.  If present, they must
        # still agree with the manifest; absence is labelled by evidence_class.
        for key, manifest_key in (("source_revision", "revision"), ("source_tree", "tree"), ("device", "deviceName"), ("driver", "driverName")):
            if key in summary and manifest.get(manifest_key):
                _require(summary[key] == manifest[manifest_key], f"summary {key} disagrees with manifest")
        if "trial_plan" in summary and manifest.get("trials"):
            _require(_json_equal(summary["trial_plan"], manifest["trials"]), "summary trial plan disagrees with manifest")


def load_pair_side(root, label):
    """Load and validate one complete raw route and its derived summary."""
    root = pathlib.Path(root)
    summary = strict(root / "summary.json")
    _require(isinstance(summary, dict), f"{label}: summary is not an object")
    _require(summary.get("workload") == SUMMARY_WORKLOAD, f"{label}: wrong summary workload ID")
    manifest = read_manifest(root)
    _check_summary_provenance(summary, manifest)
    side = {
        "label": label,
        "root": root,
        "summary": summary,
        "manifest": manifest,
        "evidence_class": manifest["evidence_class"],
        "canonical": {},
        "runs": {},
        "records": [],
        "sequences": {},
    }
    all_records = []
    for pass_name in PASS_ORDER:
        section = summary.get(pass_name)
        _require(isinstance(section, dict), f"{label}/{pass_name}: missing pass arm")
        declared = _integer(section.get("runs"), f"{label}/{pass_name}/runs", 1)
        if pass_name in manifest["trials"]:
            _require(declared == manifest["trials"][pass_name], f"{label}/{pass_name}: declared trial count differs from manifest")
        pass_dir = root / pass_name
        _require(pass_dir.is_dir(), f"{label}/{pass_name}: pass directory is missing")
        run_dirs = sorted(path for path in pass_dir.glob("run-*"))
        labels = [path.name for path in run_dirs]
        expected_labels = [f"run-{index:02d}" for index in range(1, declared + 1)]
        _require(labels == expected_labels, f"{label}/{pass_name}: missing, repeated, or unexpected trials")
        _require(all(path.is_dir() for path in run_dirs), f"{label}/{pass_name}: trial path is not a directory")
        _check_runs_tsv(root, pass_name, labels, manifest["current"])
        runs = []
        sequences = []
        for run_dir in run_dirs:
            _check_command(run_dir)
            record, samples = read_run_evidence(run_dir, pass_name)
            sequence = _validate_run_record(run_dir, pass_name, record, samples, manifest)
            run = run_from_record(run_dir, record, samples)
            _require(run["defects"] == [], f"{label}/{run_dir.name}: raw run reports defects")
            runs.append(run)
            sequences.append(sequence)
            all_records.append(record)
        _require(len(runs) == declared, f"{label}/{pass_name}: raw trial count differs from summary")
        canonical = pass_summary(runs)
        for key in ("camera_digest", "view", "build", "adapter", "device_note", "gpu_timestamps_supported", "cold_boundary"):
            values = canonical[key] if isinstance(canonical[key], list) else [canonical[key]]
            _require(len(values) == 1, f"{label}/{pass_name}: inconsistent {key} across trials")
        for name in CLASS_ORDER:
            _require(
                len({run["classes"][name]["n"] for run in runs}) == 1,
                f"{label}/{pass_name}/{name}: class sample plan differs across trials",
            )
        _compare_stored_section(section, canonical, f"{label}/{pass_name}")
        side["canonical"][pass_name] = canonical
        side["runs"][pass_name] = runs
        side["sequences"][pass_name] = sequences
        side["records"].extend(record for record in all_records if record.get("pass") == pass_name)
    correctness = _validate_correctness(root, manifest)
    all_records.append(correctness)
    _require(_json_equal(summary.get("correctness"), correctness), f"{label}: stored correctness disagrees with raw correctness")
    _require(summary.get("defects") == [], f"{label}: summary reports defects")
    _require(summary.get("axes_law") == AXES_LAW, f"{label}: wrong axes law")
    _require(summary.get("budget_source") == BUDGET_SOURCE, f"{label}: wrong budget source")
    # Device, scene and quality are singleton identities within each arm.
    for key in ("adapter", "device_note", "view"):
        _require(len({record[key] for record in all_records}) == 1, f"{label}: inconsistent {key} across evidence")
    side["adapter"] = all_records[0]["adapter"]
    side["device_note"] = all_records[0]["device_note"]
    side["view"] = all_records[0]["view"]
    side["build"] = all_records[0].get("build")
    timing_records = side["records"]
    side["scene"] = {
        record.get("scene", record.get("scene_id", record.get("workload")))
        for record in timing_records
    }
    if "scene" in correctness:
        side["scene"].add(correctness["scene"])
    scene_ids = {record["scene_id"] for record in all_records if "scene_id" in record}
    _require(len(scene_ids) <= 1, f"{label}: inconsistent scene_id identity")
    side["scene_id"] = next(iter(scene_ids), None)
    side["quality"] = {
        record.get("quality", record.get("build"))
        for record in timing_records
        if record.get("build") is not None
    }
    if "quality" in correctness:
        side["quality"].add(correctness["quality"])
    _require(len(side["scene"]) == 1, f"{label}: inconsistent scene identity")
    _require(len(side["quality"]) <= 1, f"{label}: inconsistent quality identity")
    side["scene"] = next(iter(side["scene"]))
    side["quality"] = next(iter(side["quality"]), None)
    explicit_devices = {record[key] for record in all_records for key in ("device", "device_name") if key in record}
    explicit_drivers = {record[key] for record in all_records for key in ("driver", "driver_name") if key in record}
    if manifest.get("deviceName"):
        explicit_devices.add(manifest["deviceName"])
    if manifest.get("driverName"):
        explicit_drivers.add(manifest["driverName"])
    if summary.get("device"):
        explicit_devices.add(summary["device"])
    if summary.get("driver"):
        explicit_drivers.add(summary["driver"])
    _require(len(explicit_devices) <= 1, f"{label}: inconsistent device identity")
    _require(len(explicit_drivers) <= 1, f"{label}: inconsistent driver identity")
    adapter_device = side["adapter"].split(" — ", 1)[0]
    device = next(iter(explicit_devices), adapter_device)
    _require(side["adapter"] == device or side["adapter"].startswith(device + " — "), f"{label}: adapter and device identity differ")
    side["device"] = device
    side["driver"] = next(iter(explicit_drivers), None)
    driver_info_values = {manifest["driverInfo"]} if manifest.get("driverInfo") else set()
    for record in all_records:
        for key in ("driver_info", "driverVersion", "driver_version", "driverInfo"):
            if key in record:
                _string(record[key], f"{label}/{key}")
                driver_info_values.add(record[key])
    for key in ("driver_info", "driverVersion", "driver_version", "driverInfo"):
        if key in summary:
            _string(summary[key], f"{label}/summary/{key}")
            driver_info_values.add(summary[key])
    _require(len(driver_info_values) <= 1, f"{label}: inconsistent driver version identity")
    side["driver_info"] = next(iter(driver_info_values), None)
    side["explicit_device"] = bool(explicit_devices)
    side["explicit_driver"] = bool(explicit_drivers)
    for key in ("scene", "quality"):
        if key in summary:
            _string(summary[key], f"{label}/summary/{key}")
            _require(summary[key] == side[key], f"{label}: summary {key} disagrees with raw evidence")
    if "scene_id" in summary:
        _string(summary["scene_id"], f"{label}/summary/scene_id")
        _require(summary["scene_id"] == side["scene_id"], f"{label}: summary scene_id disagrees with raw evidence")
    for key in ("revision", "source_revision"):
        if key in summary:
            _require(manifest.get("revision") is not None and summary[key].lower() == manifest["revision"], f"{label}: stale summary {key}")
    for key in ("source_tree", "tree_sha"):
        if key in summary:
            _string(summary[key], f"{label}/summary/{key}")
            _require(
                manifest.get("tree") is not None and summary[key].lower() == manifest["tree"],
                f"{label}: stale summary {key}",
            )
    if "tree" in summary:
        _string(summary["tree"], f"{label}/summary/tree")
        _require(
            summary["tree"].lower() in {value for value in (manifest.get("revision"), manifest.get("tree")) if value},
            f"{label}: stale summary tree",
        )
    side["correctness"] = correctness
    return side


def _compare_pair_sides(a, b):
    problems = []
    for pass_name in PASS_ORDER:
        for field, description in (
            ("camera_digest", "camera identity"),
            ("view", "presentation geometry"),
            ("build", "build/quality"),
            ("adapter", "device"),
            ("device_note", "device class"),
            ("cold_boundary", "cold boundary"),
        ):
            if a["canonical"][pass_name][field] != b["canonical"][pass_name][field]:
                problems.append(f"{pass_name}: {description} differs — NOT a valid pair")
        budget_a = {run["budget_ns"] for run in a["runs"][pass_name]}
        budget_b = {run["budget_ns"] for run in b["runs"][pass_name]}
        if budget_a != budget_b:
            problems.append(f"{pass_name}: budgets differ")
        if len(a["runs"][pass_name]) != len(b["runs"][pass_name]):
            problems.append(f"{pass_name}: trial counts differ")
        for index, (sequences_a, sequences_b) in enumerate(
            zip(a["sequences"][pass_name], b["sequences"][pass_name]), 1
        ):
            for name in CLASS_ORDER:
                if sequences_a[name] != sequences_b[name]:
                    problems.append(f"{pass_name} run-{index:02d}/{name}: camera sequence differs")
    for key, description in (("scene", "scene"), ("scene_id", "scene ID"), ("quality", "quality")):
        if a[key] != b[key]:
            problems.append(f"{description} identity differs — NOT a valid pair")
    if a["explicit_device"] != b["explicit_device"]:
        problems.append("device evidence is incomplete on one side")
    if a["device"] != b["device"]:
        problems.append("device identity differs — NOT a valid pair")
    if a["explicit_driver"] != b["explicit_driver"]:
        problems.append("driver evidence is incomplete on one side")
    if a["driver"] != b["driver"]:
        problems.append("driver identity differs — NOT a valid pair")
    if a["driver_info"] != b["driver_info"]:
        problems.append("driver version identity differs — NOT a valid pair")
    content_keys = {
        key
        for side in (a, b)
        for key in side["correctness"]
        if key.endswith("_digest") or key in ("content_id", "scene_id")
    }
    for key in sorted(content_keys):
        if a["correctness"].get(key) != b["correctness"].get(key):
            problems.append(f"correctness content {key} differs — NOT a valid pair")
    return problems


def _identity_evidence(side):
    if side["explicit_driver"] and side["explicit_device"]:
        return "manifest-driver-device"
    if side["explicit_driver"] or side["explicit_device"]:
        return "partial-explicit-identity"
    return "adapter-device-note"


def _paired_report(a, b):
    report = {
        "status": "paired",
        "protocol": "paired A/B — same content, same camera; per-class deltas against both sides' noise floor",
        "estimator": ESTIMATOR_LABEL,
        "evidence": {"a": a["evidence_class"], "b": b["evidence_class"]},
        "identity_evidence": {"a": _identity_evidence(a), "b": _identity_evidence(b)},
        "source": {
            "a": {"revision": a["manifest"].get("revision"), "tree": a["manifest"].get("tree")},
            "b": {"revision": b["manifest"].get("revision"), "tree": b["manifest"].get("tree")},
        },
        "passes": {},
        "pairing_problems": [],
    }
    for pass_name in PASS_ORDER:
        table = {}
        for name in CLASS_ORDER:
            ax_a = a["canonical"][pass_name]["axes"][name]
            ax_b = b["canonical"][pass_name]["axes"][name]

            def noise(side_axis, axis, stat):
                distribution = side_axis[axis][stat]
                return None if distribution is None else distribution["max"] - distribution["min"]

            def mid(side_axis, axis, stat):
                distribution = side_axis[axis][stat]
                return None if distribution is None else distribution["median"]

            row = {}
            for axis, stat in (("cpu", "p50_ns"), ("cpu", "p99_ns"), ("gpu", "p50_ms"), ("gpu", "p99_ms")):
                value_a = mid(ax_a, axis, stat)
                value_b = mid(ax_b, axis, stat)
                if value_a is None or value_b is None:
                    row[f"{axis}_{stat}"] = {"delta": None, "verdict": "axis empty on one side"}
                    continue
                delta = value_b - value_a
                floor = max(
                    value
                    for value in (noise(ax_a, axis, stat), noise(ax_b, axis, stat))
                    if value is not None
                )
                verdict = (
                    "outside the noise floor (candidate regression/gain)"
                    if abs(delta) > floor
                    else "inside the noise floor (no difference)"
                )
                row[f"{axis}_{stat}"] = {
                    "a": value_a,
                    "b": value_b,
                    "delta": delta,
                    "noise_floor": floor,
                    "verdict": verdict,
                }
            for axis_key in ("cpu", "gpu"):
                row[f"{axis_key}_misses"] = {
                    "a": sum(ax_a[axis_key]["misses_per_run"]),
                    "b": sum(ax_b[axis_key]["misses_per_run"]),
                }
            table[name] = row
        report["passes"][pass_name] = table
    return report


def _write_pair_report(path, report):
    pathlib.Path(path).write_text(json.dumps(report, indent=1, allow_nan=False) + "\n", encoding="utf-8")


def pair(a_root, b_root, out_path):
    """Validate both complete raw routes before emitting any A/B delta."""
    sides = {}
    problems = []
    for label, root in (("a", a_root), ("b", b_root)):
        try:
            sides[label] = load_pair_side(root, label)
        except Exception as exc:  # fail closed on every evidence/parse failure
            problems.append(f"{label}: {type(exc).__name__}: {exc}")
    if not problems:
        try:
            problems.extend(_compare_pair_sides(sides["a"], sides["b"]))
        except Exception as exc:
            problems.append(f"pair comparison: {type(exc).__name__}: {exc}")
    if problems:
        report = {
            "status": "refused",
            "protocol": "paired A/B — validation refused before performance deltas",
            "estimator": ESTIMATOR_LABEL,
            "evidence": {
                label: sides[label]["evidence_class"] if label in sides else "unavailable"
                for label in ("a", "b")
            },
            "pairing_problems": problems,
            "passes": {},
        }
        _write_pair_report(out_path, report)
        print(f"use-route-summary: PAIR REFUSED — {problems}")
        return 1
    try:
        report = _paired_report(sides["a"], sides["b"])
    except Exception as exc:
        problems.append(f"report generation: {type(exc).__name__}: {exc}")
        report = {
            "status": "refused",
            "protocol": "paired A/B — validation refused before performance deltas",
            "estimator": ESTIMATOR_LABEL,
            "evidence": {"a": sides["a"]["evidence_class"], "b": sides["b"]["evidence_class"]},
            "pairing_problems": problems,
            "passes": {},
        }
        _write_pair_report(out_path, report)
        print(f"use-route-summary: PAIR REFUSED — {problems}")
        return 1
    _write_pair_report(out_path, report)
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
