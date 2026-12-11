# Raised loading platform

The [editable Blender scene](loading-platform.blend) contains six objects for a 2.25 m wide, 3.25 m long platform. The ramp meets the deck at 0.625 m. The two rails, base stringers, and raised edge markers stay editable. The edge markers use raised geometry and shadows to provide contrast within the shared ochre material.

![The raised loading platform in PostRust, with a ramp up to the deck, two guardrails, and raised edge markers](preview.jpg)

## Edit and export

1. Install and enable [PostRust Static Mesh](../blender-loading-ramp/prepare_mesh.py) in Blender 4.5.9 LTS using **Edit → Preferences → Add-ons → Install from Disk**.
2. Open the Blender file, save a scratch copy, and try moving the two rails inward by the same amount. Work in Object Mode and keep their scale at one.
3. Select all six platform pieces and choose **File → Export → Check PostRust Assembly**. Resolve any issues, then choose **File → Export → PostRust Assembly (.glb)**. Save to your scratch directory.
4. Import the exported GLB from a new PostRust project. Alternatively, import the [supplied platform GLB](loading-platform.glb) directly. The supplied asset's mesh identity begins with `d096cb2b4711728a`. Save and close. Move your scratch GLB aside and reopen the project to check the stored asset.

The platform is a static visual prop for the editor's reference room. Player collision uses the reference room's layout.

## Rebuild

From the repo root, supply a new scratch directory. The script writes the editable scene and exports all six parts through the same assembly operator as the menu.

```text
blender --background --factory-startup --python-exit-code 1 --python examples/blender-loading-platform/build_platform.py -- "<scratch>/platform"
```

The supplied GLB is 22,852 bytes with 312 triangles and SHA-256 `5105a881ed6e7bb3e06cb724c1623e6782b1e0b01c14a7a80b844f0822c9870d`. See the [export and desktop verification record](../../docs/EDITOR-VISUAL-REVIEW.md#loading-platform-and-windows-dpi).
