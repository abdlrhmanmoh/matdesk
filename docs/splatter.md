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
- `splatter(layout,background,pattern[,mask])` or `layout | splatter(background,pattern[,mask])`. Background and patterns must all be Gray or all Color (linear RGB); the result has that type. Without a Gray mask, the entire stamp square is opaque. For 2–16 variants supply pairs: `splatter(l,bg,a,mask_a,b,mask_b,...)`. Use `1` for opaque. Each placement's uniform choice selects one equal-width bin. **Keep variant order, number, masks and `resample` identical across passes**; independent calls do not validate this relationship. To inspect cumulative coverage, use zero background and constant one for every pattern.
- Later accepted candidates cover earlier ones. Inverse-transform destination texel centers, sample source and mask with the [filter](#small-stamps) (clamp to source edge), then `old * (1-alpha) + pattern * alpha`, with sampled alpha clamped to [0,1]. Supply straight, not premultiplied, data. Height and roughness use this same rule, not maximum or addition. Generate normals and AO from the final height; tangent normals cannot be splattered directly.
- The rasterizer copies the background once and visits only each rotated square's unwrapped bounding box. Destination addresses wrap in both axes, including corners. Large rotated stamps can overlap their own periodic copies; ties within a stamp use increasing unwrapped row then column. UV squares appear rectangular at non-square resolutions. The validation budget `count * max² <= 64` bounds nominal source area before density; rotated boxes can cost up to twice that plus pixel rounding. Not a memory budget. Each pass repeats sampling, not layout generation. Rows are shared among workers with the same result for any number of them.
- Layouts use the usual per-resolution session cache. A tint edit independent of density and masks can reuse layout, height, roughness, normals and AO. Layouts can be aliased but are not PNG targets or required field socket types. No special graph-instance syntax, per-stamp graph evaluation, weighted variant table or per-candidate graph inputs.

## Small stamps

A pattern is rendered at the size of the whole tile, then drawn at the size of the stamp. A leaf one tenth of the tile wide shows ten pattern texels per output texel.

- `resample=bilinear`, the default, reads only the four nearest of them. Thin veins and mask edges turn jagged or break up, and change with resolution.
- `resample=area` averages all of them, so small stamps look like the large ones seen from further away. Use it whenever stamps are smaller than about half the tile. It costs little: averaged copies are made once per pass, only at the sizes needed.
- `resample=nearest` copies one texel unmixed. Use it when the pattern is an ID or a hard mask that must not gain values in between. It breaks up fine detail like bilinear does.
- `resample=bicubic` is a little sharper than bilinear for stamps near the full tile size.

```text
height = splatter(fall,.1,leaf.height,leaf.mask,resample=area)
```

Give the option by name, anywhere in the call. `filter=` is an older spelling of it and keeps working. Area weights the pattern by its mask, so whatever the pattern holds outside the mask does not bleed into the edge. A stamp drawn at the full tile size is unchanged. The square border of an unmasked stamp stays hard, which keeps grids free of seams. Stamps narrower than a texel can still be missed.

## One identity per piece

`stamp_regions(layout,mask[,mask...])` returns the visible part of every stamp as a [region](regions.md) grid. Pass the same masks as `splatter`, in the same order, and the same `resample`.

```text
pieces = stamp_regions(fall,leaf.mask,resample=area)
shade = region_random(pieces,5)
mean_height = region_stat(pieces,height)
```

Give each leaf, stone or tile its own color, roughness or tilt with `region_random`, using a different seed for each property. A piece owns a texel where its mask is above one half and no later piece does the same. Its identity is its place in the layout, not its position in the picture: it survives a higher `count`, thinning by `density`, another resolution and being partly covered. It changes with the order of a grid when `columns` or `rows` change. `region_gradient` and `region_map` follow the visible fragment, so for coordinates across a whole stamp splat `u()` or `v()` instead. See [leaf litter](../examples/leaf_litter.matdesk).

## Piles that cut into each other

By default a later stamp covers an earlier one, which suits leaves and paper. Stones, bark chips and scales are heights: where two meet, the higher one shows. Give these options by name, next to `resample`.

- `blend=max` keeps the higher value, so pieces cut into each other along natural lines. `blend=add` sums them, for lumps and stacked dust. The default is `blend=over`.
- `vary=.5` takes up to half of each stamp's brightness away at random. With heights this sinks some pieces below others; use .3 to .6 for gravel, where equal heights look printed.
- `stamp_tops(layout,pattern[,mask...],resample=,vary=)` returns the piece that shows at each place as a [region](regions.md). Give it the same heights, masks, `resample` and `vary` as the `splatter` with `blend=max`, then color each stone with `region_random`.

```text
bed = scatter_layout(4,900,.05,.13,360)
height = splatter(bed,0,stone.height,stone.mask,resample=area,blend=max,vary=.5)
pieces = stamp_tops(bed,stone.height,stone.mask,resample=area,vary=.5)
tint = region_random(pieces,3)
```

## Ordered grids

`grid_layout(columns,rows,seed=0,stagger=0,jitter=0,scale=1,degrees=0,density=1,size_map=1,rotation_map=1)` produces a reusable layout for the same `splatter` passes. See the [staggered bond and mapped marks](../examples/grid.matdesk).

- Choose 1–256 columns and rows. One candidate per cell starts at its center. Candidates are visited left to right, top to bottom; later stamps composite over earlier ones. No sorting after displacement. For alternating brick courses use `stagger=.5` with an even row count. Stagger shifts odd rows right by 0–1 cell. Odd row counts place two unshifted rows next to each other at the seam.
- Jitter 0–1 displaces each center independently by up to half a cell per axis. Sample the three optional gray maps bilinearly at that displaced center with wrapping. Clamp each sample to [0,1]. Density is the probability of keeping the stamp. Scale (0–1) times size map sets the fraction of a cell occupied per axis; zero skips it. Degrees (0–360) times rotation map gives a clockwise angle, not a random range. The seed controls jitter, thinning and variant choice on independent lanes. Editing density never moves surviving candidates.
- Rotation is in **cell space** before stretching to the rectangular cell. A full unrotated grid without jitter covers each destination texel exactly once. A 90° turn rotates the pattern inside that same footprint. Other angles or displaced centers can overlap, wrap or leave gaps. For undistorted stamps match the columns:rows ratio to the image aspect. The original scatter and path layouts still use UV squares.
- Share the same layout and variant masks for color, height and roughness. Placement depends only on the grid settings and controls, not the pattern. See [coverage, seam and cache tests](../tests/grid.rs).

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
