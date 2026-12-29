# Phase 1H — Splatter

A layout is a cached list of placements, not a pixel field. Feed it to as many `splatter` passes as needed. Patterns, masks, density and backgrounds are ordinary expressions; native nodes and [subgraph outputs](subgraphs.md) follow exactly the same rules.

```text
spots = scatter_layout(47,120,.04,.17,360,noise(81,3,4))
disc = circle(.5,.5,.4) | levels(-.008,.008,1) | invert()
mask = splatter(spots,0,1,disc)
height = spots | splatter(.05,gradient(),disc)
base_color = spots | splatter(rgb(.02,.01,.01),rgb(.6,.1,.02),disc)
```

## Contract

- `scatter_layout(seed,count,min,max,degrees[,density])` takes a `u64` seed, 0–65,536 candidate stamps and a uniform square side length in normalized tile UV (`0 < min <= max <= 1`). Equal endpoints fix the size. `degrees` is a clockwise random range from zero up to the supplied maximum, 0–360, in image coordinates (+Y down). Zero fixes orientation. Uniform independent centers on the unit torus; no grid, spacing guarantee or collision rejection.
- Optional Gray `density` is a probability, not coverage. Sample periodically at the candidate center, clamp to [0,1] and compare against a separate seeded draw. Zero rejects everything; one keeps everything. Candidate index and separate random lanes determine center, acceptance, side, rotation and variant. Changing count preserves the common candidate prefix; thinning never re-rolls surviving stamps. Repeatability is for the same build and domain; rasterized density can change with resolution.
- `splatter(layout,background,pattern[,mask])` or `layout | splatter(background,pattern[,mask])`. Background and patterns must all be Gray or all Color (linear RGB); the result has that type. Without a Gray mask, the entire stamp square is opaque. For 2–16 variants supply pairs: `splatter(l,bg,a,mask_a,b,mask_b,...)`. Use `1` for opaque. Each placement's uniform choice selects one equal-width bin. **Keep variant order, number and masks identical across passes**; independent calls do not validate this relationship. To inspect cumulative coverage, use zero background and constant one for every pattern.
- Later accepted candidates cover earlier ones. Inverse-transform destination texel centers, sample source and mask separately with bilinear filtering (clamp to source edge), then `old * (1-alpha) + pattern * alpha`, with sampled alpha clamped to [0,1]. Supply straight, not premultiplied, data. Height and roughness use this same rule, not maximum or addition. Generate normals and AO from the final height; tangent normals cannot be splattered directly.
- The rasterizer copies the background once and visits only each rotated square's unwrapped bounding box. Destination addresses wrap in both axes, including corners. Large rotated stamps can overlap their own periodic copies; ties within a stamp use increasing unwrapped row then column. UV squares appear rectangular at non-square resolutions. The validation budget `count * max² <= 64` bounds nominal source area before density; rotated boxes can cost up to twice that plus pixel rounding. Not a memory budget. Each pass repeats sampling, not layout generation. No mipmaps or supersampling: fine veins and subpixel stamps can alias or disappear.
- Layouts use the usual per-resolution session cache. A tint edit independent of density and masks can reuse layout, height, roughness, normals and AO. Layouts can be aliased but are not PNG targets or required field socket types. No special graph-instance syntax, per-stamp graph evaluation, weighted variant table or fixed tile sampler.

## Layouts along a curve

`curve_layout(path,seed,count,min,max,align=1)` produces the same kind of layout from a [path](path.md), evenly spaced by arc length instead of random. Everything above about `splatter` (backgrounds, masks, 2–16 variants, ordering, wrapping, aliasing) applies unchanged. It has no density or random rotation; size and variant use the same random lanes as `scatter_layout`, and the same `count * max² <= 64` budget applies.

## Forest floor

[ForestFloor](../examples/forest_floor.matdesk) uses three editable Leaf → Veins graphs over procedural loam. Change `seed`, `count` or `green` in its header, or patch `fresh` independently in a loaded session. `fall` drives four aligned passes. Inspect the flat shaded `target/forest/preview.png`, the raw maps, a CPU quad and a non-square mask:

```sh
cargo build --release
target/release/matdesk examples/forest_floor.matdesk --pbr 768 768 target/forest
target/release/matdesk examples/forest_floor.matdesk --view quad 384 target/forest-quad.png
target/release/matdesk examples/forest_floor.matdesk mask 512 320 target/forest-mask.png
```
