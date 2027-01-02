# The finished picture

The [views](inspect.md) are quick and made for work: one fixed studio, no light that bounces, everything equally sharp. `--final` is a second, slower picture for the end of the work. It follows light from the eye through the scene, so things shade, tint and mirror each other, and it has a lens and lamps that can be moved. The views keep their pixels.

```sh
matdesk examples/weathered_steel.matdesk --final 1200 1200 steel.png
matdesk examples/river_stones.matdesk --final 1500 1000 stones.png shape=ground pitch=30 fstop=4
matdesk examples/star_glass.matdesk --final 1500 1000 window.png shape=wall sky=overcast
matdesk examples/models/crate.matdesk --final 1500 1000 crate.png yaw=30 lens=80
```

A graph made for a model is shown on it. A tile is shown on a ball, or with `shape=ground` and `shape=wall` as a surface that goes on without end, at its real size if it has a `surface` line. The relief of a tile is real there, with an outline and shadows of its own.

`matdesk --final help` lists every setting. All are `NAME=VALUE`, in any order. The program prints the settings that it used, camera and lamps included, so a picture can be taken again or changed from there. Agents have the same settings in `look` with `view=final`, and save large pictures by `export_maps` with `target=final`.

## Camera

`yaw` and `pitch` say from where, `lens` the focal length in millimeters: 24 is wide, 60 usual, 120 flat. The thing fills the picture by itself; `zoom=2` comes twice as near and `shift=.1,0` moves the picture. In a scene `frame=Body,Lid` fills the picture with some slots or objects of the model and leaves the rest around them. `fstop=4` blurs what lies before and behind the middle, as a real lens of that size would, so a small thing blurs more than a large one. `target`, `distance` and `focus` set the same by hand, in meters.

## Light

- **Lamps** are glowing rectangles that face the middle of the picture. `lamp=yaw:-40,pitch:35,strength:1.6` can be repeated up to eight times. Strength 1 makes a white surface that faces the lamp just white, however large or far it is. Large and near is soft, small or far is hard. `kelvin` is the color: 3000 a warm bulb, 5500 noon, 8000 shade. The camera does not see lamps, surfaces mirror them.
- **Without lamps** there is a key light to the left of the eye and a weaker one behind on the right. The first `lamp` replaces both, `lamps=off` leaves only the sky.
- **The sky** is `studio`, `day`, `overcast`, `evening` or `none`, or a Radiance `.hdr` picture of a whole surrounding, `sky=room.hdr`. None comes with the program. `sky_strength` and `sky_yaw` change it.
- **The backdrop** is a gray floor that bends up into a wall. Turn it off with `backdrop=off` when the model brings its own room.
- **Exposure** is in stops. Colors stay as they are up to a bright gray, and lights above it roll off to white as on film. `tone=linear` cuts them off instead, to compare numbers.

## Time

`samples=128` is the default, 32 is enough to judge light. Four times the samples halve the noise. What is left is cleaned by comparing two halves of the samples: places that have settled stay as they are. `denoise=off` shows the picture as it is.

A scene of 62,000 triangles with eight slots of 4096 pixel maps, on four cores of a server at 2.3 GHz:

| Picture | Samples | Light | Memory |
| --- | --- | --- | --- |
| 960 x 640 | 32 | 20 s | 1.7 GB |
| 1920 x 1280 | 128 | 250 s | 1.7 GB |

Nearly all of that memory is maps: twelve bytes for a texel. The picture takes some 60 bytes for a pixel. Making the maps comes before the light and is often the longer part. `maps=1024` makes smaller ones, and `maps=FOLDER` reads those that `--pbr` saved, so that a new camera does not make them again.

## What it knows

Base color, normal, roughness, metallic, opacity, emissive, transmission, anisotropy, subsurface, clear coat, sheen and thin films. `ao` is not used, since corners darken by themselves. Glass is a thin sheet that bends what is behind it by its relief, or a solid body where `surface` has a `thickness` and the model is closed.

Checked beside a widely used path tracer with the same model, maps, camera and light: the mean brightness was within 2% in each channel, and 90% of all 16 pixel blocks within 6%. A white thing in even light cannot be seen, whatever its roughness.

The same graph and settings give the same bytes on every computer and with any number of threads. `tests/final.rs` holds that.

## Limits

- On a model relief is in the shading only, as in the maps.
- Light that glass gathers onto other things comes as noise first and is softened. There is no shadow through clear glass from a lamp, only the light that finds its way.
- No hair, fog or animation. Light in a `subsurface` material goes through to the other side but does not spread sideways, so small relief in skin or marble looks a little too crisp.
- `opacity` is a share of light that passes, without bending.
- Up to 8192 pixels to a side, which needs about 5 GB for the picture alone.

## Methods

Written from published descriptions, no code taken over: path tracing with multiple importance sampling (E. Veach, 1997), GGX facets (B. Walter and others, 2007; E. Heitz, 2014; J. Dupuy and A. Benyoub, 2023), energy compensation (E. Turquin, 2019), scrambled Sobol samples (B. Burley, 2020; S. Laine and T. Karras, 2011), non-local means with known noise (F. Rousselle and others, 2012), the shadow terminator (J. Hanika, 2021), colors of glowing bodies (B. Kim and others, 2002).
