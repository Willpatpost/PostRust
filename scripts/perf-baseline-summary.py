#!/usr/bin/env python3
"""perf-baseline-summary.py — fold a perf-baseline.sh artifact tree into
per-route manifests and summaries.

Companion of scripts/perf-baseline.sh (the runner captures raw; this
script never replaces a raw sample with a summary — every run's full
stdout/stderr stays on disk next to what is written here). It emits,
per route, the dec2audit.md §8.4 manifest (tree SHA, dirty state,
command/cwd/env note, exit statuses, workload parameters and actual-
work counters as the route's own printed logical lines, warm-up/
sample counts, estimator, allocation-census cross-references, RSS/
VmHWM, fingerprints/digests) plus a summary table of the headline
metrics with across-run dispersion (median/min/max over the measured
processes; the cold entry is reported separately and never mixed
in), and the top-level index.json / environment.json / AVAILABILITY.md
/ README.md.

It re-checks, as defects (nonzero exit): any run's nonzero exit
status; a timing route whose metric parser matched nothing (parser
rot); a cargo route with no `test result:` lines; cross-run logical-
line divergence; a double-run route whose comparison diverged or
was refused as vacuous; and the two pin oracles against the values
recorded in docs/dec2baseline.md (the C0 evidence table).

FA-02 (2026-12-08): the route PROTOCOL is verified before any
branch folds a directory — every route's runs.tsv must carry the
runner's exact run shape (timing: 1 cold + TRIALS measured; the
four double-run routes: run-01 + run-02 AND a correctness.txt
positive verdict verified against both raw outputs; the
w12-real-soak window/recovery pair; single-run correctness routes;
w11's four arms each 1 cold + TRIALS measured), with no duplicate
labels or files, no header-only TSV, and every requested route one
this summarizer knows. Missing data is a DEFECT, never a zero
measurement; the manifest and index.json carry the expected-vs-
actual route coverage and trial counts so a short or absent
measurement is visible where the numbers are read (index.json's
protocol_complete is true only when the protocol genuinely verified
— the arm routes included, per the ruled NOTE-5 truth-fix).

FA-02 Ergo review (2026-12-09): two more exit-0 absence paths closed.
(a) PER-RUN METRIC COVERAGE AGAINST THE ROUTE SPECIFICATION — the
expected metric set comes from the spec's metric declarations (the
route's vocabulary), never from what the runs happened to parse: a
family absent from every run is a defect, and a family missing from
one run is a defect, never a silent smaller n (a supplementary
(row,name)-level consistency gate keeps cross-run key sets honest;
the zero-measured row render is only the display). (b) The two
lavapipe soak routes (w12-real-soak / w12-soak-loop), exempt from the
battery result-line check and carrying no correctness.txt, must still
produce NON-EMPTY run output — an empty file with exit 0 is absence,
never evidence.

python3 stdlib only (the ci-* house discipline).
"""

import json
import os
import re
import sys

# The campaign pins, from docs/dec2baseline.md's C0 evidence table
# (fingerprint #1 / save #1 rows) — the current-HEAD identity this
# baseline must observe unmoved.
PIN_ENGINE = "6504123a47cab66f"
PIN_STATE = "937bd3b6f56f07e0"
PIN_SAVE_LEN = "1209"
PIN_SAVE_FNV = "c6c1b46c7d21843b"

TIMING_ROUTES = {
    "w1-entity-scale", "w2-locomotion", "w2-sustained-demo", "w2-matrix",
    "w2-envelope", "w2-10k-active", "w3-behavior", "w3-queued-0",
    "w3-queued-100", "w3-queued-1000", "w3-queued-10000",
    "w3-queued-100000", "w4-collide-1", "w4-collide-8", "w4-collide-64",
    "w4-collide-512", "w4-collide-4096", "w5-persistence",
    "w5-paired-60hz", "w10-audio-callback", "w11-editor-cold",
    "instr-ab", "w12-shell-soak",
}
DOUBLE_RUN_ROUTES = {"oracle-fingerprint", "oracle-save", "w1-sim-double", "w5-persist-demo"}

# FA-02: the runner's exact per-route protocol — the labels and run
# counts a route's artifact tree must carry for its measurement to
# EXIST at all (perf-baseline.sh phase 3/4: timing routes = one
# `cold` + TRIALS `measured`; the four double-run routes = `run-01` +
# `run-02` with a correctness.txt comparison; w12-real-soak = its
# `soak-window` + `recovery` pair; every other correctness route =
# one `single` run; w11-editor-cold = four arms x (cold + measured),
# verified HERE so the returned flag is the truth). A runs.tsv that
# deviates — empty, a run short, duplicate labels, an unexpected
# extra row — is a DEFECT, never a zero measurement: the base defect
# was exactly a header-only double-run TSV certifying "no defects"
# while the route never ran.
W11_ARMS = ("new", "open", "move", "sample")


def protocol_expectation(route, trials):
    """(kind, expected, description): the run shape one route must carry."""
    if route in DOUBLE_RUN_ROUTES:
        return ("double", ["run-01", "run-02"],
                "double run (two fresh processes, compared via correctness.txt)")
    if route == "w12-real-soak":
        return ("double", ["soak-window", "recovery"],
                "soak window + fresh-process recovery relaunch")
    if route == "w11-editor-cold":
        return ("arms", list(W11_ARMS),
                "four arms x (1 cold + N measured fresh processes)")
    if route in TIMING_ROUTES:
        return ("timing", trials, "1 cold + N measured processes, serial")
    return ("single", ["single"], "single execution (deterministic count/pin battery)")


def check_route_protocol(route, runs, trials, defects):
    """Verify the route's runs.tsv carries its protocol. True when complete."""
    kind, expected, description = protocol_expectation(route, trials)
    labels = [run["label"] for run in runs]
    files = [run["file"] for run in runs]
    if not runs:
        defects.append(
            f"{route}: runs.tsv records NO runs (header-only) — the route's "
            f"protocol ({description}) never happened; an absent measurement "
            f"is a defect, never a zero one")
        return False
    complete = True
    # Every row must name a distinct raw output file — two rows
    # pointing at one file would double-count its samples.
    duplicate_files = sorted({value for value in files if files.count(value) > 1})
    if duplicate_files:
        defects.append(f"{route}: duplicate file(s) in runs.tsv: {duplicate_files}")
        complete = False
    if route in DOUBLE_RUN_ROUTES and any(run["file"] != run["label"] + ".stdout.txt"
                                           for run in runs):
        defects.append(f"{route}: double-run file does not match its process label")
        complete = False
    if kind == "timing":
        cold = labels.count("cold")
        measured = labels.count("measured")
        if cold != 1 or measured != trials or len(labels) != 1 + trials:
            defects.append(
                f"{route}: trial protocol incomplete — expected 1 cold + "
                f"{trials} measured processes, found {cold} cold + {measured} "
                f"measured over {len(labels)} row(s) (a short measurement is a "
                f"defect, never a smaller n; an unexpected label is a defect, "
                f"never an extra sample)")
            complete = False
    elif kind == "arms":
        # FA-02 NOTE-5 (ruled): the arm protocol verifies HERE — not
        # deferred to the route's branch — so the returned flag (and
        # index.json's protocol_complete) is the truth: complete only
        # when the arms genuinely verify. Each arm must carry exactly
        # 1 cold + TRIALS measured rows, and every row must belong to
        # one of the arms (a foreign label is a defect, never an
        # ignored extra sample).
        cold_by_arm = {arm: 0 for arm in expected}
        measured_by_arm = {arm: 0 for arm in expected}
        foreign = []
        for label in labels:
            arm, _, arm_kind = label.rpartition("-")
            if arm in cold_by_arm and arm_kind == "cold":
                cold_by_arm[arm] += 1
            elif arm in measured_by_arm and arm_kind == "measured":
                measured_by_arm[arm] += 1
            else:
                foreign.append(label)
        if foreign:
            defects.append(
                f"{route}: foreign run label(s) {sorted(set(foreign))} — every "
                f"row must belong to one of the arms {list(expected)}")
            complete = False
        for arm in expected:
            if cold_by_arm[arm] != 1 or measured_by_arm[arm] != trials:
                defects.append(
                    f"{route}: the {arm} arm's trial protocol incomplete — "
                    f"expected 1 cold + {trials} measured, found "
                    f"{cold_by_arm[arm]} cold + {measured_by_arm[arm]} measured "
                    f"(a short arm is a defect, never a smaller n)")
                complete = False
    else:
        # Labels are unique per row on the double/single protocols
        # (timing protocols deliberately repeat cold/measured, and
        # w11 repeats its arm labels — there the counts govern).
        duplicate_labels = sorted({value for value in labels if labels.count(value) > 1})
        if duplicate_labels:
            defects.append(f"{route}: duplicate label(s) in runs.tsv: {duplicate_labels}")
            complete = False
        if sorted(labels) != sorted(expected):
            defects.append(
                f"{route}: run labels {sorted(labels)} do not match the "
                f"protocol's {sorted(expected)} ({description})")
            complete = False
    return complete


def protocol_summary(route, runs, trials):
    """The manifest's expected-vs-actual line (coverage + trial counts)."""
    kind, expected, description = protocol_expectation(route, trials)
    labels = [run["label"] for run in runs]
    if kind == "timing":
        want = f"1 cold + {trials} measured"
        found = f"{labels.count('cold')} cold + {labels.count('measured')} measured"
    elif kind == "arms":
        want = f"4 arms x (1 cold + {trials} measured)"
        found = f"{len(runs)} run rows across {len({l.rsplit('-', 1)[0] for l in labels})} arm(s)"
    else:
        want = " + ".join(expected)
        found = f"{len(labels)} run(s): {', '.join(labels)}"
    return want, found, description

# --------------------------------------------------------------------------
# Per-route parse specs. row_keys: (regex, key-template) pairs that set the
# current row context; metrics: (names, regex, key_group-or-None); logical:
# the cross-run identity line set, with masks that blank measured quantities
# inside otherwise-deterministic lines.
# --------------------------------------------------------------------------

def _spec(w, rows=None, metrics=None, logical=None, masks=None, notes=None):
    return {
        "w": w,
        "row_keys": [(re.compile(r), t) for r, t in (rows or [])],
        "metrics": [(names, re.compile(r), key) for (names, r, key) in (metrics or [])],
        "logical_re": re.compile(logical) if logical else None,
        "masks": [(re.compile(p), repl) for p, repl in (masks or [])],
        "notes": notes or "",
    }

