# Matdesk graphs

A graph is a text file that turns into seamless PBR maps. One `name = expression` per line, in any order; `#` starts a comment. Every value is a field over one tile that wraps at its edges, or over the UV layout of a model.

This page holds facts: what the language does, where its limits are and what breaks a result. How you get to a material is up to you, and every approach named here is only one that has worked.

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
- **Maps.** A material needs `out` lines named base_color, normal, ao, roughness, metallic and height. opacity, emissive, subsurface, transmission, anisotropy, anisotropy_rotation, coat_weight, coat_roughness, sheen_weight, sheen_roughness, sheen_color, film_weight, film_thickness and film_normal are optional.
- **Light through a material.** `opacity` cuts holes, as in leaves on a card or a wire mesh. `transmission` is glass, clear water and gems: white is clear, `base_color` tints it, `roughness` frosts it, and `surface(...,ior=1.33)` sets the refractive index, 1.5 for glass by default. `subsurface` is light that goes into wax, skin, marble and leaves and out on the other side; light=behind shows it, and `surface(...,thickness=.004,scatter=.002)` in meters says how much gets through.
- **Layers.** `coat_weight` is a smooth clear layer over the whole relief, as varnish, resin and car paint, with `coat_roughness`. `sheen_weight` is the light that fibers of suede, velvet, felt and wool catch at the edge, with `sheen_roughness` and `sheen_color`. Neither belongs into base_color. `film_weight` with `film_thickness` in micrometers (.2 blue, .24 sea green, .28 gold, .32 copper) gives colors that change with the angle, as oil, tempered steel and beetle shells have; a `film_normal` that differs from crystal to crystal makes them flash one by one, as in labradorite.
- **Types.** gray, color, normal, region, path and layout do not mix by themselves. `+ - * /`, `min` and `max` work on gray. Use `blend` to mix colors by a mask and `gradient_stops` to color a gray field.
- **Color.** `srgb(180,105,75)` takes the 0..255 values of a color picker. `rgb(.45,.14,.07)` is linear. Real surfaces rarely go below 0.02 or above 0.8 linear.
- **Pipes.** `x | f(a)` is `f(x,a)`. A literal number works where a field is expected.
- **Parameters.** `$name` reads a header parameter wherever a number can stand, also calculated: `$width*.5`, `1-$wear`, `$seed+1`. A field cannot stand there, except for the edges of `smoothstep`, which may be fields: `smoothstep(loss,damage,damage+.01)`.
- **Numbers with a name.** `let across = round($surface.width/$pitch)` on a line of its own makes `$across`, a fixed number for counts and sizes. round, floor, ceil, even (the nearest even number), min, max and sqrt work there. So a graph can take millimeters and count pieces itself. view=steps lists how many pieces a region step has and how large they are in millimeters.
- **Angles.** `sin(x)`, `cos(x)` take radians, 6.2832 for a full turn, and `atan2(y,x)` gives them back.
- **The same formula several times.** `local Dot(x: gray, y: gray, size=.1)`, lines with an `out`, then `end`, on lines of their own inside the file, make a small graph that `@Dot(x=a,y=b)` calls. It sees only its own inputs, and it cannot call another local one. A file holds one graph and any number of locals.
- **Colors and maps as parameters.** `paint: color = srgb(150,40,30) "Paint"` and `dirt: gray = 0 "Where dirt gathers"` in the header are fields with a default. Use them by bare name, without `$`. Callers pass a color, a number or a whole field: `@Plate(paint=srgb(20,60,120),dirt=grime)`. A gray input can also default to `u()` or `v()`.
- **Ready graphs** start with `@`: `b = @Bricks(columns=6,alternate=6,rows=12)`, then `b.edge`, `b.id`, `b.column`. A graph with one output is used directly.
- **Noise.** `fractal` is the natural one, with detail down to the pixel and `style=billow` or `ridged`. `voronoi` gives cells; `output=id` is a whole number for each, the same at every size, `output=x` and `y` the place in it, and `id_regions(id)` makes regions of them without gaps. noise, fbm and worley are older and show squares or soft blobs.
- **Per piece variation.** `random(b.column,b.row,3)` gives each brick its own value. For flood-filled shapes and stamps, `region_random` gives a shade, `region_color` a color, `region_gradient(...,random=360)` a tilt, `region_map(...,fit=tile,random_turn=360,random_shift=1)` its own cut of a wood or stone pattern, and `region_value` its place, size or index.
- **Repeated shapes.** `shape(kind,size,top)` draws discs, squares, polygons, stars, rings, drops, balls, cones and pyramids as height, `cube()` a cube with three shades. Draw one shape, lay it out with `grid_layout`, `scatter_layout`, `packed_layout` (random stamps of many sizes that do not cover each other), `ring_layout` or `curve_layout`, and stamp it with `splatter`. Vary the layout with `stamp_move`, `stamp_size`, `stamp_turn`, `stamp_keep`, `stamp_pick`, `stamp_order` and `stamp_level`, each with its own seed and map. `stamp_regions` or `stamp_tops` then give every piece its own color through `region_random` or `stamp_value`.
- **Pieces in space.** `pile(layout,0,solid_stone(),tilt=40)` lets one solid per stamp fall on the ground, turned in space, until it rests on what lies below, and sees the pile from above. `solid_stone` (rock, chips, pebbles), `solid_sheet` (leaves, flakes, from a mask), `solid_rod` (twigs, roots, straw), `solid_turned` (a profile around an axis), `solid_cut` (a path cut from a plate) and `solid_join` make the solids. Another `pile` can fall on the first: `pile(small,first,solid_stone(),settle=4)`. `pile_map` gives height, mask and the place on each piece, `pile_pieces` a region per piece, `pile_paint` lays a picture on them. Heights are in tile widths, so `full` in `pile_map` is `surface` depth divided by its width when proportions are to be true.
- **Hair and fibers.** `fibers(ground,60000,.1,.002)` grows thin strands on a height or on a pile: `degrees` and a `flow` map set the direction, `stand` and `droop` how they rise, `clump` and `clumps` the locks, `density` and `long` where they are thin or short. It gives a pile too, so `pile_map` reads it: `mask` is the opacity, `x` runs from root to tip, `tone` is random per strand. Strands are drawn into the maps; hair that stands out beyond the edge of a model needs real hair in the 3D program.
- **Words, logos and pictures.** `text("KEEP DRY",.12,stencil)` writes, also Arabic with the font `bold`. **Any other font works too:** copy its `.ttf` into this folder, from the computer's own fonts for example, and name it: `text("شارع النيل",.2,"naskh.ttf")`. Arabic is joined by the rules of that font, which tracing letters as SVG does not give. `svg("logo.svg",.5)` and `image("photo.png",.5)` read files next to the graph in the same way; `output=paint` with `output=mask` or `alpha` puts their paint on a material by `blend`. A complicated shape is easier from a file, or from markup in place, than from discs and squares: `svg("<svg viewBox='0 0 2 1'><path d='M0 1 1 0 2 1z'/></svg>")`. All of them serve as stamps. Real markings are thin, at most a tenth of a millimeter, and worn, so their mask has gaps. `words: text = "KEEP DRY"` in the header makes them a parameter, read as `$words`.
- **Along a line.** `bezier("M0 .5C.2 .1 .8 .9 1 .5")` draws a curve with handles, `svg_path` takes one from a file. `stroke` gives it a width, also one that runs out with `end=0`. `curve_layout(path,1,400,.05,.08,step=.03,random_side=.02,random_turn=20)` sets stamps along it by distance: chains, stitches, rivets, leaves on a vine.
- **Pull one way.** `extend(mask,.3,90,linear)` stretches a shape down for runs, drips and shadows, also with a color and `mask=`. `directional_blur(x,.05,90,way=one)` wipes a picture that way.
- **A material inside another.** Import it and call it: `wall = @OldBrick()`. `wall.relief` is its height in the depth of your own `surface`, so reliefs of different materials stack as they would in reality: `height = max(brick,plaster)`. `tile(wall.base_color,$wall.surface.across,$wall.surface.down)` repeats it to its true size. Then derive normal and ao from the combined height.
- **Maps that agree.** They do when normal, ao and wear masks come from the height, and color and roughness from the same masks.
- **Lines of an even width.** `line_distance(x)` gives the distance to where any field is 0, whatever its slope. Warped `voronoi(...,output=border)` swells and thins without it. `smooth_min` and `smooth_max` join two shapes without a crease.
- **Depth** is what makes relief believable. Paint is 0.1 to 0.5 mm thick, rust and plaster 1 to 4 mm, brick joints 5 to 10 mm, cobbles 20 to 40 mm. The sphere shows the real depth; `displacement` in look exaggerates it and `detail` sharpens it, for the picture only. `occlusion` is nearly white on shallow materials, and that is right.
- **Versions.** `variants` in look shows up to nine in one picture: `{"seed":[1,2,3,4]}`, or two parameters as a grid.
- **Figures.** look gives numbers beside every picture. Contrast is the spread of lightness, 0 to 100, in fine parts (under 1/128 of the height), middle ones and coarse ones (over 1/16). The color maps of 25 scans of real surfaces, measured the same way, have 1.9 to 5.4 fine, 1.5 to 4.7 middle and 0.7 to 2.7 coarse for the middle half of them (0.5 to 10.5, 0.4 to 12 and 0.1 to 6 for all), and grays from 26 to 227. With `reference`, a PNG or JPEG photo, both get the same figures and the answer names what differs most. They say how a picture differs, not whether it is good.
- **Colors from a photo.** look on a PNG or JPEG in the folder gives its main colors with their shares, dark to light, as `srgb()` text and as one `gradient_stops` line; `zoom` and `center` read a part. The graph stays free of the photo. `match_color(x,image("photo.jpg",1,fit=stretch))` takes all of its tones by order of brightness instead, and then needs the file. The light and shadow of a photo are part of its colors.
- **Color as a whole.** `color_adjust(c,hue=10,saturation=.8,temperature=.2,contrast=1.1)` grades a finished color, each by a number or a map. `equalize(x)` spreads any gray evenly, so a cut at .3 covers 30% and the stops of a gradient are shares of the tile.
- **Repetition.** With 2 or 3 periods one big shape dominates and the eye finds it in every tile. 4 or more for the largest shapes hide it. look gives a Repetition figure for the color: below 3 it is seldom seen, above 5 easily, and it says where the broad shapes are. One odd board or stone can still be found again, which only `view=tiled` shows. A tile of more meters with more pieces hides it best, as mossy_wall does beside mossy_brick.
- **Tiling.** Everything repeats by itself except turns other than 90 degrees, `scale` by anything but 1/2, 1/3 and so on, `crop`, `polar` and ramps of `u()` or `v()` that do not come round. A warning names the step that breaks it, and the cut is then visible on the material.
- **Stretch.** Different periods per axis give directions: `fractal(5,60,2)` makes vertical streaks, `fractal(5,4,120)` brushed horizontal lines.
- **Metal.** metallic is 1 on bare metal and 0 elsewhere. Steel is about srgb(180,178,174) with roughness .25 to .5. Metal, water and anything glossy show on the sphere and the tilted plane, where they mirror a window and a sky. Flat they look dull. Brushed metal and hair stretch the highlight: `out anisotropy` from 0 to 1 says how far, `out anisotropy_rotation` in which direction, as a share of a full turn from u towards the top of the tile. The highlight lies across the brushing, so .25 for metal brushed along u.
- **Glass in pictures.** Previews light it from the front over a checkered board, which is not in the maps. `light=behind` in look puts a bright sky behind it, as in a window; stained glass looks grey without. `base_color` is the tint of the light that passes. There is no depth absorption, so a deeper tone where glass is thick has to be in `base_color`.
- **Bit depth.** Every call takes `bits=8`, `16` or `32`, and `x | bits(16)` does it for an expression. Steps already work in 32-bit float, so a lower depth only loses precision for what follows, and 8 and 16 cut values to 0..1. Set `bits=16` on the step behind a map or mask to save that file with 16 bits: worth it for the roughness and normal of glossy surfaces and for maps that will be graded later. Choices in export_maps win over the graph.
- **Sampling.** Steps that move, bend or stamp a picture take `resample=`. The default bilinear suits heights, noise and color. Use `nearest` for IDs, regions and hard masks, above all before `edge_detect` or `flood_fill`: it keeps edges sharp and invents no values in between. Use `area` for stamps drawn small.
- **Engines.** Programs differ in packed channels, file names and the direction of the normal map. The `target` of export_maps sets them: blender, gltf, godot, unreal, unity or specgloss. For any other program use `normals`, `glossiness` and `pack`.
- **The finished picture.** `view=final` in look follows real light: soft shadows, things that tint and mirror each other, a lens. It takes some ten seconds, so work with the quick views and use it to judge a material in light or for the picture that is shown. `final={"shape":"ground","pitch":30,"fstop":4}` lays a tile out as a floor, `wall` stands it up. For a scene, `frame` names the slots to fill the picture with. The answer repeats camera and lamps in full, to change from there. Large ones are saved by export_maps with `target=final`.
- **A model with UVs.** Put a `.glb`, `.gltf` or `.obj` file into the folder. look on it shows the model, its UV layout, its size, the names of its slots and objects, and what is wrong with the UVs. A graph that opens it with `m = model("crate.glb")` makes maps for that layout; the section on models below has a full example.
- **Sprites.** A graph with only `out base_color` and `out opacity` is one picture with alpha: a spell, smoke, an icon, a frame. look shows it on a checkerboard, on black and on white, export_maps saves one PNG, and nothing has to repeat. Color under the soft edge counts, so let it go on beyond the mask instead of fading it to black. Light needs color divided by its strongest channel c and `power(c,.4545)` as opacity. Sizes are shares of the picture; for lines on the pixel grid pass the saved width and height as parameters, as `@UiFrame` does. A frame of an animation is one export with another value in `set`.
- **Limits.** Values are clamped to 0..1 when written. Keep height inside that range or flat patches appear.
- **Fine detail** separates a real surface from a drawn one. Color and roughness vary there at 2 to 8 pixels, as `fractal(5,220,octaves=3,roughness=.8)-.5` does with a small weight, and the height is broadly uneven. Colors within one real material differ less than one expects.

