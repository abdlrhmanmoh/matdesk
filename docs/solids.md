# Solids and piles

`splatter` lays flat patterns over each other, so every stone shows the same side. `pile` works with solid pieces instead: each one is turned in space, falls on what is already there and is seen from above.

```text
bed = packed_layout(4,500,.05,.13,360,-.35)
stone = solid_stone(1,faces=11,soft=.35,flat=.35)
rock = pile(bed,0,stone,tilt=40)
chips = pile(packed_layout(5,1500,.01,.03),rock,stone,settle=6,tilt=60)
height = pile_map(chips,height,full=.12)
tone = region_random(pile_pieces(chips),3)
```

## Shapes

A solid fits a box one stamp wide. `x` and `y` run like the tile, `z` is up.

- `solid_stone` is a ball cut by planes. Every stamp gets new planes, so no two stones are alike. `faces=0` is a pebble, `flat=.9` with few faces a slab, `long=1` a splinter.
- `solid_sheet` bends a mask in space, with the tip of a leaf up in the tile. `relief` raises its veins.
- `solid_rod` is a round twig from left to right, with side shoots.
- `solid_turned` spins an open path around the upright line at `x=.5`.
- `solid_cut` cuts a closed path from a plate. `hole` opens a round hole in the middle.
- `solid_join` makes one piece of two: a head and a shank are a bolt.

## How pieces come to rest

Stamps fall in the order of their layout, and `packed_layout` puts large ones first. A piece slides up to `settle` times its size to a lower place, takes over a share `lean` of the slope there, leans by up to `tilt` degrees more, and goes down until a share `sink` of its base is in the ground. `steady` tries several leans and keeps the one that lies lowest, so that a bolt lies on its side; at 0 it may stand on its end. Nothing is pushed away by a later piece, and pieces do not roll on.

The fall is worked out on one grid of 512 by 512 cells, from a layout, a ground and solids made 2048 texels wide whatever size is rendered, so a pile keeps its arrangement at every size. That costs a small preview up to a few seconds when leaves are cut from masks. Strands of `fibers` read a ground of the size that is rendered: one may lie a little differently, but none moves the next. Pieces smaller than about 1/200 of the tile are too small for it and only sit roughly right. `onto` takes a gray ground, `scale` tile widths high, or an earlier pile. The pieces of one pile may cover the tile 64 times at most.

## Hair and fibers

`fibers` grows up to 400000 thin strands on a gray ground or on an earlier pile, and gives a pile that the same operations read.

```text
hair = fibers(0,70000,.13,.002,flow=(fractal(3,2)-.5)*.3,degrees=80,stand=.35,clump=.55,clumps=.04)
height = pile_map(hair,above,full=.045)
color = blend(skin,gradient_stops(pile_map(hair,x),0,root,1,tip),pile_map(hair,mask))
```

Each strand starts at a root, points along `degrees` plus the turn of the `flow` map, bends by `curl` and `kink`, and rises by `stand` until `droop` brings it down again. `clump` pulls the tips of neighbors together, `bundle` their roots, and `twist` winds them around the middle of the clump. Lying strands follow the ground; `stiff=1` lays them straight over its hollows. Strands pass through each other where they cross and do not push.

A strand is often thinner than a texel. `samples=2`, the default, draws four samples for each texel, so `mask` is a real opacity and `x`, `y`, `z`, `tone` and `kind` are means over the strands that show there. Strands thinner than a sample are drawn one sample wide, so very fine hair looks denser in small pictures. Above 3072 texels there is one sample for each. `pile` takes `samples` as well; there the default is 1. `pile_pieces` keeps one strand per texel, so use `tone` for random colors.

## Reading a pile

Heights are in tile widths. `pile_map(p,height,full=.12)` is 1 at 0.12 tile widths, which is true to scale when the `surface` depth is 0.12 of its width. `x`, `y` and `z` are the place on the piece before it was turned, so a pattern read with `sample` runs through a stone and turns with it:

```text
band = sample(fractal(3,1,14,octaves=4),pile_map(p,x),pile_map(p,z))
```

`layer` tells which of several piles a piece fell with, `solid` which of the solids it is. `pile_paint(p,back,picture)` lays a picture on the pieces, one for all solids or one for each.

Only what is seen from above is kept: a height field has no undersides, so displacement draws a wall below the rim of a leaf or a twig that hangs free. More `sink`, or soil between the pieces, keeps those walls low. `pile_map(p,above,full=.08,fill=.1)` starts at the level that a tenth of the tile lies below, whatever the shapes are. It is 1 at 0.08 tile widths above that level, or at the highest pieces if they reach further, so a change of shape does not cut the tops off. `max(x,0)` then is the soil.

Ready graphs: [Fur](../library/fur.matdesk), [CarpetPile](../library/carpet_pile.matdesk), [Felt](../library/felt.matdesk), [Straw](../library/straw.matdesk), [Fuzz](../library/fuzz.matdesk), [StonePile](../library/stone_pile.matdesk), [ForestLitter](../library/forest_litter.matdesk), [WoodChips](../library/wood_chips.matdesk), [LooseBolts](../library/loose_bolts.matdesk). Code: `src/solid.rs`.