SUSTAINED_LOGICAL = (
    r"^sustained-load cell:|^  logical progress:|^  fidelity level:|^  backlog |"
    r"^  classification:|^  latency:|^  determinism:|^  failure/saturation:|"
    r"^  determinism proof:|^-- population|^   \[N/A\]|^sustained-load composition table|^  population \d+ scenario"
)
SUSTAINED_MASKS = [
    (r"D_base [\d.]+", "D_base <measured>"),
    (r"base [\d.]+ ≥", "base <measured> ≥"),
]
SUSTAINED_METRICS = [
    (("exec_p50_ms", "exec_p95_ms"),
     r"^  computational cost \(public-boundary split, ms/window\): execution p50 ([\d.]+) / p95 ([\d.]+)", None),
    (("admission_p50_ms", "accounting_p50_ms"),
     r"admission p50 ([\d.]+) · accounting p50 ([\d.]+)$", None),
    (("mem_resident_B", "mem_snapshot_B", "mem_snapshot_us"),
     r"^  memory: resident (\d+) / snapshot (\d+) B in (\d+) us", None),
]
SUSTAINED_W = ("W2 spine-10k-active (the sustained codec binds routine identity to the "
               "world entity count, so the chains are genuinely active — the executed/"
               "scheduled/backlog counters are the active-work proof); W3 demand classes; "
               "W9 ledger-size-dependent memory")

