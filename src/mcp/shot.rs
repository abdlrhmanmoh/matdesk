//! One picture of a material or of one of its steps.
use super::{color, crop, figures, missing, model, on_grounds};
use crate::Result;
use matdesk::{
    Light, Lighting, Session, Steps,
    export::{self, Format, Image},
    inspect::{Material, View},
};

pub(super) struct Shot<'a> {
    pub view: &'a str,
    pub step: Option<&'a str>,
    /// None when the call does not say.
    pub light: Option<Lighting>,
    pub displacement: Option<f64>,
    pub detail: Option<f64>,
    pub zoom: f64,
    pub center: [f64; 2],
    /// How a model is seen; None is from four sides.
    pub camera: Option<matdesk::Shot>,
    /// The largest tile that answers in time.
    pub affordable: u32,
}

/// What a call gives back.
pub(super) struct Taken {
    pub image: Image,
    pub text: String,
    pub figures: String,
    /// What to measure against a reference, with its name; None is the picture itself.
    pub subject: Option<Image>,
}

impl Shot<'_> {
    /// The picture at `size` pixels and what to say about it. `fine` is the size of the
    /// whole tile that a zoomed part is cut from.
    pub fn take(
        &self,
        session: &mut Session,
        steps: &Steps,
        size: u32,
        fine: u32,
    ) -> Result<Taken> {
        match self.step {
            Some(step) => self.of_step(session, steps, step, fine),
            None => self.of_material(session, steps, size, fine),
        }
    }

    fn of_step(
        &self,
        session: &mut Session,
        steps: &Steps,
        step: &str,
        fine: u32,
    ) -> Result<Taken> {
        let found = steps.steps.iter().find(|s| s.name == step);
        let found = found.ok_or_else(|| {
            let names: Vec<_> = steps.steps.iter().map(|s| s.name.as_str()).collect();
            format!("no step {step}; there are {}", names.join(", "))
        })?;
        let mut text = format!("{step}, {:?}", found.kind);
        if let Some(depth) = found.depth {
            text += &format!(", {}-bit", depth.bits());
        }
        if let Some([low, mean, high]) = found.values {
            text += &format!(", {low:.3} to {high:.3}, mean {mean:.3}");
        }
        let run = session.evaluate_outputs(&[step], fine, fine)?;
        let cut = (f64::from(fine) / self.zoom).round() as u32;
        let image = crop(color(export::display(&run, step)?), [cut; 2], self.center);
        Ok(Taken {
            figures: figures::of_step(&run, step, &image),
            image,
            text,
            subject: None,
        })
    }

    fn of_material(
        &self,
        session: &mut Session,
        steps: &Steps,
        size: u32,
        fine: u32,
    ) -> Result<Taken> {
        if self.view == "sprite" {
            return self.as_sprite(session, fine);
        }
        let missing = missing(steps);
        if !missing.is_empty() {
            return Err(format!(
                "the material still misses {missing}. Look at one step or at view=steps meanwhile"
            )
            .into());
        }
        if self.view == "model" {
            return self.on_model(session, size);
        }
        let shape = match self.view {
            "quad" => Some((View::Quad, size / 2)),
            "sphere" => Some((View::Sphere, size)),
            "cube" => Some((View::Cube, size)),
            "tiled" => Some((View::Tiled, size)),
            "flat" => None,
            _ => {
                return Err(
                    "view is quad, sphere, cube, flat, sprite, tiled, model, steps or source"
                        .into(),
                );
            }
        };
        let mut text = match self.view {
            "quad" => "Sphere, cube, tilted plane and the tile repeated.".to_owned(),
            view => format!("View {view}."),
        };
        // A curved surface needs more detail than its panel has pixels.
        let texels = match shape {
            Some(_) => [(2 * size).min(self.affordable.max(size)); 2],
            None => session.surface().map_or([fine; 2], |s| s.picture(fine)),
        };
        let maps = session.maps();
        if maps.contains(&"transmission") && self.light.is_none() {
            text += " Lit from the front, over a checkered board that is not in the maps. light=behind shows the glass against a bright sky.";
        }
        if maps.contains(&"subsurface") && self.light.is_none() {
            text += " light=behind shows how much light comes through the material.";
        }
        let light = self.light.unwrap_or(Light::Front.into());
        let volume = session.volume();
        let mut relief = session.relief();
        relief.scale = self.displacement.unwrap_or(relief.scale);
        relief.detail = self.detail.unwrap_or(relief.detail);
        let run = session.evaluate_outputs(&maps, texels[0], texels[1])?;
        let image = if let Some((kind, panel)) = shape {
            let material = Material::new(&run)?
                .with_volume(volume)
                .with_relief(relief)
                .with_light(light);
            let bytes = material.render_rect(kind, [panel; 2], kind.camera())?;
            let side = if kind == View::Quad { 2 * panel } else { panel };
            Image {
                dimensions: [side; 2],
                format: Format::Rgb8,
                bytes,
            }
        } else {
            let part = texels.map(|n| (f64::from(n) / self.zoom).round() as u32);
            crop(
                export::Material::new(&run)?
                    .with_volume(volume)
                    .with_light(light)
                    .preview(),
                part,
                self.center,
            )
        };
        let subject = match shape {
            Some(_) => Some(color(export::display(&run, "base_color")?)),
            None => None,
        };
        Ok(Taken {
            image,
            text,
            figures: figures::of_material(&run, true)?,
            subject,
        })
    }

    fn as_sprite(&self, session: &mut Session, fine: u32) -> Result<Taken> {
        let wanted = session.surface().map_or([fine; 2], |s| s.picture(fine));
        let has = |name: &&str| session.graph().contains(name);
        let targets: Vec<_> = ["base_color", "opacity"].into_iter().filter(has).collect();
        if !targets.contains(&"base_color") {
            return Err("a sprite needs out base_color, and out opacity to cut it out".into());
        }
        let run = session.evaluate_outputs(&targets, wanted[0], wanted[1])?;
        let sprite = export::Sprite::new(&run)?;
        let part = wanted.map(|n| (f64::from(n) / self.zoom).round() as u32);
        // One picture ends at its border.
        let half = 0.5 / self.zoom;
        let center = self.center.map(|c| c.clamp(half, 1. - half));
        Ok(Taken {
            image: on_grounds(&sprite, |image| crop(image, part, center)),
            text: "The sprite on a checkerboard, and at half the size on black and on white."
                .into(),
            figures: figures::of_sprite(&sprite),
            subject: Some(color(export::display(&run, "base_color")?)),
        })
    }

    fn on_model(&self, session: &mut Session, size: u32) -> Result<Taken> {
        let light = self.light.unwrap_or(Light::Front.into());
        let sets = session.model().map_or(1, |m| m.sets().len());
        let most = (f64::from(self.affordable) / (sets as f64).sqrt()) as u32;
        let (dressed, image, maps) = model::dressed(session, self.camera, light, size, most)?;
        let mut text = match self.camera {
            None => "The model from the front right, the back left, above and below".to_owned(),
            Some(shot) => format!("The model from yaw {}, pitch {}", shot.yaw, shot.pitch),
        };
        text += &format!(", with maps of {maps} pixels.");
        if sets > 1 {
            text +=
                &format!(" All {sets} sets of maps are on it; the figures are those of the first.");
        }
        Ok(Taken {
            image,
            text,
            figures: figures::of_material(dressed.run(), false)?,
            subject: None,
        })
    }
}
