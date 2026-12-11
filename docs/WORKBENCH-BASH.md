# Bash workbench completion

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

## Verification

Run the Bash tests from the repository root.

```bash
bash scripts/test-postrust-completion.bash
```

Both shells read the same completion table. The PowerShell test checks that
table's mode names, options, and enum values against the Rust parser.
[PowerShell setup and verification](WORKBENCH-POWERSHELL.md)

The Bash battery exited 0 on Git Bash 5.3.20 and Ubuntu 24.04 under WSL
with Bash 5.2.21. Interactive Tab checks covered values and directory names
with spaces, brackets, and apostrophes. The PowerShell battery exited 0 on
PowerShell 7.7.0 and Windows PowerShell 5.1.26100.10248. The tested source
tree before this verification note was `242b327596d6eea592fb9bc8205b2cef59bb89c1`.

`cargo fmt --all -- --check`,
`cargo clippy --locked --workspace --all-targets -- -D warnings`, and
`cargo test --locked -p engine-slice --test cli_corpus` exited 0.
