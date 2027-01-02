//! The final picture: light followed from the eye through the scene, with a lens and lamps
//! that can be moved. Slower than the views in `inspect` and `Dressed`, which stay as they
//! are, and for the end of the work.
//!
//! Path tracing with light sampled where it comes from and where surfaces send it, weighed
//! after E. Veach, 1997. Every pixel adds up the same samples in the same order whatever
//! the number of workers, so a picture is the same on every computer.
use crate::mathlib::Math as _;
use crate::model::vector::{V, add, cross, dot, mul, sub, unit};
use crate::{Error, Model, Run, inspect::Relief, parallel};
use std::{f32::consts::PI, sync::Arc};

mod clean;
mod covered;
mod film;
mod light;
mod random;
mod scene;
mod settings;
mod surface;
#[cfg(test)]
mod tests;

use covered::Covered;
pub use film::Tone;
use film::{Film, First, Texel};
use light::{Around, Panel};
pub use light::{Lamp, Panorama, Sky};
use random::Dice;
pub use scene::Maps;
use scene::{Place, Scene, facing};
pub use settings::{Camera, Settings, Shape};
use surface::{Surface, bent, bright, glass_facet, mirrored};

/// Radius of the ball that shows a tile, in meters.
const BALL: f32 = 0.1;
/// Cells of the relief to each side of a tile.
const BALL_CELLS: usize = 768;
const FIELD_CELLS: usize = 1024;
/// Brightest light that comes by way of other surfaces, in shown brightness. Without it a
/// few paths that find a lamp by chance leave sparks.
const SPARK: f32 = 10.;

impl crate::Session {
    /// The maps of the document for a final picture, made at a size, one for every set. Only
    /// what light needs, and packed one after another.
    pub fn packed(&mut self, size: [u32; 2]) -> Result<Vec<Maps>, Error> {
        let mut names = self.maps();
        // Shadow in corners comes from the light itself.
        names.retain(|n| !["ao", "height"].contains(n));
        self.each_set(|session, _| Maps::new(&session.evaluate_outputs(&names, size[0], size[1])?))
    }
}

/// Hears about the work and may stop it.
pub type Watch<'a> = &'a (dyn Fn(Option<f32>) -> bool + Sync);

/// Something to take pictures of, with its maps.
pub struct Studio {
    scene: Scene,
    model: Option<Arc<Model>>,
}
/// What to show and to say about a picture.
pub struct Picture {
    /// Row-major sRGB8.
    pub pixels: Vec<u8>,
    /// Camera and lamps as they were, in the words of the settings.
    pub used: String,
}

impl Studio {
    /// A model in its maps, one for each of its sets.
    pub fn model(model: Arc<Model>, maps: Vec<Maps>, volume: crate::Volume) -> Result<Self, Error> {
        if maps.len() != model.sets().len().max(1) {
            return Err(Error::InvalidParameter("maps for every set"));
        }
        let (ior, thick) = (volume.ior as f32, volume.thickness > 0.);
        Ok(Self {
            scene: Scene::of_model(Arc::clone(&model), maps, ior, thick).with_body(volume),
            model: Some(model),
        })
    }
    /// A tile, on a ball or as a ground or wall that goes on. `run` holds its `height`.
    pub fn tile(
        maps: Maps,
        run: &Run,
        relief: Relief,
        surface: Option<crate::Surface>,
        volume: crate::Volume,
        settings: &Settings,
    ) -> Result<Self, Error> {
        let height = run.get("height").ok_or(Error::InvalidParameter("height"))?;
        let mut relief = relief;
        if let Some(scale) = settings.displace {
            relief.scale = f64::from(scale);
        }
        let ior = volume.ior as f32;
        let scene = match settings.shape {
            Shape::Sphere => Scene::of_ball(maps, height, relief, BALL, BALL_CELLS, ior),
            shape => {
                let size = surface.map_or([1.; 2], |s| [s.width as f32, s.height as f32]);
                let standing = shape == Shape::Wall;
                Scene::of_field(maps, height, relief, size, standing, FIELD_CELLS, ior)
            }
        };
        let scene = scene.with_body(volume);
        Ok(Self { scene, model: None })
    }

