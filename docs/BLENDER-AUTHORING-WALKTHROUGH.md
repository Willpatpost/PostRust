# Your first Blender prop in PostRust

Import the supplied quarter-turn stairs, shorten the upper flight in Blender, and bring the edited mesh into a second project. You will need Blender 4.5.9 LTS, a PostRust checkout, and a scratch folder outside the checkout.

## 1. Import the reference stairs

1. Copy [`stairs-quarter-turn.glb`](../examples/blender-stair-landings/stairs-quarter-turn.glb) into your scratch folder. From the repository root, run `cargo run --locked -p engine-slice -- --app`.
2. Choose **New Project**, use **Browse (F3)** to select an existing parent folder, and name the project **Workshop stairs**.
3. Press **I** for **Import Mesh**. Use **Browse (F3)** to choose the GLB, then choose **Import**. The stairs appear in the scene and the toolbar's **Mesh** identity starts with `0709151ad4a13a17`.
4. Use **Save (S)** and **Close Project (C)**. You can reopen this reference from **Recent Projects (R)**.

![PostRust showing the original quarter turn with a five-tread upper flight](authoring/quarter-turn-original.jpg)

## 2. Shorten the upper flight and export the assembly

![Rendered Blender preview showing two flights joined by a square landing](../examples/blender-stair-landings/preview.png)

1. Open [`stair-landings.blend`](../examples/blender-stair-landings/stair-landings.blend) in Blender and save a scratch copy as `workshop-turn.blend`.
2. Choose the **Quarter turn** scene in Blender's scene selector. In the Outliner, select **Upper flight**. In **Modifier Properties**, open its Array and change **Count** from **5** to **4**. Leave the lower flight, landing, and object placements alone. Save the scratch copy.
3. From the repository root, run the assembly exporter. Replace both example paths with paths in your scratch folder. Give the exporter a fresh output directory. It evaluates the Arrays and bakes the three pieces into one static mesh.

```text
blender --background "<scratch>/workshop-turn.blend" --python-exit-code 1 --python examples/blender-stair-landings/export_landing.py -- "<scratch>/edited"
```

Use `edited/stairs-quarter-turn.glb` for the next step. The lower flight and landing stay in place, and the final tread is 0.1875 m lower. The export also produces a standalone `stair-landing.glb`. [Assembly dimensions and export contract](../examples/blender-stair-landings/README.md)

## 3. Import, recover from a refusal, and reopen

1. Create a fresh project named **Workshop short flight**. Distinct successful imports accumulate in a project, so use the two projects to compare versions.
2. To try recovery, save a plain-text file called `incomplete.glb` in the scratch folder and attempt to import it. PostRust keeps the form open with the explanation below the buttons. Replace the path via **Browse (F3)** or select the whole field and paste the corrected path.

   ![PostRust retaining the entered path and showing the invalid GLB refusal inside the import form](authoring/import-refused.jpg)

3. Import `edited/stairs-quarter-turn.glb`. The upper flight now has four treads. For the Count-only edit in step 2, the **Mesh** identity starts with `531edf5ff7ff81fa` on Blender 4.5.9.

   ![PostRust showing the edited quarter turn with a four-tread upper flight](authoring/quarter-turn-edited.jpg)

4. Save and close. Temporarily move the scratch GLB to another folder, then reopen **Workshop short flight** from **Recent Projects**. The stairs and mesh identity should match the scene you saved.

## Export a single prop directly from Blender

Use the PostRust add-on for a single ramp or stair flight. Install [`prepare_mesh.py`](../examples/blender-loading-ramp/prepare_mesh.py) using **Edit → Preferences → Add-ons → Install from Disk** and enable **PostRust Static Mesh**. Start with [`loading-ramp.blend`](../examples/blender-loading-ramp/loading-ramp.blend), select **Loading ramp** in Object Mode, and choose **File → Export → Check for PostRust**. Resolve any issues in the dialog. Use **File → Export → PostRust Static Mesh (.glb)** and import the result using step 1. [Exporter options and command-line preparation](../examples/blender-loading-ramp/README.md#edit-and-export-your-own-version)

The [editor visual checklist](EDITOR-VISUAL-REVIEW.md) covers the layout, transform fields, and Play controls.