## What is ready

Complete **realistic** materials. find_nodes gives the whole text for a name, look shows one by its name without saving it, and write_graph can save it under a new name to change it. They are there to start from, to borrow from or to ignore:

{MATERIALS}

The list goes by subject, the best of each subject first: `brick_wall` is the reference brick and `terracotta_floor` the reference clay floor. The wide ones (mossy_wall, rainy_road, snowy_street, rainy_street, dusty_floor, rusty_roof, steel_plate, oak_boards) are for large surfaces, their closer partners for a small prop. write_graph adds the model, drawing or helper graph that a ready material reads.

Complete **stylized** materials, painted as for a game with a drawn look: large simple shapes, few chosen cracks, flat strokes, and light painted into the color. They share one range of colors and one light, from above left, and dress a scene together. Their names all start with `stylized_`; none of the materials above looks like this, and none of these looks real:

{STYLIZED}

Finished sprites, for the few times that no material is asked for:

{SPRITES}

They are thin; `@MagicCircle`, `@SmokePuff` and `@UiFrame` do the work and have more settings.

**Materials inside materials.** Those saved in the folder can be imported, with all their outputs. Parameters pass through as deep as you nest:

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

Heights are 0 to 1 of the depth each material states in its own `surface` line, so two of them mix right only at the same scale. Normal and ao of the mix come from the mixed height.

