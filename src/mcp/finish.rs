//! The finished picture for agents: a small one to look at, a large one as a file.
use super::{Answer, Arguments, CHECK_SIZE, Server, Value, missing, open, write};
use crate::{
    Result,
    final_cli::{Source, studio, usual},
};
use matdesk::{
    Session,
    export::{Format, Image},
    render::{Picture, Settings},
};
use std::fs;

/// Samples of all pixels that a client waits for.
const PATIENCE: u64 = 40_000_000;

struct Asked {
    settings: Settings,
    maps: Option<Source>,
    aspect: Option<f64>,
}

/// A value as the settings read it.
fn words(key: &str, value: &Value) -> Result<String> {
    Ok(match value {
        Value::Number(n) => n.clone(),
        Value::String(text) => text.clone(),
        Value::Bool(on) => if *on { "on" } else { "off" }.into(),
        Value::Array(items) => {
            let items = items.iter().map(|v| words(key, v));
            items.collect::<Result<Vec<_>>>()?.join(",")
        }
        Value::Object(members) => {
            let pair = |(name, v): &(String, Value)| Ok(format!("{name}:{}", words(key, v)?));
            let pairs = members.iter().map(pair);
            pairs.collect::<Result<Vec<_>>>()?.join(",")
        }
        Value::Null => return Err(format!("final {key} is null").into()),
    })
}

impl Server {
    fn asked(&self, args: &Arguments, samples: u32) -> Result<Asked> {
        let mut asked = Asked {
            settings: Settings {
                samples,
                ..Settings::default()
            },
            maps: None,
            aspect: None,
        };
        let members = match args.get("final") {
            None => return Ok(asked),
            Some(Value::Object(members)) => members,
            Some(_) => return Err("final is an object of settings".into()),
        };
        let mut set = |key: &str, text: &str| {
            let file = |name: &str| self.folder.file(name).map_err(|e| e.to_string());
            (asked.settings.set(key, text, file)).map_err(|e| format!("final {e}"))
        };
        for (key, value) in members {
            match (key.as_str(), value) {
                (_, Value::Null) => (),
                ("maps", value) => {
                    let text = words(key, value)?;
                    asked.maps = Some(Source::parse(&text, |name| self.folder.exported(name))?);
                }
                ("aspect", value) => {
                    let aspect = value.as_f64().filter(|x| (0.1..=10.).contains(x));
                    asked.aspect = Some(aspect.ok_or("final aspect is 0.1 to 10")?);
                }
                ("lamps", Value::Array(lamps)) => {
                    set("lamps", "off")?;
                    for lamp in lamps {
                        set("lamp", &words(key, lamp)?)?;
                    }
                }
                (key, value) => set(key, &words(key, value)?)?,
            }
        }
        Ok(asked)
    }
    fn finished(
        &self,
        session: &mut Session,
        asked: &Asked,
        maps: &Source,
        size: [u32; 2],
    ) -> Result<(Image, String)> {
        let studio = studio(session, &asked.settings, maps)?;
        // A call that the client gave up on stops at the next row.
        let now = self.now.clone();
        let watch = move |_: Option<f32>| {
            let gone = now.as_ref().and_then(|id| open().get(id).copied());
            !gone.unwrap_or(false)
        };
        let picture = studio.shoot(size, &asked.settings, &watch)?;
        let Picture { pixels, used } = picture.ok_or("cancelled")?;
        let image = Image {
            dimensions: size,
            format: Format::Rgb8,
            bytes: pixels,
        };
        Ok((image, used))
    }

    pub(super) fn look_finished(&self, args: &Arguments, session: &mut Session) -> Result<Answer> {
        const USED: [&str; 6] = ["path", "view", "final", "size", "reference", "set"];
        args.only(&USED, "other views; view=final takes")?;
        let steps = session.steps(CHECK_SIZE, CHECK_SIZE)?;
        let missing = missing(&steps);
        if !missing.is_empty() {
            return Err(format!("the material still misses {missing}").into());
        }
        let asked = self.asked(args, 32)?;
        let long = args.size("size", 128, 1024)?.unwrap_or(768);
        let short = |ratio: f64| ((f64::from(long) * ratio).round() as u32).max(16);
        let size = match asked.aspect.unwrap_or(1.5) {
            wide if wide >= 1. => [long, short(1. / wide)],
            tall => [short(tall), long],
        };
        let work = u64::from(size[0]) * u64::from(size[1]) * u64::from(asked.settings.samples);
        if work > PATIENCE {
            return Err(format!(
                "{} samples of {}x{} pixels take too long to wait for; look with fewer, or save the picture with export_maps target=final",
                asked.settings.samples, size[0], size[1]
            )
            .into());
        }
        let affordable = self.kept.affordable(session);
        let sets = session.model().map_or(1, |m| m.sets().len());
        let most = (f64::from(affordable) / (sets as f64).sqrt()) as u32;
        let wanted = usual(size);
        let made = Source::Made(wanted.min(most.max(256)));
        let maps = asked.maps.as_ref().unwrap_or(&made);
        let (image, used) = self.finished(session, &asked, maps, size)?;
        let mut text = format!("The finished picture. Settings: {used}");
        if let Source::Made(side) = maps
            && *side < wanted
        {
            text += &format!(
                "\nThe graph is heavy, so its maps have {side} pixels here. maps sets another size, or takes those of an earlier export."
            );
        }
        self.finish(args, image, None, text, &steps.warnings)
    }

    /// The picture as a file, `on` a model that the call names.
    pub(super) fn export_finished(
        &self,
        args: &Arguments,
        path: &str,
        on: Option<&str>,
    ) -> Result<String> {
        const USED: [&str; 7] = ["path", "target", "final", "size", "height", "set", "models"];
        args.only(&USED, "the maps; target=final takes")?;
        let source = self.folder.read(path)?;
        let mut set = args.set()?;
        set.extend(on.map(|model| ("model".into(), model.into())));
        let mut session = self.load(path, &set)?;
        self.has_model(&session)?;
        let missing = missing(&session.steps(CHECK_SIZE, CHECK_SIZE)?);
        if !missing.is_empty() {
            return Err(format!("the material still misses {missing}").into());
        }
        let asked = self.asked(args, 128)?;
        let width = args.size("size", 16, 8192)?.unwrap_or(1920);
        let aspect = asked.aspect.unwrap_or(1.5);
        let height = (f64::from(width) / aspect).round().clamp(16., 8192.) as u32;
        let size = [width, args.size("height", 16, 8192)?.unwrap_or(height)];
        let made = Source::Made(usual(size));
        let maps = asked.maps.as_ref().unwrap_or(&made);
        let (image, used) = session.aside(|session| self.finished(session, &asked, maps, size))?;
        // Nothing is written before the picture is there.
        let (dir, name) = self
            .folder
            .export(path, on.map(matdesk::choice_name).as_deref())?;
        let saved = write(&dir.join("final.png"), image)
            .and_then(|()| Ok(fs::write(dir.join("source.matdesk"), &source)?))
            .and_then(|()| Ok(fs::write(dir.join("final.txt"), format!("{used}\n"))?));
        if let Err(e) = saved {
            for file in ["final.png", "source.matdesk", "final.txt"] {
                let _ = fs::remove_file(dir.join(file));
            }
            let _ = fs::remove_dir(&dir);
            return Err(format!("export failed, nothing was kept: {e}").into());
        }
        Ok(format!(
            "Saved the finished picture, {}x{}, as {name}/final.png\nFull path: {}\nSettings, also in final.txt: {used}\n",
            size[0],
            size[1],
            matdesk::shown(&dir.join("final.png")),
        ))
    }
}
