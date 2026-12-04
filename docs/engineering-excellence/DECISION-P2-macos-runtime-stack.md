# DECISION-P2 — the macOS runtime stack: bundle + self-configure (a1)

Status: **RATIFIED 2026-12-03 — a1 SELECTED.** The owner directive
`OWNER-DIRECTIVE-2026-12-03-PP1L-HOLD-PP2M-RATIFY.md` (sha256
`3a8249851b4bca0ae3c1614fc7b6566f4090b41b672b758ecca39f85aadffa5a`)
ruled all six §10 points as drafted (precedence, the fail-closed
policy and its message drafts, the bundled names, the clean-Mac
form, the count shape as prediction). Drafted 2026-12-02 by lane
pp2m, branch `ee/pp2m-mac-stack`, base `7c8c9d8` (the pp1l tip =
`5c9d9d9` + the two held P1-linux docs commits), under the
platform-parity engagement (OWNER-DIRECTIVE-2026-12-02-platform-parity.md
§3, the companion plan's P2 stage); implemented post-ratification
by the pp2c lane on the same branch.

**The gating evidence record:** the CONSOLIDATED P0-mac record
(`OWNER-DIRECTIVE-2026-12-01-night-P0MAC-CONSOLIDATED.md` in the
campaign logs, sha256
`0a9e788a525dc579f75f11f4f025690640391a75184cd2eb000dccff932de079`)
— which SUPERSEDES the earlier `P0-MAC-GUI-ADDENDUM-2026-12-02.md`
filing (do not diff-and-merge; the consolidated record is the
authority). Every macOS fact below is that record's measurement, at
tree `main` @ `5c9d9d9b79888f781086312e381df0a2813d94ce`, executed
on the MacBook (Apple M1, macOS 26), machine-witnessed.

## 1. The question

Does the macOS alpha carry its own Vulkan stack, or require an
install? A clean Mac has NO in-box loader — the fundamental
difference from Windows/Linux, where a machine with a Vulkan driver
carries the loader in the platform's default search. The release
exe is self-contained on every platform (measured: `otool -L` =
Apple in-box frameworks + libSystem/libiconv/libobjc ONLY — SDL
static, SQLite bundled, the Vulkan loader dlopen'd at runtime), so
the loader + an ICD is the ONE external runtime need the macOS
directory has to answer.

## 2. The gating evidence (the consolidated record's measurements)

- **THE BLOCKER (measured):** macOS 26 does NOT search
  `/usr/local/lib` — the loader at `/usr/local/lib` is found ONLY
  via `DYLD_FALLBACK_LIBRARY_PATH=/usr/local/lib`, which every GUI
  leg of the battery needed. A double-clicked portable alpha cannot
  rely on an env var. **This is the P2 blocker for double-click
  distribution.**
- The loader-absent launch already refuses cleanly typed:
  `no Vulkan loader available` + the dlopen trace (the existing
  `RendererError::NoLoader` family) — the refusal arm exists and is
  graceful; what is missing is discovery of a bundled stack.
- Default driver proven **MoltenVK** (patch `357`) by differential
  run against the second Metal-backed ICD (KosmicKrisp/Mesa, loader
  `1.4.363`); the engine runs on BOTH, `--corner --validation on`
  601 frames **validation 0/0 on both**.
- `VK_EXT_metal_surface` present — the engine's only
  surface-extension need.
- GUI walkthrough-class parity with Windows ACHIEVED at `5c9d9d9`
  modulo the loader env var (packaging, not an engine defect): B0
  hub, B1 the full authoring loop (import/drag/save, undo-redo
  0-byte identities, numeric edit, play/WASD/pause/step/stop,
  quit-relaunch-reopen, undo-after-reopen machine-proven), B2 window
  gymnastics (0-byte resize/minimize identities, focus-loss mid-drag
  cancel), B3 the fail-closed refusal battery — zero console output,
  zero crashes across ~46 states.
- Cosmetic quirk: MoltenVK's version string reads "Vulkan 1.1.357"
  (the patch field) — no action.

## 3. The option space (the companion plan's P2 stage, verbatim)

- **(a1) Bundle + self-configure:** ship `libvulkan.dylib` + the
  MoltenVK dylib + the ICD json beside the exe; the app sets
  `VK_ICD_FILENAMES` to the bundled ICD when present, before loader
  construction; fail-closed typed refusal when neither a bundled nor
  a system stack exists. A small, deliberate code change — red-first
  witnesses (the bundled-present/bundled-absent/corrupt-ICD
  refusals); a DECISION doc, owner-ratified. The standard
  portable-app pattern.
- **(a2) Bundle + a launcher:** a `.command` script exporting the
  env vars — no code change, but double-click opens a Terminal
  window (UX wart, and the close-kills-app class returns).
- **(b) Require an SDK install:** docs-only; the heaviest ask of
  testers; the honest fallback if (a1) proves unsound on the
  evidence.
- **(c) rpath/install_name patching of the shipped loader:**
  post-build binary mutation — fragile, off house style; expected
  REJECTED, recorded as considered.

## 4. The evidence per option

- **(a1):** fits every measured fact — no dylib needs to touch a
  system path (the blocker is only DISCOVERY, and loading by
  explicit path answers it); the engine already runs on MoltenVK
  with validation 0/0 (the exact driver the bundle would ship); the
  loader-absent refusal already exists typed (the fail-closed arm
  is an extension, not a new surface); licensing is clear
  (Apache-2.0, §8 below). Cost: a small renderer code change with
  witnesses, plus an owner-side assembly step in the recipe.
- **(a2):** ALSO answers the blocker (the launcher exports
  `DYLD_FALLBACK_LIBRARY_PATH` before the exe starts, which dyld
  honors at launch), with zero code change — but the Terminal
  window on every double-click, the close-kills-app class returning
  through that Terminal, and a two-file front door (script + exe)
  that the walkthrough's "double-click the alpha" bar does not
  meet. Rejected on UX + parity grounds, not feasibility.
- **(b):** the heaviest ask of testers (an SDK install for a
  portable alpha contradicts §1e's self-contained-directory law in
  spirit), and on macOS 26 the SDK's own `/usr/local/lib` install
  is STILL not on the default search — the env var would be needed
  anyway, making (b) strictly worse than the launcher form. The
  honest fallback only if (a1) proves unsound in verification.
- **(c):** post-build binary mutation of the shipped loader —
  fragile across loader versions, off house style (we do not patch
  artifacts we did not build), and unnecessary given (a1)'s
  explicit-path loading. **Expected REJECTED; recorded as
  considered.**

## 5. The selected option (a1) + its trades — RATIFIED

**RATIFIED: the a1 selection itself** (vs a2/b/c above). The
consolidated record's §4-1 finding states the expectation ("P2 must
bundle/self-configure"); this doc drafted the shape; the owner
directive of 2026-12-03 selected a1.

The trades a1 accepts, recorded:

1. **A renderer code change** (the self-configure + the loading
   arms + the witnesses) where a2 would need none — bought back by
   the front door staying "double-click the exe" on every platform.
2. **An owner-side assembly step** in the macOS recipe (copying the
   two Apache-2.0 dylibs + writing the manifest — §7 below), where
   Windows ships one vcruntime copy and Linux none. The repo ships
   CODE + RECIPE only: never a committed dylib, never a Cargo
   dependency (bundling is packaging per §1e; the
   dependency pillar is untouched), never a build.rs fetch.
3. **A fail-closed posture on broken bundles** (§6.4): a partial or
   corrupt bundle refuses typed instead of silently falling back to
   the system loader — surfaces packaging errors at construction
   with named files, at the cost of refusing on a machine where a
   system loader WOULD have worked. The alternative (silent
   fallback) hides exactly the defect the distributed alpha must
   never ship with.
4. **The `VK_ICD_FILENAMES` precedence choice** (§6.3): an explicit
   user value wins over the bundled manifest — the developer
   override (the owner's own differential-driver testing on the
   MacBook is this workflow); the distributed alpha has no user env,
   so the bundle applies where it must.

## 6. The a1 implementation shape (ratified; implemented by pp2c)

Everything in this section is the documented design, now
implemented: the module is declared, the context seam is one call,
and the decision cores the starting material stubbed are filled
(§9). The §6.4 message drafts are implemented AS DRAFTED (their
exact wording rides the composed PR for review before merge).

### 6.1 The loading seam (verified against the source at `7c8c9d8`)

The loader is opened at exactly TWO places, both in
`crates/engine-renderer/src/vulkan/context.rs::VulkanContext::new`
(grep over every crate at this tree: these are the only
`Entry::load` / `SDL_Vulkan_LoadLibrary` sites):

- **:350** — `unsafe { Entry::load() }`, mapped to
  `RendererError::NoLoader(format!("{error}"))`;
- **:366** — `unsafe { sdl3::sys::vulkan::SDL_Vulkan_LoadLibrary(core::ptr::null()) }`,
  mapped to `RendererError::Surface("SDL could not open the Vulkan
  loader")`, with the load-bearing ordering comment (SDL must hold
  the loader open BEFORE the window's `vulkan_instance_extensions`
  query — its offscreen driver only advertises
  `VK_EXT_headless_surface` when its own enumeration can see it).

The self-configure must run BEFORE BOTH. The design moves the two
opens into one new module — `engine-renderer/src/vulkan/loader_stack.rs`
("the Vulkan runtime loader stack": detection, self-configuration,
refusals, and the opening of both entry points — one concern per
module, AGENTS.md priority 2) — leaving the context seam as ONE
call (`loader_stack::open()?`) that returns the live ash `Entry`,
with SDL's handle opened inside per the same ordering contract.

### 6.2 The loader-by-path mechanism (the measured blocker answered)

Investigated at the pinned dependency versions (ash `0.38.0+1.3.281`,
sdl3-sys `0.7.2+SDL-3.4.18`; registry sources read directly):

- **dlopen BY NAME cannot find the bundle** — ash's `Entry::load()`
  on macOS opens `"libvulkan.dylib"` by name, and no platform's
  by-name search includes the executable's own directory; macOS 26
  additionally does not search `/usr/local/lib` (the measured
  blocker). REJECTED as the bundled mechanism.
- **In-process `DYLD_FALLBACK_LIBRARY_PATH` is inert** — dyld reads
  the `DYLD_*` variables at process LAUNCH; setting them via
  `std::env::set_var` after start does not affect dlopen's search.
  (This is why every battery leg needed the env var AT launch.)
  REJECTED.
- **The launcher route is option (a2)** — rejected at the option
  level (§4), not the mechanism level.
- **CHOSEN: explicit-path loading at BOTH entry points + the ICD
  env var.** ash `0.38` exposes `Entry::load_from(path)` (loads the
  Vulkan library from an explicit path — the same unsafe contract
  as `load()`), and `SDL_Vulkan_LoadLibrary` takes a non-null
  path argument. Both open the SAME absolute path (the bundled
  `libvulkan.1.dylib` beside the exe), so dlopen returns the same
  handle for both — ONE loaded loader library serves ash's function
  table and SDL's `vkGetInstanceProcAddr`; this satisfies by
  construction SDL's documented non-null-path contract ("retrieve
  the functions through SDL unless you can guarantee path points to
  the same loader library the application linked to"). The driver
  itself needs no mechanism: `VK_ICD_FILENAMES` points the loader at
  the bundled manifest (the loader's documented ICD override, read
  at instance construction), and the loader resolves the manifest's
  RELATIVE `library_path` against the manifest's own directory — so
  `"./libMoltenVK.dylib"` beside the manifest needs no path
  trickery and the directory stays relocatable.

### 6.3 The self-configuration + the recorded precedence

At renderer construction (before either open): scan the
executable's own directory (`current_exe().parent()`) for the three
bundled names; when the layout is complete and no user
`VK_ICD_FILENAMES` is set, write the bundled manifest's absolute
path into `VK_ICD_FILENAMES` (`std::env::set_var` — unsafe in
edition 2024; the SAFETY argument: the write is once, on the
application's main thread, at renderer construction — after SDL's
initialization reads (at `SDL_Init`, calling thread) and before the
hub opens any project (the persistence workers spawn at project
open, after `run_hub` constructs the renderer); no engine code
reads the process environment from a background thread).

**RATIFIED: the precedence.** An EXPLICIT user
`VK_ICD_FILENAMES` wins over the bundled manifest (the environment
is left untouched; the loader still opens from the bundle — the
search blocker is orthogonal to driver selection). Rationale: the
owner's differential-driver testing (MoltenVK against the second
ICD) is exactly this workflow and must keep working on a bundled
build; a distributed alpha has no user env, so the bundle applies
precisely where it must. A set-but-empty value is an explicit user
choice and also wins. The alternative (bundled always wins) was
considered and rejected: it would break developer override on
distributed builds for no self-containment gain.

### 6.4 The fail-closed typed refusals (draft messages)

All through the EXISTING typed family — `RendererError::NoLoader`
(payload-carrying, distinguishable, `Display`: `no Vulkan loader
available — is a Vulkan runtime installed? ({payload})`) — no new
enum arm; three payload classes:

- **No stack** (bundle absent + the by-name system load failed; the
  exact composition `open` executes on the system arm):
  `no system Vulkan loader ({ash failure}) and no bundled stack
  beside the executable — restore the alpha's bundled Vulkan files
  (libvulkan.1.dylib, libMoltenVK.dylib, MoltenVK_icd.json) or
  install a Vulkan runtime (MoltenVK or the Vulkan SDK)`.
- **Partial bundle**: `the bundled Vulkan stack beside the
  executable is incomplete — {missing names} missing; restore the
  alpha's original files`.
- **Corrupt manifest**: `the bundled Vulkan ICD manifest {path} is
  corrupt ({problem}); restore the alpha's original files` — where
  `{problem}` is one of: unreadable / not UTF-8 / past the 8 KiB
  read bound / no `library_path` member / empty `library_path` /
  `library_path` resolving to no file beside the manifest.
- **Bundled loader open failure**: `the bundled Vulkan loader
  {path} could not be opened ({error}); restore the alpha's
  original files` (fail-closed: no silent system fallback once the
  bundle is chosen).
- **Off-macOS: byte-identical to today** — `NoLoader` carrying the
  raw ash failure, unchanged (witnessed).

**RATIFIED: the fail-closed partial/corrupt policy** (refuse,
never silently fall back — §5.3) **and the message drafts above**
(the family and mechanism are ratified; the exact wording rides the
code-lane PR for review before merge).

The manifest pre-flight is a BOUNDED member scan, not a JSON
parser (the dependency pillar): read at most 8 KiB, extract the
`library_path` string member, refuse if absent/empty/dangling. The
loader itself remains the authority on full manifest validity; the
pre-flight catches exactly the corruption classes that would
otherwise surface as a confusing no-device refusal after a silent
zero-ICD instance creation.

### 6.5 The cfg structure (macOS activation + the Linux-testable logic layer)

- **The activation gate is ONE cfg'd constant** —
  `BUNDLED_STACK_ACTIVATION: bool`, `true` only on
  `cfg(target_os = "macos")`. Everything downstream reads it as a
  plain `bool`: the decision core takes it as a PARAMETER
  (`plan(scan, user_icd, activation)`), so the whole logic layer is
  platform-independent and Linux-testable. Why the gate exists at
  all: a clean Linux/Windows machine with a Vulkan driver has the
  system loader in the default search — macOS uniquely lacks an
  in-box one, and the bundled shape is a macOS-only packaging
  concern (the directive's standing rule: bundling is packaging per
  §1e).
- **The dylib arms compile on EVERY platform** (ash's
  `load_from`, SDL's path-taking call, the `set_var`) — gated at
  runtime by the constant, not `#[cfg]`-hidden. Reason recorded:
  the SHELL-15 lesson (cfg-hidden warning classes land unreviewed);
  compiling the arms everywhere means the Linux clippy gate reviews
  them, and the gate pair is pinned by twin witnesses (one runs per
  platform — count-uniform across CI legs).
- **The pod cannot execute macOS code** — stated honestly: the
  logic witnesses run on Linux against a temp fake bundled layout
  with injected env values; the platform-real arms (actually
  dlopen'ing the bundled dylibs) are owner-MacBook verification legs
  (§6.7). No CI runner carries a Vulkan loader to bundle (the
  macos-15 runner has none, documented in the workflow), so no
  cfg'd CI witness can load real dylibs either.

### 6.6 The red-first witness shapes (the post-ratification battery)

All logic-layer, Linux-runnable (a temp fake bundled layout; the
"dylibs" are content-free placeholders the logic only stats):

1. `bundled_present_selects_the_bundled_icd` — the recipe's three
   files + the recipe's manifest shape → the plan opens the bundled
   loader by explicit path and applies the bundled manifest.
2. `an_explicit_user_icd_environment_wins_over_the_bundled_stack` —
   the precedence witness (no env write when the user value is set).
3. `bundled_absent_without_a_system_stack_refuses_typed_with_the_corrective_hint`
   — the plan keeps the system path; the load failure composes into
   the typed `NoLoader` refusal with the hint (both remedies, the
   three file names, the family `Display` prefix intact).
4. `a_partial_bundled_layout_refuses_typed_naming_the_missing_file`
   — fail-closed on a half-shipped bundle.
5. `a_corrupt_bundled_icd_manifest_refuses_typed` — garbage
   manifest.
6. `an_icd_manifest_with_an_empty_library_path_refuses`.
7. `an_icd_manifest_pointing_at_a_missing_library_refuses` — the
   dangling-target check that pins the recipe's manifest-relative
   `library_path` contract.
8. `an_oversized_icd_manifest_refuses` — the bounded pre-flight.
9. `the_bundled_activation_never_fires_off_macos` — a COMPLETE
   layout with the gate closed still plans the system loader (the
   unchanged Linux/Windows contract).
10. `the_system_refusal_off_macos_keeps_the_family_message_exact` —
    byte-identical to the pre-P2 refusal off macOS.
11. The cfg-gate twin pair (the macOS witness asserts the gate
    constant is true; the not-macOS twin asserts false) — one runs
    per platform, holding the count uniform.

RED-first discipline: the three logic cores stubbed to pre-change
behavior (scan always Absent / plan always System / refusal
passthrough) make every new-behavior witness fail for its own
reason — the baseline the starting-material file on this branch
already carries (§9).

**Count-shape prediction (post-ratification measurement material —
predicted BEFORE any measurement, shard-enumerated per the AUDIT-5
lesson):** +11 per renderer-test leg (the 10 platform-independent
witnesses + 1 cfg twin per platform; NO new test binary, so result
lines unmoved) — the tests-shard renderer leg `398 → 409` passed /
0 ignored / 9 result lines on ALL THREE OS legs (ubuntu, windows,
macos-15) and the isolated renderer-release battery `398 → 409` /
9 on ubuntu+windows; heavy g1/g2/g3, the macos-arm64 job, the E10
headless composition (engine-renderer is excluded from its graph
by the gate's own grep — the headless lib stays 134), and the
fingerprint/save/sim pins all UNMOVED (no engine-core/engine-slice
source touched). The workflow-verbatim measurement commands and the
pin companion are the SEAT's, never the lane's.

### 6.7 The self-containment acceptance bar — OWNER RULES THE WHEN

**The bar:** a Mac WITHOUT the Vulkan SDK opens the bundled alpha
and the hub appears. **RATIFIED: the when + the form** — a FRESH
TEST USER ACCOUNT on the MacBook (a genuinely separate machine, if
conveniently available, repeats the leg before the final distribute
ruling — not required for the ratification); **never breaking the
owner's own environment to fake a clean machine** (the owner's
`/usr/local/lib` stack stays untouched; a fresh user account has no
`DYLD_*` env and no SDK — the honest clean-Mac analog).

The verification legs (owner-MacBook, post-ratification):

1. **The positive leg:** assemble the bundle per §7; on the clean
   Mac/user, double-click (or `./engine-slice` from Finder) → the
   hub window appears — through the bundled loader + MoltenVK, zero
   env vars.
2. **The negative legs:** remove the three bundled files → the
   typed no-stack refusal with the hint; corrupt the manifest → the
   typed packaging refusal; verify the app never silently degrades.
3. **The developer-override leg:** `VK_ICD_FILENAMES` set to a
   custom manifest → the custom driver wins (the precedence proof).
4. **The determinism legs:** `--fingerprint-selftest` = the
   platform-uniform pins through the bundled stack
   (`engine=6504123a47cab66f` / `state=937bd3b6f56f07e0` — already
   proven byte-exact on this hardware at `5c9d9d9`; the loader path
   cannot move them, and the post-ratification lane re-proves it).

## 7. The packaging recipe (owner-side assembly — the repo ships code + recipe only)

The macOS copy list (SIX entries — the Windows four minus the CRT
piece, plus the three Vulkan files; the layout contract the
detection scans for):

```text
PostRustAlpha/
  engine-slice            the release editor (no suffix)
  README.txt              the first-run guide (copied from sample/FIRST-RUN.txt)
  crate-mesh.glb          the walkthrough's import mesh (copied from sample/)
  libvulkan.1.dylib       the Vulkan loader (Vulkan-Loader project, Apache-2.0)
  libMoltenVK.dylib       the MoltenVK ICD runtime (Apache-2.0)
  MoltenVK_icd.json       the ICD manifest (WRITTEN by this recipe)
```

- **Sources:** the build machine's installed stack — the owner's
  MacBook carries both measured (`/usr/local/lib` loader 1.4.363 +
  MoltenVK); the Vulkan SDK or `brew molten-vk` install provides
  the same files. The two dylibs are COPIED, never patched (option
  (c) rejected); the manifest is WRITTEN by the recipe (the SDK's
  own manifest uses installation-relative paths that do not survive
  copying — the recipe's manifest is the same shape with
  `"library_path": "./libMoltenVK.dylib"`, keeping the directory
  relocatable).
- **The manifest content** (the exact shape the detection's member
  scan reads):

  ```json
  {
      "file_format_version" : "1.0.0",
      "ICD" : {
          "library_path" : "./libMoltenVK.dylib",
          "api_version" : "1.2.357"
      }
  }
  ```

- **Pre-assembly verification (owner-side):** `otool -L` both
  dylibs — expect Apple in-box frameworks + libSystem only (no
  transitive bundling needed; the consolidated record's own `otool`
  evidence class); check the dylibs' license notices at copy time
  (§8).
- **Quarantine note (recorded for the pp1m docs lane):** an
  unsigned dylib beside an unsigned exe inherits the same
  Gatekeeper quarantine handling as the exe itself (right-click
  open or `xattr -d com.apple.quarantine` on the directory — one
  command covers every entry); a quarantine-blocked dlopen lands
  in the typed bundled-loader-open refusal, never a silent
  failure. Codesigning stays deferred to the installer stage per
  FUTURE-APP.
- **P1-mac sequences AFTER the ruling** (the consolidated directive
  §6.3): the ALPHA-PORTABLE macOS section + the FIRST-RUN.txt
  macOS stub resolution are the pp1m lane's, shaped by this ruling.

## 8. Licensing (the vcruntime-note pattern)

`libvulkan.1.dylib` (the Vulkan-Loader project) and
`libMoltenVK.dylib` (MoltenVK) are **Apache-2.0** — redistributable.
Recorded beside the vcruntime note's pattern in ALPHA-PORTABLE (the
Windows section's precedent: the one non-tree-origin file class
the directory ships — here TWO dylibs; the manifest is
recipe-authored content, not a redistributed file). The MIT OR
Apache-2.0 tree (`LICENSE-MIT` / `LICENSE-APACHE`) is unaffected;
no Cargo dependency is added (the dependency pillar untouched);
nothing is committed to the repo (packaging per §1e). The standing
rule this records: "shipping loader/MoltenVK dylibs beside the exe
is PACKAGING, not a registry dep" (the platform-parity directive
§7).

## 9. The implementation (landed on the lane branch)

`crates/engine-renderer/src/vulkan/loader_stack.rs` is declared in
`vulkan.rs` and compiled into the renderer; the context seam is the
single call `super::loader_stack::open()?` (§6.1). The three
logic cores the starting material stubbed are filled (the bounded
layout scan + manifest member pre-flight, the pure `plan` decision
with the recorded precedence and the fail-closed refusals, the
activation-aware no-stack refusal), and the `open` / SDL-open /
env-apply arms (§6.2/§6.3) load the bundled loader by explicit path
at both entry points. The §6.6 witness battery (12 test functions:
the 10 platform-independent logic witnesses + the cfg-gate twin
pair, one of which runs per platform) measured RED against the
stubs (8 failed / 3 passed — the three unchanged-behavior pins) and
GREEN after the fill (11 passed on Linux, 316 pre-existing lib
tests filtered). The full gate set + the count companion + the
off-macOS byte-identity witnesses are the pp2c lane's evidence
(`reports/pp2c-<sha>.md` in the campaign logs); the
platform-real macOS arms are the owner-MacBook legs (§6.7), since
the pod cannot execute macOS code.

## 10. The ratification points — RULED 2026-12-03 (all as drafted)

1. **The a1 selection** (vs a2/b/c — §3/§4/§5).
2. **The `VK_ICD_FILENAMES` precedence**: explicit user env wins
   over the bundled manifest (§6.3).
3. **The fail-closed partial/corrupt policy** and the refusal
   message drafts (§6.4).
4. **The bundled file names** (`libvulkan.1.dylib` /
   `libMoltenVK.dylib` / `MoltenVK_icd.json` — the canonical SDK
   names; §7).
5. **The clean-Mac verification leg's when + form** (second machine
   vs fresh test user account — §6.7).
6. Implicit: the count-shape acceptance (§6.6) and the P1-mac
   sequencing already ruled (§7's closing note).

Nothing here blocks the queue: the draft IS the deliverable; the
code stays unlanded; P0-linux / P1-linux / P3 research continue
unchanged (the consolidated directive §6.4); the Windows gate stays
owner-side at the pinned `5c9d9d9`, untouched.
