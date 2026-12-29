# Phase 1D: periodic pavement

```sh
cargo build --release
target/release/strata examples/cobblestone.strata height 768 768 target/cobblestone.png
# Optional visual check with ImageMagick, not an engine dependency:
magick -size 2304x2304 tile:target/cobblestone.png target/cobblestone-3x3.png
```

Try `stone`, `regions`, `shoulder`, `lift` or `rough` instead of `height`. Increase `.026` in `stone` for wider joints; change `lift`'s seed for different heights without changing the layout. For a 2:1 raster try doubling the horizontal cell and noise counts. The example is an editable height study, not a physical simulation. Export is still clamped 8-bit gray.

## Operations

[Existing syntax](grayscale.md) applies: optional labels in any order, finite f32 literals, u64 seeds, and pipes supplying the first input. All axes wrap. **Distance, bevel and slope radius use square texels in units of the shorter image side**: divide a pixel count by `min(width,height)`. This differs from the per-axis UV units of `blur` and `warp`. Foreground is strictly above 0.5.

- `cells(seed,x,y,jitter)` returns distance to the nearest Voronoi boundary **in lattice units**, zero at the joint, not F2−F1 or a site ID. Integer counts 1–1024 per tile axis; jitter 0–1 places one point per cell within ±jitter/2 of its center on each axis. Lattice squares stretch with the image; choose counts proportional to the raster for uniform pixel widths. Even translated copies of a single site form boundaries. `cells(47,9,11,.76) | histogram_scan(.026,0)` leaves about .052 lattice units of grout before warp or wear.
- `histogram_scan(input,position,width)` is a linear 0–1 ramp centered at position over the given nonnegative full width, clamped outside. Zero width means `input > position`. No global histogram or percentile calculation.
- `distance(input,cap)` returns the exact periodic Euclidean distance to the nearest foreground texel center, clipped to a positive cap **without** normalization. Empty → cap, full → zero. For inside distance on a binary mask use `distance(invert(mask),cap)`.
- `bevel(input,radius)` uses distance to the nearest background center divided by positive radius, clamped to `t` in [0,1], then `t²(3−2t)`. Empty → zero, full → one. See [bevel controls](#bevel-controls) for other profiles and outward relief.
- `edge_detect(input)` returns the maximum absolute difference from the four axial neighbors. A binary step marks both sides. No normalization or threshold.
- `slope_blur(input,guide,radius,samples)` averages the center and 1–32 additional equally spaced bilinear samples in the fixed uphill direction of the guide's centered one-pixel differences (divided by two). For radius `R` in pixels and gradient magnitude `g` per pixel, travel is `R * min(1,R*g)`. Radius parameter 0–0.25; zero or flat guide returns the center exactly. Mean only, no advection.
- `flood_fill(input)` labels four-connected foreground, including both seams, with one plus the component's minimum row-major index. Background is zero. At most `u32::MAX` pixels. `Run::get(name).unwrap().labels()` exposes the exact u32 plane; pixels are only a seed-zero random preview. Aliases and cached fields retain the plane. Other scalar operations consume the preview, not IDs, and don't propagate labels.
- `region_random(input,seed)` accepts only flood fill or an alias, checked when building the graph. It hashes the integer label and seed to [0,1); background stays zero. Shades can collide without merging components. IDs and therefore shades can change with resolution, edits or narrow joints closing on the sampled grid. These are raster components, not persistent analytic site IDs.

## Bevel controls

`bevel(input,radius,side=inward,profile=smooth,smoothing=0,width_map=1)` returns gray height in [0,1]. The two-argument form is unchanged. See the [comparison graph](../examples/bevel.strata).

- The gray input is binary at `input > .5`. For `inward`, background stays black; height starts from the normalized distance to background. For `outward`, foreground stays white; height starts from **one minus** the normalized distance to foreground. Distance is wrapped Euclidean center-to-center distance divided by local width and clamped to [0,1]. Call this low-to-high height `t`. No subpixel coverage or continuous signed contour. Empty masks stay zero and full masks stay one.
- Radius must be finite and positive (no other cap). Width in pixels is `radius * min(width,height) * clamp(width_map,0,1)`. The gray multiplier is sampled at the output texel, not at the nearest seed. Zero local width gives the hard binary mask; widths up to one texel also give a hard step. Sharp map changes can create abrupt shoulders.
- Profiles map `t` to height `y`: `linear` gives t, `round` gives √(t(2−t)), `smooth` gives t²(3−2t), `concave` gives t² and `convex` gives t(2−t). Side and profile take literal names. Numeric `smoothing` in [0,1] interpolates from y to y²(3−2y), easing the endpoints without blurring neighbors.
- For custom handles use `mask | bevel(.085,profile=linear) | curve(.12,.7,.85,.3)`. This keeps the [Bezier operation](adjust.md) separate and cacheable; no inline curve parameter. Handles outside the height range can produce overshoot.

## Implementation and cost

Independent Rust kernels in `src/stone.rs`, informed by the [research notes and credits](research/algorithms.md); no upstream implementation or asset imported. The EDT uses circular row scans and a three-period column lower envelope (method reference: [Felzenszwalb and Huttenlocher, 2012](https://theoryofcomputing.org/articles/v008a019/index.html)). Linear work, one f64 scratch plane plus a column hull for distance and bevel; only `nearest_source` requests site indices. Cells minimize projected bisector distance, expanding the candidate window until a triangle-inequality bound excludes farther sites. The padded site grid uses 16 bytes per point. Iterative flood fill adds four retained bytes per pixel plus a temporary index stack. The session retains all evaluated stages, including anonymous fields; no memory admission control. Start small. The CLI's 8192-per-axis limit is not a memory guarantee.

On an i5-11400H, rustc 1.100.0, release build predating worker threads, median wall time of five fresh CLI renders of `height` including startup and PNG writing was 77 ms at 256², 694 ms at 768² and 622 ms at 1024×512. These are local observations, not warm session timings or the full design benchmark. Reuse `Session` for edits; e.g. changing `lift` alone reuses the flood labels and shoulder.
