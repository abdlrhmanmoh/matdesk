<p align="center">
  <img src="docs/images/matdesk.svg" width="88" alt="Matdesk folded M logo">
</p>
<h1 align="center">Matdesk</h1>
<p align="center"><strong>Materials written as text, baked into seamless PBR maps.<br>Made for AI agents to use, readable for people.</strong></p>
<p align="center">
  <a href="#gallery">Gallery</a> ·
  <a href="#try-it">Try it</a> ·
  <a href="#models">Models</a> ·
  <a href="#a-whole-scene">A whole scene</a> ·
  <a href="#connect-an-agent">Connect an agent</a> ·
  <a href="#what-is-in-it">What is in it</a> ·
  <a href="#limits">Limits</a> ·
  <a href="docs/cookbook.md">Cookbook</a>
</p>

[![White glazed tiles, cracked and chipped down to the red clay, on a sphere and up close](docs/images/broken_tiles.jpg)](examples/agent/broken_tiles.matdesk)

<p align="center"><sub><a href="examples/agent/broken_tiles.matdesk">Broken tiles</a>, made by an AI agent from one prompt and a photo to compare with. The photo is not part of it, only the graph.</sub></p>

<p align="center"><a href="https://abdlrhmanmoh.github.io/matdesk/try/"><strong>Try it in your browser</strong></a> · <a href="https://abdlrhmanmoh.github.io/matdesk/live/">Play with a live zellige</a><br><sub>Eight ready materials to change with sliders, made on your own device by the same engine. Nothing to install.</sub></p>

