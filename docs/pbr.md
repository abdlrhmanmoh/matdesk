# Phase 1E: editing and baking cobblestone

> **Phase 1E reference.** Export channels, node conventions and map semantics below remain current; current runtime options, cache scope and worker threads are in [README](../README.md) and [decisions](decisions.md).

```sh
cargo build --release
time target/release/matdesk examples/cobblestone.matdesk --pbr 768 768 target/pbr
target/release/matdesk examples/cobblestone.matdesk wear 512 320 target/wear.png
```

The first render evaluates six named targets together and writes those names plus `preview.png` and [`material.json`](#files-for-an-importer) to the directory. It creates directories and replaces same-name files; writes are not atomic. Use a fresh destination if previous results matter. `-` still reads stdin. Single-node renders write scalar gray8 as before (even `height`), RGB as sRGB8 and normals as RGB8 data.

|Required graph binding|PNG interpretation|
|---|---|
|`base_color`|RGB8, sRGB transfer from linear color|
|`normal`|RGB8 tangent XYZ, signed components mapped by `0.5*n+0.5`; flat is (128,128,255). [16 bits](#bit-depth) on request|
|`ao`, `roughness`, `metallic`|linear gray8; white means unoccluded, rough, metallic respectively|
|`height`|linear gray16, 0 low to 1 high, no physical units embedded|

Three more maps are written when the graph declares them as outputs. A plain binding of the same name stays internal.

|Optional `out`|PNG interpretation|
|---|---|
|`opacity`|linear gray8, white is solid|
|`emissive`|RGB8, sRGB transfer from linear color; set the strength in the renderer|
|`subsurface`|linear gray8, white lets the most light through|
|`transmission`|linear gray8, white is as clear as glass|
|`anisotropy`|linear gray8, how far the highlight is drawn out|
|`anisotropy_rotation`|linear gray8, its direction as a share of a full turn|
|`coat_weight`|linear gray8, white is fully under a clear coat|
|`coat_roughness`|linear gray8, roughness of the coat; .03 without the map|
|`sheen_weight`|linear gray8, how much light fibers catch|
|`sheen_roughness`|linear gray8, how far it spreads from the edge; .5 without the map|
|`sheen_color`|RGB8, sRGB transfer; white without the map|
|`film_weight`|linear gray8, share of the light that a thin film or inner plates send back|
|`film_thickness`|linear gray8, white is 1 micrometer; .22 without the map|
|`film_normal`|RGB8 tangent XYZ like `normal`, where the plates lie another way than the surface|

`preview.png` and the 3D views add the glow and show cutouts over a neutral gray. See the [leaf card](../examples/leaf_card.matdesk). A graph that is only a cut-out picture is a [sprite](sprites.md).

`anisotropy` and `anisotropy_rotation` are for brushed metal, hair and satin. 0 mirrors the same every way. The direction is the one in which the highlight is stretched, counted from u towards the top of the tile, which is across the brushing: .25 for metal brushed along u, 0 along v. It is the way of the Anisotropic and Anisotropic Rotation inputs of Blender's Principled BSDF with a tangent from the UV map. Both the quick views and the finished picture show it. The `gltf` target packs both into one file, as `KHR_materials_anisotropy` has it. See the [brushed steel](../examples/brushed_steel.matdesk).

`coat_weight` puts a clear layer over everything else: varnish on wood, resin over carbon fiber, car paint, glaze. It mirrors by itself, with its own roughness and an index of 1.5, and it is smooth: it fills the relief of the normal map, while the surface below keeps its own. It takes from the surface what it mirrors. `sheen_weight` is the light of fibers that stand up, in suede, velvet, felt and wool, seen most where the surface turns away. Nothing of either is in `base_color`. Names and meaning are those of the Coat and Sheen inputs of Blender's Principled BSDF. The `gltf` target packs them as `KHR_materials_clearcoat` and `KHR_materials_sheen` have them. 0, or no such map, leaves every picture as it was, to the byte. See the [carbon fiber](../examples/carbon_fiber.matdesk) and the [suede](../examples/suede.matdesk). Where a spot lets light through by `transmission`, the coat shows only on the rest.

`film_weight` is for colors that no pigment makes and that change with the angle: oil on water, tempered steel, anodized titanium, beetle shells, and the flash of labradorite and opal. Light from both faces of a film meets itself, and its color follows from `film_thickness`, in micrometers, and from the view: about .1 is white, .2 deep blue, .24 sea green, .28 gold, .32 copper, more repeats them paler. With `film_normal` the mirror is inside and leans by itself, so each crystal lights up and goes out on its own when the camera or a lamp moves. It is as rough as the surface. `film_thickness` times 1000 is the Thin Film Thickness in nanometers of Blender's Principled BSDF; the leaning plates have no input there. This is a model of three colors and not of the whole spectrum. See the [labradorite](../examples/labradorite.matdesk).

Three maps deal with light that is not simply reflected. `opacity` cuts holes: where it is black there is nothing, as between the leaves of a card. `transmission` is glass, clear water, gems and clear plastic: the surface is there, mirrors the room and shows what lies behind it, tinted by `base_color` and blurred by `roughness`. `subsurface` is light that enters and leaves nearby, as in wax, skin, marble and leaves.

```text
surface(width=.5,height=.5,depth=.004,ior=1.5,thickness=.006)
out transmission = 1-frame
```

`ior` is the refractive index, 1.5 if left out: 1.33 for water, 1.5 for glass, 1.77 for sapphire, 2.42 for diamond. `thickness` in meters is what lies behind the surface; zero, the default, is a thin sheet. Both go into `material.json` under `transmission` when the material has that map. The preview shows such materials in front of a checkered board.

Light that goes into a `subsurface` material comes out on the other side too. `--light behind` shows that in the quick views, and a final picture with a lamp behind the thing does. In the other lights of the quick views nothing comes from behind, and they stay as they were. `thickness` says how thick the wall is, and `scatter`, .002 if left out, how far light goes inside before it turns, both in meters: a sheet passes half of the light, and a wall of many times `scatter` nearly none, and deeper in color. Wax and marble have some 1 to 5 mm.

```text
surface(width=.12,height=.12,depth=.0008,thickness=.003,scatter=.003)
out subsurface = 1
```

See the [beeswax](../examples/beeswax.matdesk), and for glass the [window with raindrops](../examples/wet_window.matdesk).

All channels clamp to [0,1] and round at output. Choose sRGB on import for base color and preview only; don't rely on PNG metadata. The preview uses the floating maps, not quantized files.

## Real-world size

State the size of one tile and the depth of its relief in meters, on a line of its own:

```text
surface(width=1.2,height=.8,depth=.01)
out normal = normal(height,$surface.scale,aspect=$surface.aspect)
out ao = ao(height,$surface.scale,aspect=$surface.aspect)
```

- `width` and `height` are the size of the tile. `depth` is the distance from height 0 to height 1. Values are literals or header `$parameters`, from a micrometer up.
- `$surface.scale` is depth divided by tile height, and `$surface.aspect` is width divided by height: exactly what `normal`, `ao` and `curvature` expect. Slopes then come out right for the stated size, and equal depths look alike across materials. They work wherever a literal does, also as an argument of a graph call.
- `$surface.width`, `$surface.height` and `$surface.depth` are the values themselves, in meters.
- Each graph sees only its own `surface`. Pass the scale to an imported graph that needs it. A patch keeps the size of the open document.
- The size does not resize patterns. Seven board rows on a tile one meter high are boards of about 14 cm; change the count or the size until that is right.
- For displacement in a renderer, scale the height map by `depth` with its zero at black. Map one tile to `width` by `height` of the surface.

The line is optional and changes nothing by itself. `--interface` and `Session::surface` report it.

## Bit depth

Steps hand 32-bit floats to each other, so nothing is rounded inside a graph unless you ask for it. Two settings exist: one inside the graph and one for the files.

### On a node

Every call that returns a gray, color or normal field takes `bits=8`, `bits=16` or `bits=32`. For an expression, use the node of the same name:

```text
grain = noise(3,64,bits=16)
mask = (grain-.4)*3 | bits(8)
cloth = @Fabric(repeats=19,bits=16)
```

The step then holds exactly what a file of that depth would, and everything after it works with that.

|Result|What 8 and 16 bits do|
|---|---|
|gray|cut to 0..1, then 256 or 65,536 even levels|
|color|cut to 0..1 and rounded as sRGB, as color files are|
|packed data from `rgb_channels` or `normal_encode`|cut and rounded without the sRGB curve; elsewhere `bits(x,8,data=on)`|
|normal|rounded as in a normal map, then made unit length again|

- `bits=32` is the default and changes nothing: negative values and values above 1 stay.
- 8 and 16 bits cannot hold such values. When more than 0.5% of a step is cut off, a render warns and names the line.
- Lowering the depth inside a graph only loses precision. It is there to match another program, to make steps on purpose, or to set how a map is saved.
- Regions, layouts and paths have no depth and refuse the setting. A graph with several outputs refuses it too, since some may be numbers such as a row: set it on one, `b.edge | bits(16)`. The steps inside a called graph keep their own settings.
- A graph that already has a parameter named `bits` keeps it.

### In the files

```sh
target/release/matdesk examples/marble/slab.matdesk --bits normal=16 --bits roughness=16 --pbr 2048 2048 target/marble
target/release/matdesk examples/marble/slab.matdesk height 2048 2048 target/height.png --bits 16
```

The first of these that applies decides for each file:

1. `--bits NAME=8|16` for one map.
2. `--bits 8|16` for all files of the run.
3. `bits=` on the step itself, also through `out name = step`. 32 is saved as 16, the most a PNG holds.
4. The usual: 16 for `height` in a material export, 8 for everything else.

Use 16 for normals and roughness of polished, wet or lacquered surfaces, where 8-bit steps show as blotches in reflections, and for any map or mask that will be graded or baked again. Files grow several times: the normal map of the oak planks goes from 2.4 MB to 15.5 MB at 2048 x 2048. A finer file does not bring back what a step has lost. The preview always has 8 bits. `--normal16` is the same as `--bits normal=16`. There is no 32-bit file format, since PNG has none.

## Files for an engine

Without further options an export has one file per map under the map's own name, with green up in the normal map. That is what Blender and most renderers want. `--target` writes what another program reads:

```sh
target/release/matdesk examples/marble/slab.matdesk --target unreal --pbr 2048 2048 target/marble
```

|`--target`|Files|Normal|
|---|---|---|
|`blender`|One per map, the default|OpenGL|
|`gltf`|`X_baseColor`, `X_normal`, `X_occlusionRoughnessMetallic`|OpenGL|
|`godot`|`X_albedo`, `X_normal`, `X_orm`|OpenGL|
|`unreal`|`T_X_BC`, `T_X_N`, `T_X_ORM`|DirectX|
|`unity`|`X_BaseMap`, `X_NormalMap`, `X_MaskMap`|OpenGL|
|`specgloss`|`X_diffuse`, `X_specular`, `X_glossiness`, `X_normal`, `X_ao`|OpenGL|

`X` is the name in the graph header, or else that of the file. Height and optional maps follow under names of the same kind, and `material.json` lists every file with its role, color space, depth and channels.

- **ORM** holds ao in red, roughness in green and metallic in blue, without a color curve. Turn sRGB off for it in the engine, as for every file marked `linear`.
- **Unity's mask map** holds metallic in red, ao in green, .5 in blue (the mask of a detail map, neutral) and smoothness, 1 - roughness, in alpha. HDRP takes it as its mask map. In URP and the built-in pipeline assign it to both Metallic and Occlusion, with smoothness from the metallic alpha.
- **Opacity** goes into the alpha of the color for glTF, Godot and Unity. The others get a file.
- **Specular and glossiness** are converted: diffuse is `base_color*(1-metallic)`, specular is `.04*(1-metallic)+base_color*metallic`, both saved as sRGB, and glossiness is `1-roughness`.
- **DirectX** normals differ in green only, which is one minus the OpenGL value.

For a program that is not listed: `--normals directx`, `--gloss` for glossiness in place of roughness, and `--pack NAME=A,B,C` or `A,B,C,D` for any mix of channels from gray maps, steps, `1-step` and numbers. `--pack orm` is short for `orm=ao,roughness,metallic`. Packed files come on top of the others.

```sh
target/release/matdesk FILE --normals directx --pack mrs=metallic,ao,0,1-roughness --bits mrs=16 --pbr 2048 2048 OUT
```

Packed files have 8 bits unless `--bits` names them by role, such as `orm`, `mask` or the name of the pack. Where a graph has no ao, opacity or metallic, a pack fills in 1, 1 and 0 and says so.

The layouts follow the public documentation of [glTF](https://registry.khronos.org/glTF/specs/2.0/glTF-2.0.html#materials), [Unity](https://docs.unity3d.com/Packages/com.unity.render-pipelines.high-definition@17.0/manual/Mask-Map-and-Detail-Map.html), [Godot](https://docs.godotengine.org/en/stable/tutorials/3d/standard_material_3d.html) and [Unreal](https://dev.epicgames.com/documentation/en-us/unreal-engine/using-texture-masks-in-unreal-engine). File names are common habits, not requirements.

## Files for an importer

`material.json` describes an export so that a script need not guess: graph name, pixel size, `surface` in meters or `null`, normal convention, parameter values as written, and for each map its file, `srgb` or `linear` color and actual bit depth. It holds no paths outside the directory. Rust callers get the same text from `Session::manifest` and the list of maps from `Session::maps`.

## Nodes and edits

- `rgb(r,g,b)` broadcasts finite **linear** components. For example, sRGB 0.5 corresponds to about 0.214 linear. The Rust API exposes `srgb_to_linear` and `linear_to_srgb`.
- `gradient_map(input,low,high)` linearly mixes two RGB fields using a clamped scalar input. `gradient_stops(input,position,color,...)` generalizes this to 2–64 linear RGB stops; `grayscale(input)` converts Color to Gray with Rec.709 luminance, and `blend_mode(a,b,mask,mode)` adds component blend modes. See [math and adjustments](adjust.md). `blend(a,b,mask)` accepts either two colors or two scalars and a scalar mask. No implicit luminance, normal blending or gamma conversion. All filters below also accept piped input.
- `normal(input,scale,filter=central,aspect=1)` defaults to a unit UV square regardless of raster aspect. Set positive `aspect` to physical width divided by height. Scale is elevation per unit input in tile heights (example: .022, or 22 mm on a 1 m tile). With U right, V down, use normalized `(-scale*dH/dU/aspect, +scale*dH/dV, 1)` for tangent +X right, +Y up, +Z outward. Central differences use width and height independently. Invert green for Y-down consumers.
- `ao(input,scale,aspect=1)` estimates obstruction in four axial directions at integer offsets `max(1,floor(density/divisor))` for divisors 128,64,32,16. Densities are width/aspect and height in texels per physical tile height. Horizontal taps stop at half a tile (at least one texel). It averages the sine of the highest positive elevation angle per direction and subtracts from one. Same scale units; tune independently for contrast. Sparse sampling can miss thin or diagonal features.
- `curvature(input,scale,aspect=1)` clamps `0.5 - scale * Laplacian(H)` using axial second differences in physical tile-height units. The horizontal term divides the UV second derivative by aspect squared. Bright ridges, dark valleys. This is an edge accent, sensitive to resolution and noise, not geometric mean curvature. All three stencils wrap both axes and require finite nonnegative scale.
- `convexity(input,radius,scale,aspect=1)` finds edges and hollows of a chosen width: above .5 on edges that would wear, below .5 where dirt collects, .5 on flats and even slopes. `radius` is a fraction of the tile height. Grain much finer than the radius is ignored, which `curvature` cannot do. Use the same scale and aspect as `normal`; raise the scale for a stronger mask. `convexity(height,.01,$surface.scale) | smoothstep(.6,.85)` is an edge mask.
- `occlusion(input,radius,scale,aspect=1)` is soft ambient occlusion from sixteen directions out to `radius`, with nearby obstacles counting most. White is open, as in `ao`. Use a radius of .02 to .05 for joints and .1 to .2 for large forms, and prefer it over `ao` in new materials.

Edit `basalt` endpoints to change the stone palette, `wear` for lip highlights, or `roughness` for broad versus sharp reflections. `metallic = 0` is an editable dielectric constant. In a live Session, patching just `basalt` leaves height, AO, normals and roughness cached. Read scalar outputs with `Run::get`, linear RGB with `Run::color` and signed XYZ with `Run::normal`; aliases preserve type. Requesting just `height` skips downstream work. `evaluate()` retains fields and ancestors at full resolution; `evaluate_outputs()` keeps only targets in the run, so start small; the CLI dimension cap isn't a memory budget.

## Normals and channels

[Editable comparison](../examples/channels.matdesk) · [Flat, ramp, ridge, seam and conversion tests](../tests/channels.rs)

- `normal(height,scale,filter=central)` retains the original wrapped central differences. `filter=sobel` smooths each derivative across the perpendicular direction with weights 1:2:1 before normalization. It suppresses some single-texel noise but can soften small relief. Both use UV derivatives, +Y up and +Z out. For a vertical ridge the normal tips left on its left face, right on its right face and is flat at a symmetric crest. Existing AO and curvature are unchanged.
- `normal_combine(base,detail)` rotates a detail normal from flat +Z onto the base normal, preserving unit length. Order matters. The rotation follows the shortest arc; for the exactly opposite base (-Z) it uses a half turn around +X. A flat detail leaves the base intact.
- `normal_encode(input,green=up)` produces linear **Color** components in [0,1]. `normal_decode(input,green=up)` clamps a linear RGB field, expands [0,1] to [-1,1] and normalizes to **Normal**. Midgray on all channels gives flat +Z. Specify `green=down` on either boundary to reverse the encoded Y direction. Internal normal fields always use +Y up.
- `channel(input,component)` extracts `red`, `green` or `blue` from Color. `rgb_channels(red,green,blue)` assembles three gray fields. Neither operation clips or changes transfer functions. They never implicitly convert a Normal.

**Export:** encoding to Color is for working with channels inside a graph. A regular Color PNG applies the sRGB transfer. Export the typed Normal for raw normal data; decoding with the same convention restores the internal orientation. The standard PBR normal export remains +Y up. To write raw encoded RGB without the sRGB transfer, use [--data](raster.md#packing-and-output).

## Height-aware material mixing

[Layered plates](../examples/layers.matdesk) imports [HeightMix](../examples/materials/height_mix.matdesk), a reusable graph with typed gray, color and normal sockets. Run `cargo run -- examples/layers.matdesk --pbr 384 256 target/layers` and inspect `weight` separately. Use matching height units and scale on both sides. All six PBR outputs share the same weight; changing one tint can reuse the weight and relief.

- `height_mask(a,b,mask,contrast=4)` clamps the starting coverage to [0,1]. At an interior coverage t, multiply the B:A odds `t/(1-t)` by `2^(contrast*(b-a))`. The output is the new B fraction. With contrast 4, a .25 height advantage doubles the odds: .5 becomes about .667. Equal heights or zero contrast keep the mask. Contrast must be nonnegative. Fully exposed A or B stays unchanged, even for extreme heights. Use a downstream scan for a harder transition.
- `blend(a,b,weight)` interpolates matching gray or linear RGB inputs. `normal_mix(a,b,weight)` interpolates two typed normals, then normalizes; exact cancellation falls back to +Z. Use this for a crossfade rather than `normal_combine`, which layers detail. Blending existing normals is not the same as recomputing derivatives of the final height. Recompute if the height transition itself should create relief.

[Tests](../tests/layers.rs) cover opposing normals, extreme odds, shared weights and tint-only edits.

## Preview and scope

`shade` uses an upper-left directional light, ambient fill and the [studio](inspect.md) that surfaces mirror as roughness and metallic allow. The angle of the reflections is that of a floor and the same for every texel, so the preview of a tile repeats like its maps. AO darkens the result. This is an inspection aid, not an energy-conserving renderer: no displacement, shadows, tone mapping or mesh tangents. Highlights may clip. Non-square images still describe one square tile and appear stretched at native aspect.

One local 768×768 release CLI run at the time of this phase took **0.829 s wall** including graph parsing, evaluation, shading and all seven PNG writes, excluding compilation. This is a historical spot check, not the research benchmark. Evaluation still walks nodes in dependency order, while individual kernels and inspection bands use scoped worker threads; there is no parallel node scheduler, physical material record, alpha compositing or transactional export yet. Original Rust kernels and graph; see the [research index](research/README.md) for prior art and upstream credits. No upstream shader or asset was copied.