    /// Take the picture. `watch` hears how much is done, from 0 to 1, now and then, and is asked
    /// in between with `None`. When it gives `false` the work stops and there is no picture.
    pub fn shoot(
        self,
        size: [u32; 2],
        settings: &Settings,
        watch: Watch,
    ) -> Result<Option<Picture>, Error> {
        if !size.iter().all(|n| (1..=8192).contains(n)) {
            return Err(Error::InvalidExtent);
        }
        let Self { scene, model } = self;
        let eye = Eye::new(&scene, model.as_deref(), size, &settings.camera)?;
        let backdrop = settings
            .backdrop
            .unwrap_or(!scene.endless() && eye.pitch > -5.);
        let backdrop = backdrop && !scene.endless();
        let scene = match backdrop {
            true => scene.with_backdrop(eye.yaw, [0.42; 3]),
            false => scene,
        };
        let usual = || {
            let lamp = |yaw: f32, pitch, strength, kelvin| Lamp {
                yaw: eye.yaw + yaw,
                pitch,
                strength,
                kelvin,
                ..Lamp::default()
            };
            match settings.sky {
                // One that goes on turns to its lights with all of itself.
                Sky::Studio | Sky::None if scene.standing() => {
                    vec![lamp(-60., 35., 1.6, 5900.), lamp(50., 10., 0.3, 7200.)]
                }
                Sky::Studio | Sky::None if scene.endless() => {
                    vec![lamp(-60., 38., 1.1, 5900.), lamp(140., 30., 0.6, 7200.)]
                }
                Sky::Studio | Sky::None => {
                    vec![lamp(-55., 42., 1.7, 5900.), lamp(125., 35., 1., 7200.)]
                }
                // A sun: far away and small.
                Sky::Day | Sky::Evening => vec![Lamp {
                    distance: 1e3 * eye.room,
                    size: [12. * eye.room; 2],
                    ..match settings.sky {
                        Sky::Day => lamp(-55., 42., 3., 5200.),
                        _ => lamp(-70., 12., 2., 3200.),
                    }
                }],
                Sky::Overcast | Sky::Picture(_) => vec![],
            }
        };
        let lamps = settings.lamps.clone().unwrap_or_else(usual);
        let used = eye.describe(settings, &lamps, backdrop);
        let panels = lamps.iter().filter(|l| l.strength > 0.);
        let panels: Vec<_> = panels
            .map(|l| Panel::new(l, eye.target, 1.6 * eye.room))
            .collect();
        let around = Around::new(
            settings.sky.clone(),
            settings.sky_yaw,
            settings.sky_strength,
        );
        if panels.is_empty() && around.dark() && !scene.glows() {
            return Err(Error::InvalidParameter("no light: give a sky or a lamp"));
        }
        let exposure = settings.exposure.m_exp2();
        let world = World::new(scene, panels, around, settings.bounces, SPARK / exposure);
        let Some(film) = world.expose(&eye, size, settings.samples, watch)? else {
            return Ok(None);
        };
        let light = match settings.denoise {
            true => clean::clean(&film)?,
            false => film.texels.iter().map(|t| t.light(film.samples)).collect(),
        };
        let mut pixels = vec![0; 3 * light.len()];
        parallel::rows(&mut pixels, 3, 65536, |first, band| {
            for (k, texel) in band.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                let i = first + k;
                let dither = Dice::new(i as u32, 0).one() - 0.5;
                *texel = film::bytes(mul(light[i], exposure), settings.tone, dither);
            }
            Ok(())
        })?;
        watch(Some(1.));
        Ok(Some(Picture { pixels, used }))
    }
}