ROUTE_SPEC = {
    "w1-entity-scale": _spec(
        w="W1 spine-small-typical (population growth, typical mixes); the 5k/20k rows are "
          "the W2 entity-lod-scale variant — see the codec caveat",
        rows=[(r"^  scale (\d+) scenario (\w+)", "scale{0}-{1}")],
        metrics=[
            (("tick_min_ms", "tick_median_ms", "tick_p95_ms", "tick_p99_ms", "tick_max_ms", "tick_n"),
             r"^  tick wall time: min ([\d.]+) / median ([\d.]+) / p95 ([\d.]+) / p99 ([\d.]+) / max ([\d.]+) ms \(n=(\d+)\)", None),
        ],
        logical=r"^  scale |^  fingerprint [0-9a-f]{8,}|^  executed |^  determinism:",
        notes="the entity-scale codec binds recurring routine chains to the first 1000 "
              "identities (the withdrawn limitation, npc.rs routine_payload_parts): the "
              "5k/20k rows are honest population-growth and fingerprint-feed evidence "
              "with that caveat, and the genuinely-active population evidence lives in "
              "the sustained-load routes (w2-matrix/w2-envelope). The route prints its "
              "own per-row double-run determinism verdicts.",
    ),
    "w2-locomotion": _spec(
        w="W2 (the consolidated §4 fold of 07-W5 locomotion-batch as a W2 variant)",
        metrics=[
            (("npcs", "samples", "p50_ms", "p99_ms", "max_ms"),
             r"^  ([^:]+): (\d+) NPCs, (\d+) samples — p50 ([\d.]+) ms, p99 ([\d.]+) ms, max ([\d.]+) ms", 0),
        ],
        logical=r"^  determinism:|^Locomotion-batch",
        notes="per-configuration batch-step cost; the route prints its own DOUBLE-RUN "
              "determinism verdict (every configuration).",
    ),
    "w2-sustained-demo": _spec(
        w=SUSTAINED_W + " — the single 1k demo cell",
        rows=[(r"^sustained-load cell: class ([\w-]+) / population (\d+) / scenario (\w+)", "cell-{0}-pop{1}-{2}")],
        metrics=SUSTAINED_METRICS,
        logical=SUSTAINED_LOGICAL,
        masks=SUSTAINED_MASKS,
        notes="the F-08/F-12 single-cell sustained-load benchmark (real routine chains + "
              "exact-count overlays); budget 200 / near reserve 60 fixed inside the route.",
    ),
    "w2-matrix": _spec(
        w=SUSTAINED_W + " — the full 9-cell reference matrix (populations 1k/5k/20k × "
          "full/mixed/event-driven), double-run per cell",
        rows=[(r"^sustained-load cell: class ([\w-]+) / population (\d+) / scenario (\w+)", "cell-{0}-pop{1}-{2}")],
        metrics=SUSTAINED_METRICS,
        logical=SUSTAINED_LOGICAL,
        masks=SUSTAINED_MASKS,
        notes="overload cells at population ≥ 5k are bounded to horizon 300 and recovery "
              "horizons are derived/capped with the caps printed as [horizon] lines — "
              "the reason-coded [N/A] skips are retained, never padded. Populations are "
              "fixed at 1k/5k/20k: there is no exactly-10k cell (see AVAILABILITY.md).",
    ),
    "w2-envelope": _spec(
        w="W2/W3 capacity envelope (budget sweep 200..3200 per population/scenario, real "
          "chains, no overlay)",
        rows=[
            (r"^-- population (\d+) scenario (\w+)", "pop{0}-{1}"),
            (r"^-- P1\.1 spine isolation", "P1.1-spine"),
        ],
        metrics=[
            (("spine_us_per_event", "spine_executed"),
             r"^  spine @ (\d+) events/tick: ([\d.]+) us/event · executed (\d+)", 0),
            (("executed_per_tick", "work_events_per_ms", "late_p95_ticks"),
             r"^  budget\s+(\d+) \(reserve \d+\): executed (\d+)/tick · work ([\d.]+) events/ms .* late p95 ([\d.]+) · verdict", 0),
        ],
        logical=r"^-- |^  ENVELOPE:|^  COMPARISON|^  spine @",
        masks=[
            (r"[\d.]+ us/event", "<measured> us/event"),
            (r"work [\d. →]+ events/ms", "work <measured> events/ms"),
        ],
        notes="the sweep's work-rate (events/ms) is the measured quantity — masked in the "
              "cross-run identity check; executed/verdict/conservation fields compare "
              "verbatim. The 20k-full row honestly reports NOT-sustained-within-sweep.",
    ),
    "w2-10k-active": _spec(
        w="W2 spine-10k-active — the EXACT 10,000-genuinely-active cell (the dec2 w2w5 "
          "lane's named wrapper): the sustained-load cell machinery at population 10,000 "
          "via its public entry points, the matrix's own composition rules at this "
          "population only, the compacted-representation variant, and the per-tick wall "
          "pass",
        rows=[
            (r"^-- population 10000 scenario (\w+)", "pop-{0}"),
            (r"^-- compacted-representation variant", "compacted"),
            (r"^-- per-tick wall distribution", "per-tick"),
        ],
        metrics=SUSTAINED_METRICS + [
            (("full_save_B", "compacted_save_B", "ledger_executed", "ledger_retain"),
             r"^  compacted representation @ 10000: full save (\d+) B vs compacted (\d+) B \(executed (\d+), retain (\d+)", None),
            (("tick_wall_min_ns", "tick_wall_p50_ns", "tick_wall_p95_ns",
              "tick_wall_p99_ns", "tick_wall_max_ns"),
             r"^tick wall \(ns, ticks 61\+ post-warmup\): min=([\d.]+) p50=([\d.]+) p95=([\d.]+) p99=([\d.]+) max=([\d.]+)", None),
            (("harness_resident_B", "harness_vmhwm_kib"),
             r"^  memory \(harness census\): resident (\d+) / VmHWM (\d+) KiB", None),
        ],
        logical=(
            SUSTAINED_LOGICAL
            + r"|^   \[horizon\]|^  active-work proof|^  final digest|^tick wall|"
              r"^=== W2|^workload:|^harness:|^-- compacted|^-- per-tick"
        ),
        masks=SUSTAINED_MASKS + [
            (r"min=[\d.]+ p50=[\d.]+ p95=[\d.]+ p99=[\d.]+ max=[\d.]+ mean=[\d.]+",
             "min=<measured> p50=<measured> p95=<measured> p99=<measured> max=<measured> mean=<measured>"),
            (r"resident \d+ / VmHWM \d+ KiB", "resident <measured> / VmHWM <measured> KiB"),
        ],
        notes="the exact-10k cell the d81f120 session named as this baseline's hole "
              "(AVAILABILITY's named gap, closed by the dec2 w2w5 lane): the wrapper "
              "drives the public cell machinery (calibrate_base_demand / CellSpec::base "
              "/ run_cell_deterministic / measure_compacted_representation) with the "
              "matrix's composition rules restated at population 10,000 only; the "
              "[horizon] lines restate the matrix's own recovery-horizon derivation "
              "(the upstream helper is private to sustained_load.rs; probe arc 100 / "
              "probe horizon 600 / cap 1200, the cap STATED whenever it binds — never "
              "hidden). The per-tick wall pass is the audit row's tick p50/p95/p99/max "
              "(the cells sample execution per 50-tick window) — masked in the identity "
              "check. The sustained codec binds routine identity to the world entity "
              "count, so at population 10,000 the chains are genuinely active (the "
              "entity-scale codec's first-1000-identities limitation does not apply to "
              "this codec).",
    ),
    "w3-behavior": _spec(
        w="W3 (behavior-witness activation fold): sustained behavior matrix, witness "
          "enumeration, activation/crossover, skip-cost curves, the stall worst case; "
          "W1/W2 memory-per-NPC tier tables",
        rows=[
            (r"^sustained cell: class ([\w-]+) / population (\d+) / synchrony (\w+)", "sust-{0}-pop{1}-{2}"),
            (r"^witness cell: population (\d+) / mix (\w+)", "witness-pop{0}-{1}"),
            (r"^activation cell: k (\d+)", "activation-k{0}"),
            (r"^skip cell: duration (\d+) events (\d+)", "skip-d{0}-e{1}"),
            (r"^stall cell:", "stall"),
        ],
        metrics=[
            (("cost_p50_ms", "cost_p99_ms", "cost_max_ms", "samples"),
             r"^  cost p50/p99/max ([\d.]+)/([\d.]+)/([\d.]+) ms/window \((\d+) samples\)", None),
            (("census_p50_us", "census_p99_us", "census_samples"),
             r"^  census p50/p99 ([\d.]+)/([\d.]+) µs per significant event \((\d+) samples\)", None),
            (("full_event_p50_us", "full_event_p99_us"),
             r"^  full-event p50/p99 ([\d.]+)/([\d.]+) µs per event", None),
            (("replay_p50_ms", "replay_p99_ms"),
             r"^  replay p50/p99 ([\d.]+)/([\d.]+) ms per activation", None),
            (("synthesis_p50_ms", "synthesis_p99_ms"),
             r"^  synthesis p50/p99 ([\d.]+)/([\d.]+) ms per activation", None),
            (("skip_elapsed_ms", "skip_ms_per_1000_events"),
             r"^  elapsed ([\d.]+) ms, ([\d.]+) ms per 1000 events", None),
            (("stall_p50_ms", "stall_p99_ms", "stall_max_ms", "stall_frames"),
             r"^  per-frame cost p50/p99/max ([\d.]+)/([\d.]+)/([\d.]+) ms \((\d+) frames", None),
        ],
        logical=(
            r"^(sustained cell|witness cell|activation cell|skip cell|stall cell|"
            r"memory table|  demand:|  logical progress:|  late executions|"
            r"  admitted witnesses:|  outcome divergence|  post-activation queues|"
            r"  crossover:|  determinism:|  worst-case|  drain:|"
            r"  budget-exhaustion attribution|  entries per NPC|  Full |  Simplified |"
            r"  EventDriven |  Dormant |    Full |    Simplified |    EventDriven |"
            r"    Dormant |  population-scale|  measured composed world|"
            r"  E-09 crossover|  the machinery:|  the script:)"
        ),
        notes="the activation section's synthesis digests are predictions by design "
              "(the finding-28 labeling, printed in the output); the stall worst case "
              "drives the --sim route's own SimDriver through the irregular cadence. "
              "The per-NPC memory tables are deterministic structure sizes.",
    ),
    "w3-queued-0": None, "w3-queued-100": None, "w3-queued-1000": None,
    "w3-queued-10000": None, "w3-queued-100000": None,
    "w4-collide-1": None, "w4-collide-8": None, "w4-collide-64": None,
    "w4-collide-512": None, "w4-collide-4096": None,
    "w5-persistence": _spec(
        w="W5 persistence-roundtrip (component distributions; LocalFile and SQLite "
          "provider sections printed separately by the route and kept separate here)",
        metrics=[
            (("min_ms", "median_ms", "p95_ms", "p99_ms", "max_ms", "n"),
             r"^  ([^:]+): min ([\d.]+) / median ([\d.]+) / p95 ([\d.]+) / p99 ([\d.]+) / max ([\d.]+) ms \(n=(\d+)\)", 0),
            (("coldopen_ms", "store_B"),
             r"^  chain cold-open validation at (\d+) revisions: ([\d.]+) ms \(store (\d+) B\)", 0),
            (("growth_B_per_snapshot", "total_B", "publications"),
             r"^  store growth: ~(\d+) B per snapshot publication \(total (\d+) B over (\d+)\)", None),
        ],
        logical=r"^(Sektor7|workload:|campaign root:|SQLite provider path|store growth:|"
                r"  chain cold-open validation|9\. PP-B4|  interpretation:)",
        masks=[(r": [0-9.]+ ms \(", ": <measured> ms (")],
        notes="fsync-bearing medians are device-dependent (pod filesystem, honestly "
              "observational); byte counts and store digests are deterministic and "
              "compare verbatim across runs. The route prints the PP-B1 SQLite provider "
              "section separately — the summary tables keep each printed label (which "
              "names its provider) as its own row.",
    ),
    "w5-paired-60hz": _spec(
        w="W5 persistence-roundtrip-60hz — the paired 60 Hz integrated runner (the dec2 "
          "w2w5 lane's named wrapper): save/load/publication latency measured WHILE a "
          "60 Hz workload is active (the campaign fixed-step clock at 60 ticks/s under "
          "a 60 frames/s deadline-paced loop; the graphical loop's FrameTiming policy — "
          "each frame advances the accumulator by the full raw elapsed interval)",
        rows=[
            (r"^-- window 1 ", "window-1"),
            (r"^-- recovery \+ the zero-advance roundtrip", "recovery"),
            (r"^-- window 2 ", "window-2"),
            (r"^-- persistence latency families", "families"),
            (r"^-- campaign \+ evidence bytes", "bytes"),
            (r"^  \[(window-1|roundtrip|window-2)\]", "families-{0}"),
        ],
        metrics=[
            (("founded", "founding_open_ms"),
             r"^  campaign: (founded|RECOVERED) · db \S+ · journal \S+ · founding open ([\d.]+) ms", None),
            (("frames", "window_wall_ms", "interval_p50_ms", "interval_p95_ms",
              "interval_p99_ms", "interval_max_ms", "over_budget_frames"),
             r"^  frame loop: (\d+) frames over ([\d.]+) ms — interval p50 ([\d.]+) / p95 ([\d.]+) / p99 ([\d.]+) / max ([\d.]+) ms · frames over the 16\.667 ms budget (\d+)/\d+", None),
            (("work_n", "work_p50_ms", "work_p95_ms", "work_p99_ms", "work_max_ms"),
             r"^  frame work \(advance \+ persistence poll\): n=(\d+) p50 ([\d.]+) / p95 ([\d.]+) / p99 ([\d.]+) / max ([\d.]+) ms", None),
            (("cutoff_tick", "cutoff_outstanding", "cutoff_peak", "window_executed",
              "domain_clamped_frames"),
             r"^  campaign at cutoff: tick (\d+) · outstanding debt (\d+) \(peak (\d+)\) · executed this window (\d+) · domain-clamped frames (\d+)", None),
            (("drain_ticks", "drain_ms", "drain_deadline_s", "drain_completed",
              "drain_outstanding_after", "drain_conservation"),
             r"^  drain: (\d+) ticks in ([\d.]+) ms \(deadline (\d+) s\) — completed (\w+) · outstanding after (\d+) · conservation (\w+)", None),
            (("closed_tick", "ticks_due", "closed_outstanding", "conservation"),
             r"^  closed at tick (\d+) · ticks due (\d+) · outstanding (\d+) · conservation (\w+)", None),
            (("tick_p50_ms", "tick_p99_ms", "boundary_p50_ms", "boundary_p95_ms",
              "boundary_p99_ms", "boundary_max_ms", "boundary_samples",
              "boundary_run_max_ms", "boundary_run_max_tick"),
             r"^  tick boundary \(gate \+ transitions \+ spine\): p50 ([\d.]+) / p99 ([\d.]+) ms · complete boundary \(tick \+ confirmation \+ action lifecycle\): p50 ([\d.]+) / p95 ([\d.]+) / p99 ([\d.]+) / max ([\d.]+) ms \((\d+) samples\) · full-run max ([\d.]+) ms at campaign tick (\d+)", None),
            (("scenario_seed", "scripted_ticks", "scenario_horizon", "registered",
              "rejected", "publications", "expected_publications"),
             r"^  scenario: ([\w-]+) · seed (\d+) · scripted ticks (\d+)/(\d+) · registered (\d+) · rejected (\d+) · publications (\d+) \(expected (\d+)\)", 0),
            (("close_tier", "close_checkpoint", "close_required_settled", "close_failure",
              "completions_confirmed", "completions_total"),
             r"^  close ([^:]+): final (?:[0-9a-f]+|none) · tier (\S+) · checkpoint (\w+) · required settled (\w+) · failure (\w+) · completions confirmed (\d+)/(\d+)", 0),
            (("evidence_samples", "evidence_verdict"),
             r"^  evidence (\w+): (\d+) samples · verdict (\w+)", 0),
            (("recovery_open_ms", "recovered_tick", "restored_fp"),
             r"^  recovery: open ([\d.]+) ms · recovered at tick (\d+) · restored fingerprint ([0-9a-f?]+)", None),
            (("reopen_ms", "roundtrip_restored_fp", "roundtrip_restored_cfg",
              "roundtrip_recovered_tick"),
             r"^  roundtrip: reopen ([\d.]+) ms · restored fingerprint ([0-9a-f?]+) · restored cfg ([0-9a-f?]+) · recovered at tick (\d+)", None),
            (("family_n", "family_records", "family_p50_ms", "family_p95_ms",
              "family_p99_ms", "family_max_ms"),
             r"^  (\w+): n=(\d+) non-null of (\d+) — p50 ([\d.]+) / p95 ([\d.]+) / p99 ([\d.]+) / max ([\d.]+) ms", 0),
            (("campaign_files", "campaign_total_B"),
             r"^  campaign bytes: (\d+) files · (\d+) B total", None),
            (("evidence_files", "evidence_total_B"),
             r"^  evidence bytes: (\d+) files · (\d+) B total", None),
        ],
        logical=(
            r"^  gate |^  scenario gate:|^=== W5|^workload:|^harness:|^shape:|"
            r"^pairing honesty:|^sim config:|^  \(families with no records"
        ),
        masks=[],
        notes="the wall-paced run's tick counts, clocks, fingerprints and revisions "
              "derive from the real elapsed time of each process (the FrameTiming "
              "policy accrues ALL elapsed time), so those quantities are METRICS, never "
              "cross-run identity lines — the identity set is the wrapper's own gate "
              "verdicts and its fixed workload-parameter lines, and the per-run "
              "equivalence proof (recovered clock == closed clock; the save→load→save→"
              "load roundtrip preserving the stage-4 state and behavior fingerprints; "
              "the close/conservation/coverage/drain gates; the S6-C1 evidence "
              "verdicts) is asserted INSIDE every run with a nonzero exit on "
              "divergence. The pod has no physical GPU: the frame side is the "
              "wrapper's deadline-paced loop (the vsync stand-in, stated in the "
              "output), never a presentation claim — the owner rig carries the "
              "presentation pairing. The SQLite provider is the campaign machinery's "
              "own; the LocalFile provider's separate measurements remain "
              "w5-persistence's own route (provider separation preserved).",
    ),
    "w10-audio-callback": _spec(
        w="W10 audio-callback-input — the standalone release timing harness (the dec2 "
          "w10w11 lane's named wrapper): the REAL trigger projection over a fixed "
          "64-tick schedule (ordering + fixed-tick outcomes, the overflow tick's typed "
          "refusal) and the REAL SDL3 device-layer mixer driven through the "
          "boolean-sink seam — the identical run_callback body SDL's audio thread "
          "runs — across idle/footstep/burst/pool-saturating/bed/pressure/ring-"
          "overflow/multi-chunk/rejected-write cells, plus the publication path's "
          "lock-held submit cost ladder, the drain's try_lock deferral under real "
          "producer contention, the callback bodies' allocation windows under the "
          "host-alloc counting seam, and both device arms (Real: this pod's typed "
          "refusal; Dummy: dispatch-level software cadence)",
        rows=[
            (r"^  cell ([\w-]+): request", "cell-{0}"),
            (r"^  submit batch (\d+):", "submit-batch-{0}"),
            (r"^  deferral distribution", "deferral"),
            (r"^  dummy-driver ", "dummy-driver"),
            (r"^  memory \(harness census\)", "memory"),
        ],
        metrics=[
            (("cb_min_ns", "cb_median_ns", "cb_p95_ns", "cb_p99_ns", "cb_max_ns", "cb_n"),
             r"^    callback cost: min (\d+) / median (\d+) / p95 (\d+) / p99 (\d+) / max (\d+) ns \(n=(\d+)\)", None),
            (("alloc_count", "alloc_bytes"),
             r"^    allocations \(measured window, host-alloc seam\): count (\d+) · bytes (\d+)", None),
            (("submit_min_ns", "submit_median_ns", "submit_p95_ns", "submit_p99_ns",
              "submit_max_ns", "submit_admitted", "submit_dropped", "submit_expected_dropped"),
             r"^  submit batch \d+: min (\d+) / median (\d+) / p95 (\d+) / p99 (\d+) / max (\d+) ns \(n=\d+\) · admitted (\d+)/batch · dropped (\d+) \(expected (\d+)\)", None),
            (("landings", "trials"),
             r"^  deferral distribution .*\(n=(\d+) landings of (\d+) trials\)", None),
            (("worst_deferrals",),
             r"^  worst observed deferral: (\d+) callbacks", None),
            (("dummy_callbacks", "dummy_worst_ns", "dummy_rejections", "dummy_voices",
              "dummy_stolen", "dummy_dropped", "dummy_pans_refused"),
             r"^  dummy-driver counters: callbacks (\d+) · worst_callback_ns (\d+) · write_rejections (\d+) · voices (\d+) · stolen (\d+) · dropped (\d+) · pans_refused (\d+)", None),
            (("dummy_window_s", "dummy_ticks", "dummy_stats_samples"),
             r"^  dummy-driver window: ([\d.]+) s at the 60 Hz producer cadence \((\d+) ticks published\) · stats samples (\d+)", None),
            (("harness_resident_kib", "harness_vmhwm_kib", "mixer_resident_B"),
             r"^  memory \(harness census\): resident (\d+) / VmHWM (\d+) KiB · mixer resident bytes (\d+)", None),
        ],
        logical=(
            r"^=== W10|^workload:|^harness:|^estimator:|^timer:|^seed:|^class policy:|"
            r"^-- section:|^  tick \d{3}:|^  projection chain:|^  projection double-run:|"
            r"^  pool bound|^  mixer double-run:|^  cell [\w-]+: request|^    counters:|"
            r"^    output digest:|^    allocations \(measured|^    recovery:|"
            r"^  bound check|^  Platform\(Real\)|^  Platform\(Dummy\)|^  honesty:|^exit gates:"
        ),
        notes="the harness's own exit gates (the projection double-run, the mixer "
              "double-run over output digests + counters + allocation windows, the "
              "pool/ring/refusal bound accounting, the recovery witness) are asserted "
              "IN-PROCESS with a nonzero exit on divergence; this summarizer's "
              "cross-run logical identity is the OUTER oracle (the same deterministic "
              "surface across fresh processes). The scheduling-dependent fields (the "
              "deferral distribution, the dummy-driver window/counters, the harness "
              "resident/VmHWM census) are METRICS, never identity lines. The "
              "real-device callback-timing arm is OWNER-RIG: this pod enumerates zero "
              "playback devices (the Real arm records the typed StreamOpen refusal — "
              "an identity line, honest about the absence), and the dummy-driver arm "
              "is dispatch-level software-cadence evidence only, stated in the "
              "harness's own output.",
    ),
    "instr-ab": _spec(
        w="cross-cutting instrumentation A/B (consolidated §4: the cost of measurement "
          "itself; the W1–W5 route runs are plain and this dedicated paired route is "
          "the disabled/enabled comparison)",
        metrics=[
            (("plain_ms", "instrumented_ms"),
             r"^  run wall \(600 ticks \+ the action\): plain ([\d.]+) ms vs instrumented ([\d.]+) ms", None),
            (("produce_min_ms", "produce_median_ms", "produce_p95_ms", "produce_p99_ms", "produce_max_ms"),
             r"^  the sample produce path \(construct \+ enqueue\): min ([\d.]+) / median ([\d.]+) / p95 ([\d.]+) / p99 ([\d.]+) / max ([\d.]+) ms", None),
        ],
        logical=r"^(S6-C1|  micro run:|  evidence:|  logical fingerprints identical:|"
                r"  limitations:|^action @ tick)",
        notes="the route asserts logical fingerprint equality between the plain and "
              "instrumented arms (printed); single-process pod timing, the owner rig is "
              "the authoritative overhead evidence (S6-C4).",
    ),
    "w12-shell-soak": _spec(
        w="W12 (the engine-shell 60 s SDL-loop soak leg, dummy driver)",
        metrics=[
            (("frames", "wall_s", "avg_ms", "p50_ms", "p95_ms", "p99_ms", "max_ms", "rss_start_kib", "rss_end_kib"),
             r"^soak: (\d+) frames over ([\d.]+)s — interval avg ([\d.]+) ms · p50 ([\d.]+) · p95 ([\d.]+) · p99 ([\d.]+) · max ([\d.]+) · rss Some\((\d+)\) -> Some\((\d+)\) KiB", None),
        ],
        logical=None,
        notes="the soak summary line is wall-clock dependent (no stable logical lines); "
              "the battery's own internal assertions (≥ 55·60 frames at the 60 fps "
              "target, quit reason, rss) plus the exit status are the gate. The /proc "
              "sampler observes the cargo parent — the printed rss lines are the "
              "memory evidence.",
    ),
}