Ready graphs, made beside scans of real surfaces:

- **Pieces:** Tiles, Planks, Herringbone, Chevron, BasketWeave, Hexagons, Scales (interlocking fish scales), Courses (straight bricks and cobbles), Bricks. All give `edge`, `id`, `px` and `py`, so one can replace another. PieceFace turns them into crisp relief, PieceRelief into rough broken stone. Real courses are straight, which a low `wander` gives. Shingles overlap. PatternGrid repeats a shape of your own.
- **Surfaces:** WoodGrain on any pieces, QuarterSawn (one board without joints: oak with rays, maple, pine, or `weathered` grey), WoodStrands (pressed strands, OSB), PressedGranules (cork, rubber floors, pressed stone), BarkFlakes (pine), SplitWood (old, cracked), SetStones (exposed aggregate: stones that never overlap), FlushStones (concrete), Aggregate (terrazzo, pebbles), Chippings (crushed rock), Gravel (round stones, piled), RiverPebbles (worn stones side by side, some banded), Hide (fine leather), Leather (coarse), Plaster, DenimWeave, Cloth (plain, twill, satin, threads up close; `turn` for herringbone, `crowd` for denim), SpunCloth (hairy wool, tweed), Knit (plain jersey), CableKnit (sweater cables and plaits, ribs between), KnitCord (knitting along any path), Perforated, TreadPlate, Corrugated, WireMesh.
- **Nature:** Ledges (bedded rock), Rock (rough, creased rock), WindRipples (sand), MudPlates (clean dried mud), DriedMud (crumbled), CurledMud (plates of every size that lift on one side), SnowCover, MossClumps, FallenLeaves (oval, oak and maple, two layers), LeafBlade (one leaf from an outline of your own).
- **Piles of real pieces:** StonePile (broken rock, slabs or pebbles, three sizes), ForestLitter (bent leaves, twigs, small stones), WoodChips (split chips and splinters), LooseBolts (bolts, nuts and washers). Each piece has its own shape and side up, and patterns that turn with it.
- **Fibers:** Fur (hair in one direction, in locks; short and wide it is grass), CarpetPile (tufts of cut yarn), Felt (fibers every which way), Straw (stalks in layers), Fuzz (loose hairs on any material, from its height).
- **Gathered on top:** Settle (moss, snow, dust or sand on any height; `upright=1` for walls). Its mask blends the other maps.
- **Glass:** HammeredGlass (broad hollows that meet in thin ridges), CastGlass (reeded, hand-made), StarLines (a planned design of eight-pointed stars, with a number for each kind of piece), LeadLines (lead and solder on any lines, also your own), LeadedPanes (random panes), Fingerprints.
- **Broken tiles and glaze:** JointDamage (round chips around the crossings of a tile grid, through the glaze into the body), PieceCracks (long branching cracks that stay on their piece, from a corner or a chip), CrackLine (one crack from any point you give), Crazing (the fine net in old glaze).
- **Water:** Water (waves, calm pools, rain rings), WaterLevel (puddles on any material, from its height), WaterPaths (streams over any height that go around what sticks out: where they ran, stood and dried).
- **Wear, from the height:** EdgeWear, CavityDirt. **From a mask:** Leaks (broad curtains), Trickles (single thin runs, some with a bead). **On their own:** Scratches, Cracks, Peeling, Grime, Smudges, Spatter, Specks (flecks and fibers far smaller than a drop), Rust (solid crust), RustBloom (specks through paint).
- **For your own knitting:** KnitStitches draws V stitches on any coordinates, so they turn and pack with whatever carries them. CableStrand gives the coordinates along one strand of a crossing. YarnLoops lays one yarn per row in loops through each other, knit or purl, and AranKnit has cables, ribs and a purl ground in it: thicker yarn and more even stitches than CableKnit, close to a braid.
- **Stylized, for the painted look only:** PaintedLight (from any height: light on the slopes, a broken highlight on the crests, shade in the hollows) with PaintedColor (lays them over a color as warm light and cool shadow), BrushStrokes (flat strokes with one hard side, own ones for every piece by its `id`), CutPieces (chiselled sides, all different, and knocked off corners for any pieces), CutBlocks (the same with courses of blocks laid out), GrassTufts (broad blades in tufts). Painted light belongs to one direction: a tile turned on a model shows it from the wrong side, and `light=0,edge=0` in the materials takes it out.
- **Simple shapes:** Ridges, Studs, and Stains for dried liquid.
- **Older ones:** Dirt, Grunge, Fabric, Twill and Setts stay for existing files; Grime, Cloth and Courses replace them.