/// The camera in its place.
struct Eye {
    yaw: f32,
    pitch: f32,
    from: V,
    target: V,
    /// Right, up and back.
    axes: [V; 3],
    /// Half the picture at one meter.
    half: [f32; 2],
    shift: [f32; 2],
    /// Radius of the lens in meters, and how far away it is sharp.
    open: f32,
    focus: f32,
    /// Size of what is shown.
    room: f32,
}
impl Eye {
    fn new(
        scene: &Scene,
        model: Option<&Model>,
        [w, h]: [u32; 2],
        camera: &Camera,
    ) -> Result<Self, Error> {
        let usual = match (model, scene.endless()) {
            (Some(_), _) => [35., 20.],
            (None, true) if scene.standing() => [20., 4.],
            (None, true) => [0., 38.],
            (None, false) => [0., 12.],
        };
        let yaw = camera.yaw.unwrap_or(usual[0]);
        let pitch = camera.pitch.unwrap_or(usual[1]);
        let (sy, cy) = yaw.to_radians().m_sin_cos();
        let (sx, cx) = pitch.to_radians().m_sin_cos();
        let back = [sy * cx, sx, cy * cx];
        let right = [cy, 0., -sy];
        let axes = [right, cross(back, right), back];
        let wide = 18. / camera.lens;
        let half = [wide, wide * h as f32 / w as f32];
        let points: Vec<V> = match (model, camera.frame.as_str()) {
            (Some(model), names) => model.part_points(names).map_err(Error::Composite)?,
            (None, "") => {
                let [low, high] = scene.bounds();
                let middle = mul(add(low, high), 0.5);
                match scene.endless() {
                    // About one tile.
                    true => {
                        let ends = [low, high].map(|p| mul(p, 0.8));
                        (0..8)
                            .map(|i| std::array::from_fn(|a| ends[i >> a & 1][a]))
                            .collect()
                    }
                    // What is seen of a ball is a disc, whose size grows as the eye comes near.
                    false => (0..48)
                        .map(|i| {
                            let (s, c) = (PI * i as f32 / 24.).m_sin_cos();
                            let r = 0.5 * (high[0] - low[0]) * (1. + 0.5 * wide * wide);
                            add(middle, add(mul(axes[0], r * c), mul(axes[1], r * s)))
                        })
                        .collect(),
                }
            }
            _ => return Err(Error::InvalidParameter("frame names parts of a model")),
        };
        let (middle, fitting) = scene::fit(&points, axes, half.map(|t| 0.86 * t));
        let mut bounds = [[f32::MAX; 3], [f32::MIN; 3]];
        for p in &points {
            for a in 0..3 {
                bounds[0][a] = bounds[0][a].min(p[a]);
                bounds[1][a] = bounds[1][a].max(p[a]);
            }
        }
        let target = camera.target.unwrap_or(middle);
        let far = camera.distance.unwrap_or(fitting / camera.zoom);
        let from = add(target, mul(back, far));
        let room = scene::far_apart(bounds).max(0.02 * scene::far_apart(scene.bounds()));
        let mut eye = Self {
            yaw,
            pitch,
            from,
            target,
            axes,
            half,
            shift: camera.shift.map(|s| 2. * wide * s),
            open: 0.,
            focus: 1.,
            room,
        };
        eye.focus = camera.focus.unwrap_or_else(|| {
            // What stands in the middle of the picture, or where that would be.
            let (from, way) = eye.ray([0.; 2], [0.; 2]);
            let ahead = -dot(way, eye.axes[2]);
            scene
                .first(from, way, 1e3 * (far + room))
                .map_or(far, |hit| hit.far * ahead)
        });
        if let Some(n) = camera.fstop {
            eye.open = 0.0005 * camera.lens / n;
        }
        Ok(eye)
    }
    /// Through a place of the picture from -1 to 1, right and up, and one of the lens.
    fn ray(&self, [x, y]: [f32; 2], [a, b]: [f32; 2]) -> (V, V) {
        let slope = [
            x * self.half[0] - self.shift[0],
            y * self.half[1] - self.shift[1],
        ];
        let lens = [a * self.open, b * self.open];
        let sharp = slope.map(|s| s * self.focus);
        let side = |v: [f32; 2]| add(mul(self.axes[0], v[0]), mul(self.axes[1], v[1]));
        let from = add(self.from, side(lens));
        let to = add(add(self.from, side(sharp)), mul(self.axes[2], -self.focus));
        (from, unit(sub(to, from)))
    }
    /// The settings that give this picture again, whatever was left to choose.
    fn describe(&self, settings: &Settings, lamps: &[Lamp], backdrop: bool) -> String {
        let short = |x: f32| {
            let digits = match x.abs() {
                x if x >= 100. => 0,
                x if x >= 1. => 2,
                _ => 4,
            };
            let text = format!("{x:.digits$}");
            match text.contains('.') {
                true => text.trim_end_matches('0').trim_end_matches('.').to_owned(),
                false => text,
            }
        };
        let far = scene::far_apart([self.from, self.target]);
        let mut out = format!(
            "yaw={} pitch={} lens={} target={} distance={}",
            short(self.yaw),
            short(self.pitch),
            short(settings.camera.lens),
            self.target.map(short).join(","),
            short(far),
        );
        if let Some(n) = settings.camera.fstop {
            out += &format!(" fstop={} focus={}", short(n), short(self.focus));
        }
        for lamp in lamps {
            let far = if lamp.distance > 0. {
                lamp.distance
            } else {
                1.6 * self.room
            };
            let [w, h] = lamp.size.map(|s| if s > 0. { s } else { 0.6 * far });
            out += &format!(
                " lamp=yaw:{},pitch:{},distance:{},width:{},height:{},strength:{},kelvin:{}",
                short(lamp.yaw),
                short(lamp.pitch),
                short(far),
                short(w),
                short(h),
                short(lamp.strength),
                short(lamp.kelvin),
            );
        }
        if lamps.is_empty() {
            out += " lamps=off";
        }
        out + if backdrop {
            " backdrop=on"
        } else {
            " backdrop=off"
        }
    }
}