Matdesk is a command-line tool, a Rust library and a small server for AI agents. A material is a text file: each line is one step, and steps feed each other like nodes in a graph. Matdesk runs it on the CPU and writes tiling texture maps, or the maps for a [model with UVs](#models). There is no editor window, and none is planned. The agent writes the graph, looks at the picture, fixes it and exports.

Inspired by [Sculta](https://github.com/wrong-nebula/sculta), which does the same for 3D models.

## Gallery

<table>
  <tr><th colspan="12">Ready materials</th></tr>
  <tr>
    <td align="center" colspan="3" width="25%"><a href="examples/cable_sweater.matdesk"><img src="docs/images/sweater.jpg" alt="Cable sweater on a sphere"></a><br><sub>Cable sweater</sub></td>
    <td align="center" colspan="3" width="25%"><a href="examples/terracotta/floor.matdesk"><img src="docs/images/terracotta.jpg" alt="Terracotta floor on a sphere"></a><br><sub>Terracotta floor</sub></td>
    <td align="center" colspan="3" width="25%"><a href="examples/brick_wall/wall.matdesk"><img src="docs/images/brick.jpg" alt="Brick wall on a sphere"></a><br><sub>Brick wall</sub></td>
    <td align="center" colspan="3" width="25%"><a href="examples/oak_floor.matdesk"><img src="docs/images/oak.jpg" alt="Oak floor on a sphere"></a><br><sub>Oak floor</sub></td>
  </tr>
  <tr>
    <td align="center" colspan="3" width="25%"><a href="examples/river_stones.matdesk"><img src="docs/images/river_stones.jpg" alt="River stones on a sphere"></a><br><sub>River stones</sub></td>
    <td align="center" colspan="3" width="25%"><a href="examples/broken_plaster.matdesk"><img src="docs/images/plaster.jpg" alt="Broken plaster on a sphere"></a><br><sub>Broken plaster</sub></td>
    <td align="center" colspan="3" width="25%"><a href="examples/marked_crate.matdesk"><img src="docs/images/crate.jpg" alt="Marked crate on a sphere"></a><br><sub>Marked crate</sub></td>
    <td align="center" colspan="3" width="25%"><a href="examples/short_fur.matdesk"><img src="docs/images/fur.jpg" alt="Short fur on a sphere"></a><br><sub>Short fur</sub></td>
  </tr>
  <tr>
    <td align="center" colspan="3" width="25%"><a href="examples/snake_skin.matdesk"><img src="docs/images/snake_skin.jpg" alt="Snake skin on a sphere"></a><br><sub>Snake skin</sub></td>
    <td align="center" colspan="3" width="25%"><a href="examples/cooling_lava.matdesk"><img src="docs/images/cooling_lava.jpg" alt="Cooling lava on a sphere"></a><br><sub>Cooling lava</sub></td>
    <td align="center" colspan="3" width="25%"><a href="examples/painted_parquet.matdesk"><img src="docs/images/painted_parquet.jpg" alt="Painted parquet on a sphere"></a><br><sub>Painted parquet</sub></td>
    <td align="center" colspan="3" width="25%"><a href="examples/marble_floor.matdesk"><img src="docs/images/marble_floor.jpg" alt="Marble floor on a sphere"></a><br><sub>Marble floor</sub></td>
  </tr>
  <tr><th colspan="12">Stylized, four of nine</th></tr>
  <tr>
    <td align="center" colspan="3" width="25%"><a href="examples/stylized_bricks.matdesk"><img src="docs/images/stylized_bricks.jpg" alt="Stylized bricks on a sphere"></a><br><sub>Stylized bricks</sub></td>
    <td align="center" colspan="3" width="25%"><a href="examples/stylized_roof_tiles.matdesk"><img src="docs/images/stylized_roof_tiles.jpg" alt="Stylized roof tiles on a sphere"></a><br><sub>Stylized roof tiles</sub></td>
    <td align="center" colspan="3" width="25%"><a href="examples/stylized_stone_blocks.matdesk"><img src="docs/images/stylized_stone_blocks.jpg" alt="Stylized stone blocks on a sphere"></a><br><sub>Stylized stone blocks</sub></td>
    <td align="center" colspan="3" width="25%"><a href="examples/stylized_grass.matdesk"><img src="docs/images/stylized_grass.jpg" alt="Stylized grass on a sphere"></a><br><sub>Stylized grass</sub></td>
  </tr>
  <tr><th colspan="12">Made by an agent, one prompt each, like the tiles above</th></tr>
  <tr>
    <td align="center" colspan="4" width="33%"><a href="examples/agent/star_window.matdesk"><img src="docs/images/agent_star_window.jpg" alt="Star window on a sphere"></a><br><sub>Star window</sub></td>
    <td align="center" colspan="4" width="33%"><a href="examples/agent/walnut_parquet.matdesk"><img src="docs/images/agent_walnut_parquet.jpg" alt="Walnut parquet on a sphere"></a><br><sub>Walnut parquet</sub></td>
    <td align="center" colspan="4" width="33%"><a href="examples/agent/brass_hatch.matdesk"><img src="docs/images/agent_brass_hatch.jpg" alt="Brass hatch on a sphere"></a><br><sub>Brass hatch</sub></td>
  </tr>
  <tr>
    <td align="center" colspan="4" width="33%"><a href="examples/agent/sandstone_wall.matdesk"><img src="docs/images/agent_sandstone_wall.jpg" alt="Sandstone wall on a sphere"></a><br><sub>Sandstone wall</sub></td>
    <td align="center" colspan="4" width="33%"><a href="examples/agent/wool_blanket.matdesk"><img src="docs/images/agent_wool_blanket.jpg" alt="Wool blanket on a sphere"></a><br><sub>Wool blanket</sub></td>
    <td align="center" colspan="4" width="33%"><a href="examples/agent/arabic_sign.matdesk"><img src="docs/images/agent_arabic_sign.jpg" alt="Arabic street sign on a sphere"></a><br><sub>Arabic street sign</sub></td>
  </tr>
</table>

Click a picture to see its graph. All of them come from Matdesk's own preview renderer, rendered larger and scaled down. The star window is shown with light behind it, a view that the preview got after the agent had made the window.

### How the agent worked

The agent worked through Matdesk's MCP server, from one prompt for each material. The graphs are exactly as it left them.

| Material | Made from | Minutes | Versions | Model | Thinking level | Built on |
| --- | --- | --- | --- | --- | --- | --- |
| [Broken tiles](examples/agent/broken_tiles.matdesk) | photo | 30.0 | 22 (3 refused) | Opus&nbsp;5.6 | High | Tiles, Plaster, MossClumps, Leaks |
| [Star window](examples/agent/star_window.matdesk) | words | 18.7 | 11 | Opus&nbsp;5.6 | High | Scratches; the design is its own |
| [Brass hatch](examples/agent/brass_hatch.matdesk) | words | 5.9 | 4 | Astra&nbsp;6.3 | High | TreadPlate, Grime, CavityDirt, Scratches, Smudges |
| [Walnut parquet](examples/agent/walnut_parquet.matdesk) | words | 12.8 | 6 (1 refused) | Astra&nbsp;6.3 | High | the material `oak_floor`, adapted |
| [Sandstone wall](examples/agent/sandstone_wall.matdesk) | words | 8.1 | 4 | Astra&nbsp;6.3 | High | Courses |
| [Wool blanket](examples/agent/wool_blanket.matdesk) | words | 8.7 | 4 | Astra&nbsp;6.3 | High | Cloth |
| [Arabic street sign](examples/agent/arabic_sign.matdesk) | words | 7.8 | 4 | Astra&nbsp;6.3 | High | Scratches, Grime and the rust runs of `rusting_paint` |

- **Minutes** run from the first call to Matdesk to the last step, by the computer's clock. Walnut, sandstone, wool and the sign were made in parallel, so their times overlap.
- **Versions** count every graph the agent sent, refused ones too. The broken tiles took 13 of the main graph, the rest are a crack graph and a scratch file, and the agent also tried out changes on the command line in between.
- **Built on** names [ready graphs](library/README.md) and materials that come with Matdesk.
- **The photo** of the tiles served only for comparison. It is not an input of the graph and is not included here.

<details>
<summary>Prompts for the brass, the walnut, the sandstone, the wool and the sign</summary>

**Brass hatch**

> Use the matdesk MCP server to make a seamless material called brass_hatch: an old brass deck plate from a ship, worn bright where people step, dark brown and slightly green in the hollows, with fine scratches. The tile is 0.5 m wide.

**Walnut parquet**

> Use the matdesk MCP server to make a seamless material called walnut_parquet: a herringbone floor of dark walnut, satin varnish, small differences in tone from block to block, thin dark joints and a few dull walking marks in the varnish. The tile is 1.2 m wide.

**Sandstone wall**

> Use the matdesk MCP server to make a seamless material called sandstone_wall: a wall of large, hand-cut yellow sandstone blocks in straight courses of different lengths, chipped corners, fine layers in the stone, sandy mortar set back from the face and a little dark weathering under the ledges. The tile is 2 m wide.

**Wool blanket**

> Use the matdesk MCP server to make a seamless material called wool_blanket: a thick woven wool blanket in cream with rust red and dark green stripes, visible yarn, soft fuzz and slightly uneven threads. The stripes must meet at the edges of the tile. The tile is 0.4 m wide.

**Arabic street sign**

> Use the matdesk MCP server to make a seamless material called arabic_sign: an old blue enamel street sign with the words شارع النيل in white, a thin white border, chipped enamel with rust showing at the chips and short rust runs below them. The enamel is glossy. The tile is 0.6 m wide and holds the sign once.

Each prompt went on with the same instructions, with the material's name in place of NAME:

```text
Work until you would show it to someone, checking it with look on the sphere, tiled and up close. Fix every warning.
Keep an honest log. Read the computer's clock for the start time before your first matdesk call and for the end time after the last one. Count every version of the graph that you saved, failed attempts included.
When finished: export the maps at 2048 for blender. Then make the folder readme/NAME in the matdesk materials folder, copy the final graph into it as NAME.matdesk, and render the sphere there with the same matdesk program that your MCP server is set to run (look up its path in your MCP config and put it in place of MATDESK):
MATDESK NAME.matdesk --view sphere 1440 render.png
Write log.txt beside it with: this whole prompt, start time, end time, minutes, number of versions, which ready graphs or materials you started from, and what you think is still weak. Do not guess: write "unknown" for anything you did not measure. Leave two empty lines for me: "model:" and "thinking level:".
```

For the sign, the picture was also turned so that the words face the viewer, with `90 0 1` at the end of the command.

</details>

<details>
<summary>Prompt for the star window</summary>

```text
Use the matdesk MCP server to make a seamless material called star_window: an old hand-made stained glass window, pieces of coloured glass held by lead strips in a geometric star design.

The library already has a material called stained_glass. Look at it first, as the example of what NOT to make: random stretched pieces with no design, flat plastic-looking colours, thick flat grey lead. Do not start from it and do not change it. You may use ready graphs from find_nodes, but not a random cell pattern for the pieces.

What must be right:
- A planned design a glazier could really cut and build: eight-pointed stars, with crosses, kites and small squares filling the space between them, and a small rosette or a smaller star inside each big star. Exact symmetry, clean straight lines, every line continuing through the joints. No leftover slivers and no gaps.
- At least 2 by 2 whole stars in the tile, so it repeats without a seam and the pattern lines up at the border.
- Colour chosen by the design, not at random: the same role in the pattern gets the same glass. A small, rich palette, for example deep cobalt, ruby, amber and emerald, with a little pale old-white glass so the dark colours can breathe. No beige filling large areas.
- Every piece is its own piece of glass: slightly different tone and tilt from its neighbour of the same colour, and colour that is uneven inside the piece, deeper where the glass is thicker, with soft streaks. Never one flat fill.
- Hand-made glass surface: gentle waves, a few stretched seed bubbles, faint reams. Different direction and strength from piece to piece. Fine and shallow: it must bend the light, not look like hammered metal.
- Lead strips that look like lead: narrow, with a rounded profile that rises above the glass, dull dark grey with a worn, slightly brighter top. Neat solder joints where strips meet: small, flat, soft-edged blobs, not balls.
- Age: a thin dark line of cement and dirt where glass meets lead, a little dust in the corners of the pieces, light oxidation on the lead. Restrained: the glass stays the star.
- Physics: glass is transparent (use transmission and IOR, about 1.52), metallic 0 and very smooth, a bit rougher only where it is dirty. Lead is opaque, metallic and much rougher. These must read as two different materials.
- No light, glow, shadow or reflection painted into the base color. Any glow must come from light passing through the glass.
- Height: glass, cement line and lead at clearly different depths. Set a real size in meters that fits the design, with lead about 6 to 8 mm wide.
- Expose at least: the main glass colours, lead width, glass waviness, colour variation, dirt amount and seed.

Work in this order: the line design on its own in black and white until it is perfect, then the lead and solder, then colour by role, then the glass inside the pieces, then dirt and roughness. Check each stage with look before the next one. Check it flat, on the sphere, tiled 3x3, and up close on one piece and one solder joint. Also try waviness and dirt at 0 and at maximum. Fix every warning. Do not stop at the first version that looks acceptable: compare it with what you know of real leaded windows, list the three weakest things, fix them, and do that at least twice.

Keep an honest log. Read the computer's clock for the start time before your first matdesk call and for the end time after the last one. Count every version you sent, refused ones included.

When finished: export the maps at 2048 for blender. Then make the folder readme/star_window in the matdesk materials folder and put in it:
- star_window.matdesk, the final graph, with any file it needs
- render.png, the sphere, made with the same matdesk program that your MCP server is set to run (look up its path in your MCP config and put it in place of MATDESK):
  MATDESK star_window.matdesk --view sphere 1440 render.png
- flat.png, one flat tile seen from the front, lit. Try --view flat first; if your matdesk does not have it, use look.
- log.txt: this whole prompt, start time, end time, minutes, number of versions, which ready graphs you used, and what is still weak. Write "unknown" for anything you did not measure. Leave two empty lines for me: "model:" and "thinking level:".

If matdesk itself lacks something you need, or you had to build by hand something that should be ready-made, or the preview cannot show the glass properly, say exactly what in the log instead of hiding it.
```

</details>

<details>
<summary>Prompt for the broken tiles</summary>

```text
Use the matdesk MCP server to make a seamless material called broken_tiles that matches the attached photo: old glazed ceramic wall tiles, stained, crazed and chipped down to the red clay.

First save the photo unchanged as references/broken_tiles.png inside the matdesk materials folder. Use it only to compare with look, never as an input of the graph: the material must be fully procedural.

Study the photo before you write anything. Write down: the width to height ratio of one tile, the joint width compared with a tile, how many tiles are chipped, how large the chips are compared with a tile, and which kinds of crack you see. Ignore the lighting and the crop of the photo: the material is evenly lit and seen from the front.

What must be right:
- Straight, nearly square tiles in a plain grid, flat, with thin slightly rounded edges. Only tiny differences in height and tilt between tiles. Straight means straight: no wavy edges.
- Deep, narrow joints: dark dirty cement, uneven, with a little dry moss and dirt caught in places.
- Chips that start at corners and edges, never in the middle of a tile. Several meet at one joint crossing, so neighbouring tiles are broken around the same point. Rounded, shell-shaped outlines with a sharp glaze edge.
- Inside a chip: rough orange-red clay, clearly lower than the glaze, with broken facets and small pits, and a thin pale line of glaze thickness around the rim. A few shallow chips lose only the glaze and show pale grey instead of clay.
- Two separate kinds of crack: a very fine crazing net in the glaze, faint and different on every tile, stronger on some and almost absent on others; and a few longer, darker, branching cracks that run from a chip or an edge across one tile. Cracks belong to their tile and stop at the joint.
- Stains with a cause: soft yellow-brown ageing, stronger near the joints, and thin grey and rust drips that run straight down from joints and chips.
- Base color: warm off-white glaze with small tone differences from tile to tile. No shadows or lighting baked in.
- Roughness: worn glaze is semi-gloss, dirt and drips are duller, clay and cement are fully matte. These must read as different surfaces. Metallic 0.
- Height: glaze, chip and joint at clearly different depths. Cracks are thin and shallow.
- At least 5 by 4 whole tiles, so the damage does not repeat too obviously. Vary it: some tiles nearly clean, some badly broken. The tile must repeat without a seam, and no chip, crack or drip may be cut at the border. Set a real size in meters that fits your tile count.
- Expose at least: glaze color, clay color, chip amount, crack amount, crazing amount, dirt amount and seed.

Before you build, look with find_nodes for ready graphs that fit, and use them only where they match the photo.

Work in this order: tiles and joints, then chips and clay, then the two kinds of crack, then stains and drips, then color and roughness. Check each stage with look before the next one. Compare flat with the photo at the same scale, and also check the sphere, tiled 3x3 and up close on one chip. Also try chip, crack and dirt amount at 0 and at maximum. Fix every warning. Do not stop at the first version that looks acceptable: list the three biggest differences from the photo, fix them, and do that at least twice.

Keep an honest log. Read the computer's clock for the start time before your first matdesk call and for the end time after the last one. Count every version you sent, refused ones included.

When finished: export the maps at 2048 for blender. Then make the folder readme/broken_tiles in the matdesk materials folder and put in it:
- broken_tiles.matdesk, the final graph, with any file it needs
- render.png, the sphere, made with the same matdesk program that your MCP server is set to run (look up its path in your MCP config and put it in place of MATDESK):
  MATDESK broken_tiles.matdesk --view sphere 1440 render.png
- flat.png, one flat tile seen from the front, lit. Try --view flat first; if your matdesk does not have it, use look.
- log.txt: this whole prompt, start time, end time, minutes, number of versions, what you measured in the photo, which ready graphs you used, and what is still weak compared with the photo. Write "unknown" for anything you did not measure. Leave two empty lines for me: "model:" and "thinking level:".

If matdesk itself lacks something you need, or you had to build by hand something that should be ready-made, say exactly what in the log instead of hiding it.
```

</details>

<details>
<summary>What the agent still found weak</summary>

- **Brass hatch:** the same dark patches and screw angles come back on every plate, and some raised treads look too evenly polished.
- **Walnut parquet:** the warmer blocks repeat visibly over a large floor, and the walking marks are easy to miss in soft light.
- **Sandstone wall:** a small pale block gives away the repeat on a wide wall, and some broken corners look rounded.
- **Wool blanket:** the fuzz is only in the maps, so no fibers stand out at the outline, and the weave is more regular than handwoven wool.
- **Arabic street sign:** some rust runs end in similar tips, and the sphere hides the border and the screws.
- **Star window:** some lines stop at a joint instead of running on, seven strips meet at the busiest joints, the streaks in the amber come close to marbled glass, and the same four stars can be recognised over a large area.
- **Broken tiles:** more tiles are damaged than in the photo, the broken clay is more even, the rims of the chips are a little too regular, and the finest cracks fade in small pictures.

</details>

The letters of the sign are outlines of [Noto Naskh Arabic](THIRD_PARTY.md#lettering-in-an-example), adjusted by the agent.

## A whole material

This is a complete file, [`glazed_tiles.matdesk`](examples/glazed_tiles.matdesk), and what it makes:

<p align="center"><img src="docs/images/glazed.jpg" width="440" alt="Glossy blue handmade tiles with pale joints, on a sphere"></p>

```text
matdesk 1
graph GlazedTiles(
  glaze: color = srgb(24,84,142) "Glaze",
  pooled: color = srgb(14,28,70) "Glaze where it is thick"
)
surface(width=.8,height=.8,depth=.004)

t = @Tiles(columns=8,rows=8,joint=.025)
shade = random(t.column,t.row,3)
lean = (random(t.column,t.row,7)-.5)*t.px
waves = fractal(4,16,octaves=4)
sand = fractal(8,170,octaves=3)
side = t.edge+(waves-.5)*.05
clay = smoothstep(side,0,.05)
thin = 1-smoothstep(side,.02,.13)

out height = clay*(.6+lean*.35+waves*.2)+sand*.03
deep = blend(glaze,pooled,shade*1.1+waves*.7-.5)
fired = blend(deep,srgb(168,160,124),thin*thin*.8)
out base_color = blend(srgb(176,168,154),fired,clay)
out roughness = blend(.9,.08+thin*.15,clay)
out metallic = 0
out normal = normal(height,$surface.scale)
out ao = occlusion(height,.02,$surface.scale)
```

`t.edge` is the distance to the joint. It shapes the relief, thins the glaze and decides where the surface is glossy, so all the maps agree. The colors in the header can be changed from outside without touching the file, for example with `--set "glaze=srgb(28,104,84)"`.

## Try it

For a first look, [open it in your browser](https://abdlrhmanmoh.github.io/matdesk/try/): pick a ready material and change its settings. Writing your own materials, connecting an agent, working on models and saving the maps take the program itself.

Download `matdesk-linux-x86_64.zip` from the [latest release](https://github.com/abdlrhmanmoh/matdesk/releases/latest). It is one program for 64-bit Intel or AMD Linux and needs nothing else installed. For Windows there is a new one, [see below](#windows). To use it with an agent, go straight to [Connect an agent](#connect-an-agent).

```sh
unzip matdesk-linux-x86_64.zip
cd matdesk
./matdesk examples/weathered_steel.matdesk --pbr 1024 1024 steel
```

`steel` now holds the maps, a `preview.png` and a `material.json` that describes them:

![Crops of the base color, normal, height, roughness, metallic and ambient occlusion maps of the steel](docs/images/maps.jpg)

<p align="center"><sub>Base color, normal, height, roughness, metallic, ambient occlusion</sub></p>

```sh
# See it on a sphere
./matdesk examples/weathered_steel.matdesk --view sphere 1024 sphere.png
# See and check every step of the graph on one sheet
./matdesk examples/weathered_steel.matdesk --steps 192 steps.png
# Change a parameter
./matdesk examples/river_stones.matdesk --view sphere 512 stones.png --set seed=9
# Look up nodes
./matdesk --nodes textile
./matdesk --inspect Tiles
```

### Build it yourself

For your own changes, or to try it on another system, you need Git and [stable Rust](https://rustup.rs/). It is developed and tested on Linux. The Windows program is [built on Linux](docs/windows.md).

```sh
git clone https://github.com/abdlrhmanmoh/matdesk
cd matdesk
cargo build --release
```

The program is then `target/release/matdesk`.

## Models

A graph can also be made for a model from Blender or another program. Its maps then fill the UV layout of that model.

<p align="center"><img src="docs/images/model_previews.jpg" alt="An old wooden crate with metal corners and a rope handle, and a worn blue oil drum on a pallet"></p>

<p align="center"><sub>A <a href="examples/models/crate.matdesk">crate</a> with four materials in one graph, and a <a href="examples/models/drum.matdesk">drum</a> with three. Also from Matdesk's preview.</sub></p>

<p align="center"><a href="examples/models/extinguisher.matdesk"><img src="docs/images/extinguisher.jpg" width="300" alt="A red fire extinguisher with chipped paint, a worn paper label in English and Arabic, a steel band and a rubber hose"></a></p>

<p align="center"><sub>A <a href="examples/models/extinguisher.matdesk">fire extinguisher</a>. The words on its label are parameters of the graph. The model was made for this example.</sub></p>

- **Opens** `.glb`, `.gltf` and `.obj` files that already have UVs.
- **Material slots:** each slot or object can get its own material, by name. Slots that share a layout share one set of maps, and slots that lie over each other get a set each.
- **Wear follows the shape:** paint chips and rubs off at edges, dirt gathers in corners and dust settles on top.
- **No seams to hide:** patterns are laid on at their real size and go across UV seams.

```sh
# What is in a model, and a picture with its UV layout
./matdesk examples/models/drum.glb --model sheet.png
# See the graph on its model, then write the maps
./matdesk examples/models/drum.matdesk --view model 1024 drum.png
./matdesk examples/models/drum.matdesk --pbr 2048 2048 drum
```

### One graph, many models

<p align="center"><img src="docs/images/one_graph.jpg" alt="A fire extinguisher, an oil drum on a pallet, a junction box and a wooden crate, all in the same worn green paint, bare steel and old wood"></p>

[`any_prop`](examples/models/any_prop.matdesk) takes its model from outside, so the same paint, metal and wood go on anything with UVs. Where a model has other names for its parts, they are matched on the command line:

```sh
./matdesk examples/models/any_prop.matdesk --pbr 2048 2048 props --on \
  "examples/models/drum.glb,Wood=Pallet,Metal=Caps,Rubber=" \
  "examples/models/crate.glb,Metal=Steel+Bolts,Rubber=Rope"
```

### High poly to low poly

<p align="center"><a href="examples/models/junction_box.matdesk"><img src="docs/images/junction_box.jpg" width="440" alt="An orange junction box with bolts, grooves and vents, chipped and dirty around them"></a></p>

<p align="center"><sub>This <a href="examples/models/junction_box.matdesk">junction box</a> has 100 triangles. The bolts, grooves and vents come from its high poly.</sub></p>

`high=` bakes a dense model of the same thing onto the one with UVs, and wear, dirt and shadow follow its bolts and grooves.

[More about models](docs/models.md)

## A whole scene

![An old red toolbox with chipped paint and rust along its lower edge, loose bolts and nuts in front of it on a worn bench, lit by a warm lamp](docs/images/toolbox.jpg)

An AI agent built this from a short request. The models come from a [script](docs/toolbox/scene.sculta) for [Sculta](https://github.com/wrong-nebula/sculta), the materials are [one Matdesk graph](docs/toolbox/scene.matdesk) with eight sets of maps, and the picture was taken with `matdesk --final`. No other 3D program was used, and nothing was retouched.

It took 189 minutes and 14 versions, in three rounds. More than half of that time was waiting for maps and pictures on four cores.

<details>
<summary>The request, translated from Arabic</summary>

> Let's start with the box.
>
> No, look, I want an agent to make the models too. We will use only Sculta and our Matdesk, without Blender.
>
> We need something really realistic.
>
> So we can put it in the README, and then we have the whole loop: materials, shading, models.

"The box" is an old steel toolbox with loose bolts, picked from three ideas. Two rounds of notes followed.
</details>

<details>
<summary>What still gives it away</summary>

- Chips and rust are in the shading only, so edges and outlines stay too clean up close.
- The chips on the wall are alike in size and spread too evenly.
- The wood goes soft very near.
</details>

`--final` is for the end of the work: light bounces between things, and there is a lens and lamps to place. It is a small path tracer on the CPU and much slower than the previews. This picture took about 7 minutes once the maps were there. [More about finished pictures](docs/final.md)

```sh
./matdesk examples/river_stones.matdesk --final 1500 1000 stones.png shape=ground pitch=30 fstop=4
```

## Sprites

![A glowing orange spell circle with Arabic words for the four elements, a puff of smoke and an empty game panel with a gold border](docs/images/sprites.jpg)

The same language makes pictures with alpha for effects and interfaces. The [spell circle](examples/spell_circle.matdesk), [smoke burst](examples/smoke_burst.matdesk) and [game panel](examples/game_panel.matdesk) are ready to change, and are laid on a dark ground here. They have not been tried in a game engine yet. [More about sprites](docs/sprites.md)

```sh
./matdesk examples/spell_circle.matdesk --sprite 1024 1024 circle.png
```

## Connect an agent

Let the agent do it. Paste this to one that can use your terminal, such as Claude Code or Codex:

```text
Set up Matdesk for me. Get the steps with
curl -fsSL https://raw.githubusercontent.com/abdlrhmanmoh/matdesk/main/docs/agent-setup.md
and follow them to the last line.
```

It installs the program, connects itself and tries it. Then restart the agent and ask for a material, for example "make me an old blue tiled wall and show it on a sphere". The ready programs are for 64-bit Intel or AMD computers with Linux or [Windows](#windows). PowerShell wants `curl.exe` in place of `curl`, which most agents know.

<details>
<summary>Or by hand</summary>

```sh
curl -fsSL https://raw.githubusercontent.com/abdlrhmanmoh/matdesk/main/scripts/install.sh | sh
```

[The script](scripts/install.sh) puts the [latest release](https://github.com/abdlrhmanmoh/matdesk/releases/latest) in `~/apps/matdesk`, checks it and prints the lines for your agent. For Claude Code that is:

```sh
claude mcp add --scope user matdesk -- ~/apps/matdesk/matdesk --mcp
```

Most others read a JSON file with this in it, with your own full path:

```json
{
  "mcpServers": {
    "matdesk": {
      "command": "/home/you/apps/matdesk/matdesk",
      "args": ["--mcp"]
    }
  }
}
```

</details>

Materials are kept in `~/matdesk-materials`. To use another folder, write its full path after `--mcp`.

The agent gets four tools:

- **`find_nodes`**: a short guide to the language, the nodes and complete materials to start from.
- **`write_graph`**: saves a graph or edits part of one, and reports likely mistakes such as an empty mask.
- **`look`**: a picture of the material, of one step, of every step or of up to nine variants at once, next to a reference if there is one. It also gives figures for color, roughness and relief.
- **`export_maps`**: writes the maps into a new folder each time.

It works only inside that folder, never deletes anything and needs no network. [Step by step, and how to update](docs/connect.md) · [More about the server](docs/mcp.md)

## Windows

`matdesk-windows-x86_64.zip` in the [latest release](https://github.com/abdlrhmanmoh/matdesk/releases/latest) is for 64-bit Windows 10 and 11 on Intel or AMD. It is new and has run only under Wine so far, not on a real Windows computer. There it makes the same maps as the Linux program, byte for byte. If you try it, please write in [Issues](https://github.com/abdlrhmanmoh/matdesk/issues) what worked and what did not.

Unpack it and open `CONNECT.md` in it: [how to connect an agent, and what Windows may say](docs/connect-windows.md) about a program that is not signed. An agent that gets the lines above sets it up by itself, which has not been tried on Windows yet either.

## What is in it

- **157 base nodes:** noise, shapes, blending, warping, blur, distance, scattering, hair and fibers, piles of 3D pieces, water runoff, flood fill, wear, normal and ambient occlusion.
- **109 [ready graphs](library/README.md):** bricks, planks, weaves, carpet, straw, wood grain, leather, rock, rust, peeling paint, scratches, leaks, water and more. Each is an editable text file.
- **91 complete materials** an agent can fetch by name and change, by subject with the best of each first. Eight of them are wide versions for large surfaces, where the closer ones [show their repetition](docs/mcp.md#repetition). Nine stylized ones come on top, in a list of their own.
- **Graphs inside graphs:** a graph can expose numbers, colors, text and masks, and be used as one step of another. The broken plaster above is laid over a complete brick material that way, at its real depth.
- **[Text, SVG and PNG](docs/drawing.md):** lettering in the graph, Arabic included, and shapes or pictures from files, all usable for scattering.
- **[Models with UVs](#models):** one graph textures a whole model, slot by slot, or many models in one run. A high poly can be baked onto its low poly on the way.
- **[Finished pictures](docs/final.md)** with bounced light, and **[sprites](docs/sprites.md)** with alpha.
- **Color from a photo:** `--palette` lists the main colors of a picture, and `match_color` takes them over into a material.
- **Glass and more:** optional maps for transmission, opacity, emission, subsurface, clear coat, sheen, anisotropy and colors of thin films.
- **Control per step:** 8, 16 or 32 [bits](docs/pbr.md#bit-depth), and nearest or smooth sampling where a step moves or stamps a picture.
- **[Export presets](docs/pbr.md#files-for-an-engine):** Blender, glTF, Godot, Unreal, Unity and specular/glossiness, or your own channel packing.
- **Checks:** warnings for empty masks, clipped maps and edges that do not meet when tiled.

The engine brings its own math instead of using that of the system, so the same file, size and version give the same maps bit for bit on another computer, however many cores do the work.

## Limits

- It runs on the CPU only. On four cores of a 2.1 GHz server, most materials measured take 5 to 20 seconds for all maps at 2048 pixels and up to about 80 at 4096. 8192 pixels needs several gigabytes of memory.
- The export presets follow the engines' public documentation. They have not been tried inside the engines yet.
- The quick preview is for judging a material and has no cast shadows apart from relief on the sphere. `--final` has them, but takes minutes, and knows no hair, fog or light inside a material.
- A high poly is baked straight onto the low one, so tall, thin details such as long bolts look flat.
- Your own fonts must be TrueType (`.ttf`). OpenType `.otf` files are not supported yet.
- Models are read from glTF and OBJ, not from FBX or `.blend`, and must have UVs already. Nothing is unwrapped here.
- On a model, relief is in the shading only, its outline does not change. A graph that makes several sets of maps is slow, the drum takes over a minute and a half at 2048 pixels on that server.
- Maps are saved as PNG, up to 16 bits per channel.
- Some materials are weaker than others. Moss and snow still look less natural than the ones shown here. The stylized ones have light painted into their color, from the upper left.

## Learn more

| Task | Guide | Editable graph |
| --- | --- | --- |
| Place stitches and stamps along a path | [Paths](docs/path.md) · [Splatter](docs/splatter.md) | [Curve scatter](examples/curve_scatter.matdesk) |
| Vary the color of every scattered piece | [Small stamps and identities](docs/splatter.md#small-stamps) | [Leaf litter](examples/leaf_litter.matdesk) |
| Give each tile its own relief | [Regions](docs/regions.md) | [Flood fill](examples/regions.matdesk) |
| Add wear from curvature and occlusion | [Map-driven wear](docs/wear.md) | [Worn paint](examples/wear.matdesk) |
| Mix six channels with one height mask | [Material layers](docs/pbr.md#height-aware-material-mixing) | [Layered plates](examples/layers.matdesk) |
| Set the real size, cut out shapes, glow | [Real-world size and extra maps](docs/pbr.md#real-world-size) | [Leaf card](examples/leaf_card.matdesk) |
| Texture a model with UVs | [Models](docs/models.md) | [Crate](examples/models/crate.matdesk) · [Drum](examples/models/drum.matdesk) |
| Take a finished picture with lamps and a lens | [Finished picture](docs/final.md) | |
| Make a picture with alpha | [Sprites](docs/sprites.md) | [Spell circle](examples/spell_circle.matdesk) |
| Bring words, logos and pictures | [Words, SVG files and pictures](docs/drawing.md) | [Marked crate](examples/marked_crate.matdesk) |
| Read PNGs and pack data channels | [Raster inputs and outputs](docs/raster.md) | [Bitmap inputs](examples/bitmap.matdesk) |
| Program pixel values and stamp sizes | [Scalar processors](docs/processors.md) | [Embossed dots](examples/processors.matdesk) |

There is also a [cookbook](docs/cookbook.md), a description of the [graph language](docs/subgraphs.md) and a guide to the [3D views](docs/inspect.md).

To use Matdesk from Rust, start with [`Graph`](examples/preview.rs) for one render or [`Session`](examples/incremental.rs) to edit a graph and reuse earlier results. `cargo doc --open --no-deps` builds the API reference. For scripts, `--error-format json` writes structured errors and `--threads N` limits the cores. The engine also runs inside a web page: [how those pages are built](web/README.md). See [incremental evaluation](docs/incremental.md) and the [CLI options](docs/cookbook.md#cli-options-and-errors).

## Contributing

Read the [contributor guide](AGENTS.md), [what works now and what may come next](docs/roadmap.md) and [design decisions](docs/decisions.md). New versions go out as described in [releasing](docs/releasing.md). Before submitting changes, run:

```sh
cargo fmt --check
cargo test --all-targets
cargo clippy --all-targets -- -D warnings
```

## License

Matdesk's original code, documentation and procedural graphs are licensed under the [MIT License](LICENSE).

Third-party material retains its own licensing terms. See [credits and notices](THIRD_PARTY.md).
