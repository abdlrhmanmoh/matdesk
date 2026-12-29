# Phase 1D: periodic pavement

> **Phase 1D reference, updated in place.** The periodic operations, regions and bevel controls below remain current; the timing and memory notes are annotated as historical where they predate later runtime work. Current CLI options, cache scope and worker threads are in [README](../README.md) and [decisions](decisions.md).

```sh
cargo build --release
target/release/matdesk examples/cobblestone.matdesk height 768 768 target/cobblestone.png
# Optional visual check with ImageMagick, not an engine dependency:
magick -size 2304x2304 tile:target/cobblestone.png target/cobblestone-3x3.png
```

Try `stone`, `regions`, `shoulder`, `lift` or `rough` instead of `height`. Increase `.026` in `stone` for wider joints; change `lift`'s seed for different heights without changing the layout. For a 2:1 raster try doubling the horizontal cell and noise counts. The example is an editable height study, not a physical simulation. Single-node scalar export stays clamped 8-bit gray; full `--pbr` export writes sRGB RGB8, linear gray8 maps and 16-bit linear height (see [PBR export](pbr.md)).

## Operations

[Existing syntax](grayscale.md) applies: optional labels in any order, finite f32 literals, u64 seeds, and pipes supplying the first input. All axes wrap. **Distance, bevel and slope radius use square texels in units of the shorter image side**: divide a pixel count by `min(width,height)`. This differs from the per-axis UV units of `blur` and `warp`. Foreground is strictly above 0.5.