struct World {
    scene: Scene,
    panels: Vec<Panel>,
    around: Around,
    /// How often each light is asked after the first surface: the lamps, then the sky.
    odds: Vec<f32>,
    bounces: u32,
    spark: f32,
}

/// The weight of one way to find light, next to another that could have found it too.
fn weigh(mine: f32, other: f32) -> f32 {
    let (a, b) = (mine * mine, other * other);
    if a + b > 0. { a / (a + b) } else { 0. }
}
fn times(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] * b[i])
}

impl World {
    fn new(scene: Scene, panels: Vec<Panel>, around: Around, bounces: u32, spark: f32) -> Self {
        let mut odds: Vec<f32> = panels.iter().map(|p| p.strength).collect();
        odds.push(around.level);
        let all: f32 = odds.iter().sum();
        odds.iter_mut().for_each(|o| *o /= all.max(1e-20));
        Self {
            scene,
            panels,
            around,
            odds,
            bounces,
            spark,
        }
    }
    fn expose(
        &self,
        eye: &Eye,
        size: [u32; 2],
        samples: u32,
        watch: Watch,
    ) -> Result<Option<Film>, Error> {
        use std::sync::atomic::{AtomicBool, Ordering};
        let [w, h] = size.map(|n| n as usize);
        let mut texels: Vec<Texel> = parallel::zeros(w * h)?;
        let stopped = AtomicBool::new(false);
        // Often enough to hear about it, without waiting for the slowest worker too often.
        let pass = (1_u32 << 22)
            .div_ceil(size[0] * size[1])
            .clamp(4, 256)
            .next_multiple_of(2);
        let mut done = 0;
        while done < samples {
            if !watch(Some(done as f32 / samples as f32)) {
                return Ok(None);
            }
            let next = samples.min(done + pass);
            parallel::rows(&mut texels, w, w, |top, band| {
                for (k, texel) in band.iter_mut().enumerate() {
                    if k % w == 0 && (stopped.load(Ordering::Relaxed) || !watch(None)) {
                        stopped.store(true, Ordering::Relaxed);
                        return Ok(());
                    }
                    let (x, y) = (k % w, top + k / w);
                    for sample in done..next {
                        let mut dice = Dice::new((y * w + x) as u32, sample);
                        // A tent around the middle of the pixel.
                        let tent = |t: f32| {
                            let t = 2. * t;
                            if t < 1. {
                                t.sqrt() - 1.
                            } else {
                                1. - (2. - t).sqrt()
                            }
                        };
                        let [a, b] = dice.pair().map(tent);
                        let at = [
                            2. * (x as f32 + 0.5 + a) / w as f32 - 1.,
                            1. - 2. * (y as f32 + 0.5 + b) / h as f32,
                        ];
                        let [a, b] = dice.pair();
                        let (s, c) = (2. * PI * a).m_sin_cos();
                        let r = b.sqrt();
                        let (from, way) = eye.ray(at, [r * c, r * s]);
                        let (light, first) = self.path(from, way, &mut dice);
                        if light.iter().all(|x| x.is_finite()) {
                            texel.add(sample, light, &first);
                        }
                    }
                }
                Ok(())
            })?;
            if stopped.load(Ordering::Relaxed) {
                return Ok(None);
            }
            done = next;
        }
        Ok(Some(Film {
            size: [w, h],
            texels,
            samples,
        }))
    }

