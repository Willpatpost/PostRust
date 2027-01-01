# PostRust guides

| I want to | Start here |
| --- | --- |
| Edit a model, import it and verify a saved project | [Blender walkthrough](BLENDER-AUTHORING-WALKTHROUGH.md) |
| Change controls or HUD scale | [Player input](PLAYER-INPUT.md) |
| Use Tab completion with `engine-slice` | [Bash](#bash-completion) or [PowerShell](#powershell-completion) |
| Check the editor workflow or test display scaling | [Editor roadmap](EDITOR-ROADMAP.md) and [desktop verification](EDITOR-ROADMAP.md#desktop-verification) |
| Assemble a portable build | [Packaging and qualification](engineering-excellence/ALPHA-PORTABLE.md) |
| Find a campaign item, design or earlier document | [Engineering index](engineering-excellence/README.md) and [program register](engineering-excellence/PROGRAM-REGISTER.md) |
| Play the Pusher room, verify replay and inspect the M1 evidence | [MVP pusher integration](MVP-PUSHER-INTEGRATION.md) |
| Check which docs-only changes trigger CI | [Entry-document inventory](#entry-document-inventory) |

## Entry-document inventory

The twenty-one live entry documents below are the complete maintained set:
the ten guides produced by the post-#252 consolidation, the restored
[development plan](engineering-excellence/DEVELOPMENT-PLAN.md), the root
[contributor map](../README.md), the owner-ratified
[engineering law](../AGENTS.md), and eight later watched records covering
register drift, the cook boundary, street planning, the E-6 brief,
evidence retention, the Pusher baseline, engine readiness and the architecture plan.
`scripts/ci-docs-gate.sh` checks their
local links, enforces that the workflow's `pull_request` doc paths match
this table's set exactly, and requires every other trigger to be a
reviewed non-entry input. A doc-only change to any of them needs the
required checks; no other docs path should trigger them.

| File | Docs-gate checks it? | `pull_request` watches it? | Should a doc-only change trigger CI? | Load-bearing role |
| --- | --- | --- | --- | --- |
| [README.md](../README.md) | Yes | Yes | Yes | Contributor map, crate inventory, build/test entry points |
| [AGENTS.md](../AGENTS.md) | Yes | Yes | Yes | Owner-ratified engineering law and mandatory first read |
| [docs/README.md](README.md) | Yes | Yes | Yes | Guide index and shell-completion instructions |
| [docs/PLAYER-INPUT.md](PLAYER-INPUT.md) | Yes | Yes | Yes | Controls, rebinding, HUD scale; the CLI names this path |
| [docs/BLENDER-AUTHORING-WALKTHROUGH.md](BLENDER-AUTHORING-WALKTHROUGH.md) | Yes | Yes | Yes | Authoring/export/reopen workflow |
| [docs/EDITOR-ROADMAP.md](EDITOR-ROADMAP.md) | Yes | Yes | Yes | Editor workflow and desktop verification |
| [docs/engineering-excellence/README.md](engineering-excellence/README.md) | Yes | Yes | Yes | Engineering control-plane index |
| [docs/engineering-excellence/ALPHA-PORTABLE.md](engineering-excellence/ALPHA-PORTABLE.md) | Yes | Yes | Yes | Portable packaging and qualification |
| [docs/engineering-excellence/DECISIONS.md](engineering-excellence/DECISIONS.md) | Yes | Yes | Yes | Design contracts and measured evidence |
| [docs/engineering-excellence/DEVELOPMENT-PLAN.md](engineering-excellence/DEVELOPMENT-PLAN.md) | Yes | Yes | Yes | Operative lane sequencing and handoffs |
| [docs/engineering-excellence/FUTURE-SCRIPTING-AND-DEPS.md](engineering-excellence/FUTURE-SCRIPTING-AND-DEPS.md) | Yes | Yes | Yes | Dependency rulings and the live Vulkan migration record |
| [docs/engineering-excellence/PROGRAM-REGISTER.md](engineering-excellence/PROGRAM-REGISTER.md) | Yes | Yes | Yes | Live lanes, audit inventory, campaign state |
| [docs/engineering-excellence/RULINGS.md](engineering-excellence/RULINGS.md) | Yes | Yes | Yes | Owner authority and append-only rulings |
| [docs/engineering-excellence/DRIFT-CHECK-PROPOSAL.md](engineering-excellence/DRIFT-CHECK-PROPOSAL.md) | Yes | Yes | Yes | Register-drift design and disclosed checker blind spots |
| [docs/engineering-excellence/G01-COOK-BOUNDARY.md](engineering-excellence/G01-COOK-BOUNDARY.md) | Yes | Yes | Yes | Source → offline cook → runtime design and rendered fixture |
| [docs/engineering-excellence/STREET-PLANNING.md](engineering-excellence/STREET-PLANNING.md) | Yes | Yes | Yes | 40 m street calibration, hypotheses, and measurement gates |
| [docs/depelim-e6-brief.md](depelim-e6-brief.md) | Yes | Yes | Yes | E-6 corpus map and implementation brief; completion is recorded separately |
| [docs/engineering-excellence/EVIDENCE-RETENTION.md](engineering-excellence/EVIDENCE-RETENTION.md) | Yes | Yes | Yes | D2-S-07 evidence manifest, custody, retention, and fresh-reviewer retrieval |
| [docs/PostRust-architecture-and-product-plan.md](PostRust-architecture-and-product-plan.md) | Yes | Yes | Yes | Approved milestone plan, architecture and acceptance criteria |
| [docs/engineering-excellence/ENGINE-READINESS.md](engineering-excellence/ENGINE-READINESS.md) | Yes | Yes | Yes | Product scope and measured limitations |
| [docs/MVP-PUSHER-INTEGRATION.md](MVP-PUSHER-INTEGRATION.md) | Yes | Yes | Yes | Active pusher MVP sequence, orchestrator handoff, and M1 baseline runbook |

At base `45d01f24` the docs-gate list contained the twelve guide/map
files, but the `pull_request` filter watched only six of them and still
carried the retired `docs/dec2*.md` and `docs/depelim*.md` globs (no live
files match them). `AGENTS.md` was outside both lists. The reconciliation
adds the missing six watches, adds `AGENTS.md` to both lists, and removes
the retired globs. The docs gate now rejects a missing entry-document
watch and any `pull_request` path outside the reviewed non-entry
allowlist, so the two lists cannot drift or broaden unnoticed.

The filter stays exact — never `docs/**`. The negative control is a
disposable docs-only PR touching only non-entry files (including names
that would have matched the retired globs); it must produce no
`engine-ci` run.

## Example assets

- [Your first Blender prop in PostRust](BLENDER-AUTHORING-WALKTHROUGH.md) walks through editing, exporting, and reopening a quarter-turn stair assembly.
- [Editor visual verification](EDITOR-ROADMAP.md#desktop-verification) covers the responsive layout and transform controls.
- [Blender loading ramp](../examples/blender-loading-ramp) — the original export→prepare→import walkthrough (the provenance-hash precedent).
- [Modular stair kit](../examples/blender-modular-stairs) — three- and five-step stair GLBs through the same workflow.
- [Quarter-turn stair landings](../examples/blender-stair-landings) — the quarter-turn landing GLBs through the same workflow (stacks on the stair kit).
- [Raised loading platform](../examples/blender-loading-platform) provides an editable six-piece assembly, a ready-to-import GLB, and its rebuild recipe.

## Bash completion

With Bash 4.2 or later, build the workbench from the repository root and
load its completer in the current shell session.

```bash
cargo build --locked -p engine-slice
source scripts/postrust-completion.bash
```

Type one of the following prefixes and press **Tab**.

| Type | Completion |
| --- | --- |
| `./target/debug/engine-slice --si` | `--sim` |
| `./target/debug/engine-slice --sim --pr` | `--presence` |
| `./target/debug/engine-slice --sim --presence t` | `tour` |
| `./target/debug/engine-slice --render --present m` | `mailbox` |
| `./target/debug/engine-slice --demo-persist ./Camp` | A matching directory |
| `./target/debug/engine-slice --app open ./Proj` | A matching project directory |

Use `./target/debug/engine-slice.exe` in Git Bash on Windows. If the
executable is on your PATH, type its name directly. For interactive shells
that read `~/.bashrc`, you can load the completer on startup by adding a
`source` line with its absolute path. Keep `postrust-completion.txt` beside
the Bash script.

The table describes the default-feature CLI. Bash uses Readline to quote
directory completions and appends a slash for further navigation. Enter
numeric values and performance sweep cell names directly. To complete
workbench flags, call the built executable at the Bash prompt. The
`--stdin` workbench prompt uses its own input reader.

### Verification

Run the Bash tests from the repository root.

```bash
bash scripts/test-postrust-completion.bash
```

Both shells read the same completion table. The PowerShell test checks that
table's mode names, options, and enum values against the Rust parser.
[PowerShell setup and verification](#powershell-completion)

The Bash battery exited 0 on Git Bash 5.3.20 and Ubuntu 24.04 under WSL
with Bash 5.2.21. Interactive Tab checks covered values and directory names
with spaces, brackets, and apostrophes. The PowerShell battery exited 0 on
PowerShell 7.7.0 and Windows PowerShell 5.1.26100.10248. The tested source
tree before this verification note was `242b327596d6eea592fb9bc8205b2cef59bb89c1`.

`cargo fmt --all -- --check`,
`cargo clippy --locked --workspace --all-targets -- -D warnings`, and
`cargo test --locked -p engine-slice --test cli_corpus` exited 0.

## PowerShell completion

From the repository root, build the workbench and load the completer into the current PowerShell session.

```powershell
cargo build --locked -p engine-slice
. ./scripts/Register-PostRustCompletion.ps1
```

Type any of these prefixes and press **Tab**.

| Type | Completion |
| --- | --- |
| `.\target\debug\engine-slice.exe --si` | `--sim` |
| `.\target\debug\engine-slice.exe --sim --pr` | `--presence` |
| `.\target\debug\engine-slice.exe --sim --presence t` | `tour` |
| `.\target\debug\engine-slice.exe --render --present m` | `mailbox` |
| `.\target\debug\engine-slice.exe --demo-persist .\Camp` | A matching directory, quoted as a single argument |

If `engine-slice` or `engine-slice.exe` is on your PATH, you can use its name directly. To load the completer at startup, add a dot-source line to your PowerShell profile using the absolute path to the script. In Windows PowerShell 5.1, use a space after the previous argument or start typing the flag, such as `--pr`. That shell skips native completion after a bare `--`.

The script registers against the executable at the PowerShell prompt. Invoke that executable directly when you want these completions. The commands inside the separate `--stdin` workbench prompt use its own input reader.

The script reads `scripts/postrust-completion.txt` from beside it. Bash uses the same table. [Bash setup](#bash-completion)

The candidates describe a default-feature build. `--app new`, `open`, and `move` require SQLite. The project hub needs SQLite and presentation. Presentation also enables `--window`, `--soak`, `--render`, `--corner`, `--scene`, `--player`, `--playable`, `--encounter`, `--combat`, `--benchmark-render`, `--benchmark-encounter`, `--benchmark-ripple-visibility`, and graphical `--demo-persist` runs. The executable checks features and combinations of flags when you run the command. Enter numeric values and performance sweep cell names directly. PowerShell can fall back to its usual filename suggestions where the completer has no candidates.

### Verification

Run the battery from the repository root. It compares suggestions against the Rust parser and exercises quoted directory names and edits earlier in a command through PowerShell's native completion API.

```powershell
pwsh -NoProfile -File scripts/Test-PostRustCompletion.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/Test-PostRustCompletion.ps1
```

Both commands exited 0 on Windows with PowerShell 7.7.0 and Windows PowerShell 5.1.26100.10248, respectively. `cargo fmt --all -- --check` and `cargo clippy --locked --workspace --all-targets -- -D warnings` also exited 0 on the tested source tree `8a3e2711ac8fd3fba4059c89fb7ba84751d2e225` (before this evidence paragraph).