```text
p = @Herringbone(repeats=2,ratio=5)
w = @WoodGrain(id=p.id,px=p.px,py=p.py,knots=.7,board=.1)
r = @PieceRelief(edge=p.edge,id=p.id,px=p.px,py=p.py,chips=.1)
out height = r.height*.9 + (w.height-.6)*.1
out worn = @EdgeWear(height=height,depth=.06)
```

Fields go in by name, as `height=height` does. EdgeWear and CavityDirt read real relief: `depth=$surface.scale` suits rough surfaces, and about .06 shallow ones such as floors, where the true depth leaves the mask empty.

## A model from another program

A graph that reads `model(...)` fills the UV layout of the model instead of a tile, with padding around every piece of it.

```text
matdesk 1
graph CrateWear(wear: number 0..1 = .5 "Bare wood on the edges")
import "barn_wood.matdesk"
import "rusting_paint.matdesk"
m = model("crate.glb")
# One mask per material slot, by the names that look gives.
steel = model_part(m,"Steel")
w = @BarnWood()
r = @RustingPaint()
# Tiles go on at their real size in meters. axes=piece turns the grain along each board.
wood = on_model(w.base_color,m,1,axes=piece,vary=piece)
paint = on_model(r.base_color,m,$r.surface.width,$r.surface.height)
worn = @ModelWear(m=m,amount=$wear)
bare = worn.bare * (1-steel)
dirt = @ModelGrime(m=m)
relief = blend(on_model(w.height,m,1,axes=piece,vary=piece),on_model(r.height,m,$r.surface.width,$r.surface.height),steel)
out height = relief
out normal = model_normal(relief,m,.004)
out ao = model_ao(m)
clean = blend(blend(wood,srgb(158,130,96),bare),paint,steel)
out base_color = blend(clean,srgb(62,52,40),dirt*.7)
out roughness = blend(.8,on_model(r.roughness,m,$r.surface.width,$r.surface.height),steel)
out metallic = 0
```

