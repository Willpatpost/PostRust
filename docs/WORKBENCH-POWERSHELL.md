# PowerShell workbench completion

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

The script reads `scripts/postrust-completion.txt` from beside it. Bash uses the same table. [Bash setup](WORKBENCH-BASH.md)

The candidates describe a default-feature build. `--app new`, `open`, and `move` require SQLite. The project hub needs SQLite and presentation. Presentation also enables `--window`, `--soak`, `--render`, `--corner`, `--scene`, `--player`, `--playable`, `--encounter`, `--combat`, `--benchmark-render`, `--benchmark-encounter`, `--benchmark-ripple-visibility`, and graphical `--demo-persist` runs. The executable checks features and combinations of flags when you run the command. Enter numeric values and performance sweep cell names directly. PowerShell can fall back to its usual filename suggestions where the completer has no candidates.

## Verification

Run the battery from the repository root. It compares suggestions against the Rust parser and exercises quoted directory names and edits earlier in a command through PowerShell's native completion API.

```powershell
pwsh -NoProfile -File scripts/Test-PostRustCompletion.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/Test-PostRustCompletion.ps1
```

Both commands exited 0 on Windows with PowerShell 7.7.0 and Windows PowerShell 5.1.26100.10248, respectively. `cargo fmt --all -- --check` and `cargo clippy --locked --workspace --all-targets -- -D warnings` also exited 0 on the tested source tree `8a3e2711ac8fd3fba4059c89fb7ba84751d2e225` (before this evidence paragraph).
