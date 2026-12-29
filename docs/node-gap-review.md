# Material authoring gaps

Baseline: Matdesk `c74d4ec` (1L), 88 tests and 68 discoverable entries: 30 original calls, 35 catalog calls and 3 editable graphs. Track gaps by the workflows artists can complete, not by matching node counts. One operation can cover several variants and a reusable graph can combine many kernels.

## Where familiar names can mislead at baseline

- **Wear and distortion:** `slope_blur` averages the center and uphill taps only. Min/max would let artists cut or grow details. `warp` takes explicit signed X/Y fields, not the slope of one grayscale guide. Add a separate scalar path; keep XY and directional calls intact.
- **Borders:** `distance` returns a clipped scalar, not nearest-source propagation. `bevel` rounds inward on a binary mask only. `edge_detect` measures local differences without width or tolerance controls.
- **Tone:** histogram range stretches an interval rather than compressing values into a range. Scan/select, curve and levels have limited shaping and channel controls. Add explicit alternatives instead of reversing existing results.
- **Relief:** normal orientation and scale, curvature conventions and AO sampling quality need explicit comparisons on flat, ramp and ridge fixtures before graphs can be ported reliably.
- **Placement:** raster labels shift with resolution, though [region shades](cobblestone.md#region-identity) mostly survive it. Flood Fill still needs useful region-local outputs. Splatter lacks per-instance control maps, selection weights and accessible IDs. Ordered tile placement is a separate workflow. Path stamps do not provide continuous texture mapping along a spline.

## Border progress since baseline

1M.3 added [nearest-source propagation](../README.md#nearest-source) separately from scalar distance. 1M.4 added [two bevel sides, five profiles, smoothing and local width](cobblestone.md#bevel-controls). The mask is still binary; compose custom shapes with `curve`. Edge width and tolerance are next.

## How to close gaps

Follow the [roadmap](roadmap.md). Favor short, editable artist graphs with useful defaults, named controls and inspectable intermediate masks. Build reusable primitives only where composition falls short. Keep CPU evaluation deterministic, test periodic rectangular domains and retain old signatures and outputs. Ship compact discovery examples with each change. Use independent implementations; do not vendor the reference or proprietary assets.
