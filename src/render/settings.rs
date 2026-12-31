//! What a final picture is asked for: words and numbers, the same on the command line and
//! for agents.
use super::{Lamp, Panorama, Sky, Tone};
use std::{path::PathBuf, sync::Arc};

/// Where the picture is taken from.
#[derive(Debug, Clone, PartialEq)]
pub struct Camera {
    /// Around the thing in degrees, 0 from the front, 90 from its right.
    pub yaw: Option<f32>,
    /// Height of the eye in degrees.
    pub pitch: Option<f32>,
    /// Focal length in millimeters on a picture 36 mm wide.
    pub lens: f32,
    /// 1 fits the thing into the picture, 2 is twice as near.
    pub zoom: f32,
    /// Slots or objects of a model that the picture is about; empty is all of it.
    pub frame: String,
    /// Middle of the picture in meters, instead of that of the thing.
    pub target: Option<[f32; 3]>,
    /// From there, in meters, instead of what fits.
    pub distance: Option<f32>,
    /// Moves the picture to the right and up, in shares of its width.
    pub shift: [f32; 2],
    /// How wide the lens is open, as on a camera; `None` keeps everything sharp.
    pub fstop: Option<f32>,
    /// Where it is sharp in meters from the eye, instead of what is in the middle.
    pub focus: Option<f32>,
}

/// What a tile is shown on. Ground and wall go on without end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Sphere,
    Ground,
    Wall,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub camera: Camera,
    /// `None` is a key light and a rim light that follow the camera.
    pub lamps: Option<Vec<Lamp>>,
    pub sky: Sky,
    pub sky_strength: f32,
    /// Turns the sky, in degrees.
    pub sky_yaw: f32,
    /// A gray floor that bends up into a wall.
    pub backdrop: Option<bool>,
    /// In stops: 1 is twice as bright.
    pub exposure: f32,
    pub tone: Tone,
    pub samples: u32,
    pub bounces: u32,
    pub denoise: bool,
    /// What a tile is shown on.
    pub shape: Shape,
    /// Depth of the relief of a tile; 1 is the real one.
    pub displace: Option<f32>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            camera: Camera {
                yaw: None,
                pitch: None,
                lens: 60.,
                zoom: 1.,
                frame: String::new(),
                target: None,
                distance: None,
                shift: [0.; 2],
                fstop: None,
                focus: None,
            },
            lamps: None,
            sky: Sky::Studio,
            sky_strength: 1.,
            sky_yaw: 0.,
            backdrop: None,
            exposure: 0.,
            tone: Tone::Film,
            samples: 128,
            bounces: 8,
            denoise: true,
            shape: Shape::Sphere,
            displace: None,
        }
    }
}

fn number(key: &str, text: &str, low: f32, high: f32) -> Result<f32, String> {
    let x = text.trim().parse::<f32>().ok();
    x.filter(|x| (low..=high).contains(x))
        .ok_or_else(|| format!("{key}={text}: expected a number from {low} to {high}"))
}
fn list<const N: usize>(key: &str, text: &str, low: f32, high: f32) -> Result<[f32; N], String> {
    let parts: Vec<&str> = text.split(',').collect();
    if parts.len() != N {
        return Err(format!("{key}={text}: expected {N} numbers with commas"));
    }
    let mut out = [0.; N];
    for (x, part) in out.iter_mut().zip(parts) {
        *x = number(key, part, low, high)?;
    }
    Ok(out)
}
fn switch(key: &str, text: &str) -> Result<bool, String> {
    match text {
        "on" | "true" => Ok(true),
        "off" | "false" => Ok(false),
        _ => Err(format!("{key}={text}: on or off")),
    }
}

impl Settings {
    pub const KEYS: [&str; 23] = [
        "shape",
        "yaw",
        "pitch",
        "lens",
        "zoom",
        "frame",
        "target",
        "distance",
        "shift",
        "fstop",
        "focus",
        "lamp",
        "lamps",
        "sky",
        "sky_strength",
        "sky_yaw",
        "backdrop",
        "exposure",
        "tone",
        "samples",
        "bounces",
        "denoise",
        "displace",
    ];

