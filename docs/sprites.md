# Sprites

A sprite is one picture with alpha, for effects, icons and interfaces. Any graph with `out base_color` and `out opacity` gives one; the other maps of a material are not needed.

```text
matdesk 1
graph Spark(color: color = srgb(255,190,90))
glow = shape(disc,.9,bell)
out base_color = color
out opacity = glow
```

```sh
matdesk spark.matdesk --sprite 256 256 spark.png
matdesk spark.matdesk --sprite 256 256 spark.png --premultiplied
matdesk spark.matdesk --view sprite 512 look.png
```

The view shows it on a checkerboard and, at half the size, on black and on white. Agents get the same with `look` and `export_maps` of the [server](mcp.md); `target` "sprite" also takes a complete material.

- **Alpha.** Straight by default, as PNG has it. Use `--premultiplied` where an engine or a blend mode asks for color that is already multiplied. The factor is applied to the values in the file, after the sRGB curve.
- **Soft edges.** With straight alpha the color below the edge still counts. Let it go on past the mask. Color that fades to black gives a dark fringe.
- **Light.** For additive blending save the light alone on black, with `emissive` as the node. For ordinary blending divide the color by its strongest channel `c` and use `power(c,.4545)` as opacity: on black it then looks like the light itself. Light pales on a white ground either way.
- **Where it is laid down.** Most 2D programs mix the values on screen, and so do the views here. Blender and engines in linear space mix light, so half-transparent parts such as a halo or a glass panel let more of a bright ground through there.
- **Size.** Without a height the views and agents keep the proportions of `surface(width=,height=)`. Lines that must sit on the pixel grid need the saved size as parameters. `UiFrame` works that way: `--set w=1000 --set h=360 --sprite 1000 360`.
- **Stretched frames.** Save `UiFrame` at 160 by 160 and cut it 64 pixels from every side: the strips between the corners do not change along their length. With `ornament=0,margin=5,notch=6,line=2,gap=2,glow_width=8` 48 by 48 and 16 pixels are enough.
- **Frames.** An animation is one render per frame with another parameter, such as `age` of `SmokePuff`. Putting them on one sheet is left to the program that plays them.

Ready: [spell circle](../examples/spell_circle.matdesk), [smoke burst](../examples/smoke_burst.matdesk), [game panel](../examples/game_panel.matdesk), on the graphs [MagicCircle, SmokePuff and UiFrame](../library/README.md).
