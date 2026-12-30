# Matdesk graphs

A graph is a text file that turns into seamless PBR maps. One `name = expression` per line, in any order; `#` starts a comment. Every value is a field over one tile that wraps at its edges.

```text
matdesk 1
graph WornPlaster(
  seed: int = 7 "Pattern variation",
  wear: number 0..1 = .4 "How much paint has come off"
)
# Real size of one tile in meters. depth is the distance from height 0 to height 1.
surface(width=1,height=1,depth=.004)

body = fractal($seed,4) | auto_levels()
grain = fractal(31,180,octaves=3,roughness=.8)
chips = fractal(12,7) | auto_levels() | smoothstep(.62,.66)
bare = chips * smoothstep($wear,.2,.5)
paint = blend(srgb(172,160,138),srgb(196,186,164),body)
plaster = blend(srgb(150,132,112),srgb(176,160,140),grain)

out height = .6 + body*.12 + grain*.03 - bare*.3
out normal = normal(height,$surface.scale,filter=sobel,aspect=$surface.aspect)
out ao = occlusion(height,.03,$surface.scale)
out base_color = blend(paint,plaster,bare)
out roughness = .55 + bare*.3 + body*.08
out metallic = 0
```

- **Recolor from outside.** The complete materials declare their colors as parameters, so `set` can change them: `{"brick_mid": "srgb(60,90,140)"}`.
- **Maps.** A material needs `out` lines named base_color, normal, ao, roughness, metallic and height. opacity, emissive, subsurface and transmission are optional.
- **Light through a material.** `opacity` cuts holes, as in leaves on a card or a wire mesh. `transmission` is glass, clear water and gems: white is clear, `base_color` tints it, `roughness` frosts it, and `surface(...,ior=1.33)` sets the refractive index, 1.5 for glass by default. `subsurface` is the glow of wax, skin, marble and leaves.
- **Types.** gray, color, normal, region, path and layout do not mix by themselves. `+ - * /`, `min` and `max` work on gray. Use `blend` to mix colors by a mask and `gradient_stops` to color a gray field.
- **Color.** `srgb(180,105,75)` takes the 0..255 values of a color picker. `rgb(.45,.14,.07)` is linear. Real surfaces rarely go below 0.02 or above 0.8 linear.
- **Pipes.** `x | f(a)` is `f(x,a)`. A literal number works where a field is expected.
- **Parameters.** `$name` reads a header parameter wherever a literal number can stand. Arithmetic is not allowed there. Shift the field instead: `smoothstep(loss-$amount,0,.01)` moves an edge over the whole range of the parameter.
- **Colors and maps as parameters.** `paint: color = srgb(150,40,30) "Paint"` and `dirt: gray = 0 "Where dirt gathers"` in the header are fields with a default. Use them by bare name, without `$`. Callers pass a color, a number or a whole field: `@Plate(paint=srgb(20,60,120),dirt=grime)`. Expose every main color of a material this way.
- **Ready graphs** start with `@`: `b = @Bricks(columns=6,alternate=6,rows=12)`, then `b.edge`, `b.id`, `b.column`. A graph with one output is used directly.
- **Noise.** `fractal` is the natural one, with detail down to the pixel and `style=billow` or `ridged`. `voronoi` gives cells. Use them instead of noise, fbm and worley, which show squares or soft blobs.
- **Per piece variation.** `random(b.column,b.row,3)` gives each brick its own value. For flood-filled shapes and stamps, `region_random` gives a shade, `region_color` a color, `region_gradient(...,random=360)` a tilt, `region_map(...,fit=tile,random_turn=360,random_shift=1)` its own cut of a wood or stone pattern, and `region_value` its place, size or index.
- **Repeated shapes.** `shape(kind,size,top)` draws discs, squares, polygons, stars, rings, drops, balls, cones and pyramids as height, `cube()` a cube with three shades. Draw one shape, lay it out with `grid_layout`, `scatter_layout`, `ring_layout` or `curve_layout`, and stamp it with `splatter`. Vary the layout with `stamp_move`, `stamp_size`, `stamp_turn`, `stamp_keep`, `stamp_pick`, `stamp_order` and `stamp_level`, each with its own seed and map. `stamp_regions` or `stamp_tops` then give every piece its own color through `region_random` or `stamp_value`.
- **Words, logos and pictures.** `text("KEEP DRY",.12,stencil)` writes, also Arabic with the font `bold`. **Any other font works too:** copy its `.ttf` into this folder, from the computer's own fonts for example, and name it: `text("شارع النيل",.2,"naskh.ttf")`. Arabic is joined by the rules of that font. Choose one that fits the period and the place instead of tracing letters as SVG. `svg("logo.svg",.5)` and `image("photo.png",.5)` read files next to the graph in the same way; `output=paint` with `output=mask` or `alpha` puts their paint on a material by `blend`. Do not build a complicated shape from discs and squares: use a file, or write its markup in place, `svg("<svg viewBox='0 0 2 1'><path d='M0 1 1 0 2 1z'/></svg>")`. All of them serve as stamps. Real markings are thin and worn: multiply the mask by a noise, and give the height at most a tenth of a millimeter. `words: text = "KEEP DRY"` in the header makes them a parameter, read as `$words`.
- **Along a line.** `bezier("M0 .5C.2 .1 .8 .9 1 .5")` draws a curve with handles, `svg_path` takes one from a file. `stroke` gives it a width, also one that runs out with `end=0`. `curve_layout(path,1,400,.05,.08,step=.03,random_side=.02,random_turn=20)` sets stamps along it by distance: chains, stitches, rivets, leaves on a vine.
- **Pull one way.** `extend(mask,.3,90,linear)` stretches a shape down for runs, drips and shadows, also with a color and `mask=`. `directional_blur(x,.05,90,way=one)` wipes a picture that way.
- **A material inside another.** Import it and call it: `wall = @OldBrick()`. `wall.relief` is its height in the depth of your own `surface`, so reliefs of different materials stack as they would in reality: `height = max(brick,plaster)`. `tile(wall.base_color,$wall.surface.across,$wall.surface.down)` repeats it to its true size. Then derive normal and ao from the combined height.
- **Order of work.** Shape the height first. Derive normal, ao and wear masks from it, then color and roughness from the same masks, so that the maps agree.
- **Depth** is what makes relief believable. Paint is 0.1 to 0.5 mm thick, rust and plaster 1 to 4 mm, brick joints 5 to 10 mm, cobbles 20 to 40 mm. The sphere shows the real depth; `displacement` in look exaggerates it and `detail` sharpens it, for the picture only. `occlusion` is nearly white on shallow materials, and that is right.
- **Repetition.** With 2 or 3 periods one big shape dominates and the eye finds it in every tile. Use 4 or more for the largest shapes, and check `view=tiled`.
- **Tiling.** Everything repeats by itself except turns other than 90 degrees, `scale` by anything but 1/2, 1/3 and so on, `crop`, `polar` and ramps of `u()` or `v()` that do not come round. A warning names the step that breaks it. Always fix it.
- **Stretch.** Different periods per axis give directions: `fractal(5,60,2)` makes vertical streaks, `fractal(5,4,120)` brushed horizontal lines.
- **Metal.** metallic is 1 on bare metal and 0 elsewhere. Steel is about srgb(180,178,174) with roughness .25 to .5. Judge metal, water and anything glossy on the sphere or the tilted plane, where they mirror a window and a sky.
- **Bit depth.** Every call takes `bits=8`, `16` or `32`, and `x | bits(16)` does it for an expression. Steps already work in 32-bit float, so a lower depth only loses precision for what follows, and 8 and 16 cut values to 0..1. Set `bits=16` on the step behind a map or mask to save that file with 16 bits: worth it for the roughness and normal of glossy surfaces and for maps that will be graded later. Choices in export_maps win over the graph.
- **Sampling.** Steps that move, bend or stamp a picture take `resample=`. The default bilinear suits heights, noise and color. Use `nearest` for IDs, regions and hard masks, above all before `edge_detect` or `flood_fill`: it keeps edges sharp and invents no values in between. Use `area` for stamps drawn small.
- **Engines.** Programs differ in packed channels, file names and the direction of the normal map. Find out where the material will be used, from the request or by asking, and give export_maps that `target`: blender, gltf, godot, unreal, unity or specgloss. For any other program use `normals`, `glossiness` and `pack`.
- **Limits.** Values are clamped to 0..1 when written. Keep height inside that range or flat patches appear.
- **Fine detail** separates a real surface from a drawn one. Give color and roughness their own variation at 2 to 8 pixels, such as `fractal(5,220,octaves=3,roughness=.8)-.5` added with a small weight, and broad unevenness to the height. Colors within one real material differ less than one expects.

