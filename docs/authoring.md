# Material authoring

The [compact brick wall](../examples/brick_wall/compact.matdesk) uses the same six PBR outputs as the [original wall](../examples/brick_wall/wall.matdesk). It is a second recipe, not a pixel-identical replacement. From the repository root, after `cargo build --release`:

```sh
target/release/matdesk --help
target/release/matdesk --inspect Bricks
target/release/matdesk examples/brick_wall/compact.matdesk --set dirt=0 --set joint=.14 --pbr 512 512 target/clean
target/release/matdesk examples/brick_wall/compact.matdesk --set aspect=1.5 --view quad 384 256 target/wall.png
target/release/matdesk examples/brick_wall/compact.matdesk base_color 512 512 target/pair.png --compare target/clean/base_color.png --crop 64 64 256 192
target/release/matdesk examples/brick_wall/compact.matdesk height 512 512 target/live.png --watch
```

## Iteration

- `--set NAME=VALUE` overrides a numeric root parameter, not a field or a nested binding. Overrides are compiled together; last value wins. Write integer seeds without a decimal point. `--interface` shows the effective interface and [declared limits](subgraphs.md#declared-parameters); add `--json` for tools. Unknown names, nonfinite numbers, values outside declared limits and invalid socket values fail before rendering.
- `--compare FILE.png` puts the rendered node or view on the left (NEW) and an opaque grayscale or RGB reference on the right (REF). It fits the reference to the render dimensions with nearest sampling, so use equal aspect ratios. Optional `--crop X Y WIDTH HEIGHT` uses render pixels from the top left after scaling. There is a nine-pixel title strip and a one-pixel divider. The reference never enters the graph. Not for `--data` or `--pbr`.
- `--watch` requires a successful initial single-PNG render from a file. It polls modification time and length every 250 ms for the root, transitive imports, bound bitmaps and comparison reference. Saves to any of them trigger a reload. The watch list follows new imports, including missing paths on a failed reload. Changes that preserve both timestamp and size can be missed. A session reuses cached results. After an error, the previous PNG stays visible and the next save retries. Stop with Ctrl-C. Use a different output path from your inputs.
- `--view VIEW WIDTH [HEIGHT] OUTPUT.png` evaluates textures and renders panels at the requested size. Use `normal(height,.01,aspect=1.5)` for a tile physically 1.5 times as wide as tall. Aspect divides the X slope for both central and Sobel differences. Pixel dimensions do not imply physical dimensions. Pass the same aspect to `ao` and `curvature` for consistent relief.

## Placement and noise

```text
b = @Bricks(columns=7, alternate=14, rows=24, seed=418, joint=.2)
tone = random(b.column,b.row,101)
paint = sample(noise(7,5),b.center_u,b.center_v)
mask = smoothstep(b.edge,-.01,.01)
```

`@Bricks` is an [editable graph](../library/bricks.matdesk). Counts are integers from 1 to 1024. Use even rows for uninterrupted alternation. `header` is 1 on odd rows; set `alternate=columns` using the same literal for equal courses. `stagger` offsets odd courses in brick widths. `slip` is total joint jitter in widths, clamped to 0–.9. `bow` scales vertical distortion in course heights. `row`, `column` and `id` are zero-based wrapped piece keys. `center_u`, `center_v` locate centers in the unbowed layout. `px`, `py` are centered local distances in course heights; `ex`, `ey` are axis clearances after subtracting half the joint width. `edge` is their minimum, positive inside. Use `random` for resolution-independent variation, rather than sampling a raster at a center.

`random(x,y,seed)` floors coordinates, saturates to signed 32-bit indices and hashes to [0,1). Wrap arbitrary indices with `modulo` before hashing. `u()` and `v()` give texel-center UV. `sample(input,x,y,resample=bilinear)` wraps absolute coordinates for gray and color; `nearest` and `bicubic` are also available.

`gradient_noise(seed,x,y,octaves=1)` uses periodic gradient lattices and quintic interpolation. Octaves alternate between UV and `(u+v,v-u)` with doubled periods and halved amplitude. Compare both noise families through normals in [noise comparison](../examples/noise_comparison.matdesk).

## Expressions and local definitions

`let across = round($surface.width/$pitch)` names a number that is fixed before anything is drawn. Read it as `$across`, also where a whole number is needed. Besides `+ - * /` a number may use `round`, `floor`, `ceil`, `even`, `min`, `max` and `sqrt`; `even` gives the nearest even number, for rows that alternate.

`/` and `*` associate left to right; zero division returns zero. Unary minus binds more tightly. `min` and `max` accept 2–66 gray arguments. `srgb(180,105,75)` converts integer bytes to linear RGB; `rgb` still takes linear components.

```text
matdesk 1
graph Surface(amount=.1)
local Center(input:gray, gain=1)
    out detail = (input-.5)*$gain
end
fine = noise(4,64) | @Center(gain=$amount)
coarse = @Center(input=noise(5,8), gain=.2)
out height = .5 + coarse - fine/2
```

Use `local Name(...)` and `end` inside a complete graph, not a binding patch. The body has its own typed inputs, parameters, bindings and explicit outputs. No nesting or capture of outer bindings. Calls use the same `@Name(...)` and `.port` rules as imported graphs.
