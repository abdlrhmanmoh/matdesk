//! `FILE --batch`: pictures and exports of one graph that share its evaluation, and
//! `FILE --seams`.
use crate::{Camera, Options, Result, final_cli, iteration, load};
use matdesk::{
    Session,
    export::{Format, Image},
};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

const KINDS: [&str; 9] = [
    "sphere", "cube", "plane", "tiled", "quad", "flat", "sprite", "pbr", "final",
];

/// One thing to make.
struct Item {
    name: String,
    kind: String,
    /// The height is that of the surface where it is left out.
    size: [Option<String>; 2],
    settings: Vec<String>,
}
impl Item {
    fn parse(text: &str) -> Result<Self> {
        let usage = || format!("{text}: expected KIND=SIZE or NAME:KIND=WIDTHxHEIGHT");
        let mut words = text.split_whitespace();
        let (kind, size) = (words.next().and_then(|w| w.split_once('='))).ok_or_else(usage)?;
        let (name, kind) = match kind.split_once(':') {
            Some((name, kind)) => (Some(name), kind),
            None => (None, kind),
        };
        if !KINDS.contains(&kind) {
            return Err(format!("{text}: expected one of {}", KINDS.join(", ")).into());
        }
        let (width, height) = match size.split_once('x') {
            Some((width, height)) => (width, Some(height)),
            None => (size, None),
        };
        for side in std::iter::once(width).chain(height) {
            side.parse::<u32>().map_err(|_| usage())?;
        }
        let name = match name {
            Some(name) => name.into(),
            // Maps of several sizes are usual, so each says its own.
            None if kind == "pbr" => format!("pbr_{size}"),
            None => kind.into(),
        };
        if name.contains(['/', '\\']) {
            return Err(
                format!("{text}: a name, not a path; everything goes into one folder").into(),
            );
        }
        if let Some(why) = matdesk::refused(&name) {
            return Err(format!("{text}: {name}: {why}").into());
        }
        let item = Self {
            name,
            kind: kind.into(),
            size: [Some(width.into()), height.map(String::from)],
            settings: words.map(String::from).collect(),
        };
        let turns = ["sphere", "cube", "plane", "tiled"].contains(&kind);
        if !item.settings.is_empty() && !turns && kind != "final" {
            return Err(format!("{text}: {kind} takes no settings").into());
        }
        if turns {
            item.camera(Camera {
                yaw: 0.,
                pitch: 0.,
                zoom: 1.,
            })?;
        } else {
            final_cli::read(&item.settings)?;
        }
        Ok(item)
    }
    /// The usual camera with the changes that were asked for.
    fn camera(&self, mut camera: Camera) -> Result<Camera> {
        for pair in &self.settings {
            let wrong = || format!("{pair}: expected yaw=, pitch= or zoom= with a number");
            let (key, value) = pair.split_once('=').ok_or_else(wrong)?;
            let value = value.parse().map_err(|_| wrong())?;
            match key {
                "yaw" => camera.yaw = value,
                "pitch" => camera.pitch = value,
                "zoom" => camera.zoom = value,
                _ => return Err(wrong().into()),
            }
        }
        Ok(camera)
    }
    /// Width, and the height if there is one.
    fn sides(&self) -> [Option<u32>; 2] {
        let side = |n: &Option<String>| n.as_ref().and_then(|n| n.parse().ok());
        [side(&self.size[0]), side(&self.size[1])]
    }
    fn square(&self) -> [u32; 2] {
        let [width, height] = self.sides();
        let width = width.unwrap_or(1);
        [width, height.unwrap_or(width)]
    }
    /// What is made in `dir`, its name there and its size.
    fn make(
        &self,
        file: &str,
        dir: &Path,
        session: &mut Session,
        opts: &Options,
    ) -> Result<(String, [u32; 2])> {
        let size = self.size.each_ref().map(Option::as_ref);
        let image = match self.kind.as_str() {
            "pbr" => {
                let size = self.square();
                if !size.iter().all(|n| (1..=8192).contains(n)) {
                    return Err("dimensions must be 1..=8192".into());
                }
                crate::export_maps(session, file, size, &dir.join(&self.name), opts)?;
                return Ok((format!("{}/", self.name), size));
            }
            "final" => {
                let size = self.square();
                if !size.iter().all(|n| (1..=8192).contains(n)) {
                    return Err("a picture has 1..=8192 pixels to each side".into());
                }
                let asked = final_cli::read(&self.settings)?;
                let (bytes, told) = final_cli::picture(session, size, asked)?;
                println!("{}", told.used);
                Image {
                    dimensions: size,
                    format: Format::Rgb8,
                    bytes,
                }
            }
            "flat" => {
                let size = crate::straight(session, size)?;
                crate::seen_straight(session, size, opts)?
            }
            "sprite" => {
                let size = crate::straight(session, size)?;
                crate::sprite_picture(session, size, opts)?
            }
            kind => {
                let view = crate::view_of(kind).ok_or("unknown view")?;
                let camera = self.camera(view.camera())?;
                crate::viewed(session, view, self.square(), camera, opts)?.0
            }
        };
        let (file, size) = (format!("{}.png", self.name), image.dimensions);
        crate::write(&dir.join(&file), image)?;
        Ok((file, size))
    }
}

