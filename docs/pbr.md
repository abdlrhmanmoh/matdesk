# Phase 1E: editing and baking cobblestone

> **Phase 1E reference.** Export channels, node conventions and map semantics below remain current; current runtime options, cache scope and worker threads are in [README](../README.md) and [decisions](decisions.md).

```sh
cargo build --release
time target/release/matdesk examples/cobblestone.matdesk --pbr 768 768 target/pbr
target/release/matdesk examples/cobblestone.matdesk wear 512 320 target/wear.png
```

The first render evaluates six named targets together and writes those names plus `preview.png` to the directory. It creates directories and replaces same-name files; writes are not atomic. Use a fresh destination if previous results matter. `-` still reads stdin. Single-node renders write scalar gray8 as before (even `height`), RGB as sRGB8 and normals as RGB8 data.

|Required graph binding|PNG interpretation|
|---|---|
|`base_color`|RGB8, sRGB transfer from linear color|
|`normal`|RGB8 tangent XYZ, signed components mapped by `0.5*n+0.5`; flat is (128,128,255)|
|`ao`, `roughness`, `metallic`|linear gray8; white means unoccluded, rough, metallic respectively|
|`height`|linear gray16, 0 low to 1 high, no physical units embedded|

All channels clamp to [0,1] and round at output. Choose sRGB on import for base color and preview only; don't rely on PNG metadata. The preview uses the floating maps, not quantized files.

## Nodes and edits

- `rgb(r,g,b)` broadcasts finite **linear** components. For example, sRGB 0.5 corresponds to about 0.214 linear. The Rust API exposes `srgb_to_linear` and `linear_to_srgb`.
- `gradient_map(input,low,high)` linearly mixes two RGB fields using a clamped scalar input. `gradient_stops(input,position,color,...)` generalizes this to 2–64 linear RGB stops; `grayscale(input)` converts Color to Gray with Rec.709 luminance, and `blend_mode(a,b,mask,mode)` adds component blend modes. See [math and adjustments](adjust.md). `blend(a,b,mask)` accepts either two colors or two scalars and a scalar mask. No implicit luminance, normal blending or gamma conversion. All filters below also accept piped input.
- `normal(input,scale)` assumes the unit UV square regardless of raster aspect. Scale is elevation per unit input in tile widths (example: .022, or 22 mm on a 1 m tile). With U right, V down, use normalized `(-scale*dH/dU, +scale*dH/dV, 1)` for tangent +X right, +Y up, +Z outward. Central differences use width and height independently. Invert green for Y-down consumers.
- `ao(input,scale)` estimates obstruction in four axial directions at integer offsets `max(1,floor(axis_size/divisor))` for divisors 128,64,32,16. It averages the sine of the highest positive elevation angle per direction and subtracts from one. Same scale units; tune independently for contrast. Sparse sampling can miss thin or diagonal features.
- `curvature(input,scale)` clamps `0.5 - scale * Laplacian(H)` using axial second differences in UV units. Bright ridges, dark valleys. This is an edge accent, sensitive to resolution and noise, not geometric mean curvature. All three stencils wrap both axes and require finite nonnegative scale.

Edit `basalt` endpoints to change the stone palette, `wear` for lip highlights, or `roughness` for broad versus sharp reflections. `metallic = 0` is an editable dielectric constant. In a live Session, patching just `basalt` leaves height, AO, normals and roughness cached. Read scalar outputs with `Run::get`, linear RGB with `Run::color` and signed XYZ with `Run::normal`; aliases preserve type. Requesting just `height` skips downstream work. `evaluate()` retains fields and ancestors at full resolution; `evaluate_outputs()` keeps only targets in the run, so start small; the CLI dimension cap isn't a memory budget.

## Preview and scope

`shade` uses a front-facing view, upper-left directional light, ambient fill, diffuse and roughness-controlled Blinn highlights tinted by metallic. AO darkens the result. This is an inspection aid, not an energy-conserving renderer: no displacement, shadows, environment reflections, tone mapping or mesh tangents. Highlights may clip. Non-square images still describe one square tile and appear stretched at native aspect.

One local 768×768 release CLI run at the time of this phase took **0.829 s wall** including graph parsing, evaluation, shading and all seven PNG writes, excluding compilation. This is a historical spot check, not the research benchmark. Evaluation still walks nodes in dependency order, while individual kernels and inspection bands use scoped worker threads; there is no parallel node scheduler, physical material record, alpha compositing or transactional export yet. Original Rust kernels and graph; see the [research index](research/README.md) for prior art and upstream credits. No upstream shader or asset was copied.