## Start from what is ready

First look for a complete material close to the goal. Ask find_nodes for its name to get the whole text, save it with write_graph under a new name and change it:

{MATERIALS}

The list starts with the best one for its subject: `brick_wall` is the reference brick and `terracotta_floor` the reference clay floor. Newer is not better by itself, so judge by the picture.

**Materials inside materials.** Save the ones you need in the folder, import them and use every output. Parameters pass through as deep as you nest:

```
matdesk 1
graph StainedWall(rust: number 0..1 = .5 "Coverage")
import "brick_wall.matdesk"
import "rusting_paint.matdesk"
surface(width=1.6,height=1.6,depth=.012)
b = @BrickWall(wear=.6)
r = @RustingPaint(rust=$rust)
over = smoothstep(r.height-b.height,-.25,-.05)
out height = blend(b.height,r.height,over)
out base_color = blend(b.base_color,r.base_color,over)
out roughness = blend(b.roughness,r.roughness,over)
out metallic = blend(b.metallic,r.metallic,over)
out normal = normal(height,$surface.scale,filter=sobel)
out ao = occlusion(height,.02,$surface.scale)
```

Heights are 0 to 1 of the depth each material states in its own `surface` line, so scale one before you mix it with another. Make a new normal and ao from the mixed height.

Otherwise build on the ready graphs. They were made beside scans of real surfaces:

