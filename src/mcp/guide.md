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

body = fbm($seed,4,4,6) | auto_levels()
grain = noise(31,90,90)
chips = fbm(12,7,7,6) | auto_levels() | smoothstep(.62,.66)
bare = chips * smoothstep($wear,.2,.5)
paint = blend(srgb(172,160,138),srgb(196,186,164),body)
plaster = blend(srgb(150,132,112),srgb(176,160,140),grain)

out height = .6 + body*.12 + grain*.03 - bare*.3
out normal = normal(height,$surface.scale,filter=sobel,aspect=$surface.aspect)
out ao = ao(height,$surface.scale,aspect=$surface.aspect)
out base_color = blend(paint,plaster,bare)
out roughness = .55 + bare*.3 + body*.08
out metallic = 0
```

- **Maps.** A material needs `out` lines named base_color, normal, ao, roughness, metallic and height. opacity, emissive and subsurface are optional.
- **Types.** gray, color, normal, region, path and layout do not mix by themselves. `+ - * /`, `min` and `max` work on gray. Use `blend` to mix colors by a mask and `gradient_stops` to color a gray field.
- **Color.** `srgb(180,105,75)` takes the 0..255 values of a color picker. `rgb(.45,.14,.07)` is linear. Real surfaces rarely go below 0.02 or above 0.8 linear.
- **Pipes.** `x | f(a)` is `f(x,a)`. A literal number works where a field is expected.
- **Parameters.** `$name` reads a header parameter wherever a literal number can stand. Arithmetic is not allowed there. Shift the field instead: `smoothstep(loss-$amount,0,.01)` moves an edge over the whole range of the parameter.
- **Ready graphs** start with `@`: `b = @Bricks(columns=6,alternate=6,rows=12)`, then `b.edge`, `b.id`, `b.column`. A graph with one output is used directly.
- **Per piece variation.** `random(b.column,b.row,3)` gives each brick its own value. `region_random` does the same for flood-filled shapes.
- **Order of work.** Shape the height first. Derive normal, ao and wear masks from it, then color and roughness from the same masks, so that the maps agree.
- **Depth** is what makes relief believable. Paint is 0.1 to 0.5 mm thick, rust and plaster 1 to 4 mm, brick joints 5 to 10 mm, cobbles 20 to 40 mm. `ao` is nearly white on shallow materials, and that is right.
- **Repetition.** With 2 or 3 periods one big shape dominates and the eye finds it in every tile. Use 4 or more for the largest shapes, and check `view=tiled`.
- **Stretch.** Different periods per axis give directions: `fbm(5,60,2,5)` makes vertical streaks, `fbm(5,4,120,5)` brushed horizontal lines.
- **Metal.** metallic is 1 on bare metal and 0 elsewhere. Steel is about srgb(180,178,174) with roughness .25 to .5. It looks dark in `view=flat`, so judge it on the sphere.
- **Bit depth.** Every call takes `bits=8`, `16` or `32`, and `x | bits(16)` does it for an expression. Steps already work in 32-bit float, so a lower depth only loses precision for what follows, and 8 and 16 cut values to 0..1. Set `bits=16` on the step behind a map or mask to save that file with 16 bits: worth it for the roughness and normal of glossy surfaces and for maps that will be graded later. Choices in export_maps win over the graph.
- **Limits.** Values are clamped to 0..1 when written. Keep height inside that range or flat patches appear.

## Masks from a mask

Real wear follows shapes. Build one field that says how worn each spot is, and take every mask from it:

```text
worn = fbm(7,5,5,6) | auto_levels()
detail = fbm(31,40,40,5) | auto_levels()
chip = smoothstep(worn,.6,.61)
# A ragged rim just inside, from the same field plus detail. A band of even width looks drawn.
rim = chip * (1 - smoothstep(worn+(detail-.5)*.08,.62,.65))
# A soft halo just outside.
halo = (1-chip) * (1 - smoothstep(distance(chip,.05),0,.03))
# Runs below: streaky columns of the chip, dragged down.
columns = fbm(53,60,2,4) | auto_levels() | smoothstep(.4,.8)
runs = streak(chip*columns,.3) * (1-chip)
```

Layer from the bottom up: `blend(blend(steel,rust,rust_mask),paint,1-chip)`, and use the same masks for height and roughness.
