# Artist generators

Editable graphs, not new Rust kernels. These sources ship in the binary; use them from any directory, file, stdin or `Session::apply` without imports:

```text
graph Surface(seed=47)
cloth = @Fabric(repeats=19)
dirt = @Dirt(seed=$seed,amount=.43)
spill = @Stains(amount=.32)
out height = cloth*.42 + dirt*.055
out weathering = max(dirt,spill)
```

Single-output instances work like ordinary fields. To use an edited copy immediately, add e.g. `import "../library/dirt.matdesk"` in a file under `examples/`. Direct imports win by exact graph name in that file only, including subsequent session patches. Duplicate imports of a name, imports matching the current header and self-calls are errors. No fallback on invalid overrides. Paths resolve relative to the importing file, not the working directory. Use trusted files only (symlinks and `..` allowed); stdin and in-memory source cannot import files. No directory scans. `--inspect Dirt` describes the compiled version; use `FILE --interface` for a local copy.

| Graph | Output | Artist controls |
|---|---|---|
| [Dirt](dirt.matdesk) | `mask` | Patchy deposits. Raise `amount` for coverage, `grit` for breakup. |
| [Stains](stains.matdesk) | `mask` | Liquid pools. Raise `amount` for coverage, `rim` for the dried edge. |
| [Ridges](ridges.matdesk) | `height` | Folded noise. Positive integer `scale` sets base cycles per tile. Try `sharpness` 1–8. |
| [Bricks](bricks.matdesk) | `edge`, `id`, local coordinates and more | Alternating courses with [per-piece fields](../docs/authoring.md#placement-and-noise). Use `b=@Bricks()` then `b.edge`. |
| [PatternGrid](pattern_grid.matdesk) | `height`, `cover`, `id`, `column`, `row` | Repeats any `pattern` you draw, with its `mask`. Loose placement, sliding rows, uneven sizes, turns in steps, mirroring, gaps and height, each with an optional map. For more than one shape or random scatter use the [layout steps](../docs/splatter.md#change-a-layout) it is made of. |
| [Studs](studs.matdesk) | `height` | Rounded crowns. Raise `cutoff` for smaller studs and `gamma` for fuller ones. |
| [Twill](twill.matdesk) | `height` | Diagonal crossover. `repeats` counts groups of four threads (positive integer, up to 1024); reduce it for small images. |
| [Grunge](grunge.matdesk) | `mask` | Dry broken deposits. Integer `scale` sets base cycles, `amount` sets coverage and `breakup` adds patch detail. |
| [Fabric](fabric.matdesk) | `height` | Alternating plain weave. `repeats` is the number of two-thread repeats on each axis (integer 1–64); `fuzz` adds grain. |

| [EdgeWear](edge_wear.matdesk) | `mask` | Chipped edges of a `height`. Pass `depth=$surface.scale`. `amount` for coverage, `width` for the band. Flat ground stays clean. |
| [CavityDirt](cavity_dirt.matdesk) | `mask` | Dirt in the hollows of a `height`. `reach` sets how far it spreads from a corner. |
| [ModelPaint](model_paint.matdesk) | `base_color`, `normal`, `roughness`, `metallic`, `height`, `bare` | Used, painted metal for a graph that reads a `model`: any `paint`, chips, rust, scratches, dirt. `where` is a map of use, `size` in meters keeps the pattern the same on small and large models. |
| [ModelWear](model_wear.matdesk) | `bare`, `scratch`, `primer`, `near`, `old`, `rub`, `skin` | The damage alone, for paint, varnish or any other skin. Flakes gather where things are hit, over UV seams. |
| [ModelGrime](model_grime.matdesk) | `mask` | Dirt in the corners of a model and splashes from the ground up. |
| [ModelDust](model_dust.matdesk) | `mask` | Dust, sand or snow on what looks up on a model, wiped off its edges. |
| [Leaks](leaks.matdesk) | `mask` | Runs down the tile from a `source` mask, such as chips, bolts or a ledge. |
| [Scratches](scratches.matdesk) | `mask` | Hairlines and a few deep cuts. `spread=20` looks brushed. |
| [Cracks](cracks.matdesk) | `mask`, `distance` | Main cracks with finer ones that stop at them. `branches` sets how many plates split again. |
| [Peeling](peeling.matdesk) | `bare`, `rim`, `height` | Flaking paint with a lifted edge. |
| [Grime](grime.matdesk) | `mask` | Patchy dirt with natural borders. Use it instead of Dirt in new materials. |
| [Smudges](smudges.matdesk) | `mask` | Cloth wipes and grease for roughness. |
| [Spatter](spatter.matdesk) | `mask` | Drops from mist to splashes. |
| [Specks](specks.matdesk) | `mask`, `tone`, `kind` | Flecks and fibers down to a twenty-thousandth of the tile, for paper, mica and dust. They keep their share of the area at any size. |
| [Rust](rust.matdesk) | `mask`, `bleed`, `tone`, `height` | From solid crust (`spots=0`) to blistered specks (`spots=1`), with stains that run down. Color it with `gradient_stops(r.tone,...)`. |
| [RustBloom](rust_bloom.matdesk) | `level`, `mask`, `bleed`, `height` | Rust breaking through paint: ragged specks with soft halos and runs. Color `level` from paint over yellow stain to dark crust, as in the [rusting paint](../examples/rusting_paint.matdesk) example. |

| [Tiles](tiles.matdesk) | `edge`, `id`, `px`, `py` | Straight or staggered grid. |
| [Planks](planks.matdesk) | the same | Boards with random end joints; `upright=1` turns them. |
| [Herringbone](herringbone.matdesk), [Chevron](chevron.matdesk), [BasketWeave](basket_weave.matdesk) | the same and `turn` | Parquet and paving. `turn` tells which way the grain runs. |
| [Hexagons](hexagons.matdesk) | the same | Honeycomb tiles. |
| [Scales](scales.matdesk) | the same and `row`, `column` | Interlocking fish-scale tiles without a straight row between them, for any surface. `point` turns them. |
| [Setts](setts.matdesk) | the same | Uneven rounded stones, straight or with `arches`. |
| [Courses](courses.matdesk) | the same | Straight courses of bricks or cobbles with slight differences from piece to piece. Use it instead of Setts, whose courses bend. |
| [Shingles](shingles.matdesk) | `height` and the same | Slates, roof tiles or scales (`round=1`) that truly overlap. |
| [PieceRelief](piece_relief.matdesk) | `height`, `mask`, `tone` | Turns any of these layouts into worn relief: bevel, seat, tilt and broken borders. |
| [PieceFace](piece_face.matdesk) | `height`, `mask`, `tone`, `old` | Crisp relief for the same layouts: clean borders, small chips and a minority of weathered pieces. Start here for bricks and tiles; PieceRelief is for rough broken stone. |

| [WoodGrain](wood_grain.matdesk) | `grain`, `late`, `pores`, `fiber_tone`, `knot`, `sap`, `tone`, `height` | Boards cut from a log, on any layout above. `arch=0` is quarter-sawn, `ragged` is high for oak and low for pine. Color it with `gradient_stops(w.grain,...)`. |
| [QuarterSawn](quarter_sawn.matdesk) | `tone`, `ring`, `late`, `vessel`, `ray`, `fiber`, `split`, `height` | One unbroken, seamless board sawn along the rays. `rays` for the flecks of oak, `porous=0` for maple, `vessels=1` for pine, `weathered=1` for grey ridged boards. |
| [WoodStrands](wood_strands.matdesk) | `tone`, `kind`, `px`, `py`, `grain`, `gap`, `splinter`, `lip`, `height`, `splinter_on`, `top_tone`, `top_kind`, `top_px`, `top_py` | Long strands laid mostly one way and pressed flat, as in OSB. `spread` and `pressed` set order and relief. `top_...` are the numbers of whatever lies on top, splinters too. Quick, where WoodChips builds a real pile. |
| [PressedGranules](pressed_granules.matdesk) | `mask`, `fines`, `crumbs`, `size`, `tone`, `kind`, `px`, `py`, `edge`, `height` | Broken granules of mixed sizes that nearly touch: cork, rubber floors, pressed stone. `gap`, `mixed`, `angular` and `pressed`. |
| [BarkFlakes](bark_flakes.matdesk) | `tone`, `kind`, `age`, `lift`, `rim`, `crack`, `grit`, `height` | Thin flakes of pine bark over each other, loose on one side. |
| [SplitWood](split_wood.matdesk) | `split`, `fray`, `fiber`, `knot`, `tone`, `height` | Old wood in the open: fibers that flow around knots, long splits, torn spots. |
| [Aggregate](aggregate.matdesk) | `mask`, `large`, `tone`, `height` | Stones in a binder: concrete, terrazzo (`angular=1`), asphalt. |
| [SetStones](set_stones.matdesk) | `mask`, `id`, `tone`, `kind`, `size`, `edge`, `px`, `py`, `bind`, `height` | Stones that never lie over each other, each with its own number and face: exposed aggregate, washed concrete, terrazzo. `flat` and `proud` set their tops. |
| [FlushStones](flush_stones.matdesk) | `mask`, `cover`, `tone`, `height` | Stones of every size worn level with the cement, some still under a film of it. Use it for concrete; Aggregate has separate round pebbles. |
| [Gravel](gravel.matdesk) | `height`, `mask`, `tone` | Loose stones piled over the ground. Watch that `size` covers it: 3.5 divided by the square root of `count`. |
| [RiverPebbles](river_pebbles.matdesk) | `mask`, `tone`, `kind`, `vein`, `grain`, `height` | Smooth stones side by side, small ones in the gaps, over a deeper layer. They keep their distance through `packed_layout`; `crowded` lets them push over each other. |
| [LeafBlade](leaf_blade.matdesk) | `mask`, `vein`, `net`, `edge`, `height` | One leaf from any outline, such as `fill(path(...))`: midrib, branches, mesh, curl and stem. `palmate=1` for maple. |
| [FallenLeaves](fallen_leaves.matdesk) | `mask`, `order`, `vein`, `net`, `edge`, `spots`, `tone`, `kind`, `age`, `height` | Two layers of oval, oak and maple leaves, each curled in its own way. |
| [Chippings](chippings.matdesk) | `mask`, `tone`, `face`, `height` | Crushed rock with flat faces lying at every angle and small stones in the gaps. Gravel has rounder stones. |
| [Leather](leather.matdesk) | `crease`, `height` | Pebbled hide with folds. |
| [Hide](hide.matdesk) | `line`, `strain`, `pores`, `height` | Fine leather with a direction: narrow pebbles between crossing creases, opened in bands by `stretch`. Leather has rounder, coarser pebbles. |
| [Plaster](plaster.matdesk) | `pits`, `tone`, `height` | Trowelled plaster, stucco (`trowel=0`) and cast concrete. |
| [Water](water.matdesk) | `crest`, `height` | Wind waves with sharp crests, from a calm pool (`waves=0`) to steep chop, with rings of raindrops (`drops`). |
| [WaterPaths](water_paths.matdesk) | `ran`, `stood`, `dried`, `film` | Water that goes around what sticks out and gathers into streams, from any height. Feed `source` for a joint, a pipe or a bolt; `fall=0` for floors. Leaks and Trickles run straight down. |
| [StonePile](stone_pile.matdesk) | `height`, `mask`, `tone`, `kind`, `grain`, `layers`, `deep` | Broken stones with shapes of their own that fell on each other, in three sizes. `faces`, `soft` and `flat` turn them into pebbles, slabs or splinters; `spread` leaves ground between them |
| [ForestLitter](forest_litter.matdesk) | `height`, `mask`, `leaf`, `twig`, `stone`, `vein`, `net`, `edge`, `order`, `tone`, `kind`, `age`, `patch`, `bark` | Leaves bent in space that rest on each other, twigs on top, small stones below |
| [WoodChips](wood_chips.matdesk) | `height`, `mask`, `tone`, `kind`, `grain`, `ring`, `end`, `deep` | Split chips and splinters with grain along each |
| [LooseBolts](loose_bolts.matdesk) | `height`, `mask`, `bolt`, `nut`, `washer`, `tone`, `kind` | Hexagon bolts, nuts and washers as they fell |
| [Fur](fur.matdesk) | `height`, `mask`, `along`, `tone`, `kind`, `lock` | Hair in one direction that gathers in locks. `flow` turns it, `density` and `long` thin and shorten it; short, wide strands make grass |
| [CarpetPile](carpet_pile.matdesk) | `height`, `mask`, `along`, `tone`, `tuft` | Tufts of cut yarn, from an even velvet to tufts that stand apart |
| [Felt](felt.matdesk) | `height`, `mask`, `tone`, `kind`, `up` | Fibers that lie every which way, with loose ones on top |
| [Straw](straw.matdesk) | `height`, `mask`, `tone`, `kind`, `along`, `across`, `order` | Stiff stalks in three layers with broken bits between |
| [Fuzz](fuzz.matdesk) | `height`, `mask`, `tone`, `along`, `rise` | Loose hairs on any material, from its height. Lay their color over yours by `mask` |
| [WaterLevel](water_level.matdesk) | `water`, `wet`, `deep`, `surface`, `height` | Floods the low parts of any height, also that of another material: pools, a damp band and depth for the tint. |
| [Ledges](ledges.matdesk) | `crack`, `bed`, `face`, `height` | Bedded rock: slabs that step in and out, straight breaks and chipped edges. First choice for cliffs and slate. |
| [Rock](rock.matdesk) | `crack`, `bed`, `face`, `height` | Broken rock with flat faces and hard ridges, massive (`layered=0`) or in beds with ledges. |
| [WindRipples](wind_ripples.matdesk) | `crest`, `grain`, `height` | Wind-combed sand with ripples that fork and join, over low dunes. |
| [MudPlates](mud_plates.matdesk) | `crack`, `tone`, `rim`, `height` | Dried mud with clean cracks, a soft lip and raised rims. First choice. |
| [DriedMud](dried_mud.matdesk) | `crack`, `tone`, `rim`, `height` | The crumbled variant: plates with raised rims, crumbled gaps and hair cracks. |
| [CurledMud](curled_mud.matdesk) | `crack`, `tone`, `lifted`, `wall`, `hair`, `height` | Plates of very different size that curl up on one side, with crumbling walls. |
| [SnowCover](snow_cover.matdesk) | `hollow`, `glint`, `height` | Snow from calm and soft to cut by the wind, with single bright crystals. |
| [MossClumps](moss_clumps.matdesk) | `clump`, `tone`, `tip`, `height` | Cushions of thousands of leafy shoots. |
| [Settle](settle.matdesk) | `mask`, `deep`, `height` | Lets moss, snow, dust or sand gather on any height, also that of another material. Lies flat or, with `upright`, on the upper edges of a wall. |
| [CastGlass](cast_glass.matdesk) | `bubble`, `height` | Reeded, hammered or hand-made glass. |
| [HammeredGlass](hammered_glass.matdesk) | `ridge`, `height` | Broad hollows of mixed sizes that meet in thin soft ridges, as on cathedral glass. Use it instead of `hammered` in CastGlass. |
| [LeadedPanes](leaded_panes.matdesk) | `lead`, `solder`, `id`, `edge`, `height` | Stained glass panes in lead strips with solder at the joints. |
| [JointDamage](joint_damage.matdesk) | `chip`, `into`, `shallow`, `rim`, `height`, `tone`, `corner`, `broken` | Round shells broken out around the crossings and sides of a tile grid, through a thin glaze into a coarse body. Lies on Tiles of the same counts; `ragged` goes from smooth to torn. |
| [PieceCracks](piece_cracks.matdesk) | `mask` | Long branching cracks that start at a corner or side of a piece and stay on it. Takes `corner` and `broken` of JointDamage, so that cracks run from chips. |
| [CrackLine](crack_line.matdesk) | `mask` | One crack with side branches from any point in any direction, on coordinates of your own. |
| [Crazing](crazing.matdesk) | `mask`, `grown` | The fine net of cracks in old glaze, with its own layout and strength per piece. |
| [Trickles](trickles.matdesk) | `bead`, `mask` | Single thin runs from a source, some starting lower and some ending in a bead. |
| [StarLines](star_lines.matdesk) | `line`, `joint`, `role`, `column`, `row` | Lines of eight-pointed stars with a small star inside, for windows, inlay and pierced screens. `role` numbers the kinds of pieces. |
| [LeadLines](lead_lines.matdesk) | `solder`, `lead`, `edge`, `height` | Lead strips and solder on any lines, given as the distance to them. |
| [Fingerprints](fingerprints.matdesk) | `mask` | Pressed and dragged fingerprints for roughness. |
| [Cloth](cloth.matdesk) | `warp`, `fiber`, `tone`, `height` | Yarn with twist and slubs. `over` and `under` set the weave: 1/1 plain, 2/2 twill, 3/1 denim, 4/1 with `step=2` satin. `turn` makes herringbone, `crowd` hides the cross threads as in denim. Use it instead of Fabric and Twill in new materials. |
| [SpunCloth](spun_cloth.matdesk) | `warp`, `heather`, `nep`, `tone`, `hair`, `fuzz_tone`, `height` | The same weaves in hairy, swollen yarn with a mix of dyed fibers: tweed, flannel, and raw denim with little `nap`. |
| [DenimWeave](denim_weave.matdesk) | `warp`, `slub`, `tone`, `height` | Even, fine denim as seen on worn cloth. Cloth shows the threads one by one. |
| [Knit](knit.matdesk) | `tone`, `height` | Jersey stitches. |
| [CableKnit](cable_knit.matdesk) | `over`, `purl`, `holes`, `tone`, `fiber`, `hairs`, `relief`, `height` | Aran cables: two strands that cross or three that are plaited (`braid=1`), with stitches that follow them, ribs and purl gutters. `smooth` goes from a straight run with a quick crossing to one continuous curve. |
| [KnitCord](knit_cord.matdesk) | `mask`, `center`, `twist`, `fiber`, `tone`, `height` | A knitted strand along any path. Where a path crosses itself the nearer line shows; use two cords to pass one over the other. |
| [YarnLoops](yarn_loops.matdesk) | `twist`, `fiber`, `tone`, `holes`, `mask`, `height` | Yarn that really runs in loops, on any two coordinates; `purl` turns to the back of the fabric. Its yarn looks thicker and more even than that of KnitStitches. |
| [AranKnit](aran_knit.matdesk) | `over`, `purl`, `holes`, `tone`, `fiber`, `relief`, `height` | Cables, ribs and a purl ground in such yarn. Thicker and more even than CableKnit, close to a braid; CableKnit has finer stitches with softer yarn. |
| [KnitStitches](knit_stitches.matdesk) | `twist`, `fiber`, `tone`, `height` | V stitches on any two coordinates: `across` in stitches, `along` in courses. |
| [CableStrand](cable_strand.matdesk) | `across`, `shift`, `rise` | Coordinates and height order of one strand of a rope or plait. |
| [Perforated](perforated.matdesk), [WireMesh](wire_mesh.matdesk) | `hole` or `gap`, `height` | Punched sheet with round holes or slots, and woven wire. The masks also serve as opacity. |
| [TreadPlate](tread_plate.matdesk), [Corrugated](corrugated.matdesk) | `mask` or `lap` and `dent`, `height` | Raised lozenges, and wavy or folded (`square=1`) sheet. |

Stylized, for materials that look painted. Made for the [stylized planks](../examples/stylized_planks.matdesk), [bricks](../examples/stylized_bricks.matdesk), [grass](../examples/stylized_grass.matdesk), [stone blocks](../examples/stylized_stone_blocks.matdesk), [roof tiles](../examples/stylized_roof_tiles.matdesk), [cobbles](../examples/stylized_cobbles.matdesk), [plaster](../examples/stylized_plaster.matdesk), [cliff](../examples/stylized_cliff.matdesk) and [dirt path](../examples/stylized_dirt_path.matdesk). They share a range of colors and the side the light comes from.

| Graph | Output | Artist controls |
|---|---|---|
| [PaintedLight](painted_light.matdesk) | `light`, `rim`, `shade` | Light of one lamp read from a `height`: slopes, a highlight along the crests that breaks off (`broken`), and shade out of the hollows. Pass `depth=$surface.scale`. |
| [PaintedColor](painted_color.matdesk) | `result` | Lays the three over a `color`, with a `warm` hue for light and a `cool` one for shadow. |
| [BrushStrokes](brush_strokes.matdesk) | `tone` | Overlapping flat strokes, hard on one side and running out on the other. With `id` every piece gets its own. |
| [CutPieces](cut_pieces.matdesk) | `rim`, `mask`, `crack`, `face` | Chiselled relief for any layout that knows the half sizes `hx` and `hy` of its pieces. `uneven=0` cuts all sides alike, which looks like a filter. |
| [CutBlocks](cut_blocks.matdesk) | the same and `id`, `px`, `py`, `hx`, `hy` | Courses of such blocks. |
| [GrassTufts](grass_tufts.matdesk) | `mask`, `along`, `tone`, `own` | A layer of tufts, tips up. `where` says where they grow; lay two layers in different greens. |

Sprites, for effects and interfaces. They do not repeat; each has `base_color` and `opacity`, see [sprites](../docs/sprites.md).

| Graph | Output | Artist controls |
|---|---|---|
| [MagicCircle](magic_circle.matdesk) | `base_color`, `opacity`, `emissive`, `lines` | Glowing circle of signs. `star` picks the figure, four words sit in the seals, `turn` and `heart_turn` animate it. `emissive` is the light alone, `lines` the clean mask. |
| [SmokePuff](smoke_puff.matdesk) | `opacity`, `base_color` | A lit puff whose life runs with `age`. `roll` turns the folds over, `light_x` and `light_y` place the light. |
| [UiFrame](ui_frame.matdesk) | `base_color`, `opacity`, `border`, `inside` | Panel or button with a metal border on the pixel grid. Give the saved size as `w` and `h`. |

The reference brick is the [brick wall](../examples/brick_wall/wall.matdesk) and the reference clay floor is the [terracotta](../examples/terracotta/floor.matdesk). Complete materials on the graphs above: [short fur](../examples/short_fur.matdesk), [cut carpet](../examples/cut_carpet.matdesk), [wool felt](../examples/wool_felt.matdesk), [straw bed](../examples/straw_bed.matdesk), [mown lawn](../examples/mown_lawn.matdesk), [woolly sweater](../examples/woolly_sweater.matdesk), [crushed stone](../examples/crushed_stone.matdesk), [woodland floor](../examples/woodland_floor.matdesk), [bark mulch](../examples/bark_mulch.matdesk), [workshop bolts](../examples/workshop_bolts.matdesk), [oak floor](../examples/oak_floor.matdesk), [washed concrete](../examples/washed_concrete.matdesk), [stone chippings](../examples/stone_chippings.matdesk), [blue denim](../examples/blue_denim.matdesk), [cable sweater](../examples/cable_sweater.matdesk), [chipped tiles](../examples/chipped_tiles.matdesk), [star glass](../examples/star_glass.matdesk), [saddle leather](../examples/saddle_leather.matdesk), [barn wood](../examples/barn_wood.matdesk), [tin roof](../examples/tin_roof.matdesk), [rusting paint](../examples/rusting_paint.matdesk), [painted steel](../examples/painted_steel.matdesk), [old brick](../examples/old_brick.matdesk), [quarry tiles](../examples/quarry_tiles.matdesk), [terrazzo tiles](../examples/terrazzo_tiles.matdesk), [asphalt road](../examples/asphalt_road.matdesk), [limestone paving](../examples/limestone_paving.matdesk), [cobbled street](../examples/cobbled_street.matdesk), [water](../examples/water_surface.matdesk), [wet cobbles](../examples/wet_cobbles.matdesk), [wet asphalt](../examples/wet_asphalt.matdesk), [rock cliff](../examples/rock_cliff.matdesk), [desert sand](../examples/desert_sand.matdesk), [cracked mud](../examples/cracked_mud.matdesk), [fresh snow](../examples/fresh_snow.matdesk), [weathered concrete](../examples/weathered_concrete.matdesk), [settled snow](../examples/settled_snow.matdesk) (as bright as cameras measure it), [river stones](../examples/river_stones.matdesk), [autumn leaves](../examples/autumn_leaves.matdesk), [forest moss](../examples/forest_moss.matdesk), [snowy cobbles](../examples/snowy_cobbles.matdesk), [mossy brick](../examples/mossy_brick.matdesk), [dusty tiles](../examples/dusty_tiles.matdesk), [frosted glass](../examples/frosted_glass.matdesk), [reeded glass](../examples/reeded_glass.matdesk), [stained glass](../examples/stained_glass.matdesk), [dirty glass](../examples/dirty_glass.matdesk), [quartersawn oak](../examples/quartersawn_oak.matdesk), [weathered board](../examples/weathered_board.matdesk), [strand board](../examples/strand_board.matdesk), [pressed cork](../examples/pressed_cork.matdesk), [herringbone tweed](../examples/herringbone_tweed.matdesk), [raw denim](../examples/raw_denim.matdesk), [sunbaked mud](../examples/sunbaked_mud.matdesk), [pine bark](../examples/pine_bark.matdesk), [hammered window](../examples/hammered_window.matdesk), [brushed steel](../examples/brushed_steel.matdesk), [Aran sweater](../examples/aran_sweater.matdesk), [exposed aggregate](../examples/exposed_aggregate.matdesk), [carbon fiber](../examples/carbon_fiber.matdesk), [suede](../examples/suede.matdesk), [beeswax](../examples/beeswax.matdesk), [labradorite](../examples/labradorite.matdesk). Start from the closest one and change its colors, controls and layout. Any of them can be imported into another graph, see [subgraphs](../docs/subgraphs.md).

## Pieces

Tiles, Planks, Herringbone, Chevron, BasketWeave, Hexagons, Setts, Shingles and Bricks lay out pieces the same way, so a material can swap one for another. `edge` is the distance to the joint, positive inside. `px` and `py` run from the center along and across the piece. All three are in short sides of a piece, so .1 means the same on every layout. `id` is a whole number per piece: `random(p.id,1,7)` gives each its own value, and a different number in the middle gives an unrelated one.

```text
p = @Herringbone(repeats=2,ratio=5)
r = @PieceRelief(edge=p.edge,id=p.id,px=p.px,py=p.py,chips=.2)
grain = sample(fractal(4,3,60),blend(u(),v(),p.turn)+random(p.id,2,7),blend(v(),u(),p.turn)+random(p.id,3,7))
out height = r.height+(grain-.5)*.05
```

Let every piece read its own part of a texture by adding a random offset per piece, as `grain` does; otherwise the pattern runs across the joints. Set `aspect` on a surface that is not square. The [cobbled street](../examples/cobbled_street.matdesk) is a complete material on Setts.

## Fields as inputs

EdgeWear, CavityDirt, Leaks and PieceRelief need fields, given by name: `@EdgeWear(height=relief,depth=$surface.scale)`. [Painted steel](../examples/painted_steel.matdesk) uses most of these together.

Except for Bricks layout data, outputs are Gray in [0,1]. White means more coverage or higher relief. Use integer seeds. For Dirt and Stains, `scale` is a positive integer cycle count (higher = smaller patches). Amount, grit, rim, breakup and fuzz run from 0 to 1. Each header [declares its limits](../docs/subgraphs.md#declared-parameters) and refuses values outside them; `--inspect Dirt` lists them. At small resolutions use fewer repeats to avoid aliasing. Fabric is a height pattern, not a complete cloth shader.

## Stitched canvas

[Stitched canvas](../examples/stitched_canvas.matdesk) combines Twill and Grunge with a reusable staggered seam. Render with `cargo run -- examples/stitched_canvas.matdesk --pbr 512 512 target/stitched`. Inspect `weave`, `aging`, `thread` or `height` separately. For a plain weave and dried spills, replace only these two bindings:

```text
weave = @Fabric(seed=47,repeats=16)
aging = @Stains(seed=12,amount=.5)
```

The bond and stitch mask do not depend on either graph. Changing aging only affects color and roughness, while changing weave also changes height, normals and occlusion. [Cache tests](../tests/generators.rs) exercise both edits. Use the compiled sources by default; a file-local import can override a generator.

## Published graphs stay put

A graph here, or one under [`examples/materials`](../examples/materials), may already be part of someone's material. After it is on `main`:

- Its result for given settings does not change, not even to look better.
- Controls keep their name, type and default. Limits may get wider.
- A new control is fine when its default leaves the result as it was.
- A different look ships as a new graph with a new name, and the summary of the old one points to it.

`tests/frozen.rs` renders every native operation, bundled graph and shared example graph and compares them with recorded samples. For something new, run `MATDESK_FREEZE=1 cargo test --test frozen` and commit the added rows. It never rewrites a row. While a new graph is still on its branch, delete its own rows and run it again after each change. Call new files under `examples/materials` from `tests/frozen/shared.matdesk`.

## Adding a bundled generator

Write a self-contained `.matdesk` file here with a short first-line `# ` summary including units, a [`matdesk N` version header](../docs/subgraphs.md#file-version), a unique PascalCase header, [declared parameters](../docs/subgraphs.md#declared-parameters) with descriptions and at least one explicit output. List the primary output first for the discovery example. No imports or graph calls in bundled sources. Gray and color inputs are allowed; discovery feeds them a noise. Register its lowercase `generator/category` and `include_str!` in `src/bundled.rs` and rebuild. Discovery reads types, limits, defaults and descriptions from the header. Choose limits that every size can render and leave room for unusual looks. Update the table, counts and source parity tests in `tests/discovery.rs`. Keep names unique ignoring ASCII case across the full index.

From the repository root:

```sh
cargo build --release
target/release/matdesk library/dirt.matdesk --interface
target/release/matdesk library/stains.matdesk mask 512 512 target/spills.png
target/release/matdesk library/fabric.matdesk height 512 512 target/weave.png
target/release/matdesk examples/worn_canvas.matdesk --pbr 512 512 target/canvas
```

[Worn canvas](../examples/worn_canvas.matdesk) combines Fabric, Dirt and Stains. It uses separate wear masks for color and roughness, so spilled liquid doesn't emboss the weave.

![Worn canvas, flat CPU preview](../docs/worn-canvas.png)