PERF_SWEEP_SPEC = _spec(
    w="",
    metrics=[
        (("fullrun_min_ns", "fullrun_p50_ns", "fullrun_p90_ns", "fullrun_p99_ns", "fullrun_max_ns", "fullrun_mean_ns"),
         r"^run_tick wall \(ns\): min=(\d+) p50=(\d+) p90=(\d+) p99=(\d+) max=(\d+) mean=([\d.]+)", None),
        (("postwarm_p50_ns", "postwarm_p90_ns", "postwarm_p99_ns", "postwarm_max_ns", "postwarm_mean_ns"),
         r"^run_tick wall \(ns, ticks 61\+ post-warmup\): p50=(\d+) p90=(\d+) p99=(\d+) max=(\d+) mean=([\d.]+)", None),
        (("rss_start_kib", "rss_end_kib", "rss_delta_kib"),
         r"^rss: start=(\d+)kB end=(\d+)kB delta=(\d+)kB", None),
    ],
    logical=r"^=== cell|^spec:|^counters:",
    notes="the cell's own warm-up separation is the 'ticks 61+ post-warmup' line; the "
          "spec/counters lines are the logical identity (fixed seed, exact counts).",
)
for _r in ("w3-queued-0", "w3-queued-100", "w3-queued-1000", "w3-queued-10000", "w3-queued-100000"):
    _s = dict(PERF_SWEEP_SPEC)
    _s["w"] = ("W3 queued-* perf-sweep cell (queue maintenance under pending depth); "
               "a W2 selected cell per the design program")
    ROUTE_SPEC[_r] = _s
COLLIDE_SPEC = _spec(
    w="",
    metrics=[
        (("min_ns", "p50_ns", "p90_ns", "p99_ns", "max_ns", "mean_ns"),
         r"^(segment_hit|sweep_axis) \(ns\): min=(\d+) p50=(\d+) p90=(\d+) p99=(\d+) max=(\d+) mean=([\d.]+)", 0),
    ],
    logical=r"^=== cell|^spec:",
    notes="the two collision-query paths (segment_hit vs sweep_axis) are "
          "separate rows; the spec line (obstacles/queries/seed/path) is "
          "the logical identity.",
)
for _r in ("w4-collide-1", "w4-collide-8", "w4-collide-64", "w4-collide-512", "w4-collide-4096"):
    _s = dict(COLLIDE_SPEC)
    _s["w"] = "W4 spatial-scaling (collide-* perf-sweep cell — the small-set vs indexed crossover ladder)"
    ROUTE_SPEC[_r] = _s

# Correctness/census routes: no timing metrics; the manifest carries the
# battery's own result lines and (where present) the runner's comparison.
CORRECTNESS_INFO = {
    "oracle-fingerprint": "W12/W1 — the fingerprint pin oracle, doubled (byte-compared); "
                          "verified against docs/dec2baseline.md's C0 evidence table.",
    "oracle-save": "W12/W5 — the save pin oracle, doubled (byte-compared); verified "
                   "against docs/dec2baseline.md's C0 evidence table.",
    "w1-sim-double": "W1 — the --sim route doubled; logical digest lines compared.",
    "w1-sim-determinism": "W1 — the sim_determinism battery (crash-test-seams shape, as CI's heavy g1 shard runs it).",
    "w3-sustained-test": "W3/W9 — the sustained_load battery (seams shape, as CI's heavy g1 shard runs it).",
    "w4-core-spatial": "W4 — the engine-core lib battery (spatial/combat/perception and "
                       "the rest of the existing battery), debug — the CI core shard's "
                       "exact shape. The K-slope battery inside it "
                       "(witness_query_cost_is_flat_in_ledger_size) asserts scan-growth "
                       "ratios calibrated for the unoptimized test profile; its own "
                       "comment reserves the release curve to the rig lane, and in "
                       "release on this pod the smallest-size leg carries a ~100 µs "
                       "floor that fails the ratio even idle (measured twice, isolated) "
                       "— the debug shape is the CI-true and profile-calibrated one.",
    "w5-pp": "W5/W9 — the PP persistence batteries (B1 providers/migration, B2 compaction, B3 checkpoint/reclaim/rotation, B4 frontiers/maintenance/orchestrated/pending/seam/worker; seams shape, as CI's heavy shards run them).",
    "w5-persist-demo": "W5 — the durable demo, headless, doubled with fresh campaign dirs; logical outcome lines compared and per-file campaign digests retained.",
    "w8-core-alloc": "W8/W1 — the three engine-core allocation census batteries (spine, spatial query, queued transitions).",
    "w8-animation-alloc": "W8 — the engine-animation battery (the CORE-05 post-first-frame allocation witnesses).",
    "w8-shell-audio": "W8/W10-functional — the engine-shell lib battery (the host-alloc seam witnesses) + the audio device-path test (dummy driver, forced in-test).",
    "w8-census-repack": "W8/W7-CPU — the census_repack battery's #[ignore]d pure-CPU measurement legs (release, serial; the standing measurement rule).",
    "w9-history": "W9 — the history_retention battery (seams shape, as CI's heavy g2 shard runs it).",
    "w9-residency": "W9 — the p2_migration_residency VmHWM witness (Linux + sqlite, default features).",
    "w9-retention-model": "W9 — the engine-persist retirement-protocol model and PP-B3 membership batteries.",
    "w12-s6": "W12/W3 — the s6_soak + s6_burst batteries (seams shape, as CI's heavy g3 shard runs them): the four cadence patterns (one-tick, real-time, catch-up batches, deep stall + drain).",
    "w12-e10-parity": "W12 — the E10 headless/presentation parity batteries (headless_surface + presentation_feature, seams shape).",
    "w12-real-soak": "W12 — the S6-C3 integrated soak smoke protocol (window + drain + close + "
                     "evidence package + fresh-process recovery relaunch, 40 s window under a "
                     "300 s external watchdog, validation on) over the REAL binary under "
                     "lavapipe (correctness only, never timing evidence). CI runs this protocol "
                     "on the debug cargo-run shape; this lane runs it on the release binary — "
                     "recorded here, honestly, as the release-shape witness.",
    "w12-soak-loop": "W12 — the Stage-1 SDL loop soak (--soak 5 --real) under lavapipe/offscreen (correctness only, never timing evidence).",
    "w11-editor-cold": "W11 editor-cold-interactive — the dec2 w10w11 lane's fresh-process arm "
                       "battery (everything measurable OUTSIDE the hub on this deviceless "
                       "pod): --app new (cold create + first save), --app open (cold open, "
                       "non-mutating), --app move (the edit/save gesture), and the "
                       "documented release --ignored sample-project generator (the m5e "
                       "assembly — the heaviest cold-authoring equivalent), each with the "
                       "runner's /proc RSS/VmHWM sampling and per-run artifact digests "
                       "(the project/save-equivalence oracle). Since R2-D2 (2026-12-05) "
                       "the new/open/move arms create/open/edit/save through the one "
                       "ProjectService boundary the hub consumes, and the sample arm "
                       "composes its asset/document operations on that same service — "
                       "W11 is therefore the stable process-level workload over the "
                       "service boundary. The service battery carries operation/"
                       "durability semantics; this route carries cold-process/RSS/"
                       "artifact identity. No timing-delta or interactive-latency claim "
                       "is made by the boundary itself.",
}

