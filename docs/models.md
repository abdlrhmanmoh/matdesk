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

glTF is an open format that Blender, Maya, 3ds Max, Houdini and the engines write, with units, names and tangents defined in its specification. FBX is closed and has none, and STL has no UVs at all. A model has at most 4 million triangles and a file 512 MB.

## Steps

`matdesk --nodes model_` lists them. `model` opens a file; `parts="Cup,Handle"` takes some of its objects or slots and leaves the rest of a scene out. `model_part` is the mask of a slot or object by name, `model_ids` gives slots, objects, loose pieces, UV pieces or vertex colors as regions. `model_ao`, `model_edges`, `model_map` and `model_color` read the shape. `on_model` lays any tile on the model at its real size. `model_normal` turns a height into a normal map.

- **Seams.** Patterns are laid on from six sides of a box in space, and slopes are followed over the surface, so neither changes at a UV seam. Texels outside the layout repeat the nearest place on the surface, which pads every piece as far as there is room.
- **Tangents** are those of MikkTSpace, which Blender, glTF, Unreal and Unity use. On the flat faces of the crate the normals that Blender reads from the map lie within a tenth of a degree of the intended ones.
- **Sets of maps.** Slots that lie over each other in the layout, by more than 2% of the smaller one, get a set each. So do UV tiles from 1001 on. `sets=one` and `sets=slots` decide it by hand.
- **Problems** in the UVs are named with the object and slot they are in: none at all, collapsed to a point, lying over each other inside a slot, outside the square, too close together. Nothing unwraps a model here.

## Wear

`ModelPaint` is used, painted metal as a whole, `ModelWear` its damage alone. They were made beside scans and photos of worn paint: most edges stay whole, some lose a thin broken line, and whole flakes with sharp corners go in the few places that are hit. `where` says which places those are.

## Time

On four cores of a server at 2.1 GHz, `--pbr` with the files:

| Graph | 2048² | 4096² |
| --- | --- | --- |
| Crate, 12,000 triangles, one set | 27 s | 84 s |
| Drum, 5,000 triangles, three sets | 102 s | not measured |
| `ModelPaint` on 1,000,000 triangles | 46 s | not measured |

## Limits

- The maps show relief by light only. The outline of the model stays as it is.
- Box projection blends where two sides meet on a slope, which softens a strong pattern there. `by=uv` follows the layout instead and shows its seams.
- Blur, distance and the masks for tiles know nothing of UV seams. Use them on a tile before it goes on.
