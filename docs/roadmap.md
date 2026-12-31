# What works now, and what may come next

State of version 0.6.0. `matdesk --nodes` and `matdesk --inspect NAME` list what the program really has; if this page disagrees with them, they are right.

## What works now

|Subject|Where|
|---|---|
|Text graphs with typed parameters, limits, local graphs and nesting|[Language](subgraphs.md), [authoring](authoring.md)|
|Noise, shapes, math, color, blur, distance, warps, transforms|[Cookbook](cookbook.md), [adjustments](adjust.md), [transforms](transform.md), [shapes](shapes.md), [sources](sources.md)|
|Scattering with stable identities, own size, turn, order and color for each piece|[Splatter](splatter.md)|
|Pieces in space that fall and pile up, hair and fibers|[Solids](solids.md)|
|Regions, flood fill, patterns that turn with each piece|[Regions](regions.md)|
|Paths, text with any `.ttf`, SVG, PNG and JPEG|[Paths](path.md), [drawing](drawing.md), [raster](raster.md)|
|Wear, runs, water over any relief|[Wear](wear.md), [ready graphs](../library/README.md)|
|PBR export with engine presets, 8 to 32 bits for each step, glass, opacity, glow|[PBR](pbr.md)|
|Models with UVs and several material slots, and a high poly baked to a low one|[Models](models.md)|
|A server with four tools for agents|[Agent server](mcp.md)|
|CPU previews, a sheet of every step, checks|[Views](inspect.md)|
|A finished picture with light that bounces, a lens and lamps|[Finished picture](final.md)|

## Known weak spots

- Engine presets follow public documentation and were not tried inside the engines.
- A height map has no undersides, so deep piles grow walls when they are strongly displaced on a sphere. Judge them flat.
- Moss, snow and felt look less natural than the best materials.
- On a model relief is in the shading only.
- Fonts are `.ttf` only. Models are glTF and OBJ.

## May come next

Ideas, not promises. None is started, and none goes in without the owner's word.

- A label or picture placed on a model by position, size and direction.
- The maps connected for you: a textured glTF or a short Blender script beside the files.
- A graphics card as an optional second engine. The processor stays the reference.
- Growing patterns such as lichen and coral; clear coat, sheen and anisotropy.
- Erosion of a height map. A first prototype failed.

Better choice among what exists goes before more nodes.

## Will not come

A window or node editor, a built-in image model, unwrapping or modelling, and files of other vendors' programs. See [decisions](decisions.md).
