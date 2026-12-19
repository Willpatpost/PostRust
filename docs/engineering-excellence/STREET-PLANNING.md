# E5 — The 40 m street: the planning package + the generated one-shop fixture

**Status: PLANNING DELIVERED + THE GENERATED ONE-SHOP STREET-MODULE FIXTURE
LANDED (test-only, one lane); NOTHING PURCHASED, NO NEW CODEC, NO NEW
DEPENDENCY, NO HARDWARE COMMITMENT, NO FINAL BUDGET — the owner-adopted
handoff-21814363 item 6 ruling: planning + a generated one-shop fixture ONLY,
every enforcement and purchase decision owner-gated. The corner stays the
FROZEN reference scene; the street is a SECOND scene beside it.**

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

| Surface | Extent | Band | Role | Levels (`1+ilog2(max)`) | Cooked bytes (base+chain) |
| --- | --- | --- | --- | --- | --- |
| Brick front | 97×33 | structure | WorldMaterial | 7 | 16,900 |
| Sign band | 65×9 | signage | WorldMaterial | 7 | 3,040 |
| Awning | 33×17 | structure | WorldMaterial | 6 | 2,928 |
| Door | 17×33 | structure | WorldMaterial | 6 | 2,928 |
| Sidewalk paving | 65×65 | structure | WorldMaterial | 7 | 22,360 |
| Curb bevel | 33×5 | structure | WorldMaterial | 6 | 848 |
| Road asphalt | 129×65 | structure | WorldMaterial | 8 | 44,464 |
| Centerline marking | 65×9 | signage | WorldMaterial | 7 | 3,040 |
| **Module total** | 8 assets | | | | **96,508** |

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
| Cook artifact disk bytes (the packed base+chain blob, a real file) | **96,508 B** across 8 assets |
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
| Cook artifact disk bytes | ≈ 482,540 B | 5 × 96,508 (shrinks if lots SHARE swatches — the manifest dedupes by digest; grows with lot variety) |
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
   residency budget = the eviction/reload contract, G01 §2) — PRCOOK01's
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
- PRCOOK01's ratification and the sampler default promotion (E2/E3's owner
  gates, the street's prerequisites).
