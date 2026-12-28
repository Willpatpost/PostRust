# Player controls

The four interactive player demos — `--player`, `--playable`, `--combat`, and
`--encounter` — accept two environment variables at startup. Defaults match
the on-screen and console controls for an unconfigured demo; each demo prints
its resolved bindings at startup.

| Variable | Value |
| --- | --- |
| `POSTRUST_BINDINGS` | Comma-separated `action=key` pairs. Use SDL key names such as `Up`, `J`, or `Right Shift`. The `fire` action also accepts `Mouse1` through `Mouse5` in left, right, middle, side 1, side 2 order. |
| `POSTRUST_LOOK_SENSITIVITY` | Mouse-look multiplier greater than zero and at most 100. The default is 1. |

Actions and their default keys:

| Action | Key | | Action | Key |
| --- | --- | --- | --- | --- |
| `forward` | `W` | | `reset` | `R` |
| `back` | `S` | | `precision` | `1` |
| `left` | `A` | | `spread` | `2` |
| `right` | `D` | | `cycle` | `Q` |
| `sprint` | `Left Shift` | | `overlay` | `O` |
| `jump` | `Space` | | `quit` | `Escape` |
| `interact` | `E` | | `fire` | left mouse button |
| `camera` | `C` | | | |

Each demo uses the actions relevant to its scenario. If you assign a key
already in use, the startup parse fails — reassign both actions in the same
setting. Unknown actions and unknown SDL key names are likewise rejected at
startup, never silently ignored.

```sh
POSTRUST_BINDINGS='forward=Up,back=Down,left=Left,right=Right,jump=J,fire=F' \
POSTRUST_LOOK_SENSITIVITY='0.6' \
cargo run --release -p engine-slice -- --encounter --hud-scale 1.5
```

`--hud-scale` multiplies the encounter HUD's size. It takes a value from 0.75
to 4. The gameplay HUD and the debug overlay have separate controls.

`--corner --free-look` is a separate presentation-only camera with fixed keys
(WASD, `R`/`F` vertical, `Shift` sprint, `Esc` quit; `--frames <count>` bounds
the run for smokes); it is not remapped by `POSTRUST_BINDINGS`.

The authoritative definitions live in `crates/engine-slice/src/player_controls.rs`
(bindings, actions, sensitivity bounds) and the `--hud-scale` parse in
`crates/engine-slice/src/main.rs`.
