# Honed white marble

![Default square marble preview](preview.png)

[Slab](slab.matdesk) layers cool stone clouds, warm inclusions and dark seams. [MineralVeins](../materials/mineral_veins.matdesk) warps diagonal bedding planes and breaks up finer cell edges. The apparent depth is painted into the color, not subsurface scattering. No bitmap inputs.

From the repository root, after `cargo build --release`:

```sh
target/release/matdesk examples/marble/slab.matdesk --pbr 512 512 target/marble
target/release/matdesk examples/marble/slab.matdesk --set seed=81 --set bend=.3 --view tiled 512 target/marble-repeat.png
target/release/matdesk examples/marble/slab.matdesk --view plane 512 target/marble-relief.png
```

`target/marble/preview.png` is the image above. The [six maps](../../docs/pbr.md) default to a square physical tile, tangent +Y up and normal height scale .006 tile heights. Set `aspect` to physical width/height. Try `width=.008` to `.025` in bedding cycles and `bend=.08` to `.35` for displacement. `branches`, `pigment`, `relief` and `polish` are intended for 0–1. `pigment` affects only color; `relief` controls etching. Seed changes the distortion and fine cell pattern without changing the large diagonal direction.

Inspect `veins`, `cloud` and `secondary` before grading. At small sizes the narrowest threads may disappear; evaluate at the delivery size before raising branch contrast. The grazing preview can wash out polished highlights; also inspect the base color directly.