    /// Change one of them. `file` finds a sky picture by the name that was given.
    pub fn set(
        &mut self,
        key: &str,
        text: &str,
        file: impl Fn(&str) -> Result<PathBuf, String>,
    ) -> Result<(), String> {
        let far = 1e6;
        let camera = &mut self.camera;
        match key {
            "shape" => {
                self.shape = match text {
                    "sphere" => Shape::Sphere,
                    "ground" => Shape::Ground,
                    "wall" => Shape::Wall,
                    _ => return Err(format!("shape={text}: sphere, ground or wall")),
                }
            }
            "yaw" => camera.yaw = Some(number(key, text, -360., 360.)?),
            "pitch" => camera.pitch = Some(number(key, text, -90., 90.)?),
            "lens" => camera.lens = number(key, text, 8., 1200.)?,
            "zoom" => camera.zoom = number(key, text, 0.05, 64.)?,
            "frame" => camera.frame = text.into(),
            "target" => camera.target = Some(list(key, text, -far, far)?),
            "distance" => camera.distance = Some(number(key, text, 1e-4, far)?),
            "shift" => camera.shift = list(key, text, -2., 2.)?,
            "fstop" => {
                camera.fstop = match text {
                    "off" | "none" => None,
                    _ => Some(number(key, text, 0.1, 128.)?),
                }
            }
            "focus" => camera.focus = Some(number(key, text, 1e-4, far)?),
            "lamp" => {
                let lamps = self.lamps.get_or_insert_default();
                if lamps.len() == 8 {
                    return Err("up to 8 lamps".into());
                }
                lamps.push(lamp(text)?);
            }
            "lamps" => match text {
                "off" | "none" => self.lamps = Some(vec![]),
                _ => return Err("lamps=off takes the usual ones away; lamp= adds one".into()),
            },
            "sky" => {
                self.sky = match Sky::parse(text) {
                    Some(sky) => sky,
                    None if text.to_ascii_lowercase().ends_with(".hdr") => {
                        let read = Panorama::read(&file(text)?);
                        Sky::Picture(Arc::new(read.map_err(|e| format!("{text}: {e}"))?))
                    }
                    None => {
                        let names = Sky::NAMES.join(", ");
                        return Err(format!("sky={text}: {names} or a .hdr file"));
                    }
                }
            }
            "sky_strength" => self.sky_strength = number(key, text, 0., 1000.)?,
            "sky_yaw" => self.sky_yaw = number(key, text, -360., 360.)?,
            "backdrop" => self.backdrop = Some(switch(key, text)?),
            "exposure" => self.exposure = number(key, text, -16., 16.)?,
            "tone" => {
                self.tone = match text {
                    "film" => Tone::Film,
                    "linear" => Tone::Linear,
                    _ => return Err(format!("tone={text}: film or linear")),
                }
            }
            "samples" => {
                let n = number(key, text, 2., 65536.)?;
                // Halves are compared, so there is an even number of them.
                self.samples = (n as u32).next_multiple_of(2);
            }
            "bounces" => self.bounces = number(key, text, 0., 64.)? as u32,
            "denoise" => self.denoise = switch(key, text)?,
            "displace" => self.displace = Some(number(key, text, 0., 20.)?),
            _ => {
                let keys = Self::KEYS.join(", ");
                return Err(format!("no setting {key}; there are {keys}"));
            }
        }
        Ok(())
    }
}

/// `yaw:-40,pitch:50,strength:3`, in any order.
fn lamp(text: &str) -> Result<Lamp, String> {
    let mut lamp = Lamp::default();
    for part in text.split(',').filter(|p| !p.trim().is_empty()) {
        let (key, value) = part
            .split_once([':', '='])
            .ok_or_else(|| format!("lamp {part}: expected name:value"))?;
        let number = |low, high| number(&format!("lamp {}", key.trim()), value, low, high);
        match key.trim() {
            "yaw" => lamp.yaw = number(-360., 360.)?,
            "pitch" => lamp.pitch = number(-90., 90.)?,
            "distance" => lamp.distance = number(1e-4, 1e6)?,
            "size" => lamp.size = [number(1e-5, 1e6)?; 2],
            "width" => lamp.size[0] = number(1e-5, 1e6)?,
            "height" => lamp.size[1] = number(1e-5, 1e6)?,
            "strength" => lamp.strength = number(0., 1e6)?,
            "kelvin" => lamp.kelvin = number(1700., 20000.)?,
            key => {
                return Err(format!(
                    "lamp has no {key}; it has yaw, pitch, distance, size, width, height, strength and kelvin"
                ));
            }
        }
    }
    Ok(lamp)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(pairs: &[(&str, &str)]) -> Result<Settings, String> {
        let mut settings = Settings::default();
        for (key, text) in pairs {
            settings.set(key, text, |_| Err("no files here".into()))?;
        }
        Ok(settings)
    }
    #[test]
    fn settings_are_read_and_mistakes_named() {
        let s = set(&[
            ("yaw", "36"),
            ("target", "0,.1,-2"),
            ("lamp", "yaw:-40, strength:3"),
            ("lamp", "size:.5,kelvin:3000"),
            ("samples", "33"),
            ("sky", "day"),
        ])
        .unwrap();
        assert_eq!(s.camera.target, Some([0., 0.1, -2.]));
        let lamps = s.lamps.unwrap();
        assert_eq!((lamps[0].strength, lamps[1].size), (3., [0.5; 2]));
        assert_eq!((s.samples, s.sky), (34, Sky::Day));
        assert_eq!(set(&[("lamps", "off")]).unwrap().lamps, Some(vec![]));
        for (key, text, said) in [
            ("lens", "x", "lens=x"),
            ("lens", "nan", "lens=nan"),
            ("target", "1,2", "3 numbers"),
            ("lamp", "color:3", "lamp has no color"),
            ("sky", "room.hdr", "no files here"),
            ("sky", "room", "studio"),
            ("fov", "3", "no setting fov"),
        ] {
            let error = set(&[(key, text)]).unwrap_err();
            assert!(error.contains(said), "{error}");
        }
    }
}
