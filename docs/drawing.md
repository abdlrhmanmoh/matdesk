# Words, SVG files and pictures

Bring a complicated shape from a file instead of building it from discs and squares. Everything here is white on black with clean edges, repeats over the tile, and works as a mask, a height or a stamp.

```text
label = text("MD-4471",.12,stencil)
logo = svg("art/logo.svg",.5,y=.7)
sticker = image("art/sticker.png",.4)
hole = image("art/sticker.png",.4,output=alpha)
painted = blend(metal,sticker,hole)
```

A [marked crate](../examples/marked_crate.matdesk) uses all of it with wear, rust and a cast plate.

## Files

Names stand in quotes and are relative to the graph file, like imports. A graph that an agent writes reads only from its own folder: links and `..` that lead out of it, absolute paths and addresses give the same answer as a missing file. `--watch` renders again when one of the files changes. A graph applied as plain text has no folder and reads no files.

|Ending|Read by|Limits|
|---|---|---|
|`.svg`|`svg`, `svg_path`|8 MB, 3 million points after curves are flattened|
|`.png`|`image`|8 or 16 bits, gray, color or palette, with or without opacity; 67 million pixels|
|`.jpg`|`image`|8 bits, gray or color, sequential or progressive, turned upright by its Exif orientation; 67 million pixels|
|`.ttf`|`text`|32 MB, TrueType outlines|

What is left out or read differently comes back as a warning next to the picture.

## Words

`text(words,size=.2,font=bold,align=center,x=.5,y=.5,degrees=0,spacing=0,leading=1,width=.9)`

- `size` is the height of a capital letter in tile heights. Words wider than `width` shrink to fit; `width=0` lets them run on around the tile.
- `\n` starts a new line, `\"` is a quotation mark.
- `x` and `y` are the middle of the block, or its left or right edge with `align`.
- `output=id` gives each letter its own gray, for `region_random` and the like through `flood_fill`, or for a letter that has dropped off.

Any TrueType font works: copy its `.ttf` next to the graph and write its file name in quotes.

```text
name = text("شارع النيل",.2,"naskh.ttf")
```

`bold` and `stencil` are [inside the program](../fonts/README.md). Fonts installed on the computer are not looked up by name, so the same folder gives the same picture everywhere. Fonts with PostScript outlines, mostly `.otf`, collections (`.ttc`) and packed web fonts are not read. A variable font is drawn at its standard weight and width; copy a separate bold file for bold.

Arabic runs from right to left with joined letters, lam-alef and vowel marks, also mixed with Latin and numbers in one line. The rules for direction cover signs and labels, not every case of the Unicode standard: parentheses around mixed text deserve a look. Letters, dots and vowels follow the rules of the font itself, from plain Kufi to Ruqaa and Nastaliq, where words slope and letters change with their neighbors. Scripts that reorder letters, such as Devanagari, are not laid out.

Words can be a parameter, and then come from outside:

```text
graph Sign(words: text = "STOP" "What it says")
out mask = text($words,.3,stencil)
```

`@Sign(words="EXIT")` in another graph, `--set words=EXIT` on the command line and `"set": {"words": "EXIT"}` from an agent change them.

## Drawings

`svg(file,size=.9,x=.5,y=.5,degrees=0,fit=page,output=mask)` paints paths, rectangles, circles, ellipses, lines and polygons with groups, `use`, transforms, fill rules, strokes with their caps, corners and dashes, opacity and simple style sheets.

- `output=mask` is white wherever something is painted, also in black or white. `output=paint` is its colors: blend them over the material with the mask. `output=id` gives each shape a gray.
- `fit=page` keeps the empty margin of the page, `fit=drawing` fits the shapes themselves.
- Markup can stand in the graph, with single quotes inside: `svg("<svg viewBox='0 0 2 1'><path d='M0 1 1 0 2 1z'/></svg>")`.
- Text (turn it into paths before saving), pictures, clipping, masks, filters and patterns are left out. Gradients become their average color. Scripts never run and links to other files are never followed.

`svg_path(file,index)` takes one curve of the drawing as a [path](path.md), in the same place as `svg` puts it.

## Pictures

`image(file,size=1,x=.5,y=.5,degrees=0,fit=whole,output=paint)`

- `output=alpha` is the opacity of the PNG. Without any it is the rectangle of the picture, and a warning says so.
- Color is read as sRGB. `output=value` keeps the numbers of the file, as heights and masks need them. `values=` decides otherwise.
- `size=1` with a square picture fills the tile, and its opposite edges meet: a tileable picture stays tileable. `fit=stretch` does it for any proportions. `size=.25,across=4,down=4` lays 4 by 4 of them without a joint.
- Pictures drawn small are averaged; `resample=nearest` keeps blocks, for IDs.

To feed a graph from the outside without naming files in it, see [raster inputs](raster.md).

## Placement

All three take `across` and `down` for copies, `shift` to move every second row, and `aspect=$surface.aspect` for tiles that are not square. `size` stays relative to the tile, so shrink it to fit. For scattered or random copies, use the result as a stamp:

```text
arrow = svg("art/arrow.svg",.9)
marks = splatter(scatter_layout(7,30,.05,.1,360),0,arrow,resample=area)
```

Colors run a few pixels past the edge of a drawing or picture, so that no dark rim shows where a soft mask lets them through.