    /// Light that comes back along one ray.
    fn path(&self, from: V, way: V, dice: &mut Dice) -> (V, First) {
        const FAR: f32 = f32::MAX;
        let mut first = None;
        let (mut from, mut way) = (from, way);
        let (mut light, mut share) = ([0.; 3], [1.; 3]);
        // How likely the last surface sent the ray here; `None` when nothing else could
        // have found the light behind it.
        let mut sent: Option<f32> = None;
        let (mut bounce, mut straight, mut steps) = (0, true, 0);
        // Mirrors seen by way of rough surfaces are blurred a little: nobody sees it, and
        // their light would come as sparks.
        let mut blur = 0_f32;
        // Light that no surface could ask for by name, behind other surfaces or their glass.
        let rare = |bounce: u32, sent: Option<f32>| bounce > 1 || (bounce == 1 && sent.is_none());
        loop {
            steps += 1;
            let hit = self.scene.first(from, way, FAR);
            let far = hit.as_ref().map_or(FAR, |h| h.far);
            let mut found = [0.; 3];
            // The camera looks past the lamps, everything else sees them.
            if !straight {
                for (k, panel) in self.panels.iter().enumerate() {
                    if let Some((_, chance)) = panel.met(from, way).filter(|m| m.0 < far) {
                        let weight = sent.map_or(1., |s| weigh(s, chance * self.odds(bounce, k)));
                        found = add(found, mul(panel.light, weight));
                    }
                }
            }
            let Some(hit) = hit else {
                let chance = self.around.density(way) * self.odds(bounce, self.panels.len());
                let weight = sent.map_or(1., |s| weigh(s, chance));
                found = add(found, mul(self.around.light(way), weight));
                light = add(light, self.kept(times(share, found), rare(bounce, sent)));
                break;
            };
            let at = self.scene.place(&hit, from, way);
            let spot = &at.spot;
            light = add(
                light,
                self.kept(times(share, add(found, spot.glow)), rare(bounce, sent)),
            );
            let side = |way: V| if dot(way, at.flat) > 0. { 1. } else { -1. };
            let leave = |way: V| add(at.point, mul(at.flat, self.scene.skin * side(way)));
            // Light may be caught between glass and glass.
            if steps > 8 {
                let stay = share[0].max(share[1]).max(share[2]).min(0.9);
                if steps > 96 || dice.one() >= stay {
                    break;
                }
                share = mul(share, 1. / stay);
            }
            if spot.cover < 1. && dice.one() >= spot.cover {
                from = leave(way);
                continue;
            }
            let view = mul(way, -1.);
            let rough = spot.rough.max(blur);
            if spot.clear > 0. && dice.one() < spot.clear {
                first.get_or_insert(First {
                    color: spot.base,
                    normal: at.normal,
                    far: hit.far,
                });
                let Some((next, through)) = self.glass(&at, view, rough, dice) else {
                    break;
                };
                if through {
                    let tint = match self.scene.thick {
                        // Half on the way in, half on the way out.
                        true => spot.base.map(|c| c.max(0.).sqrt()),
                        false => spot.base,
                    };
                    share = times(share, tint);
                }
                from = leave(next);
                way = next;
                sent = None;
                straight = false;
                if bright(share) < 1e-4 {
                    break;
                }
                continue;
            }
            // Only glass is measured by its refractive index.
            let ior = if spot.clear > 0. { self.scene.ior } else { 1.5 };
            let kinds = [rough, spot.metal, ior];
            let surface = Surface::brushed(at.normal, view, spot.base, kinds, at.grain);
            let passed = (spot.subsurface > 0. && spot.metal < 1.)
                .then(|| self.scene.body.passed(spot.subsurface, spot.base));
            let normals = match spot.layers {
                Some(_) => [at.normal, facing(at.round, at.flat, view), at.film, view],
                None => [at.normal, at.normal, at.normal, view],
            };
            let surface = Covered::new(surface, normals, spot.layers, [rough, blur], passed);
            first.get_or_insert_with(|| First {
                color: surface.color(),
                normal: at.normal,
                far: hit.far,
            });
            if bounce >= self.bounces {
                break;
            }
            let direct = self.lit(&at, &surface, bounce, dice);
            light = add(light, self.kept(times(share, direct), bounce > 0));
            let Some(next) = surface.bounce(dice) else {
                break;
            };
            let above = dot(next.way, at.flat) > 0.;
            let wrong = above != (dot(next.way, at.normal) > 0.);
            if !above && !surface.thin() || surface.thin() && wrong {
                break;
            }
            share = times(share, next.share);
            if bounce >= 2 {
                let stay = share[0].max(share[1]).max(share[2]).min(0.95);
                if dice.one() >= stay {
                    break;
                }
                share = mul(share, 1. / stay);
            }
            if !next.smooth {
                blur = 0.35;
            }
            from = match above {
                true => add(at.start, mul(at.flat, self.scene.skin)),
                false => leave(next.way),
            };
            way = next.way;
            sent = Some(next.density);
            straight = false;
            bounce += 1;
        }
        let first = first.unwrap_or(First {
            color: [1.; 3],
            normal: [0.; 3],
            far: 0.,
        });
        (light, first)
    }
    /// Light by way of other surfaces, without sparks.
    fn kept(&self, light: V, rare: bool) -> V {
        let peak = light[0].max(light[1]).max(light[2]);
        match rare && peak > self.spark {
            true => mul(light, self.spark / peak),
            false => light,
        }
    }
    /// How often a light was asked at the surface before this bounce.
    fn odds(&self, bounce: u32, light: usize) -> f32 {
        if bounce <= 1 { 1. } else { self.odds[light] }
    }
    /// Light that comes to a surface straight from lamps and sky.
    fn lit(&self, at: &Place, surface: &Covered, bounce: u32, dice: &mut Dice) -> V {
        let start = add(at.start, mul(at.flat, self.scene.skin));
        let ask = |light: usize, dice: &mut Dice, odds: f32| -> V {
            let pair = dice.pair();
            let (way, far, chance, glow) = match self.panels.get(light) {
                Some(panel) => match panel.choose(start, pair) {
                    Some((way, far, chance)) => (way, far * 0.9999, chance, panel.light),
                    None => return [0.; 3],
                },
                None if self.around.dark() => return [0.; 3],
                None => {
                    let way = self.around.choose(pair);
                    (
                        way,
                        f32::MAX,
                        self.around.density(way),
                        self.around.light(way),
                    )
                }
            };
            let above = dot(way, at.flat) > 0.;
            if chance <= 0. || !above && !surface.thin() {
                return [0.; 3];
            }
            // Light from behind a thin body starts there.
            let start = match above {
                true => start,
                false if dot(way, at.normal) < 0. => add(at.point, mul(at.flat, -self.scene.skin)),
                false => return [0.; 3],
            };
            if surface.thin() && above && dot(way, at.normal) <= 0. {
                return [0.; 3];
            }
            let (answer, sent) = surface.answer(way);
            if bright(answer) <= 0. {
                return [0.; 3];
            }
            let open = self.scene.passes(start, way, far);
            let chance = chance * odds;
            mul(times(answer, glow), open * weigh(chance, sent) / chance)
        };
        let lights = self.panels.len() + 1;
        if bounce == 0 {
            return (0..lights).fold([0.; 3], |sum, k| add(sum, ask(k, dice, 1.)));
        }
        let mut chosen = dice.one();
        for (k, odds) in self.odds.iter().enumerate() {
            if chosen < *odds {
                return ask(k, dice, *odds);
            }
            chosen -= odds;
        }
        [0.; 3]
    }
    /// Where a ray goes on from clear glass, and whether that is behind it.
    fn glass(&self, at: &Place, view: V, rough: f32, dice: &mut Dice) -> Option<(V, bool)> {
        let ior = self.scene.ior;
        let facet = glass_facet(at.normal, view, rough, dice);
        let cos = dot(view, facet).max(1e-3);
        let mirror = || {
            let way = sub(mul(facet, 2. * cos), view);
            (dot(way, at.flat) > 0.).then(|| (unit(way), false))
        };
        if self.scene.thick {
            let ratio = if at.outside { 1. / ior } else { ior };
            if dice.one() < mirrored(cos, ratio) {
                return mirror();
            }
            let way = unit(bent(view, facet, ratio)?);
            return (dot(way, at.flat) < 0.).then_some((way, true));
        }
        // A sheet mirrors with both of its sides.
        let once = mirrored(cos, 1. / ior);
        if dice.one() < 2. * once / (1. + once) {
            return mirror();
        }
        // In through the side with the relief, out through a flat one.
        let inside = bent(view, facet, 1. / ior)?;
        let out = bent(mul(inside, -1.), at.round, ior);
        let way = unit(out.unwrap_or(inside));
        Some(match dot(way, at.flat) < 0. {
            true => (way, true),
            false => (mul(view, -1.), true),
        })
    }
}
