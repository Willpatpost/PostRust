# perf-baseline artifact tree

Written by `scripts/perf-baseline.sh` + `scripts/perf-baseline-summary.py` at the tree SHA recorded in `environment/git-sha.txt` (dirty state in `environment/git-status.txt`).

- `build/` — the cargo build and `cargo test --no-run` logs (the Compiling lines are the build-liveness witness; a lane-local CARGO_TARGET_DIR, never the shared pool dir).
- `environment/` — the raw platform/toolchain/tree facts, honestly recorded (including the explicit absence of a physical GPU and of host power-mode control).
- one directory per route: `command.txt` (the exact invocation), `context.txt` (cwd + environment note), `runs.tsv` (label / file / exit / wall_ms / sampled RSS), every run's raw `run-*.stdout.txt`, `manifest.txt` (the §8.4 manifest), `summary.txt` (the headline-metric dispersion table).
- `index.json` — the machine-readable route index; `AVAILABILITY.md` — the W1–W12 coverage and named-unavailability table.

Trial protocol: timing routes = one retained cold entry + 10 measured processes, serial (docs/ergo-archive/reports/07-define-optimization-strategy.md §6.3); census/oracle routes = single executions of deterministic count/pin batteries (their own internal double-runs are the determinism proof), the pin oracles and the durable demo doubled with comparison. Every number is pod-observational; the two lavapipe routes are correctness evidence only, never timing evidence.