- `cells(seed,x,y,jitter)` returns distance to the nearest Voronoi boundary **in lattice units**, zero at the joint, not F2−F1 or a site ID. Integer counts 1–1024 per tile axis; jitter 0–1 places one point per cell within ±jitter/2 of its center on each axis. Lattice squares stretch with the image; choose counts proportional to the raster for uniform pixel widths. Even translated copies of a single site form boundaries. `cells(47,9,11,.76) | histogram_scan(.026,0)` leaves about .052 lattice units of grout before warp or wear.
- `histogram_scan(input,position,width)` is a linear 0–1 ramp centered at position over the given nonnegative full width, clamped outside. Zero width means `input > position`. No global histogram or percentile calculation.
- `distance(input,cap)` returns the exact periodic Euclidean distance to the nearest foreground texel center, clipped to a positive cap **without** normalization. Empty → cap, full → zero. For inside distance on a binary mask use `distance(invert(mask),cap)`.
- `bevel(input,radius)` uses distance to the nearest background center divided by positive radius, clamped to `t` in [0,1], then `t²(3−2t)`. Empty → zero, full → one. See [bevel controls](#bevel-controls) for other profiles and outward relief.
- `edge_detect(input)` returns the maximum absolute difference from the four axial neighbors. A binary step marks both sides. No normalization or threshold by default. See [edge controls](#edge-controls).
- `slope_blur(input,guide,radius,samples)` averages the center and 1–32 additional equally spaced bilinear samples in the fixed uphill direction of the guide's centered one-pixel differences (divided by two). For radius `R` in pixels and gradient magnitude `g` per pixel, travel is `R * min(1,R*g)`. Radius parameter 0–0.25; zero or flat guide returns the center exactly. Mean only, no advection.
- `flood_fill(input)` finds four-connected foreground components, wrapping both seams, and returns a **region**, not gray. Regions pass through aliases, graph inputs declared `name:region` and graph outputs. Rust reads them with `Run::region(name)`: `labels()` is an exact u32 plane, zero for background and then 1..=`count()` in row-major order of each first texel. Labels belong to one raster and shift with resolution.
- Where a gray field is expected (arithmetic, filters, `gray` graph inputs, PNG output), a region is read as `region_random(input,0)`, a preview shade per region. Older graphs that used `flood_fill` as gray keep loading. There is no way back: gray never becomes a region, and `Run::get` returns nothing for one.
- `region_random(input,seed)` gives each region a random shade in [0,1); background stays zero. The shade depends on the seed and the region's center, so it survives a change of resolution or aspect. See [region identity](#region-identity).

Use [Flood Fill tools](regions.md) for area, per-component reductions, local U/V, directional gradients and pattern mapping.

## Region identity

A region is identified by its area center in UV, measured along the region itself so that one crossing a seam has a single center. The center is rounded to a 64×64 periodic grid. A region that circles the tile along an axis has no center there and uses a fixed value instead. Regions sharing a grid cell are told apart by size, largest first. The same mask at the same resolution always gives the same shades.

Limits: the result is stable, not guaranteed. A shade changes when

- regions merge or split as narrow joints close or open on the sampled grid (the usual cause in this material at 256²);
- a center lies near a grid cell edge and resampling moves it across. Tiny regions, whose center moves most, are the likeliest;
- several regions share a cell and their order by size changes, which takes hundreds of small regions.

For this material's mask over six seeds, compared with 2048², the foreground area whose shade differs was about 9% at 256², 1.3% at 512² and 0.5% at 1024². Moving or reshaping a region by an edit can also change its shade. These are raster components, not analytic site IDs.

## Edge controls

`edge_detect(input,width=1,tolerance=0)` compares each gray texel with every sample one through `width` steps away along each of the four wrapped axes (left, right, up, down). Width is an integer **1–32 in texels**, not a fraction of the shorter side. It sets reach on each side of a step, not total line thickness. No diagonal samples.

Keep the maximum absolute difference unchanged if it exceeds the nonnegative tolerance; otherwise return zero. For example, with tolerance 0.1 a difference of 0.1 disappears and 0.3 stays 0.3. The cutoff applies after measuring the full reach, so wider settings can pick up gradual ramps. Compare [classic, wide and strong](../examples/edges.matdesk).

## Bevel controls

`bevel(input,radius,side=inward,profile=smooth,smoothing=0,width_map=1)` returns gray height in [0,1]. The two-argument form is unchanged. See the [comparison graph](../examples/bevel.matdesk).

- The gray input is binary at `input > .5`. For `inward`, background stays black; height starts from the normalized distance to background. For `outward`, foreground stays white; height starts from **one minus** the normalized distance to foreground. Distance is wrapped Euclidean center-to-center distance divided by local width and clamped to [0,1]. Call this low-to-high height `t`. No subpixel coverage or continuous signed contour. Empty masks stay zero and full masks stay one.
- Radius must be finite and positive (no other cap). Width in pixels is `radius * min(width,height) * clamp(width_map,0,1)`. The gray multiplier is sampled at the output texel, not at the nearest seed. Zero local width gives the hard binary mask; widths up to one texel also give a hard step. Sharp map changes can create abrupt shoulders.
- Profiles map `t` to height `y`: `linear` gives t, `round` gives √(t(2−t)), `smooth` gives t²(3−2t), `concave` gives t² and `convex` gives t(2−t). Side and profile take literal names. Numeric `smoothing` in [0,1] interpolates from y to y²(3−2y), easing the endpoints without blurring neighbors.
- For custom handles use `mask | bevel(.085,profile=linear) | curve(.12,.7,.85,.3)`. This keeps the [Bezier operation](adjust.md) separate and cacheable; no inline curve parameter. Handles outside the height range can produce overshoot.

## Implementation and cost

Independent Rust kernels in `src/stone.rs`, informed by the [research notes and credits](research/algorithms.md); no upstream implementation or asset imported. The EDT uses circular row scans and a three-period column lower envelope (method reference: [Felzenszwalb and Huttenlocher, 2012](https://theoryofcomputing.org/articles/v008a019/index.html)). Linear work, one f64 scratch plane plus a column hull for distance and bevel; only `nearest_source` requests site indices. Cells minimize projected bisector distance, expanding the candidate window until a triangle-inequality bound excludes farther sites. The padded site grid uses 16 bytes per point. Iterative flood fill retains four bytes per pixel and temporarily uses eight more plus a stack. `Session` keeps visited fields (including anonymous stages) in an in-memory cache with a default 512 MiB byte budget and eviction; `evaluate_outputs` keeps only targets in the run. The budget covers cached buffers and bookkeeping, not live runs, scratch buffers or transient allocations (see [cache scope](incremental.md#cache)). Start small; the CLI's 8192-per-axis limit is not a memory guarantee.

Historical measurement: on an i5-11400H, rustc 1.100.0, a release build predating worker threads, median wall time of five fresh CLI renders of `height` including startup and PNG writing was 77 ms at 256², 694 ms at 768² and 622 ms at 1024×512. These local observations predate the current session cache and configurable worker threads and are not warm session timings or the full design benchmark. Reuse `Session` for edits; e.g. changing `lift` alone reuses the flood labels and shoulder.