AVAILABILITY = [
    ("W1", "spine-small-typical",
     "w1-entity-scale, w1-sim-double, w1-sim-determinism, w8-core-alloc (spine/spatial allocation censuses)",
     "—"),
    ("W2", "spine-10k-active",
     "w2-10k-active (the EXACT 10k cell — the dec2 w2w5 lane's named wrapper), w2-matrix, "
     "w2-envelope, w2-sustained-demo, w2-locomotion, w3-queued-* (the selected perf-sweep cells)",
     "— (the d81f120 session's named hole — no CLI entry point emitted the exactly-10k cell "
     "— is CLOSED by the dec2 w2w5 lane's wrapper: scripts/perf-w2-10k-cell drives the "
     "public cell machinery at population 10,000 with the matrix's own composition rules). "
     "The genuinely-active-work proof is the sustained codec's (it binds routine identity "
     "to the world entity count). The entity-scale 5k/20k rows on w1-entity-scale are NOT "
     "active-chain evidence (that codec binds recurring chains to the first 1000 "
     "identities) — recorded as the codec caveat on w1-entity-scale."),
    ("W3", "overload-stall-recovery",
     "w2-matrix (demand classes), w2-envelope, w3-behavior (stall worst case), "
     "w3-queued-*, w3-sustained-test, w12-s6 (the irregular driver cadences)",
     "—"),
    ("W4", "spatial-scaling",
     "w4-collide-1/8/64/512/4096, w4-core-spatial, w8-core-alloc (spatial_query_allocations)",
     "—"),
    ("W5", "persistence-roundtrip-60hz",
     "w5-paired-60hz (the paired 60 Hz integrated runner — the dec2 w2w5 lane's named "
     "wrapper), w5-persistence (LocalFile + SQLite sections printed separately by the "
     "route), w5-persist-demo, w5-pp",
     "the PRESENTATION side of the 60 Hz pairing on a physical GPU (owner-rig: this pod "
     "has no physical GPU — the wrapper's frame side is a deadline-paced loop, the "
     "vsync stand-in, stated in its own output). The d81f120 session's named hole — no "
     "route measured save/load/publication latency while a 60 Hz workload was active — "
     "is CLOSED pod-side by the dec2 w2w5 lane's wrapper: the campaign fixed-step clock "
     "at 60 ticks/s under the 60 fps loop, the S6-C1 latency families, the "
     "recovery/roundtrip/close equivalence gates asserted per run."),
    ("W6", "populated-corner-frame", "NONE",
     "owner-rig pending: the --corner maximal-composition route, the corner RouteSeries, "
     "and the census_composition/census_attach/census_vram/census_ripple rig batteries "
     "are #[ignore]d real-device legs; this pod has no physical GPU (lavapipe is "
     "correctness-only and these are rig measurement legs)."),
    ("W7", "render-scaling-residency",
     "the census_repack CPU legs ride W8 (w8-census-repack)",
     "owner-rig pending: census_vram/attach/composition and the render_* batteries are "
     "real-device rig legs; the render-CPU-derived-path sub-case belongs to the rig "
     "session."),
    ("W8", "allocation-census",
     "w8-core-alloc, w8-animation-alloc, w8-shell-audio, w8-census-repack (including the "
     "#[ignore]d measurement legs)",
     "the composition census gate: census_composition is a real-device rig battery "
     "(owner-rig)."),
    ("W9", "history-retention-boundedness",
     "w9-history, w9-residency, w9-retention-model, w5-pp (compaction/reclamation), "
     "w2-matrix + w3-sustained-test (sustained-load ledger growth)",
     "—"),
    ("W10", "audio-callback-input",
     "w10-audio-callback (the dec2 w10w11 lane's standalone release timing harness)",
     "the REAL-DEVICE callback-timing arm (owner-rig: this pod enumerates zero "
     "playback devices — the harness's Real arm records the typed StreamOpen "
     "refusal as an identity line; the dummy-driver arm is dispatch-level "
     "software-cadence evidence only, stated in its own output). The d81f120 "
     "session's named hole — no release harness measured the callback body's "
     "cost distribution, the publication path's lock-held work, or the device "
     "boundary's typed degradations — is CLOSED pod-side by the dec2 w10w11 "
     "lane's harness: scripts/perf-w10-audio-callback drives the identical "
     "run_callback body through the boolean-sink seam with the host-alloc "
     "counting seam installed in the harness process, the projection/fixed-tick "
     "oracle double-run in-process, the submit-cost ladder, the try_lock "
     "deferral distribution under real contention, and both device arms."),
    ("W11", "editor-cold-interactive",
     "w11-editor-cold (the dec2 w10w11 lane's fresh-process arm battery)",
     "the INTERACTIVE fields (owner-rig: first usable frame, input-to-present, "
     "steady-state interactive, VRAM — no GPU, no window, no input surface on "
     "this pod; recorded as named owner-rig manifest fields, never fabricated). "
     "The d81f120 session's named hole — no launcher harness measured the "
     "editor's cold surfaces — is CLOSED pod-side by the dec2 w10w11 lane's "
     "arms: --app new/open/move over a fixed dir cleared per invocation "
     "(fresh-process cold startup + the save gesture) and the documented "
     "release --ignored sample-project generator, each with /proc RSS/VmHWM "
     "sampling, per-run path-stripped artifact digests (the project/save-"
     "equivalence oracle: byte-identical saved projects across processes), "
     "and the executable size + sha256."),
    ("W12", "integrated-soak-determinism",
     "w12-s6, w12-shell-soak, w12-real-soak, w12-soak-loop, w12-e10-parity, "
     "oracle-fingerprint, oracle-save, w1-sim-double",
     "—"),
]

TEST_RESULT_RE = re.compile(
    r"^test result: (\w+)\. (\d+) passed; (\d+) failed; (\d+) ignored; (\d+) measured")
RUNNING_RE = re.compile(r"^\s*Running (.+) \(")


