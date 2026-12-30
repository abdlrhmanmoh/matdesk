# Material authoring gaps

Baseline: Matdesk `c74d4ec` (1L), 88 tests and 68 discoverable entries: 30 original calls, 35 catalog calls and 3 editable graphs. Track gaps by the workflows artists can complete, not by matching node counts. One operation can cover several variants and a reusable graph can combine many kernels.

## Where familiar names can mislead at baseline

- **Wear and distortion:** `slope_blur` averages the center and uphill taps only. Min/max would let artists cut or grow details. `warp` takes explicit signed X/Y fields, not the slope of one grayscale guide. Add a separate scalar path; keep XY and directional calls intact.
- **Borders:** `distance` returns a clipped scalar, not nearest-source propagation. `bevel` rounds inward on a binary mask only. `edge_detect` measures local differences without width or tolerance controls.
- **Tone:** histogram range stretches an interval rather than compressing values into a range. Scan/select, curve and levels have limited shaping and channel controls. Add explicit alternatives instead of reversing existing results.
- **Relief:** normal orientation and scale, curvature conventions and AO sampling quality need explicit comparisons on flat, ramp and ridge fixtures before graphs can be ported reliably.
- **Placement:** raster labels shift with resolution, though [region shades](cobblestone.md#region-identity) mostly survive it. Flood Fill still needs useful region-local outputs. Splatter lacks per-instance control maps, selection weights and accessible IDs. Ordered tile placement is a separate workflow. Path stamps do not provide continuous texture mapping along a spline.

## Map-driven wear since baseline

1U and 1V added [explicit bitmap inputs](raster.md) and a [typed wear graph](wear.md). It accepts supplied curvature and visibility rather than pretending procedural variation is evidence of wear.

## Relief progress since baseline

1S added [explicit normal conversions, combination and Sobel filtering](pbr.md#normals-and-channels). Flat, ramp and ridge tests cover signs and local relief. Curvature remains an accent, and AO is a local visibility estimate rather than full horizon integration.

## Placement progress since baseline

1P added [ordered grids](splatter.md#ordered-grids) with per-candidate density, size and rotation maps. Random scatter retains its original behavior. Explicit variant weights and stable IDs remain gaps.

1X added [scalar processors](processors.md): straight-line gray expressions per pixel or cell, with grid stamp size as the pattern output. No general scripting or arbitrary stamp transforms.

1W added [continuous pattern mapping](path.md#continuous-mapping) alongside discrete stamps. It reuses flattened paths; it does not introduce a new spline format.

## Region progress since baseline

1O added [area, gray reductions, local gradients and mapping](regions.md) without changing label identity. Color mapping, random directions, colors and per-piece turns, sizes and shifts [came later](regions.md#patterns-with-a-will-of-their-own).

## Border progress since baseline

1M.3 added [nearest-source propagation](cookbook.md#nearest-source) separately from scalar distance. 1M.4 added [two bevel sides, five profiles, smoothing and local width](cobblestone.md#bevel-controls). The mask is still binary; compose custom shapes with `curve`. 1M.5 added [axial edge width and tolerance](cobblestone.md#edge-controls).

## Tone progress since baseline

1M.6 separates [output compression and feathered selection](adjust.md#tone-controls) from the original input stretch and triangular selection. 1M.7 covers grayscale input/output levels and eased thresholds by [composing existing calls](adjust.md#shaping-comparison). [ChannelLevels](adjust.md#per-channel-levels) now applies independent black, white and gamma corrections to linear RGB.

## Masonry findings since baseline

Building the [original brick wall](../examples/brick_wall/README.md) exposed gaps in piece IDs, local coordinates, noise direction, non-square relief and CLI iteration. The [authoring backlog](authoring-backlog.md) records the original workarounds. The [compact wall](../examples/brick_wall/compact.matdesk) demonstrates the resulting [authoring tools](authoring.md), including the editable `@Bricks` layout.

## How to close gaps

Follow the [roadmap](roadmap.md). Favor short, editable artist graphs with useful defaults, named controls and inspectable intermediate masks. Build reusable primitives only where composition falls short. Keep CPU evaluation deterministic, test periodic rectangular domains and retain old signatures and outputs. Ship compact discovery examples with each change. Use independent implementations; do not vendor the reference or proprietary assets.
