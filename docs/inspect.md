# Phase 1F: headless 3D inspection

```sh
cargo build --release
target/release/matdesk examples/cobblestone.matdesk --view quad 384 target/quad.png
target/release/matdesk examples/cobblestone.matdesk --view plane 512 target/plane.png 0 -75 1
```

`FILE|- --view sphere|cube|plane|tiled|quad WIDTH [HEIGHT] OUTPUT.png [YAW PITCH ZOOM]` uses the [six PBR bindings](pbr.md). Each dimension (1–4096) applies to textures and panels; omitted height defaults to width. Quad produces a 2×2 grid of panels, in reading order: sphere, rounded cube, grazing displaced plane, overhead 3×3 repeat. Output is sRGB8; use an existing parent directory. The render timer excludes loading, graph evaluation and PNG encoding.

`--view flat WIDTH [HEIGHT] OUTPUT.png` is the lit tile seen straight on, up to 8192 pixels per side, without camera, background or displacement. From the width alone it takes the proportions of `surface(width=,height=)`; both numbers together are used as they are. It is the picture that `look` shows with `view=flat`.

`--light behind` puts a bright overcast sky behind the material in every view and dims the studio in front, so that `transmission` shows as in a window by day. The default, `front`, shows glass over a checkered board that is not part of the maps. In `look` the same choice is `light`, and an export of a material with `transmission` holds both pictures, `preview.png` and `preview_backlit.png`.

For a picture with light that bounces, a lens and lamps, see [the finished picture](final.md).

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

`--light even` is a gray dome with one soft box and no window that burns out: the same for every material, for colors and roughness beside each other. `--light chart` is for frosted and patterned glass: behind it stand a red ball and bars that nearly touch it, and a blue ball and bars far behind it. Roughness blurs by distance, so satin glass still shows the near ones, while an opaque surface shows neither. Around a 3D view they stand uncovered, to compare. Thickness and refraction come from `surface(...,ior=,thickness=)`. `--exposure -1` halves the light of any view, `1` doubles it. Neither touches the maps.

Only geometry and pixels are rebuilt. Quad borrows the same maps across panels; separate CLI invocations start fresh.

## Several pictures in one run

```sh
matdesk tiles.matdesk --batch out sphere=512 flat=1024 tiled=512 pbr=1024 pbr=2048 'low:final=1024x768 pitch=8 samples=64'
```

Every item is the same, byte for byte, as its own command would make it, but steps of the same size are made once, and what does not depend on the size, such as where the pieces of a pile lie, once for all. Kinds are sphere, cube, plane, tiled, quad, flat, sprite, pbr and final. `NAME:` in front names the file or folder; without it a view is `sphere.png` and maps go to `pbr_1024/`. `batch.json` lists the items in the order of the command with path, pixels and settings.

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
| `high_poly` | A model does not find its [high poly](models.md#high-poly) in some places, or only far away, or by no name. Names the objects and where in the layout. |
| `seam` | The edges of an output do not meet when the tile repeats. Names the outputs, the sides, the step that breaks it and what would keep it. See [below](#seams). |
| `unused` | No declared output needs the binding. |

An orange frame marks the step on the sheet. `flat` is also checked on every ordinary render at its real size, and printed to stderr as `matdesk: warning: line 26, rust_mask (*): 0 everywhere, although its inputs vary`, or as one `{"warning":{...}}` object per line with `--error-format json`. The render still succeeds. A constant such as `metallic = 0` never warns, and neither does a product with a parameter at 0, such as `hairs*$fuzz` with the control turned off.

`seam` is checked on every render too, for the outputs of that render.

`FILE --seams SIZE [--json]` puts figures beside that answer: for every map how much it changes across the border, in steps of 8 bits, next to the mean and the largest change between lines inside. A joint that lies on the border changes as much as the joints inside do, and on a nearly even map any ratio is large, so the figures alone do not tell. `cut` comes from the neighboring tile and does.

In Rust, use `Session::seam_report`, `Session::steps`, `Session::seams`, `Steps::sheet` and `Run::warnings`.

### Pieces

A region step also says how many regions it has and how large they are: the width and height of their boxes, the smallest, the middle and the largest, in millimeters where the document has `surface(width=,height=)`. It shows at once that a paving stone meant to be 250 mm wide came out 246 by 328.

### Seams

```text
matdesk: warning: line 4, grain (rotate): breaks the tile. The edges of height, normal do not meet, left to right or top to bottom. Turns of 90 degrees keep the tile. ...
```

The check does not measure how strong an edge looks. It renders the same steps for the neighboring tile, at 127×127 whatever the size of the render, and compares where the two begin. A joint or a change of brick on the border is the same in both and never warns. Other things it knows:

- A cut that a warp or a move carries into the tile, or that a filter softens, still counts. A Gaussian blur of .03 or more hides it.
- Stamps and the pattern of `region_map` are finite pictures and need not repeat.
- A ramp such as `u()*3` is a coordinate. It warns only as a map of a material.
- Folds such as `abs(u()-.5)` and shapes that end before the border are fine.

It takes pictures bound from files as they are, and does not see the cut that `region_gradient` has inside a region that circles the tile. `--compare` and the `tiled` view show those.

## Conventions and limits

- Bilinear periodic sampling with texel centers at half offsets. U right, V down, tangent +Y up (`N × T`). The sphere wraps twice around longitude and once pole to pole, with polar distortion. Each cube face gets one tile; face seams can be visible.
- Both planes displace actual vertices by `(clamp(height,0,1) − .5) × .022` tile widths along local +Z, matching the example normal scale. Grid divisions per side equal the shorter panel dimension clamped to 32–384. The depth buffer resolves overlaps. Shading uses the original tangent frame to avoid counting the height slope twice; supply a corresponding normal map. Sphere and cube use normal shading only.
- The sphere is displaced by the height map at the depth that `surface` states, one ray per pixel, so there is no mesh to see. The outline, overlaps and shadows in deep joints are those of the real relief. Without a `surface` line height 1 is 2.2 % of the tile above 0. Near the poles, where the tile comes together, the relief levels out. `plane` and `tiled` use a grid of up to 384 cells per axis times the detail; the cube stays smooth.
- `--displace N` exaggerates the relief of these views: 1 is the real depth, 0 leaves a smooth shape, 20 is the limit. `--detail N` sets how closely the sphere and the grid follow the map, from .25 to 4; 1 is the quick default. The MCP tool `look` has both as `displacement` and `detail`. Neither changes a map or `material.json`.
- Surfaces stand in a small studio: a sky over a dark floor, a tall window to the upper left and a strip of light behind on the right. Smooth ones mirror it, rough ones blur it, metals tint it and every surface mirrors more at a grazing angle. It is computed in `src/studio.rs` without an image file or samples. Planes that face the viewer reflect like a floor seen at an angle; a horizon line would otherwise cut through the picture. Judge water, lacquer and metal on the sphere or the tilted plane. Not a physical BRDF. No cast shadows, no reflection of the surface in itself, antialiasing, mipmaps or arbitrary meshes. Fine detail may alias at grazing angles or in repeats; highlights can clip.

Original Rust implementation, rasterized in parallel horizontal bands; no upstream code, shaders or assets copied. See [research credits](research/README.md). No new dependencies.