def median(values):
    ordered = sorted(values)
    return ordered[len(ordered) // 2]


def read_text(path):
    try:
        with open(path, "r", encoding="utf-8", errors="replace") as handle:
            return handle.read()
    except OSError:
        return None


def parse_runs_tsv(path):
    rows = []
    with open(path, "r", encoding="utf-8") as handle:
        header = handle.readline()
        if not header.startswith("label\t"):
            raise SystemExit(f"summarize: {path} is missing its header line")
        for line in handle:
            parts = line.rstrip("\n").split("\t")
            if len(parts) != 6:
                raise SystemExit(f"summarize: {path} has a malformed row: {line!r}")
            rows.append({
                "label": parts[0], "file": parts[1], "exit": int(parts[2]),
                "wall_ms": int(parts[3]), "rss": parts[4], "vmhwm": parts[5],
            })
    return rows


def mask_line(line, masks):
    for pattern, repl in masks:
        line = pattern.sub(repl, line)
    return line


def extract(spec, text):
    """One raw output -> (metrics {(key,name): value}, logical [masked lines])."""
    metrics = {}
    logical = []
    row = "cell"
    for line in text.splitlines():
        for row_re, template in spec["row_keys"]:
            match = row_re.match(line)
            if match:
                row = template.format(*match.groups())
                break
        for names, metric_re, key_group in spec["metrics"]:
            match = metric_re.search(line)
            if not match:
                continue
            groups = match.groups()
            if key_group is None:
                key = row
                pairs = list(zip(names, groups))
            else:
                key = f"{row}-{groups[key_group]}"
                value_groups = [g for i, g in enumerate(groups) if i != key_group]
                pairs = list(zip(names, value_groups))
            for name, value in pairs:
                metrics[(key, name)] = value
        if spec["logical_re"] is not None and spec["logical_re"].match(line):
            logical.append(mask_line(line, spec["masks"]))
    return metrics, logical


def parse_test_results(text):
    results = []
    current = "(unknown target)"
    for line in text.splitlines():
        running = RUNNING_RE.match(line)
        if running:
            current = running.group(1)
            continue
        match = TEST_RESULT_RE.match(line)
        if match:
            results.append({
                "target": current,
                "status": match.group(1),
                "passed": int(match.group(2)),
                "failed": int(match.group(3)),
                "ignored": int(match.group(4)),
                "measured": int(match.group(5)),
            })
    return results


def fmt(value):
    try:
        number = float(value)
    except (TypeError, ValueError):
        return str(value)
    if number == int(number) and abs(number) < 1e15:
        return str(int(number))
    return f"{number:g}"


def distribution(values):
    """median/min/max over float-parseable values; None if none parse."""
    numbers = []
    categorical = set()
    for value in values:
        try:
            numbers.append(float(value))
        except (TypeError, ValueError):
            categorical.add(str(value))
    if numbers:
        return (median(numbers), min(numbers), max(numbers), len(numbers), None)
    if categorical:
        return (None, None, None, 0, sorted(categorical))
    return None


def write_manifest(route, spec, runs, extra_lines, out_dir, trials):
    lines = []
    kind = "timing" if route in TIMING_ROUTES else "correctness"
    if route in DOUBLE_RUN_ROUTES:
        protocol = "double run (two fresh processes, compared)"
    elif route == "w12-real-soak":
        protocol = "soak window + fresh-process recovery relaunch (correctness only)"
    elif route == "w11-editor-cold":
        protocol = ("four fresh-process arms (new / open / move over a fixed project "
                    "dir cleared per invocation — the sqlite store embeds the project "
                    "path in its bytes, so cross-process byte-identity needs the stable "
                    "path — then the cargo-spawned release --ignored sample-project "
                    "generator), one retained cold entry + N measured processes per "
                    "arm, serial")
    elif kind == "timing":
        protocol = f"one retained cold entry + {len([r for r in runs if r['label'] == 'measured'])} measured processes, serial"
    else:
        protocol = "single execution (deterministic count/pin battery)"
    lines.append(f"route: {route}")
    lines.append(f"workloads: {spec['w'] if spec else CORRECTNESS_INFO.get(route, '')}")
    lines.append(f"kind: {kind}")
    lines.append(f"protocol: {protocol}")
    # FA-02: route coverage + trial counts in the manifest itself, so
    # missing data is visible where the measurement is read, never
    # folded into a zero row.
    want, found, description = protocol_summary(route, runs, trials)
    lines.append(f"route coverage: {len(runs)} run(s) recorded (protocol: {description})")
    lines.append(f"trial check: expected {want}; found {found}")
    command = read_text(os.path.join(out_dir, "command.txt")) or "(missing)"
    context = read_text(os.path.join(out_dir, "context.txt")) or "(missing)"
    lines.append(f"command: {command.strip()}")
    for context_line in context.strip().splitlines():
        lines.append(f"context-{context_line}")
    lines.append(f"runs (label / file / exit / wall_ms / peak_rss_kib / vmhwm_kib):")
    for run in runs:
        lines.append(f"  {run['label']} / {run['file']} / {run['exit']} / "
                     f"{run['wall_ms']} / {run['rss']} / {run['vmhwm']}")
    if not runs:
        exit_stamp = "NO RUNS (vacuous — never a pass)"
    elif all(r["exit"] == 0 for r in runs):
        exit_stamp = "ALL ZERO"
    else:
        exit_stamp = "FAILURES PRESENT"
    lines.append(f"exit-status-check: {exit_stamp}")
    lines.extend(extra_lines)
    if spec and spec["notes"]:
        lines.append(f"caveats: {spec['notes']}")
    lines.append("allocation-census cross-references: w8-core-alloc, "
                 "w8-animation-alloc, w8-shell-audio, w8-census-repack")
    lines.append("estimator: the routes print their own min/median/p95/p99/max "
                 "(sorted samples, ceil(q·n)-1 indexing, the benchmark::report shape); "
                 "across-run aggregation in summary.txt uses sort + upper median "
                 "(index n//2) over the measured processes only — the cold entry is "
                 "never mixed in, and component medians are never added into an "
                 "end-to-end median")
    with open(os.path.join(out_dir, "manifest.txt"), "w", encoding="utf-8") as handle:
        handle.write("\n".join(lines) + "\n")


def verify_double_run(route, out_dir, verdict, defects):
    """Repeat the runner's comparison so a stale verdict cannot certify new files."""
    expected = "double-run outputs BYTE-IDENTICAL (the pins are stable across processes)"
    prefixes = None
    if route == "w1-sim-double":
        expected = "sim double-run logical digest lines IDENTICAL across the two runs"
        prefixes = (b"  campaign:", b"  backlog:", b"  lanes:", b"  watermark:",
                    b"  npc:", b"  fingerprints:")
    elif route == "w5-persist-demo":
        expected = "persist-demo double-run logical outcome lines IDENTICAL"
        prefixes = (b"  recovery anchor:", b"  closed at tick", b"  close:")
    if (verdict or "").strip() != expected:
        defects.append(f"{route}: missing or unrecognized positive comparison verdict")
    outputs = []
    for label in ("run-01", "run-02"):
        try:
            with open(os.path.join(out_dir, label + ".stdout.txt"), "rb") as handle:
                raw = handle.read()
        except OSError as error:
            defects.append(f"{route}/{label}: cannot read comparison input ({error})")
            return
        lines = [line for line in raw.splitlines() if line.startswith(prefixes)] if prefixes else raw
        if not lines or not raw.strip():
            defects.append(f"{route}/{label}: no comparable output")
        outputs.append(lines)
    if outputs[0] != outputs[1]:
        defects.append(f"{route}: raw comparison DIVERGED")


def main():
    if len(sys.argv) < 4:
        raise SystemExit("usage: perf-baseline-summary.py OUT TRIALS ROUTES...")
    out_root, routes = sys.argv[1], sys.argv[3:]
    try:
        trials = int(sys.argv[2])
    except ValueError:
        raise SystemExit("usage: perf-baseline-summary.py OUT TRIALS ROUTES... (TRIALS must be an integer)")
    defects = []
    index = []
    protocol_complete = 0

    # FA-02 route coverage: every route this summarizer is asked to
    # fold must be one it knows how to verify — an unknown id means
    # the runner's route table and the summarizer's have drifted, and
    # the fold would silently carry a directory it never checked.
    known_routes = set(ROUTE_SPEC) | set(CORRECTNESS_INFO)
    for route in routes:
        if route not in known_routes:
            defects.append(
                f"{route}: not a route this summarizer knows (runner/summarizer "
                f"route-table drift — the directory cannot be verified)")

    # ---- environment.json ----
    environment = {}
    env_dir = os.path.join(out_root, "environment")
    if os.path.isdir(env_dir):
        for name in sorted(os.listdir(env_dir)):
            content = read_text(os.path.join(env_dir, name))
            if content is not None:
                environment[name.replace(".txt", "")] = content.strip()
    with open(os.path.join(out_root, "environment.json"), "w", encoding="utf-8") as handle:
        json.dump(environment, handle, indent=1, sort_keys=True)
        handle.write("\n")

    # ---- per-route ----
    for route in routes:
        out_dir = os.path.join(out_root, route)
        tsv_path = os.path.join(out_dir, "runs.tsv")
        if not os.path.isfile(tsv_path):
            defects.append(f"{route}: no runs.tsv (the route never ran)")
            continue
        runs = parse_runs_tsv(tsv_path)
        spec = ROUTE_SPEC.get(route)
        kind = "timing" if route in TIMING_ROUTES else "correctness"

        # FA-02: the protocol check — the route's runs.tsv must carry
        # the runner's exact run shape before any branch can fold it.
        defects_before = len(defects)
        valid_shape = check_route_protocol(route, runs, trials, defects)

        for run in runs:
            if run["exit"] != 0:
                defects.append(f"{route}/{run['file']}: exit status {run['exit']}")
            if not os.path.isfile(os.path.join(out_dir, run["file"])):
                defects.append(f"{route}/{run['file']}: listed in runs.tsv but missing")

        extra = []
        summary_lines = [f"# {route} — {kind}", ""]

        if route == "w11-editor-cold":
            # The bespoke multi-arm timing route: four arms share one runs.tsv
            # (labels arm-cold / arm-measured), so the generic single-command
            # timing branch cannot key them. Everything the generic branch
            # derives per route is derived here per arm. The arm PROTOCOL
            # itself (each arm exactly 1 cold + TRIALS measured, every row
            # belonging to an arm) is verified in check_route_protocol —
            # FA-02 NOTE-5: the flag must be the truth, so the verification
            # lives where the flag is computed, not here.
            arms = W11_ARMS
            summary_lines.append(
                "## per-arm process wall (the runner's outer measurement, launch to "
                "exit; median / min / max over the measured processes — the cold "
                "entry is listed separately and never mixed in)")
            summary_lines.append("")
            summary_lines.append("arm\tkind\tmedian_ms\tmin_ms\tmax_ms\tn")
            arm_walls = {}
            for arm in arms:
                rows_a = [r for r in runs
                          if r["label"] in (f"{arm}-cold", f"{arm}-measured")]
                if not rows_a:
                    # The protocol check above already recorded why (the
                    # arm's counts are zero); here it is only flow control.
                    continue
                measured = [r["wall_ms"] for r in rows_a
                            if r["label"] == f"{arm}-measured"]
                cold = next((r for r in rows_a if r["label"] == f"{arm}-cold"), None)
                if measured:
                    arm_walls[arm] = median(measured)
                    summary_lines.append(
                        f"{arm}\tmeasured\t{median(measured)}\t{min(measured)}\t"
                        f"{max(measured)}\t{len(measured)}")
                if cold is not None:
                    summary_lines.append(
                        f"{arm}\tcold\t(cold entry)\t-\t-\t1 (wall {cold['wall_ms']} ms)")
                sampled = [int(r["rss"]) for r in rows_a if r["rss"] != "-"]
                if sampled:
                    extra.append(
                        f"{arm} arm: sampled peak RSS median {median(sampled)} / "
                        f"max {max(sampled)} KiB over {len(sampled)} sampled runs")
            summary_lines.append("")
            # Per-arm cross-run logical identity: the CLI's status + object
            # lines (and the sample route's identity + result lines), with
            # the per-run DIRECTORY masked — the only run-varying field.
            logical_arm = re.compile(
                r"^(created|opened|saved) project |^object \d+ |"
                r"^the sample project is generated at |^test app::sample::|"
                r"^test result: |^running 1 test")
            identity_verdicts = []
            for arm in arms:
                per_run_lines = []
                for r in runs:
                    if r["label"] not in (f"{arm}-cold", f"{arm}-measured"):
                        continue
                    text = read_text(os.path.join(out_dir, r["file"]))
                    if text is None:
                        defects.append(f"{route}/{r['file']}: unreadable")
                        continue
                    lines_a = []
                    for line in text.splitlines():
                        if logical_arm.match(line):
                            line = re.sub(r"at \S+ \(tick", "at <dir> (tick", line)
                            line = re.sub(r"generated at \S+ —",
                                          "generated at <dir> —", line)
                            # libtest's duration tail on the result line is
                            # a wall-clock measurement (0.01s vs 0.02s across
                            # otherwise identical runs — found by the first
                            # real session, 8-vs-3 splits), never identity:
                            # masked like the directory, while every count on
                            # the line (passed/failed/ignored/measured/
                            # filtered) stays pinned.
                            line = re.sub(r"finished in \d+\.\d+s",
                                          "finished in <t>s", line)
                            lines_a.append(line)
                    per_run_lines.append(lines_a)
                reference = next((lines_a for lines_a in per_run_lines if lines_a),
                                  None)
                if reference is None:
                    defects.append(
                        f"{route}: the {arm} arm printed no logical lines (route "
                        f"output format changed — the comparison would be vacuous)")
                    identity_verdicts.append(f"{arm}: NO LOGICAL LINES")
                elif all(lines_a == reference for lines_a in per_run_lines):
                    identity_verdicts.append(f"{arm}: IDENTICAL")
                else:
                    identity_verdicts.append(f"{arm}: DIVERGED")
                    defects.append(
                        f"{route}: the {arm} arm's logical lines diverged across runs")
            # The project/save-equivalence oracle: every measured run's
            # saved-artifact digest, per arm, must be byte-identical.
            artifact_rows = {}
            for r in runs:
                m = re.match(r"run-(\d+)-([a-z]+)-(cold|measured)\.stdout\.txt$",
                             r["file"])
                if not m:
                    continue
                art = read_text(os.path.join(
                    out_dir, f"run-{m.group(1)}-{m.group(2)}.artifacts.txt"))
                if art is None:
                    continue
                fields = dict(line.split("\t", 1) for line in art.strip().splitlines()
                              if "\t" in line)
                artifact_rows.setdefault(m.group(2), []).append((r["label"], fields))
            for arm in arms:
                rows_a = artifact_rows.get(arm, [])
                if not rows_a:
                    defects.append(f"{route}: the {arm} arm has no artifact records")
                    continue
                measured_digests = [fields.get("digest") for label, fields in rows_a
                                    if label == f"{arm}-measured" and fields.get("digest")]
                if measured_digests:
                    if len(set(measured_digests)) == 1:
                        extra.append(
                            f"{arm} arm artifact oracle: {len(measured_digests)} "
                            f"measured runs, saved-project digest {measured_digests[0]} "
                            f"— BYTE-IDENTICAL")
                    else:
                        defects.append(
                            f"{route}: the {arm} arm's saved artifacts diverged "
                            f"across measured runs")
                        extra.append(f"{arm} arm artifact oracle: DIVERGED")
                first = rows_a[0][1]
                extra.append(
                    f"{arm} arm artifacts: {first.get('files', '?')} files · "
                    f"{first.get('kib', '?')} KiB (per-run digests in "
                    f"run-XX-{arm}.artifacts.txt)")
            # The W11 executable-size field (route-local; the environment
            # capture holds the same hash) and the named owner-rig absences.
            binary = read_text(os.path.join(out_dir, "binary.txt"))
            if binary:
                extra.append("executable: " + " · ".join(binary.strip().splitlines()))
            extra.append(
                "owner-rig fields (no GPU, no window, no input surface on this pod "
                "— never fabricated here): first usable frame · input-to-present · "
                "steady-state interactive · VRAM")
            extra.append(
                "pod-measurable W11 fields: executable size+sha256 (binary.txt) · "
                "cold fresh-process startup per arm (the walls above) · the save "
                "gesture (the move arm's wall = open + edit + save) · RSS/VmHWM "
                "(the /proc sampler) · project/save equivalence (the artifact-digest "
                "oracle)")
            runner_verdict = read_text(os.path.join(out_dir, "artifact-identity.txt"))
            if runner_verdict is not None:
                extra.append("runner-side artifact verdict:")
                extra.extend("  " + line
                             for line in runner_verdict.strip().splitlines())
                if "DIVERGED" in runner_verdict:
                    defects.append(
                        f"{route}: the runner's artifact-identity comparison diverged")
            extra.append(
                "cross-run logical-line identity (per arm, the run directory "
                f"masked): {'; '.join(identity_verdicts) if identity_verdicts else 'none'}")
            entry = {
                "route": route, "kind": kind,
                "workloads": CORRECTNESS_INFO.get(route, ""),
                "runs": len(runs),
                "exits": sorted({r["exit"] for r in runs}),
                "identity": "; ".join(identity_verdicts),
                "arms": {arm: {"wall_ms_median": arm_walls.get(arm)}
                         for arm in arms},
            }
        elif kind == "timing" and spec is not None:
            per_run = []
            for run in runs:
                text = read_text(os.path.join(out_dir, run["file"]))
                if text is None:
                    defects.append(f"{route}/{run['file']}: unreadable")
                    continue
                metrics, logical = extract(spec, text)
                per_run.append((run, metrics, logical))
            # cross-run logical identity (all runs, cold included)
            if not per_run:
                # FA-02: no readable runs at all — the protocol and
                # unreadable defects above carry the reason; an empty
                # per_run must never read as a compared measurement.
                identity = "NO RUNS (see the defects above — never a pass)"
            elif spec["logical_re"] is None:
                identity = "no stable logical lines (see caveats — the battery's own " \
                           "assertions and exit status are the gate)"
            else:
                reference = per_run[0][2]
                identity = "IDENTICAL"
                for run, _, logical in per_run[1:]:
                    if logical != reference:
                        identity = "DIVERGED"
                        defects.append(
                            f"{route}: cross-run logical lines diverged "
                            f"(run {run['file']} vs {per_run[0][0]['file']})")
                        break
            # metric table
            collected = {}
            for run, metrics, _ in per_run:
                for (key, name), value in metrics.items():
                    collected.setdefault((key, name), []).append((run["label"], value))
            if not collected and per_run:
                defects.append(f"{route}: the metric parser matched nothing "
                               f"(parser rot vs the route output)")
            # FA-02 (Ergo re-review, BLOCKER): the expected metric set
            # comes from the ROUTE SPECIFICATION, never from observation.
            # An observation-derived expectation (the union of keys the
            # runs happened to parse) lets a metric family absent from
            # EVERY run pass silently — the declared family never enters
            # the union, so no run is ever "missing" it. The spec's
            # metric declarations are the route's vocabulary; every run
            # must cover every declared name (row-keyed metrics are
            # covered by any row instance; row-level divergence stays
            # the logical-identity check's job). All timing-route specs
            # declare fixed-structure families — no conditional metric
            # exists in the definitions, so the declared set is enforced
            # as-is (a future conditional metric must be marked in its
            # spec, never silently exempted).
            declared_metrics = set()
            for names, _metric_re, _key_group in spec["metrics"]:
                declared_metrics.update(names)
            for run, metrics, _ in per_run:
                produced = {name for (_row, name) in metrics}
                missing = sorted(declared_metrics - produced)
                if missing:
                    defects.append(
                        f"{route}/{run['file']}: missing DECLARED metric(s) "
                        f"{missing} — the route spec declares them; a metric "
                        f"absent from a run (or from every run) is a defect, "
                        f"never a silent omission")
            # FA-02 (Ergo review): cross-run metric-key consistency —
            # the supplementary (row, name)-level gate. Every run must
            # carry every key the runs COLLECTIVELY observed; this
            # catches a run producing a name in a different row than
            # the others (a partial-row omission the name-level gate
            # above cannot see). Observation-derived by design — it is
            # a consistency check, not the expected set (that is the
            # declared-vocabulary gate above).
            for run, metrics, _ in per_run:
                missing = sorted(set(collected) - set(metrics))
                if missing:
                    defects.append(
                        f"{route}/{run['file']}: missing metric key(s) "
                        f"{[f'{k}/{n}' for k, n in missing]} — every run must "
                        f"carry the route's full metric-key set (a missing "
                        f"key is a defect, never a smaller n)")
            summary_lines.append(
                "## headline metrics across the measured processes "
                "(median / min / max, n; the cold entry is listed separately and "
                "never mixed in)")
            summary_lines.append("")
            summary_lines.append("row\tmetric\tmedian\tmin\tmax\tn\tcold")
            ordered = sorted(collected.items(), key=lambda item: (item[0][0], item[0][1]))
            for (key, name), pairs in ordered:
                measured = [v for lbl, v in pairs if lbl == "measured"]
                cold = next((v for lbl, v in pairs if lbl == "cold"), "-")
                if not measured:
                    # FA-02: a row with zero measured samples is an
                    # ABSENCE — a defect fired above (the trial-protocol
                    # count, or the per-run metric-key enforcement); it
                    # must never render as a zero measurement.
                    summary_lines.append(
                        f"{key}\t{name}\t(NO MEASURED SAMPLES — a defect "
                        f"fired above)\t-\t-\t0\t{cold}")
                    continue
                dist = distribution(measured)
                if dist is None:
                    summary_lines.append(f"{key}\t{name}\t(categorical) "
                                         f"{sorted(set(measured))}\t-\t-\t{len(measured)}\t{cold}")
                else:
                    med, lo, hi, count, cats = dist
                    med_s = fmt(med) if med is not None else "-"
                    summary_lines.append(
                        f"{key}\t{name}\t{med_s}\t{fmt(lo)}\t{fmt(hi)}\t{count}\t{cold}")
            summary_lines.append("")
            wall_measured = [r["wall_ms"] for r in runs if r["label"] == "measured"]
            wall_cold = [r["wall_ms"] for r in runs if r["label"] == "cold"]
            if wall_measured:
                summary_lines.append(
                    f"process wall (the runner's outer measurement, launch to exit): "
                    f"median {median(wall_measured)} / min {min(wall_measured)} / "
                    f"max {max(wall_measured)} ms over {len(wall_measured)} measured "
                    f"processes; cold entry {wall_cold[0] if wall_cold else '-'} ms")
            sampled = [r for r in runs if r["rss"] != "-"]
            if sampled:
                peaks = [int(r["rss"]) for r in sampled]
                summary_lines.append(
                    f"sampled peak RSS: median {median(peaks)} / max {max(peaks)} KiB "
                    f"over {len(peaks)} sampled runs ({len(runs) - len(sampled)} run(s) "
                    f"shorter than the 100 ms poll interval — recorded as unsampled, "
                    f"never as zero)")
            summary_lines.append("")
            extra.append(f"cross-run logical-line identity: {identity}")
            if spec["logical_re"] is not None and per_run and per_run[0][2]:
                extra.append(f"logical lines ({per_run[0][0]['file']} — the route's "
                             "own workload parameters, actual-work counters and "
                             "fingerprints):")
                extra.extend("  " + line for line in per_run[0][2])
            entry = {
                "route": route, "kind": kind, "workloads": spec["w"],
                "runs": len(runs),
                "exits": sorted({r["exit"] for r in runs}),
                "identity": identity,
                "metrics": len(collected),
                "wall_ms_median": median(wall_measured) if wall_measured else None,
            }
        else:
            info = CORRECTNESS_INFO.get(route, "")
            if kind == "timing" and spec is None:
                defects.append(f"{route}: timing route without a parse spec")
            # correctness routes: battery result lines + any comparison verdict
            test_total = None
            for run in runs:
                text = read_text(os.path.join(out_dir, run["file"])) or ""
                results = parse_test_results(text)
                if results:
                    test_total = results
                    break
            if test_total is not None:
                extra.append("battery result lines (the harness's own counts):")
                passed = failed = ignored = 0
                for result in test_total:
                    extra.append(f"  {result['target']}: {result['status']} · "
                                 f"{result['passed']} passed / {result['failed']} failed "
                                 f"/ {result['ignored']} ignored / {result['measured']} measured")
                    passed += result["passed"]
                    failed += result["failed"]
                    ignored += result["ignored"]
                    if result["failed"]:
                        defects.append(f"{route}: {result['target']} reports "
                                       f"{result['failed']} failed test(s)")
                extra.append(f"  totals: {passed} passed / {failed} failed / "
                             f"{ignored} ignored")
                summary_lines.append(
                    f"battery totals: {passed} passed / {failed} failed / "
                    f"{ignored} ignored across {len(test_total)} result lines")
            elif route in ("w1-sim-double", "w5-persist-demo", "oracle-fingerprint",
                           "oracle-save", "w12-real-soak", "w12-soak-loop"):
                pass  # bespoke routes: the comparison verdict below is the evidence
            else:
                defects.append(f"{route}: no `test result:` lines found in its output")
            # FA-02 (Ergo review, SHOULD-FIX 1): the two lavapipe soak
            # routes are engine-binary runs, not cargo-test batteries — they
            # carry no `test result:` lines and (unlike the double-run
            # routes) no correctness.txt. The exemption above must not
            # certify EMPTY output: each run's raw file must be non-empty.
            # Empty is NOT genuinely legal here — the soak window, the
            # recovery relaunch and the Stage-1 loop all print substantial
            # output on success — so a zero-byte stdout+stderr with exit 0
            # is absence, never evidence.
            if route in ("w12-real-soak", "w12-soak-loop"):
                for run in runs:
                    text = read_text(os.path.join(out_dir, run["file"]))
                    if text is not None and not text.strip():
                        defects.append(
                            f"{route}/{run['file']}: empty output — the route "
                            f"always prints its run output; an empty file with "
                            f"exit 0 is not evidence (the exemption must not "
                            f"certify absence)")
            verdict = read_text(os.path.join(out_dir, "correctness.txt"))
            if route in DOUBLE_RUN_ROUTES:
                verify_double_run(route, out_dir, verdict, defects)
            if verdict is not None:
                extra.append(f"comparison verdict: {verdict.strip()}")
                if "DIVERGED" in verdict:
                    defects.append(f"{route}: the double-run comparison diverged")
                if "vacuous" in verdict:
                    defects.append(f"{route}: the comparison refused a vacuous pass "
                                   f"(no comparable lines — the route's output format "
                                   f"changed)")
                summary_lines.append(f"comparison verdict: {verdict.strip()}")
            # pin checks for the oracles (docs/dec2baseline.md's C0 evidence table)
            if route == "oracle-fingerprint":
                text = read_text(os.path.join(out_dir, "run-01.stdout.txt")) or ""
                pins = dict(line.strip().split("=", 1) for line in text.splitlines() if "=" in line)
                if pins.get("engine") != PIN_ENGINE or pins.get("state") != PIN_STATE:
                    defects.append(
                        f"{route}: pins moved (engine={pins.get('engine')} "
                        f"state={pins.get('state')}; expected {PIN_ENGINE}/{PIN_STATE} "
                        f"per docs/dec2baseline.md)")
                else:
                    extra.append(f"pin check vs docs/dec2baseline.md: engine={PIN_ENGINE} "
                                 f"state={PIN_STATE} — UNMOVED")
                    summary_lines.append(f"pins unmoved: engine={PIN_ENGINE} state={PIN_STATE}")
            if route == "oracle-save":
                text = read_text(os.path.join(out_dir, "run-01.stdout.txt")) or ""
                pins = dict(line.strip().split("=", 1) for line in text.splitlines() if "=" in line)
                if (pins.get("save-len") != PIN_SAVE_LEN
                        or pins.get("save-fnv") != PIN_SAVE_FNV):
                    defects.append(
                        f"{route}: save pins moved (save-len={pins.get('save-len')} "
                        f"save-fnv={pins.get('save-fnv')}; expected {PIN_SAVE_LEN}/"
                        f"{PIN_SAVE_FNV} per docs/dec2baseline.md)")
                else:
                    extra.append(f"pin check vs docs/dec2baseline.md: save-len={PIN_SAVE_LEN} "
                                 f"save-fnv={PIN_SAVE_FNV} — UNMOVED")
                    summary_lines.append(
                        f"save pins unmoved: save-len={PIN_SAVE_LEN} save-fnv={PIN_SAVE_FNV}")
            if spec is not None and spec["notes"]:
                extra.append(f"caveats: {spec['notes']}")
            entry = {
                "route": route, "kind": kind, "workloads": info,
                "runs": len(runs),
                "exits": sorted({r["exit"] for r in runs}),
                "identity": (read_text(os.path.join(out_dir, "correctness.txt"))
                             or "").strip() or "single execution",
            }

        if valid_shape and len(defects) == defects_before:
            protocol_complete += 1
        write_manifest(route, spec, runs, extra, out_dir, trials)
        want, found, _ = protocol_summary(route, runs, trials)
        entry["trial_check"] = f"expected {want}; found {found}"
        summary_lines.append("")
        summary_lines.append("raw samples: every run's full stdout+stderr is retained "
                             "in this directory (never summarized away).")
        with open(os.path.join(out_dir, "summary.txt"), "w", encoding="utf-8") as handle:
            handle.write("\n".join(summary_lines) + "\n")
        index.append(entry)

    # ---- index.json ----
    with open(os.path.join(out_root, "index.json"), "w", encoding="utf-8") as handle:
        json.dump({
            "runner": "scripts/perf-baseline.sh",
            "summarizer": "scripts/perf-baseline-summary.py",
            "route_coverage": {
                "requested": len(routes),
                "with_runs": sum(1 for entry in index if entry["runs"] > 0),
                "protocol_complete": protocol_complete,
                "trials_per_timing_route": trials,
            },
            "routes": index,
            "defects": defects,
        }, handle, indent=1)
        handle.write("\n")

    # ---- AVAILABILITY.md ----
    avail = ["# W-route availability — this baseline session", "",
             "Generated by scripts/perf-baseline-summary.py. Claim law (the audit's "
             "§8.7 and the consolidated §5): every number in this artifact tree is a "
             "pod-observational denominator — no budgets (CD-18 unratified), no "
             "optimization claims, raw samples retained per run. A result on an "
             "unavailable platform route is inconclusive, never zero or fabricated.", "",
             "| W | Named workload | Covered by (route dirs) | Unavailable routes and the reason |",
             "|---|---|---|---|"]
    for wid, name, covered, unavailable in AVAILABILITY:
        avail.append(f"| {wid} | {name} | {covered} | {unavailable} |")
    avail += ["",
              "Cross-cutting modes (consolidated §4):",
              "",
              "- **Instrumentation A/B** is carried by `instr-ab` — the existing "
              "`--benchmark-instrumentation` route measures the disabled/enabled pair "
              "and asserts logical fingerprint equality. The W1–W5 route runs "
              "themselves are plain (instrumentation off): this runner adds no code, "
              "so the A/B requirement is satisfied by the dedicated paired route.",
              "- **W5 provider separation**: the persistence benchmark prints its "
              "LocalFile and SQLite sections separately; the raw outputs retain both "
              "verbatim and the w5-persistence summary tables key every metric by the "
              "route's own printed label, which names its provider. The paired 60 Hz "
              "integrated runner (w5-paired-60hz) rides the campaign machinery's own "
              "SQLite provider — its measurements are the integrated campaign's, never "
              "a LocalFile substitute; the LocalFile provider's separate paired "
              "measurements remain the component route's own.",
              "- **W2/W3 active-work proof**: the sustained-load routes print "
              "executed/scheduled/backlog counters per cell; each manifest carries "
              "them verbatim under its logical-lines block.",
              "",
              "Locally-supported Ws (the dispatch scope): W1, W2, W3, W4, W5, W8, W9, "
              "W10, W11, W12. W6/W7 are owner-rig legs (never run here); W10/W11's "
              "real-device/interactive arms remain owner-rig (their pod-side "
              "harnesses record the typed absence as named fields)."]
    with open(os.path.join(out_root, "AVAILABILITY.md"), "w", encoding="utf-8") as handle:
        handle.write("\n".join(avail) + "\n")

    # ---- README.md ----
    readme = [f"# perf-baseline artifact tree", "",
              f"Written by `scripts/perf-baseline.sh` + "
              f"`scripts/perf-baseline-summary.py` at the tree SHA recorded in "
              f"`environment/git-sha.txt` (dirty state in `environment/git-status.txt`).",
              "",
              "- `build/` — the cargo build and `cargo test --no-run` logs (the "
              "Compiling lines are the build-liveness witness; a lane-local "
              "CARGO_TARGET_DIR, never the shared pool dir).",
              "- `environment/` — the raw platform/toolchain/tree facts, honestly "
              "recorded (including the explicit absence of a physical GPU and of host "
              "power-mode control).",
              "- one directory per route: `command.txt` (the exact invocation), "
              "`context.txt` (cwd + environment note), `runs.tsv` (label / file / "
              "exit / wall_ms / sampled RSS), every run's raw `run-*.stdout.txt`, "
              "`manifest.txt` (the §8.4 manifest), `summary.txt` (the headline-metric "
              "dispersion table).",
              "- `index.json` — the machine-readable route index; `AVAILABILITY.md` — "
              "the W1–W12 coverage and named-unavailability table.",
              "",
              "Trial protocol: timing routes = one retained cold entry + "
              f"{trials} measured processes, serial (docs/ergo-archive/reports/"
              "07-define-optimization-strategy.md §6.3); census/oracle routes = single "
              "executions of deterministic count/pin batteries (their own internal "
              "double-runs are the determinism proof), the pin oracles and the durable "
              "demo doubled with comparison. Every number is pod-observational; the "
              "two lavapipe routes are correctness evidence only, never timing "
              "evidence."]
    with open(os.path.join(out_root, "README.md"), "w", encoding="utf-8") as handle:
        handle.write("\n".join(readme) + "\n")

    if defects:
        print("perf-baseline-summary: DEFECTS:")
        for defect in defects:
            print(f"  - {defect}")
        return 1
    print(f"perf-baseline-summary: {len(routes)} route(s) summarized, no defects")
    return 0


if __name__ == "__main__":
    sys.exit(main())
