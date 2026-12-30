# Phase 1F: headless 3D inspection

```sh
cargo build --release
target/release/matdesk examples/cobblestone.matdesk --view quad 384 target/quad.png
target/release/matdesk examples/cobblestone.matdesk --view plane 512 target/plane.png 0 -75 1
```

`FILE|- --view sphere|cube|plane|tiled|quad WIDTH [HEIGHT] OUTPUT.png [YAW PITCH ZOOM]` uses the [six PBR bindings](pbr.md). Each dimension (1–4096) applies to textures and panels; omitted height defaults to width. Quad produces a 2×2 grid of panels, in reading order: sphere, rounded cube, grazing displaced plane, overhead 3×3 repeat. Output is sRGB8; use an existing parent directory. The render timer excludes loading, graph evaluation and PNG encoding.

Single views accept all three camera numbers together. Orthographic camera at +Z, +Y up; rotate the object about Y then X in degrees, then scale the framing (0.01–20, may crop). Positive yaw moves the front right, positive pitch moves it down. Defaults: cube `32 24 .67`, plane `0 -61 1`, otherwise `0 0 1`. Back faces are culled; a plane seen from behind may disappear.

For camera sweeps, keep one evaluated run alive in Rust:

```rust
use matdesk::inspect::{MAPS, Material, View};
let run = session.evaluate(&MAPS, 512, 320)?;
let mat = Material::new(&run)?;
for yaw in [10., 30., 50.] {
    let mut camera = View::Cube.camera();
    camera.yaw = yaw;
    let rgb = mat.render(View::Cube, 384, camera)?;
    // Consume row-major RGB bytes here.
}
```

Only geometry and pixels are rebuilt. Quad borrows the same maps across panels; separate CLI invocations start fresh.

## Every step at once

```sh
target/release/matdesk examples/leaf_litter.matdesk --steps 192 target/steps.png
```

Renders every binding of the document at SIZE×SIZE and puts them on one sheet in the order of the text, each with its name and value range, followed by the lit preview. Fields that leave 0–1 or use only a narrow band of it are stretched to fit, which the range shows; maps are shown as written. Paths and layouts have no picture. The report on stdout lists the same steps with lowest, highest and mean value, then the warnings. Leave the PNG out for the report alone, or add `--json` for one object. Sizes from 32 to 1024 are allowed; 192 keeps a sheet of 30 steps readable. Works with `--set`, `--bitmap` and `--watch`.

| Warning | Meaning |
|---|---|
| `flat` | A step came out the same everywhere although its inputs vary, such as a mask that is all black. Reported at the step where it starts, not for all that follow. |
| `sparse` | All but 0.2% of the tile has one value. |
| `clipped` | More than 0.5% of a map lies outside 0–1 and will be cut off on export. |
| `weak` | The normal map is so shallow that an 8-bit file rounds it to flat. |
| `unused` | No declared output needs the binding. |

An orange frame marks the step on the sheet. `flat` is also checked on every ordinary render at its real size, and printed to stderr as `matdesk: warning: line 26, rust_mask (*): 0 everywhere, although its inputs vary`, or as one `{"warning":{...}}` object per line with `--error-format json`. The render still succeeds. A constant such as `metallic = 0` never warns.

In Rust, use `Session::steps`, `Steps::sheet` and `Run::warnings`.

## Conventions and limits

- Bilinear periodic sampling with texel centers at half offsets. U right, V down, tangent +Y up (`N × T`). The sphere wraps twice around longitude and once pole to pole, with polar distortion. Each cube face gets one tile; face seams can be visible.
- Both planes displace actual vertices by `(clamp(height,0,1) − .5) × .022` tile widths along local +Z, matching the example normal scale. Grid divisions per side equal the shorter panel dimension clamped to 32–384. The depth buffer resolves overlaps. Shading uses the original tangent frame to avoid counting the height slope twice; supply a corresponding normal map. Sphere and cube use normal shading only.
- Linear studio approximation: upper-left key, rim, sky/ground reflection, roughness-dependent highlight, metallic tint and AO. Not a physical BRDF. No cast shadows, antialiasing, mipmaps or arbitrary meshes. Fine detail may alias at grazing angles or in repeats; highlights can clip.

Original Rust implementation, rasterized in parallel horizontal bands; no upstream code, shaders or assets copied. See [research credits](research/README.md). No new dependencies.
