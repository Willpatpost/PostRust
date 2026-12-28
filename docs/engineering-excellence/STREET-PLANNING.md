# E5 — The 40 m street: the planning package + the generated one-shop fixture

**Status: PLANNING DELIVERED + THE GENERATED ONE-SHOP STREET-MODULE FIXTURE
LANDED (test-only, one lane); NOTHING PURCHASED, NO NEW CODEC, NO NEW
DEPENDENCY, NO HARDWARE COMMITMENT, NO FINAL BUDGET — the owner-adopted
handoff-21814363 item 6 ruling: planning + a generated one-shop fixture ONLY,
every enforcement and purchase decision owner-gated. The corner stays the
FROZEN reference scene; the street is a SECOND scene beside it.**

**B4 UPDATE (2026-12-19, the overnight directive's street lane): THE
FIVE-SHOP STREET DEMO IS DELIVERED** — `render_street_scene.rs` beside the
module fixture: the identical-content control (forty repeated entries vs
eight shared surface entries vs SEVEN shared cooked identities — all
byte-for-byte on 46 views), the varied art (five original generated
storefronts), the fixed traversal (reload/evict/return + the failed-reload
last-good law), and the separate measured reporting with a machine-readable
result — see §8. The byte-label correction this update carries: the
96,508 B one-shop figure below is the RAW packed base+chain payload, NOT
the cooked artifact form; the PRCOOK02 files for the same eight assets
measure 98,380 B of artifacts plus 2,433 B of manifests (§3.1, measured).

> **Current-status reconciliation — 2026-12-28:** PRCOOK02 is the experimental format (PRCOOK01 is historical), and #332 made `PerMaterialSamplers` the ordinary attach path. The B4 “explicit B only / no default flip” and PRCOOK01-ratification statements below are dated history. Later D6 street-product, residency, and product-integration records govern those newer surfaces; public format compatibility, continuous streaming, and hardware budgets remain separate gates.

- The charter: the handoff-21814363 ANALYSIS.md PART 2 E5 lane (the owner's
  item 6: "planning + a generated one-shop fixture ONLY; the corner frozen as
  the reference scene"; the 40 m production scene, purchases, codecs, final
  hardware and performance budgets stay owner-gated).
- The fixture (this lane's only code): `crates/engine-slice/tests/
  render_street_module.rs` at `f0bb1c1d` — the G01 one-shop pattern at street
  scale. Evidence: `~/.local/state/opencode/e5-evidence/` (the device log, the
  gates, the frozen-reference proofs).
- The rulings: `DECISIONS.md`'s E5-STREET-PLANNING entry.

## 1. The frozen corner (the reference scene — unchanged, proven)

The original corner scene stays the reference: this lane touches NO
production file, NO corner file, and NO legacy battery (a new test binary
only). The proof, re-run at the fixture's tree on this pod's lavapipe (the
logs retained at `e5-evidence/`):

| Battery | Command (exit 0) | Result |
| --- | --- | --- |
| The corner lighting oracle | `SDL_VIDEODRIVER=offscreen cargo test -p engine-slice --test render_corner -- --ignored --nocapture --test-threads=1` | **1 passed** — pixel oracle max RGB error 0/255, the warmed allocation census exact |
| The G01 mip fixture + one-shop | `… --test render_mip_levels -- --ignored --nocapture --test-threads=1` | **5 passed** — the one-shop's disk/residency figures byte-identical to the G01 record (48,156 B / 49,196 B) |
| The visual-orientation regression | `… --test render_orientation -- --ignored --nocapture --test-threads=1` | **1 passed** |

The street, when commissioned, is a SECOND scene; the corner's captures,
pins and batteries are the reference the street's qualification is compared
against.

## 2. The layout (the module — HYPOTHESES, calibrated by the fixture)

The plan's repeating unit is the **8 m street module** the fixture renders:
one shop lot facing its street half. The 40 m production street is FIVE such
modules side by side along the shop row (a hypothesis — the production
commission may vary lot widths, add endcaps and a far-side row; every such
change re-derives the budgets below before adoption).

```
z (m)   0        2.5       2.8                    9.0
        │ shop   │sidewalk │bevel│     road half      │
        │ front  │ (paving)│curb │   (asphalt+marking)│
        ▼ wall   ▼ y=0.12  ▼    ▼ y=0                ▼ module far end
```

- **The shop lot** (the G01 one-shop's own front, unchanged in shape): an
  8 m brick front wall 3 m tall; a 0.8 m sign band above it (y 3.2–4.0); an
  awning slanted out to z=1.2 over a 1 m door (z=0.02).
- **The street half**: a 2.5 m sidewalk plate at curb height (y=0.12); a
  0.3 m beveled curb edge down to the road plane; a 6.2 m road half to
  z=9.0; a painted 0.45 m centerline strip at z 5.8–6.25, lifted 2 cm off
  the road plane.
- **The pedestrian viewpoint** the fixture drives: eye height 1.82 m on the
  sidewalk (1.7 m over the road), the forty-frame sidewalk dolly panning
  past the shop front.
- **Deferred planning items (open, not designed)**: the far-side row; shop
  variety across lots (the fixture's one-shop is the CALIBRATION unit, not
  the art direction); ground/road accessories (street furniture, wiring);
  night lighting and weather roles (the engine's existing wet/post passes
  are candidates, unmeasured here).

## 3. The asset inventory (all GENERATED today — nothing purchased)

Every module surface maps ONE generated swatch at an ODD extent under the
`WorldMaterial` role — the G01 one-shop's own swatch class (the 2×2-checker
block mosaic over the two-band 16-color palette, the odd tail row/column
carrying a level-0-only signature). The bands are the plan's signage law:
**structure surfaces draw from the dark band, signage surfaces from the
bright band** — the pure battery pins the discrimination margin on the
actual bytes (measured: every lit interior signage texel stays more than
8/255 from every lit interior structure texel under the same lighting; the
measured minimum is far above the bound — see the fixture's
`the_street_bands_discriminate_signage_from_structure`).

| Surface | Extent | Band | Role | Levels (`1+ilog2(max)`) | RAW payload (base+chain) |
| --- | --- | --- | --- | --- | --- |
| Brick front | 97×33 | structure | WorldMaterial | 7 | 16,900 |
| Sign band | 65×9 | signage | WorldMaterial | 7 | 3,040 |
| Awning | 33×17 | structure | WorldMaterial | 6 | 2,928 |
| Door | 17×33 | structure | WorldMaterial | 6 | 2,928 |
| Sidewalk paving | 65×65 | structure | WorldMaterial | 7 | 22,360 |
| Curb bevel | 33×5 | structure | WorldMaterial | 6 | 848 |
| Road asphalt | 129×65 | structure | WorldMaterial | 8 | 44,464 |
| Centerline marking | 65×9 | signage | WorldMaterial | 7 | 3,040 |
| **Module total** | 8 assets | | | | **96,508 (RAW)** |

### 3.1 RAW payload vs the cooked file form (the label correction, measured)

The 96,508 B figure is the RAW payload — the packed base+chain blob the
offline cook design assembles BEFORE the PRCOOK02 envelope. The real
PRCOOK02 artifact files for the same eight assets measure **98,380 B**
(header + level table + payload), plus **2,433 B** of manifests with the
G01-swatch names (the manifest bytes are name-length dependent; the
street-scene battery's longer names measure 2,769 B). Both figures are
MEASURED on real files (`render_street_scene.rs`'s
`the_control_forms_cook_to_real_v2_files_and_share_identities_exactly`,
device-independent — file bytes, not device counters). The earlier drafts'
use of "cook artifact disk bytes" for the raw figure is corrected here;
the fixture's own print now labels it the raw payload.

The purchase path (acquired art for the production street) is OWNER-GATED
and is NOT required for the planning calibration: the cooked-artifact
figures below are properties of the extents and roles, not of the art —
swapping generated swatches for licensed art at the same extents keeps
every budget figure (the G01 §2 manifest law: licensing and source hashes
live OUTSIDE runtime data, in the source manifest only).

## 4. The LOD/mip budget (HYPOTHESES, calibrated by the fixture's measurements)

**The measured calibration point** (this pod's lavapipe — llvmpipe, LLVM
19.1.7, 256 bits, Vulkan 1.4.305, B8G8R8A8_UNORM; correctness-class evidence
only, NEVER owner-hardware performance and never a budget):

| Metric | Measured (the fixture, `f0bb1c1d`) |
| --- | --- |
| RAW payload (the packed base+chain blob, a real file) | **96,508 B** across 8 assets |
| PRCOOK02 artifact files (the real cooked form) | **98,380 B** + 2,433 B manifests (§3.1) |
| Chain payload (every level of every asset) | 96,508 B |
| Residency (the admission's CPU estimate) | **98,172 B** (96,508 + 1,536 mesh + 128 materials) |
| Attach census | texture_bytes 134,912 (device-aligned), samplers 3 (atlas + scene nearest + trilinear), staging pool 131,072 B (1 growth event — the module's batch exceeds the 64 KiB floor), upload submits 2, blocking wait ~210 µs |
| CPU frame ms p50/p99/max (the 40-frame sidewalk dolly) | 2.29 / 2.53 / 2.53 |
| GPU render ms p50/p95/p99/max (timestamped frames) | 1.56 / 1.72 / 9.40 / 9.40 (the first-frame pipeline warm-up is the outlier class on a software rasterizer) |
| Validation errors | 0 |

Command (exit 0, the log `e5-evidence/street-module-device-lavapipe.log`):
`SDL_VIDEODRIVER=offscreen cargo test -p engine-slice --test
render_street_module -- --ignored --nocapture --test-threads=1` on the
user-local lavapipe stack (Debian trixie `mesa-vulkan-drivers
25.0.7-2+deb13u1` + `libvulkan1`/`vulkan-validationlayers 1.4.309.0-1`,
extracted user-local — the pod has no system Vulkan; the stack is rebuilt
tooling, documented in the DECISIONS entry).

**The 40 m hypotheses the plan scales to** (5 modules; every figure a
HYPOTHESIS until measured on the owner's rig — the module is the
calibration point, NOT a budget):

| Figure | 5-module hypothesis | Derivation |
| --- | --- | --- |
| RAW payload | ≈ 482,540 B | 5 × 96,508 (shrinks if lots SHARE swatches — the identity dedup drops the marking's copy; grows with lot variety) |
| PRCOOK02 files | ≈ 491,900 B + manifests | 5 × 98,380 — MEASURED exactly by the B4 control (§8) |
| Residency (admission estimate) | ≈ 490,860 B | 5 × 98,172 |
| Staging pool at attach | 131,072 B (the same quantum) | the pool is shared per attach batch; 5 modules in ONE scene attach one batch |
| Sampler census | 3 | unchanged by lot count (the pooled samplers) |
| Texel densities | brick ≈ 48.5/m, road ≈ 32/m, paving ≈ 16/m | the fixture's authored UV repeats |

The earlier 256–1,536 MiB texture proposals and the 12 ms GPU / 10 ms CPU
p99 targets from the pre-G01 street drafts remain HYPOTHESES of the same
class: measure before adopting (the G01 §8.3 law, unchanged).

## 5. The measurement plan (what must be measured BEFORE any adoption)

1. **The owner's rig, the street module first**: the fixture's own workload
   (the close-pose oracles, the far pose, the sidewalk dolly) re-run on the
   owner's actual lower-tier hardware — the frame tails, descriptor writes,
   live table storage and attachment cost measured SEPARATELY (the sampler
   ruling's law: descriptor counts alone cannot establish cost parity).
2. **The cook path's dependencies resolved first**: the street's streaming
   contract rides the cooked-artifact manifest (per-asset digests + the
   residency budget = the eviction/reload contract, G01 §2) — PRCOOK02's
   ratification (E2's hardening package, owner-gated) and the sampler-policy
   direction (E3, B) are the street's prerequisites, not its parts.
3. **Streaming before scale** (the G01 §8.4 ladder, carried forward): drive
   away, reverse, teleport, return — correct collision + edits at each
   return — before extrapolating to a playable district (crowds, traffic,
   persistent history). The 40 m street is the FIRST rung of that ladder,
   not the district.
4. **The far side and the night/weather roles** measured as their own
   modules before they join the layout (§2's deferred items).

## 6. The fixture (delivered, test-only)

`crates/engine-slice/tests/render_street_module.rs` — a NEW isolated binary
(zero contact with the corner, its builder, or any production file):

- **Generated swatches** (no acquired content), all ODD extents, the
  two-band signage/structure split with the pure margin battery on the
  actual bytes.
- **The drawn verification**: the exact close-pose oracles on the SIGN BAND
  (vertical) and the ROAD CENTERLINE (the street's own surface class — a
  horizontal lifted plane, ray-intersected on its own plane), each the
  bilinear hypothesis under the trilinear sampler at negative LOD, asserted
  against the same public CPU lighting reference the corner battery uses,
  on pixels selected a safe margin from every texel boundary; the FAR pose
  at the street's full 40 m (the brick chain serving a mid-chain blend,
  the sampled pixel inside the chain's lit envelope).
- **The measured calibration** (§4's table) with `E5:` prefixes.
- **The census laws pinned**: samplers 3; the staging pool power-of-two and
  covering the whole upload batch; validation clean across the battery.

## 7. Owner-gated (this plan creates no decision silently)

- The 40 m production scene's commission (and every layout change that
  re-derives §4's budgets).
- Asset purchases, art direction, lot variety, the far-side row.
- Any codec (RGBA8 stays; the G01 law), any new dependency.
- Final hardware, performance budgets, every enforced residency/streaming
  threshold.
- PRCOOK02's ratification and any further sampler-policy change (E2/E3's owner
  gates, the street's prerequisites).

## 8. The five-shop street demo (B4, DELIVERED 2026-12-19 — test-only)

`crates/engine-slice/tests/render_street_scene.rs` (the street lane's second
battery, on the shared machinery in `tests/common/street.rs`): the
overnight directive's street deliverable — a separate runnable scene using
generated assets and EXPLICIT per-material sampling
(`attach_program_experimental(PerMaterialSamplers)` only; NO default flip),
the corner FROZEN (the module battery and the corner batteries are
untouched, re-verified byte-identical at this tree).

### 8.1 The identical-content control (the sharing laws, MEASURED)

The same five-lot row (the module's own geometry translated along X)
rendered three ways, every form cooked to REAL PRCOOK02 files and reloaded
against retained digests before attach; FIVE close sign views + the FORTY
moving views of the canonical path + one marking close view compared
BYTE FOR BYTE:

| Five shops | Texture entries | Unique cooked identities | RAW payload | Artifact files | Manifests | Staging | Pod texture bytes (floor 8,192) | RTX texture bytes | Radeon texture bytes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Repeated copies | 40 | 7 | 482,540 | 491,900 | 13,805 | 524,288 | 641,792 | 1,062,912 | 740,352 |
| Shared by surface | 8 | 7 | 96,508 | 98,380 | 2,761 | 131,072 | 134,912 | 219,136 | 154,624 |
| Shared by identity | 7 | 7 | 93,468 | 95,100 | 2,424 | 131,072 | 129,280 | 210,432 | 146,688 |
| Distinct stress | 40 | 40 | 482,540 | 491,900 | 13,805 | 524,288 | 641,792 | 1,062,912 | 740,352 |

- **All 46 views agreed byte for byte within each device** for the two
  sharing forms against the repeated form (the pod's llvmpipe MEASURED by
  this battery; the RTX/Radeon columns are the desktop review's reference
  observations — device counters stay OUT of universal pins, which is why
  the battery asserts the equalities and the structural laws, never the
  device bytes).
- The sign band and the road marking share IDENTICAL generated bytes and
  cook to the SAME digest (asserted on the actual files) — the
  seven-identity dedup's premise.
- The five independent sets required the LARGER staging pool: 524,288 B
  against the shared forms' 131,072 B (the pool's power-of-two growth law,
  asserted).
- The distinct-content control intentionally changes one byte per entry
  (forty unique identities) and carries NO equality claim; it draws under
  its own oracles (the residency stress case).
- Duplicated base bytes (the host-side duplication sharing saves):
  294,628 B (repeated) / 2,340 B (surface-shared) / 0 (identity).

### 8.2 The varied art (original generated content, SEPARATE from the control)

Five distinct storefronts on the same 8 m pitch and the module's street
half VERBATIM under every lot: per-lot silhouettes (front heights
2.7–3.6 m), parapet caps and flanking pilasters, awning shapes with
stripe patterns, glyph-bearing sign faces (per-lot extents 49×9 to
81×13, 3–5 glyph cells), single/double/transomed entrances, per-lot UV
densities and material response (specular 0.04–0.08, power-of-two
shininess). The pure battery pins: every extent odd; five distinct sign
and brick identities; the signage-vs-structure band margin on the actual
bytes; the street scale (the module's street vertices, translated, under
every lot); and the EDIT LAW — respraying one lot's sign leaves every
other lot byte-identical. The device battery proves each lot's sign
close-pose EXACTLY (the analytic bilinear + lit oracle under the lot's
own material), every lot's sign serving its chain's lit envelope at the
street's full 40 m, and the marking oracle at three lots (clear
navigation).

### 8.3 The fixed traversal (the streaming ladder's first rung, at fixture scope)

The canonical forty-pose camera path — `street_camera_path`, pure and
reproducible bit for bit — covers entry, approach, lateral, far LOD,
reversal, teleport and return (the return pose is EXACTLY the entry
pose). Over the seven-identity scene: the return capture reproduces the
entry capture byte for byte; a SECOND disk reload replaces the drawn
generation through the attach transaction's retirement path (the
eviction this fixture supports — the whole 40 m street stays resident,
no distance-based streaming eviction exists here) with texture bytes
preserved exactly across the swap, and the path re-runs byte-identical;
a CORRUPTED artifact refuses typed (DigestMismatch) with the last-good
scene still drawing the same bytes; the healed file reloads. Edits are
proven at the fixture level (the respray battery); collision and replay
have no application path for a static render scene — all labeled
fixture-only in the battery's own output.

### 8.4 The reporting + the machine-readable result

Every device test prints its `STREET:` rows and ONE
`STREET-RESULT-*: {json}` line — workload, adapter, resolution, build,
warm-up, sample counts, capture overhead, per-form files/payload/
admission/duplicated bases/device counters/staging/descriptor sets/
upload waits/frame tails, the traversal's eviction and refusal verdicts.
With `STREET_EVIDENCE_DIR` set, the representative captures (raw
tightly-packed frame bytes, 262,144 B each) and the `result-*.json`
files land there for agents. Measured on this pod's llvmpipe (debug,
256×256, 2 warm-up frames, 46 or 40 captured frames per form, capture
overhead ~0.4 ms/frame interleaved-measured): CPU frame p50 ≈ 2.9–4.5 ms
across forms; GPU p50 ≈ 1.9–2.4 ms; host peak 142,440 KiB. Correctness-
class evidence only — never owner-hardware performance, never a budget.

### 8.5 One-command launch (the deliverable)

```bash
STREET_EVIDENCE_DIR=/tmp/street-run SDL_VIDEODRIVER=offscreen \
LD_LIBRARY_PATH=/tmp/opencode/vulkan-trixie/root/usr/lib/x86_64-linux-gnu \
VK_ICD_FILENAMES=/tmp/opencode/vulkan-trixie/lvp-local-icd.json \
VK_LAYER_PATH=/tmp/opencode/vulkan-trixie/layers-local \
CARGO_BUILD_JOBS=4 CARGO_TARGET_DIR=/tmp/opencode/target-street \
cargo test --locked -p engine-slice --test render_street_scene -- \
  --ignored --nocapture --test-threads=1
```

(the wrapper `launch.sh` in the lane's evidence directory carries the
same command; the pure batteries run without the Vulkan environment via
the same command without `--ignored`). The camera path, every pose's
phase and eye, is printed by
`the_camera_path_is_reproducible_and_covers_every_traversal_phase`.

### 8.6 The RED record (the discipline the battery came from)

Both desktop probes were re-run at the exact base `1bd9fd6f` on the pod
BEFORE the battery was written (the lane's evidence directory retains
both logs): every observed behavior already held, so — like the
internal-integration lane — no engine defect shape existed at the base.
The battery's own teeth then caught two defects in the lane's own shared
test machinery, both fixed in-tree with the batteries re-verified: the
bilinear oracle's left-edge REPEAT wrap (a debug overflow / an
accidental release wrap at texel −1) and the varied lots' per-lot
material response the oracles must light with. The one defect the probes
DID find is documentary — §3.1's raw-vs-cooked label correction.
