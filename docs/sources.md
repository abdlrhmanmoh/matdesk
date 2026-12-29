# Tileable sources

[Compare three sources](../examples/sources.matdesk) or render the combined relief:

```sh
cargo run -- examples/sources.matdesk height 384 256 target/sources.png
```

## Periodic gradient

`wave(x,y,phase=0)` evaluates `(1-cos(2π(xu+yv+phase)))/2` at normalized texel centers. Both cycle counts are integers in 0–1024. `(1,0)` gives vertical bands, `(0,1)` horizontal bands and `(3,2)` a diagonal pattern. With both zero the value is constant. Phase is in turns; adding one turn gives the same pattern. Negative phase is allowed. Whole cycles guarantee periodicity along both axes without resampling a rotated ramp. Equal cycles need not mean equal physical wavelengths on a rectangle. Sample well above two texels per cycle to avoid aliasing. Use `gradient()` for a non-repeating linear ramp within one tile.

## Editable generators

- [Ridges](../library/ridges.matdesk) folds four layers of periodic value noise around midgray. Increase `sharpness` to narrow the crests. Edit `seed` to change the terrain without changing its base scale.
- [Studs](../library/studs.matdesk) multiplies perpendicular waves. Increase `cutoff` for a smaller footprint or raise `gamma` for a fuller crown. Each tile has `repeats` crowns along each axis. The output is height, not signed distance. For signed UV distance use `circle` or `rounded_box`.

Both are [bundled graphs](../library/README.md), so a local edit can override them without rebuilding the evaluator. Their default outputs and the editable sources are checked together in [discovery tests](../tests/discovery.rs). See [source tests](../tests/sources.rs) for wrapped phase shifts and cache behavior.
