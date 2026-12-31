# Models with UVs

A graph can be made for a model from another program instead of a tile. Its maps then fill the UV layout of that model.

![A wooden crate and an oil drum on a pallet, each textured by one graph](images/models.jpg)

Rendered in Blender with the exported maps. The [crate](../examples/models/crate.matdesk) has four material slots on one shared layout, so it gets one set of maps. The [drum](../examples/models/drum.matdesk) has three slots whose UVs lie over each other, so its graph makes three. A third, the [fire extinguisher](../examples/models/extinguisher.matdesk), has a paper label whose words are parameters, laid around the tank. All three models are part of this project and under its license.

```sh
matdesk crate.glb --model sheet.png                      # what is in it, and a picture with its layout
matdesk crate.matdesk --view model 640 crate.png         # four sides
matdesk crate.matdesk --view model 900 900 near.png 35 22 3   # yaw, pitch and zoom
matdesk crate.matdesk --pbr 2048 2048 maps               # the maps
```

Agents do the same with `look` and `export_maps`.

## Files

| Read | Not read |
| --- | --- |
| `.glb` and `.gltf` (glTF 2.0) with their `.bin` files beside them, `.obj` | `.fbx`, `.blend`, `.usd`, `.stl`: export glTF 2.0 |
| UV maps, normals, vertex colors, names of materials and objects, transforms, mirrored parts | Draco and meshopt compression, skeletons, animation, materials and textures of the file |

glTF is an open format that Blender, Maya, 3ds Max, Houdini and the engines write, with units, names and tangents defined in its specification. FBX is closed and has none, and STL has no UVs at all. A model has at most 4 million triangles, a high poly 10 million, and a file 512 MB.

## Steps

`matdesk --nodes model_` lists them. `model` opens a file; `parts="Cup,Handle"` takes some of its objects or slots and leaves the rest of a scene out. `model_part` is the mask of a slot or object by name, `model_ids` gives slots, objects, loose pieces, UV pieces or vertex colors as regions. `model_ao`, `model_edges`, `model_map` and `model_color` read the shape. `on_model` lays any tile on the model at its real size. `model_normal` turns a height into a normal map.

- **Seams.** Patterns are laid on from six sides of a box in space, and slopes are followed over the surface, so neither changes at a UV seam. Texels outside the layout repeat the nearest place on the surface, which pads every piece as far as there is room.
- **Tangents** are those of MikkTSpace, which Blender, glTF, Unreal and Unity use. On the flat faces of the crate the normals that Blender reads from the map lie within a tenth of a degree of the intended ones.
- **Sets of maps.** Slots that lie over each other in the layout, by more than 2% of the smaller one, get a set each. So do UV tiles from 1001 on. `sets=one` and `sets=slots` decide it by hand.
- **Problems** in the UVs are named with the object and slot they are in: none at all, collapsed to a point, lying over each other inside a slot, outside the square, too close together. Nothing unwraps a model here.

## One graph, many models

A graph that takes its model from outside is set up once and run on anything with UVs, as [any_prop](../examples/models/any_prop.matdesk) is:

```text
graph WorkshopPaint(m: model, wear: number 0..1 = .6)
wood = model_part(m,"Wood")
```

```sh
matdesk any_prop.matdesk --pbr 2048 2048 maps --on models/*.glb            # a folder in maps for each
matdesk any_prop.matdesk --view model 300 300 all.png 30 18 1 --on models/*.glb   # one picture of all
matdesk any_prop.matdesk --set m=drum.glb --view model 640 drum.png        # one of them, for any command
```

