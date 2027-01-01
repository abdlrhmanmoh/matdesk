//! Models: the file itself, and a graph shown on the model it is made for.
use super::{Answer, Arguments, Server, small_enough};
use crate::{Result, legend, texels};
use matdesk::{
    Model, Session,
    export::{Format, Image},
};
use std::sync::Arc;

/// A camera, when the call sets one. Without it a model is shown from four sides.
pub(super) fn camera(
    args: &Arguments,
    zoom: f64,
    center: [f64; 2],
) -> Result<Option<matdesk::Shot>> {
    let angle = |name: &str, most: f64| -> Result<Option<f32>> {
        match args.number(name)? {
            Some(x) if x.abs() > most => Err(format!("{name} is -{most} to {most} degrees").into()),
            x => Ok(x.map(|x| x as f32)),
        }
    };
    let (yaw, pitch) = (angle("yaw", 360.)?, angle("pitch", 90.)?);
    if yaw.is_none() && pitch.is_none() && zoom <= 1. {
        return Ok(None);
    }
    let usual = matdesk::Shot::ROUND[0];
    Ok(Some(matdesk::Shot {
        yaw: yaw.unwrap_or(usual.yaw),
        pitch: pitch.unwrap_or(usual.pitch),
        zoom: zoom as f32,
        center: center.map(|x| x as f32),
    }))
}

/// A graph on its model in a square of `size` pixels, with maps of at most `most`.
/// Also gives the size of the maps.
pub(super) fn dressed(
    session: &mut Session,
    shot: Option<matdesk::Shot>,
    light: matdesk::Lighting,
    size: u32,
    most: u32,
) -> Result<(matdesk::Dressed, Image, u32)> {
    // Turning the model is quick when it needs no other maps than the four sides do. It gets
    // finer ones only where those are quick to make; zooming in is what asks for detail.
    let round = texels(size / 2, 1.);
    let maps = match shot {
        Some(shot) if shot.zoom > 1. => texels(size, f64::from(shot.zoom)),
        Some(_) => match texels(size, 1.).min(most / 2) {
            fine if fine > round + round / 4 => fine,
            _ => round,
        },
        None => round,
    };
    let maps = maps.min(most.max(512));
    let dressed = session.dress([maps; 2])?.with_light(light);
    let image = match shot {
        Some(shot) => picture(size, dressed.render([size; 2], shot)?),
        None => all_round(&dressed, size)?,
    };
    Ok((dressed, image, maps))
}
fn picture(side: u32, bytes: Vec<u8>) -> Image {
    Image {
        dimensions: [side; 2],
        format: Format::Rgb8,
        bytes,
    }
}
/// A model from its four sides.
pub(super) fn all_round(dressed: &matdesk::Dressed, size: u32) -> Result<Image> {
    Ok(picture(size / 2 * 2, dressed.round(size / 2)?))
}

/// Turn to the maps that show `slot`, and say which set they are.
pub(super) fn choose(session: &mut Session, slot: &str) -> Result<String> {
    let model = session
        .model()
        .ok_or("slot works with a graph that reads a model")?;
    let sets = model.sets();
    let named = |n: &str| n.eq_ignore_ascii_case(slot.trim());
    let found = sets
        .iter()
        .position(|s| named(&s.name))
        .or_else(|| (sets.iter()).position(|s| model.slots_of(s).into_iter().any(named)));
    let Some(found) = found else {
        return Err(format!("no slot {slot}; there are {}", model.slots().join(", ")).into());
    };
    session.use_set(found);
    Ok(match sets.len() {
        1 => "One set of maps holds all slots.\n".into(),
        _ => format!("Set {}.\n", sets[found].name),
    })
}

impl Server {
    /// What a model file holds: words, the bare model and its layout.
    pub(super) fn look_at_model(&self, path: &str, args: &Arguments) -> Result<Answer> {
        args.only(
            &["path", "parts", "zoom", "center", "size", "yaw", "pitch"],
            "graphs; a model takes",
        )?;
        let zoom = args.zoom()?;
        let shot = camera(args, zoom, args.center()?)?;
        let size = args.size("size", 128, 1024)?.unwrap_or(960);
        let file = self.folder.file(path)?;
        let model = Model::open(&file, args.text("parts")?.unwrap_or(""))
            .map_err(|e| format!("{path}: {e}"))?;
        let model = Arc::new(model);
        let (side, bytes) = match shot {
            Some(shot) => (size, model.plain([size; 2], shot)?),
            None => (size / 2 * 2, model.sheet(size / 2)?),
        };
        let image = Image {
            dimensions: [side; 2],
            format: Format::Rgb8,
            bytes,
        };
        let mut text = model.report();
        text += &format!("Colors in the picture: {}.\n", legend(&model));
        if shot.is_none() {
            text += "From the front right, the back left and above; last the UV layout.\n";
        }
        let parts = match args.text("parts")? {
            Some(parts) => format!(",parts=\"{parts}\""),
            None => String::new(),
        };
        text += &format!("model(\"{path}\"{parts}) opens it in a graph beside it.\n");
        let (png, _) = small_enough(&image)?;
        Ok(Answer {
            text,
            picture: Some(png),
        })
    }
}
