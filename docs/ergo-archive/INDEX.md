# Ergo session archive

- extracted: 2026-12-03 13:52:26 (point-in-time snapshot; the live store was never written to)
- main session: `ses_dcac11ec8ffen7yWc3pRBkBse6` (Ergo PostRust), created 2026-12-02 00:34, 197 messages
- descendant sessions captured: 10 (of 18 sessions total on this machine)
- if the Ergo chat is still running, re-run `tools/extract_ergo.py` to capture newer output

| # | gen | session | agent | title | msgs | parts | tok out | created | last activity | report |
|---|-----|---------|-------|-------|------|-------|---------|---------|---------------|--------|
| 00 | 0 | `ses_dcac11ec8ffen7yWc3pRBkBse6` | everything | Ergo PostRust | 197 | 567 | 75726 | 2026-12-02 00:34 | 2026-12-02 20:47 | `reports/00-ergo-postrust-main.md` |
| 01 | 1 | `ses_dcabd5b28ffewLiwL2AKyoB1x7` | explore | Explore engine-core | 23 | 105 | 17110 | 2026-12-02 00:38 | 2026-12-02 03:34 | `reports/01-explore-engine-core.md` |
| 02 | 1 | `ses_dcabd5b27ffehtk7k6TT3J2I0q` | explore | Explore engine-persist | 44 | 143 | 17807 | 2026-12-02 00:38 | 2026-12-02 03:39 | `reports/02-explore-engine-persist.md` |
| 03 | 1 | `ses_dcabd5b23ffeHJ8rR9TF38Po72` | explore | Explore engine-renderer | 27 | 93 | 20688 | 2026-12-02 00:38 | 2026-12-02 03:42 | `reports/03-explore-engine-renderer.md` |
| 04 | 1 | `ses_dcabd5b23ffdRZVyabXA7LmdI0` | explore | Explore shell animation | 32 | 73 | 15618 | 2026-12-02 00:38 | 2026-12-02 03:25 | `reports/04-explore-shell-animation.md` |
| 05 | 1 | `ses_dcabd5b22ffeYLRTMKlIqIO3Zc` | explore | Explore engine-slice | 45 | 140 | 20271 | 2026-12-02 00:38 | 2026-12-02 03:41 | `reports/05-explore-engine-slice.md` |
| 06 | 1 | `ses_dc7e2160cffekyV1D49GOQxuZD` | explore | Inventory cleanup debt | 78 | 425 | 42409 | 2026-12-02 13:56 | 2026-12-02 17:31 | `reports/06-inventory-cleanup-debt.md` |
| 07 | 1 | `ses_dc7e2160cffducbRNMsu7HXOJU` | optimizer | Define optimization strategy | 29 | 120 | 23100 | 2026-12-02 13:56 | 2026-12-02 15:39 | `reports/07-define-optimization-strategy.md` |
| 08 | 1 | `ses_dc757a518ffeMevGSaigSgskfo` | explore | Inventory cleanup candidates | 52 | 205 | 49390 | 2026-12-02 16:28 | 2026-12-02 20:14 | `reports/08-inventory-cleanup-candidates.md` |
| 09 | 1 | `ses_dc757a518ffdVijA3Qggrm32Ww` | researcher | Verify audit claims | 83 | 313 | 26774 | 2026-12-02 16:28 | 2026-12-02 19:15 | `reports/09-verify-audit-claims.md` |
| 10 | 1 | `ses_dc757a515ffebXEVnCRiXgfMJe` | optimizer | Design baseline program | 33 | 88 | 14315 | 2026-12-02 16:28 | 2026-12-02 17:56 | `reports/10-design-baseline-program.md` |

## Layout

- `COMPILATION.md` - the consolidated record: Part 0 provenance and reading rules, Part 1 the main chat's arc + its full narrative verbatim, Parts 2-3 all ten subagent final reports verbatim (task + report, with provenance), Part 4 the compiler's synthesis (what the delivered doc kept/dropped, corroboration matrix, the W-portfolio collision, owner-ruling pointers)
- `reports/NN-*.md` - per session: task prompt + every assistant text part + compact tool log
- `reports/00a-main-user-prompts.md` - the three full steering prompts
- `raw/NN-*.jsonl` - full fidelity: every message, part, tool call payload, reasoning trace
- `parts/` - assembly inputs: the verbatim core and main narrative as mechanically extracted; diffable against `COMPILATION.md` to prove no synthesis bleed into the verbatim parts
- `tools/extract_ergo.py` - the snapshot extractor (copies the live store read-only, then reads the copy; never writes the live DB)

## Two forms of this archive

- **Canonical (this folder, local machine):** byte-original, exactly as extracted; nothing substituted.
- **Published (`docs/ergo-archive/` on branch `docs/dec2audit`):** identical to this copy except for the sanitization documented below. No other bytes differ.

**Sanitization spec (published copy only).** Before publishing to the public repository, every local home-directory path prefix was replaced by `~` in all four byte forms it occurs in — plain `C:\Users\<owner>`, JSON-escaped (two backslashes per separator), forward-slash, and double-JSON-escaped — 10,640 substitutions across 22 files; plus two occurrences of a mistyped home path (`C:\<owner>\...`, missing the `Users` segment) in subagent 06's transcript, replaced the same way; plus `tools/extract_ergo.py` resolving its `TMP`/`ARCH` paths via `os.path.expanduser` instead of hardcoded home paths so the published extractor stays runnable anywhere. The canonical copy retains the originals. The substitution is a pure prefix replacement, fully specified here, so the two forms stay mutually reconcilable.

Kept in both forms, deliberately: the owner's public commit identity (`William Poston <willpatpost@gmail.com>`, already public on every commit in this repository) inside quoted `git reflog`/`git log` output; the public GitHub handle in repository URLs and merge subjects; and the pre-rename document-name mentions preserved as quoted history (see `COMPILATION.md` Part 0 for the rename record).