- **Agents** put `{"m":"drum.glb"}` into `set`, a list into `variants` to see several side by side, and `models` into `export_maps` for a numbered directory each. Paths count from the folder of the server there, and nothing outside is read. On the command line they are paths like any other.
- **A graph that names its model** runs on another one as well: `--on` works on it, and so does `model` as the name in `--set` and `set`. The new model takes the place of the whole call, settings such as `parts` and `high` included, because those belong to the old one.
- **Names of parts.** `model_part(m,"Metal")` on a model without that part names every part that is missing and those that the model has. `crate.glb,Metal=Steel+Bolts,Rubber=` says that Steel and Bolts are the Metal of the graph, and that there is no Rubber. In a file the same is `model("crate.glb",names="Metal=Steel+Bolts,Rubber=")`.
- **Settings of `model`** go behind the file in the same way: `low.glb,high=high.glb`, `scene.glb,parts=Cup+Lid`, `cup.glb,uv=2`.
- **One that fails** does not stop the others. It is named when it happens and again at the end, and the command then reports a failure.
- **Size.** Ready wear, dirt and paint fit the size of each model, so the same paint has larger flakes on a larger one. `size` in meters keeps flakes, chipped edges and relief the same everywhere. The pattern repeats after that length, which soft clouds on a large flat face show first; on a model more than three times as long, choose a larger size.

The graph, the file of the model and the settings decide the result, never the order of the models or what else is made in the same run. `material.json` keeps the choice as `chosen`.

## High poly

```text
m = model("junction_box_low.glb",high="junction_box_high.glb")
out normal = normal_combine(model_detail(m),p.normal)
out height = model_relief(m)
out ao = model_ao(m)
```

`high=` opens a dense model of the same thing in the same place. The maps still belong to the low poly and its UVs. The [junction box](../examples/models/junction_box.matdesk) is a small pair to start from.

- **Wear, dirt and shadow follow it.** `model_ao`, `model_edges`, `model_map` and `model_color` read the high poly, and so do `ModelPaint`, `ModelWear`, `ModelGrime` and `ModelDust`. A bolt that exists only there gets its own chips and its own dirt.
- **`model_detail`** is its normal map, in MikkTSpace. `normal_combine` puts relief of your own on it.
- **`model_relief`** is its height: .5 on the low poly, brighter above it. 0 and 1 are the largest distance found, or `range` in meters.
- **Names.** With several objects, `Knob_low` looks at `Knob_high` only, so close parts do not print on each other. `_low`, `_lp`, `_high`, `_hp` and what follows them do not count, and `Knob_high_bolts` belongs to `Knob_low` too. `pairs=all` lets everything look at everything.
- **Distance.** How far the high poly lies from the low one is measured by itself, for every object. `distance=` in meters decides it by hand. A ray never goes past the middle between two parts that face each other, nor out through the back.
- **Bolts stay upright.** Rays turn towards the soft normal only close to hard edges, so details on a flat face do not lean. No cage has to be made.
- **Misses.** Where a ray meets nothing the nearest place on the high poly is taken, so no hole is left. Every check says which object it happens on, how often and where in the layout, and `model_relief(m,missed)` is the mask. Parts that run into each other always have some.

## Wear

`ModelPaint` is used, painted metal as a whole, `ModelWear` its damage alone. They were made beside scans and photos of worn paint: most edges stay whole, some lose a thin broken line, and whole flakes with sharp corners go in the few places that are hit. `where` says which places those are.

## Time

On four cores of a server at 2.1 GHz, `--pbr` with the files:

| Graph | 2048² | 4096² |
| --- | --- | --- |
| Crate, 12,000 triangles, one set | 27 s | 84 s |
| Drum, 5,000 triangles, three sets | 102 s | not measured |
| `ModelPaint` on 1,000,000 triangles | 46 s | not measured |

A high poly of 5 million triangles takes 10 s to open and 0.9 GB of memory. Its normal map takes about 3 s more at 1024² and 10 s at 2048².

## Limits

- A strongly curved low poly with few sides shows its corners in the outline, whatever its maps hold.
- Details of a high poly on both sides of a hard edge are squeezed or stretched a little within the band where the rays turn.
- The maps show relief by light only. The outline of the model stays as it is.
- Box projection blends where two sides meet on a slope, which softens a strong pattern there. `by=uv` follows the layout instead and shows its seams.
- Blur, distance and the masks for tiles know nothing of UV seams. Use them on a tile before it goes on.
