# FUTURE-WORK: the engine-app (the product front-end)

**Status:** planning record from the owner discussion, 2026-11-29 (post-campaign, at the
bonus-cleanup wave). Owner-ratified direction; NOTHING BUILT YET. Companion doc:
`FUTURE-SCRIPTING-AND-DEPS.md` (scripting, dependencies, physics). Decision record:
D-EE-13 in `DECISIONS.md`.

## The product

A **game-development engine editor** distributed as a standard desktop application:
download from the internet, run the installer, open the installed GUI. Not a shipped
game — the app IS the editor (the Unity Hub / Godot Project Manager class of product).

## The front door (the industry-standard hub)

Open to a start menu: **new game development · load saved development progress ·
settings · guides/how-tos · quit to desktop.** This is the exact convention of every
major engine (Godot's Project Manager, Unity's Hub, Unreal's project browser).

**Multiple games simultaneously:** many projects exist; **one project open per editor
instance** (the universal convention — no engine edits two projects in tabs in one
process). The hub lists all projects; opening a second project launches a second
instance. Build hub + one-project-per-instance first; multiple instances comes free.

## Projects map onto existing machinery

| Menu item | Existing engine concept |
|---|---|
| New game development | **A campaign root** — the persist layer's core concept (directory + journal + chain + founding identity) |
| Load saved development progress | `recover_at` — the most crash-tested path in the codebase |
| Multiple projects / instances | Campaign roots are identity-isolated; concurrent-writer safety is audited (head locks, typed stale refusals) |
| Project import/export (share a .zip) | The backup system (PERSIST-02) |
| Settings | A small prefs file — a different durability class than the journal; do NOT route prefs through engine-persist |
| Guides / how-tos | Rendered on the existing overlay/text stack |
| Quit | Clean close — and the journal makes even a crash quit safely |

The hub itself: a directory scan of campaign roots + a recent-projects list.

## Architecture (the staged discipline — the A06/E10 precedents)

1. **Grow the product layer IN PLACE first**: a module (`src/app/`) in the composition
   crate — menu state machine, prefs, save-slot browser, an `app` entry mode on the
   binary. Feature-gate workbench modes vs product mode (the E10 presentation-feature
   pattern).
2. **Extract a thin `engine-app` crate only when the boundary earns itself** (the
   A06/D-EE-10 rule): the trigger is the workbench and the product fighting over the
   crate — build times, feature sprawl, shard weight.
3. **Rename the composition crate at a quiet boundary** (never during in-flight lanes)
   to an honest name (`engine-game` class) once the product layer exists and the
   shapes are visible.
4. **engine-slice is NOT disposable** (recorded correction): it holds the save system
   (crossing), the NPC world (sim/region/npc), the playable content (encounter/player
   worlds), and the composition the app consumes. What does not ship is the workbench
   BINARY (CLI modes, benchmarks, census) and the tests — not the crate.

Dependency shape: `engine-app → engine-slice (default features) → {core, persist,
renderer, shell, animation}` — one direction, no new edges.

## Editor feature inventory (tiered)

**EXISTS / strong base:** windowed shell (SDL, E2-hardened); renderer with overlay +
glyph atlas + text metrics (the menu draws in-engine on this stack); shadows/post/sky;
skeletal animation core + admission (R8); positional audio (bounded, audit-hardened);
scene admission/replacement (R4 SceneDescription — the editor's data path);
WorldConfig/RegionConfig (the inspector's data-model seed); save/journal/backup
(best-in-class); determinism + replay.

**PARTIAL:** particles (rain exists; no editor); benchmarks/frame stats (no live HUD);
WGSL composition (shader hot-reload base).

**NEW — cheap (days–weeks):** project hub; prefs; save-slot browser; guides rendering;
command palette; themes/docking.

**NEW — the editor core (months):** scene hierarchy/outliner; viewport camera rigs;
**gizmos** (move/rotate/scale, snapping, grid — the classic first hard feature);
inspector panel; **undo/redo** (see wedge 2); multi-select/prefabs; asset browser +
thumbnails; play/pause/step in editor (wiring over the existing player/encounter
worlds); live inspection while playing; collision/AI debug overlays.

**NEW — large (quarters+):** asset import (glTF first); hot reload (assets + code);
timeline/animation editor; cinematics; terrain/vegetation; 2D sprite/tilemap stack;
visual scripting UI; plugin API; localization; input-rebinding UI; export presets.

**DEFERRED:** networking (replication/rollback — the determinism wedge makes this
easier than for competitors); console/mobile/web targets.

## The wedges (the reasons users switch — advertise these)

1. **Time-travel debugging + deterministic bug reports** — scrub the game backward;
   a user submits save+journal and the dev replays the exact bug bit-identically. No
   engine ships this first-class.
2. **Crash-proof projects + project-level undo** — the journal cannot corrupt or lose
   work; undo is an operation log the engine already has.
3. **Bounded and instant** — ~15 MB binary, cold-start in a blink, no dep sprawl
   (see the companion doc for the zero-dep end state).

## Build order

Hub → viewport + gizmos → inspector + undo → play mode → asset import. Each stage
enables testing the next. **The content gap is the largest non-engineering item** (the
audit was explicitly pre-asset-production); asset authoring runs alongside editor
construction, not after it.

## Packaging / installer

Windows: Inno Setup or cargo-wix (the code-signing cert is the real-world friction —
unsigned triggers SmartScreen). Linux: AppImage. macOS: deferred (Vulkan = MoltenVK —
the `macos-molvk-research` workflow exists). CI already builds all three platforms —
installer artifacts on tags are one step away. The installer ships the engine-app
binary + assets only, never the workbench.
