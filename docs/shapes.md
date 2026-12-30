# Shapes

`shape` and `cube` draw white on black with clean edges, ready as stamps, masks and height. `circle` and `rounded_box` give [signed distances](grayscale.md) instead. Words and shapes from a file come with [`text` and `svg`](drawing.md).

```text
star = shape(star,.8,slope,sides=6,inner=.4)
ring = shape(disc,hollow=.6,top=dome)
tiles = splatter(grid_layout(8,8),0,shape(polygon),resample=area)
```

## Outlines and tops

`shape(kind,size=.9,top=flat,...)` combines an outline with a relief.

|Outline|`sides`|`inner`|
|---|---|---|
|`disc`, `square`, `drop`|||
|`polygon`, `star`|corners, 6 and 5 if left out|waist of the star, 1 is as wide as its tips|
|`capsule`||thickness as a share of the length|
|`cross`||width of the arms|
|`crescent`||thickness|

|Top|On a disc|On a square|
|---|---|---|
|`flat`|disc|square|
|`slope`|cone|pyramid|
|`dome`|ball, or hemisphere|pillow|
|`parabola`|paraboloid|softer pillow|
|`bell`|gaussian that ends at the edge|bell|
|`wedge`|ramp from left to right|ramp|

- `size` is the width in shares of the tile, `width` and `height` stretch it, `degrees` turns clockwise, `x` and `y` place it. Shapes over an edge of the tile go on at the other side.
- `hollow` cuts out the middle, as a share of the whole: a disc becomes a ring, a square a frame. The top then runs over the rim, so `hollow=.6,top=dome` is a round ring.
- `soft` lets the edge rise over that share of the way to the middle.
- `output=mask` gives the outline alone, for the mask of a stamp that has a top.

## Cube

`cube(degrees=45,tilt=35)` draws a cube in three dimensions, without perspective. `degrees` turns it around its upright axis and `tilt` says how far from above it is seen, 0 from the side and 90 from the top; `roll` turns the picture. No turn makes it larger than `size`.

`top`, `left` and `right` are the shades of the faces, `top_ramp`, `left_ramp` and `right_ramp` what is added from the upper to the lower edge of each. `bevel` rounds the edges and mixes the shades there, up to a ball at 1.

`output=` reads something else: `mask` the outline, `face` 1/3 on top, 2/3 left and 1 right, `height` how far the surface comes forward, `u` and `v` the place on each face. With those any pattern can be laid on the faces:

```text
wood = fractal(3,3,24)
boards = sample(wood,cube(output=u),cube(output=v)) * cube(output=mask)
```
