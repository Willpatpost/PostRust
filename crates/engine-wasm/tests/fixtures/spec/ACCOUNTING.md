# The spec-corpus accounting — every fixture, every command

**Status:** the measured accounting of record for the vendored
WebAssembly 1.0 suite (73 fixtures, 19,270 commands — PROVENANCE.md
for the sources). The runner (`tests/spec_mvp.rs`) enforces this
table's twin manifest on every run: any drift in any count fails the
suite, so neither coverage nor refusals can silently change.

**The law (DIALECT.md §6):** every command is PASSED, DELIBERATELY
UNSUPPORTED, or UNRESOLVED. The measured state: **18,838 passed
(97.8%), 430 deliberately unsupported (2.2%), 2 accounted conversion
divergences, 0 unresolved.**

## The unsupported classes (all deliberate, DIALECT.md §2)

1. **`module_type: "text"` — 430 commands**: the text-format
   malformed batteries (`token`, `comments`, `names`, `align`'s text
   arms, `imports`' "import after *" class, ...). The product dialect
   is BINARY-ONLY; a `wat` parser is not product surface. The
   `.wast` sources carry these cases in full for review.
2. **`trunc_sat` / typed-select / reftypes modules — 2 commands**
   (`conversions`, `select`): the module command refuses typed
   (UnsupportedProposal) and the dependent assert_returns cascade.
3. **The accounted conversion divergences — 2 commands** (`if`
   lines 564, 576): wabt 1.0.12 ELIDES an empty `(else)` clause, so
   the compiled binary is valid where the source-level module is
   not ("type mismatch" per the 1.0 reference). The engine is
   correct about the binary it was given; the divergence is
   recorded here, not worked around.

## The measured table

| fixture | total | passed | text | cascade | unresolved |
|---|---|---|---|---|---|
| address | 243 | 242 | 1 | 0 | 0 |
| align | 156 | 110 | 46 | 0 | 0 |
| binary | 82 | 82 | 0 | 0 | 0 |
| binary-leb128 | 81 | 81 | 0 | 0 | 0 |
| block | 171 | 169 | 2 | 0 | 0 |
| br | 84 | 84 | 0 | 0 | 0 |
| br_if | 118 | 118 | 0 | 0 | 0 |
| br_table | 168 | 168 | 0 | 0 | 0 |
| break-drop | 4 | 4 | 0 | 0 | 0 |
| call | 82 | 82 | 0 | 0 | 0 |
| call_indirect | 152 | 141 | 11 | 0 | 0 |
| comments | 4 | 4 | 0 | 0 | 0 |
| const | 668 | 638 | 30 | 0 | 0 |
| conversions | 435 | 435 | 0 | 0 | 0 |
| custom | 10 | 10 | 0 | 0 | 0 |
| data | 45 | 45 | 0 | 0 | 0 |
| elem | 55 | 55 | 0 | 0 | 0 |
| endianness | 69 | 69 | 0 | 0 | 0 |
| exports | 82 | 82 | 0 | 0 | 0 |
| f32 | 2512 | 2512 | 0 | 0 | 0 |
| f32_bitwise | 364 | 364 | 0 | 0 | 0 |
| f32_cmp | 2407 | 2407 | 0 | 0 | 0 |
| f64 | 2512 | 2512 | 0 | 0 | 0 |
| f64_bitwise | 364 | 364 | 0 | 0 | 0 |
| f64_cmp | 2407 | 2407 | 0 | 0 | 0 |
| fac | 7 | 7 | 0 | 0 | 0 |
| float_exprs | 900 | 900 | 0 | 0 | 0 |
| float_literals | 161 | 85 | 76 | 0 | 0 |
| float_memory | 90 | 90 | 0 | 0 | 0 |
| float_misc | 441 | 441 | 0 | 0 | 0 |
| forward | 5 | 5 | 0 | 0 | 0 |
| func | 123 | 107 | 16 | 0 | 0 |
| func_ptrs | 36 | 36 | 0 | 0 | 0 |
| globals | 78 | 78 | 0 | 0 | 0 |
| i32 | 443 | 443 | 0 | 0 | 0 |
| i64 | 389 | 389 | 0 | 0 | 0 |
| if | 151 | 139 | 10 | 2 | 0 |
| imports | 149 | 133 | 16 | 0 | 0 |
| inline-module | 1 | 1 | 0 | 0 | 0 |
| int_exprs | 108 | 108 | 0 | 0 | 0 |
| int_literals | 51 | 31 | 20 | 0 | 0 |
| labels | 29 | 29 | 0 | 0 | 0 |
| left-to-right | 96 | 96 | 0 | 0 | 0 |
| linking | 118 | 118 | 0 | 0 | 0 |
| load | 97 | 84 | 13 | 0 | 0 |
| local_get | 36 | 36 | 0 | 0 | 0 |
| local_set | 53 | 53 | 0 | 0 | 0 |
| local_tee | 97 | 97 | 0 | 0 | 0 |
| loop | 81 | 79 | 2 | 0 | 0 |
| memory | 71 | 71 | 0 | 0 | 0 |
| memory_grow | 94 | 94 | 0 | 0 | 0 |
| memory_redundancy | 8 | 8 | 0 | 0 | 0 |
| memory_size | 42 | 42 | 0 | 0 | 0 |
| memory_trap | 173 | 173 | 0 | 0 | 0 |
| names | 483 | 483 | 0 | 0 | 0 |
| nop | 88 | 88 | 0 | 0 | 0 |
| return | 84 | 84 | 0 | 0 | 0 |
| select | 111 | 111 | 0 | 0 | 0 |
| skip-stack-guard-page | 11 | 11 | 0 | 0 | 0 |
| stack | 5 | 5 | 0 | 0 | 0 |
| start | 19 | 19 | 0 | 0 | 0 |
| store | 68 | 61 | 7 | 0 | 0 |
| switch | 28 | 28 | 0 | 0 | 0 |
| token | 2 | 0 | 2 | 0 | 0 |
| traps | 36 | 36 | 0 | 0 | 0 |
| type | 5 | 3 | 2 | 0 | 0 |
| unreachable | 62 | 62 | 0 | 0 | 0 |
| unreached-invalid | 111 | 111 | 0 | 0 | 0 |
| unwind | 50 | 50 | 0 | 0 | 0 |
| utf8-custom-section-id | 176 | 176 | 0 | 0 | 0 |
| utf8-import-field | 176 | 176 | 0 | 0 | 0 |
| utf8-import-module | 176 | 176 | 0 | 0 | 0 |
| utf8-invalid-encoding | 176 | 0 | 176 | 0 | 0 |

## How the runner counts

Per command: `module`/`register`/`action`/`assert_*` outcomes are
counted when they occur; a module refused for an unsupported proposal
sets a cascading marker — the commands depending on that instance
cascade as unsupported (never silently skipped, never failed). The
equation `passed + text + cascade + unresolved == total` is asserted
per fixture, and the pinned manifest is compared per fixture per
column.