pub fn run(
    file: &str,
    args: &[String],
    opts: &Options,
    workspace: &mut iteration::Workspace,
) -> Result<()> {
    let [dir, items @ ..] = args else {
        return Err("usage: matdesk FILE --batch DIR KIND=SIZE...".into());
    };
    if items.is_empty() {
        return Err(format!("--batch {dir}: name what to make, as sphere=512 pbr=1024").into());
    }
    if opts.watch || opts.compare.is_some() {
        return Err("--watch and --compare follow one picture".into());
    }
    let items = (items.iter().map(|text| Item::parse(text))).collect::<Result<Vec<_>>>()?;
    let names: Vec<_> = items.iter().map(|i| i.name.to_lowercase()).collect();
    if let Some(name) = matdesk::repeated(&names) {
        return Err(
            format!("two things are called {name}; name one of them, as near:sphere=512").into(),
        );
    }
    let has = |kind: &str| items.iter().any(|item| item.kind == kind);
    if opts.request != Default::default() && !has("pbr") {
        return Err("--target, --normals, --gloss and --pack belong to pbr".into());
    }
    let mut opts = opts.clone();
    opts.said = Some(Arc::default());
    let dir = PathBuf::from(dir);
    // Results wait for the pictures after them.
    workspace.session.set_cache_budget(KEPT);
    let session = load(file, &opts, workspace, None)?;
    if session.model().is_some() && !items.iter().all(|i| ["pbr", "final"].contains(&&*i.kind)) {
        return Err(
            "the views of --batch show a tile; of a graph for a model it makes pbr and final"
                .into(),
        );
    }
    fs::create_dir_all(&dir)?;
    // Equal sizes one after the other need their steps once; the list keeps its order.
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by_key(|&i| {
        let [width, height] = items[i].square();
        (u64::from(width) * u64::from(height), i)
    });
    let mut made = vec![None; items.len()];
    for i in order {
        let done = items[i].make(file, &dir, session, &opts);
        made[i] = Some(done.map_err(|e| format!("{}: {e}", items[i].name))?);
    }
    let mut list = String::from("{\"format\":1,\"program\":");
    list += &format!("\"matdesk {}\"", env!("CARGO_PKG_VERSION"));
    list += ",\"made\":[";
    for (i, (item, done)) in items.iter().zip(made).enumerate() {
        let (path, [width, height]) = done.expect("made or stopped");
        list += if i == 0 { "\n" } else { ",\n" };
        let text = [
            item.name.as_str(),
            &item.kind,
            &path,
            &item.settings.join(" "),
        ];
        let [name, kind, path, settings] = text.map(matdesk::json_text);
        list += &format!(
            "{{\"name\":{name},\"kind\":{kind},\"path\":{path},\"pixels\":[{width},{height}],\"settings\":{settings}}}"
        );
        println!(
            "{} {width}x{height} -> {}",
            item.kind,
            matdesk::shown(&dir.join(&item.name))
        );
    }
    fs::write(dir.join("batch.json"), list + "\n]}\n")?;
    Ok(())
}
/// Bytes of results that may wait.
const KEPT: usize = 768 << 20;

pub fn seams(
    file: &str,
    args: &[String],
    opts: &Options,
    workspace: &mut iteration::Workspace,
) -> Result<()> {
    const USAGE: &str = "usage: matdesk FILE --seams SIZE [--json]";
    let (size, json) = match args {
        [size] => (size, false),
        [size, flag] if flag == "--json" => (size, true),
        _ => return Err(USAGE.into()),
    };
    let size: u32 = size.parse().map_err(|_| USAGE)?;
    if !(32..=4096).contains(&size) {
        return Err("seams are measured at 32..=4096 texels".into());
    }
    let report = load(file, opts, workspace, None)?.seam_report(size)?;
    match json {
        true => println!("{}", report.to_json()),
        false => print!("{report}"),
    }
    Ok(())
}