- **Any model.** `graph Paint(m: model, ...)` in place of the `m = model(...)` line leaves the model open. `{"m":"drum.glb"}` in `set` chooses it, `variants` with a list of them shows several, `models` in export_maps makes maps for each. A graph that names its model takes another one as `{"model":"drum.glb"}`. When parts have other names there, `"drum.glb,Metal=Caps+Hoops,Rope="` says which ones the graph means and that it has no rope; a part that is missing is an error that lists those of the model.
- **Material slots.** `model_part(m,"Steel")` is the mask of one slot or object, `model_ids(m,slot)` all of them as a region; `piece` tells loose parts of the mesh apart, such as single boards and bolts. IDs painted as vertex colors come from `model_color(m,paint)`, those in a picture made for the layout from `image("ids.png",1,fit=stretch)`; `color_mask(x,srgb(255,0,0))` turns one color of either into a mask.
- **One set of maps or several.** Slots that share a layout get one set. Slots that lie over each other in it have a texture each, so the same graph makes a set for each, and export_maps saves each in a directory with its name. `sets=` in `model` decides it by hand.
- **Used paint, whole.** `p = @ModelPaint(m=m,paint=srgb(30,66,108),where=used,amount=.4,rust=.5)` gives `p.base_color`, `p.normal`, `p.roughness`, `p.metallic` and `p.height`: chips down to primer and metal, old ones rusty, scratches, rubbed corners, dirt in the grooves. Several colors go in as one field, `paint=blend(orange,white,model_part(m,"White"))`.
- **Where it wears.** Photos of used objects show most edges whole, hairlines along some, and whole flakes gone in a few places. `where` in ModelPaint and ModelWear says which: handles, feet and rims high, the rest low, from `model_part` and `model_map(m,level)`.
- **Masks that are ready.** `@ModelWear(m=m)` has `bare`, `scratch`, `primer`, `near`, `old`, `rub` and `skin`, for any skin on any ground. `@ModelGrime(m=m)` is dirt in corners and splashes, `@ModelDust(m=m)` dust, sand or snow from above. They fit the size of the model by themselves; `size` in meters, also in ModelPaint, keeps the pattern the same on models of different sizes.
- **Shape.** `model_ao` is shadow in corners, `model_edges` worn edges or, with `hollows`, places that gather dirt, `model_map(m,up)` where dust and rain land, `model_map(m,level)` splashes from the ground. All read the shape in space, so they go on over UV seams.
- **A high poly.** `m = model("crate_low.glb",high="crate_high.glb")` bakes a dense model of the same thing onto the one with UVs. `model_ao`, `model_edges` and the ready wear, dirt and paint then follow its bolts and grooves by themselves. `model_detail(m)` is its normal map, so `out normal = normal_combine(model_detail(m),p.normal)`; `model_relief(m)` is its height. Objects pair by name, Knob_low with Knob_high. The distance is found by itself; a check names the objects and places where the high poly is not found, and `model_relief(m,missed)` shows them.
- **Tiles on it.** Noise and patterns drawn straight into the layout break at every seam and change size from piece to piece. `on_model(tile,m,width,height)` lays them on from six sides instead, and any material can go through it. `by=uv` follows the layout where it was laid out by hand, as along a rope.
- **Relief.** Steps that look at neighbors, such as `normal`, `occlusion`, `blur`, `distance` and `EdgeWear`, do not know the seams. Use them on a tile before it goes on, `model_normal(height,m,meters)` at the end, and `model_edges` for edges. The maps show relief by light only; the outline of the model stays.
- **What is not read.** `.fbx`, `.blend`, `.usd` and `.stl` need an export to glTF 2.0 without compression. Skeletons and animation are ignored, the model is taken as it rests.

## Masks from a mask

Real wear follows shapes. One field that says how worn each spot is can give every mask:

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

Layers then go from the bottom up, `blend(blend(steel,rust,rust_mask),paint,1-chip)`, with the same masks in height and roughness.
