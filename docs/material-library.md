# Phase 2 material library

The first three recipes are released. Candidates further down remain proposals, not shipped assets. Keep finished materials under `examples/` and reusable generators in the [editable library](../library/README.md).

## Released materials

| Material | Expose | Acceptance evidence |
|---|---|---|
| [Oak planks](../examples/oak/README.md) | Board layout, grain spacing, knots, stain | Fibers follow the board direction. Adjacent planks vary. Stain edits leave height and normals untouched. [Recipe tests](../tests/recipes.rs) and [grain tests](../tests/grain.rs). |
| [White marble](../examples/marble/README.md) | Vein width, bend, branch density, pigment | Veins cross repeat boundaries without breaks. Pigment and relief strength are independent. [Recipe tests](../tests/recipes.rs) and [vein tests](../tests/veins.rs). |
| [Cracked concrete](../examples/concrete/README.md) | Crack width, depth, chips, aggregate, dust | Fine branches connect to larger fractures. Depth edits preserve the crack mask, and dust is color only. [Recipe tests](../tests/recipes.rs) and [fracture tests](../tests/fractures.rs). |

## Later candidates (proposed)

| Material | Workflow to validate |
|---|---|
| Terrazzo | Weighted chip variants, stable IDs and palette changes |
| Gravel | Density, seam-aware separation and independent stone variation |
| Brushed steel | Directional scratches and controlled roughness |
| Weathered limestone | Pitting, erosion and recessed deposits |
| Rusted metal | Layered oxidation, exposed metal and roughness transitions |
| Leather | Cellular grain and fine surface relief |
| Painted timber | Wood reuse, chipped paint and exposed substrate |

## Acceptance checklist for each recipe

The first three releases meet these checks. Apply the same list to each new recipe.

- [x] Supply a versioned, editable graph with useful numeric defaults, deterministic seeds and named intermediate fields for layout, masks and relief. Document any required input assets and their provenance.
- [x] Expose the six [PBR outputs](pbr.md): `base_color`, `height`, `normal`, `roughness`, `metallic` and `ao`. State physical aspect, height scale and normal convention. Validate finite values, unit normals and intended channel ranges.
- [x] Include a short README with parameter meanings, suggested ranges, a seed change and exact commands to reproduce the maps and preview. Keep generated experiments in `target/` until reviewed.
- [x] Inspect a 3×3 tiled view for seams on both axes and a grazing plane for relief. Compare at 384×256, 512² and 2048². Check that important features stay in place as resolution changes; first and last texels need not be equal.
- [x] Check repeated renders and worker-count independence. Change a color control and confirm unrelated relief is reusable. Add focused regression tests and review representative images before recording new [visual baselines](visual-regression.md).
- [x] Publish a reviewed preview, document how to regenerate the full maps, link the example from the gallery and add it to the [benchmark matrix](benchmarks.md). Record remaining limitations rather than promising arbitrary scale or speed.

## Review commands

From the repository root, after `cargo build --release`:

```sh
graph=examples/oak/planks.matdesk
target/release/matdesk "$graph" --interface
target/release/matdesk "$graph" --pbr 512 512 target/review-maps
target/release/matdesk "$graph" --view tiled 512 target/review-tiled.png
target/release/matdesk "$graph" --view plane 512 target/review-plane.png
```