- **Pieces:** Tiles, Planks, Herringbone, Chevron, BasketWeave, Hexagons, Courses (straight bricks and cobbles), Bricks. All give `edge`, `id`, `px` and `py`, so one can replace another. PieceFace turns them into crisp relief, PieceRelief into rough broken stone. Real courses are straight: keep `wander` low. Shingles overlap. PatternGrid repeats a shape of your own.
- **Surfaces:** WoodGrain on any pieces, SplitWood (old, cracked), FlushStones (concrete), Aggregate (terrazzo, pebbles), Chippings (crushed rock), Gravel (round stones), Hide (fine leather), Leather (coarse), Plaster, DenimWeave, Cloth (plain, twill, satin, threads up close), Knit (plain jersey), CableKnit (sweater cables and plaits, ribs between), KnitCord (knitting along any path), Perforated, TreadPlate, Corrugated, WireMesh.
- **Nature:** Ledges (bedded rock), Rock (rough, creased rock), WindRipples (sand), MudPlates (clean dried mud), DriedMud (crumbled), SnowCover, MossClumps.
- **Gathered on top:** Settle (moss, snow, dust or sand on any height; `upright=1` for walls). Blend the other maps by its mask.
- **Glass:** CastGlass (reeded, hammered, hand-made), LeadedPanes (stained glass), Fingerprints.
- **Water:** Water (waves, calm pools, rain rings), WaterLevel (puddles on any material, from its height).
- **Wear, from the height:** EdgeWear, CavityDirt. **From a mask:** Leaks. **On their own:** Scratches, Cracks, Peeling, Grime, Smudges, Spatter, Rust (solid crust), RustBloom (specks through paint).
- **For your own knitting:** KnitStitches draws the V stitches on any coordinates, so they turn and pack with whatever carries them. CableStrand gives the coordinates along one strand of a crossing.
- **Simple shapes:** Ridges, Studs, and Stains for dried liquid.
- **Older ones:** Dirt, Grunge, Fabric, Twill and Setts stay for existing files. Use Grime, Cloth and Courses.

```text
p = @Herringbone(repeats=2,ratio=5)
w = @WoodGrain(id=p.id,px=p.px,py=p.py,knots=.7,board=.1)
r = @PieceRelief(edge=p.edge,id=p.id,px=p.px,py=p.py,chips=.1)
out height = r.height*.9 + (w.height-.6)*.1
out worn = @EdgeWear(height=height,depth=.06)
```

Fields go in by name, as `height=height` does. EdgeWear and CavityDirt read real relief: pass `depth=$surface.scale` on rough surfaces, and about .06 on shallow ones such as floors, where the true depth leaves the mask empty.

## Masks from a mask

Real wear follows shapes. Build one field that says how worn each spot is, and take every mask from it:

```text
worn = fractal(7,5) | auto_levels()
detail = fractal(31,40) | auto_levels()
chip = smoothstep(worn,.6,.61)
# A ragged rim just inside, from the same field plus detail. A band of even width looks drawn.
rim = chip * (1 - smoothstep(worn+(detail-.5)*.08,.62,.65))
# A soft halo just outside.
halo = (1-chip) * (1 - smoothstep(distance(chip,.05),0,.03))
# Runs below: streaky columns of the chip, dragged down.
columns = fractal(53,60,2) | auto_levels() | smoothstep(.4,.8)
runs = streak(chip*columns,.3) * (1-chip)
```

Layer from the bottom up: `blend(blend(steel,rust,rust_mask),paint,1-chip)`, and use the same masks for height and roughness.
