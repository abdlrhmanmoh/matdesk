//! Display-only comparisons and dependency watching. Never publish a partial frame.
use crate::{Options, Result, Session, diagnostic, png, render};
use ::png::{BitDepth, ColorType, Decoder, Transformations};
use std::{
    collections::BTreeMap,
    fs,
    io::{BufReader, Read as _},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

#[derive(Default)]
pub struct Workspace {
    pub session: Session,
    pub files: WatchList,
}

#[derive(Default)]
pub struct WatchList(BTreeMap<PathBuf, Option<(SystemTime, u64)>>);

fn stamp(path: &Path) -> Option<(SystemTime, u64)> {
    let meta = fs::metadata(path).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}
impl WatchList {
    pub fn clear(&mut self) {
        self.0.clear()
    }
    pub fn track(&mut self, path: &Path) {
        self.0.entry(path.to_owned()).or_insert_with(|| stamp(path));
    }
    pub fn contains(&self, path: &Path) -> bool {
        self.0.contains_key(path)
            || path.canonicalize().is_ok_and(|output| {
                self.0
                    .keys()
                    .any(|input| input.canonicalize().is_ok_and(|p| p == output))
            })
    }
    fn changed(&self) -> bool {
        self.0.iter().any(|(path, before)| stamp(path) != *before)
    }
}

pub fn execute(args: &[String], opts: &Options) -> Result<()> {
    let mut workspace = Workspace::default();
    if opts.watch && args.first().is_none_or(|s| s == "-" || s.starts_with("--")) {
        return Err("--watch requires a graph file".into());
    }
    if !opts.watch {
        // One render has no later run to serve, so release fields after their last reader.
        workspace.session.set_cache_budget(0);
        return render(args, opts, &mut workspace);
    }
    render(args, opts, &mut workspace)?;
    loop {
        std::thread::sleep(Duration::from_millis(250));
        if workspace.files.changed()
            && let Err(error) = render(args, opts, &mut workspace)
        {
            diagnostic(error, opts.error_format)
        }
    }
}

pub fn publish(path: &str, opts: &Options, write: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    let path = Path::new(path);
    if !opts.watch && opts.compare.is_none() {
        return write(path);
    }
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::File::create_new(&tmp)?;
    let result = (|| {
        write(&tmp)?;
        if let Some(reference) = &opts.compare {
            pair(&tmp, Path::new(reference), opts.crop)?;
        }
        matdesk::replace(&tmp, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

#[test]
fn nested_import_changes_and_missing_files_trigger_retries() {
    let dir = std::env::temp_dir().join(format!("matdesk-watch-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let root = dir.join("root.matdesk");
    let child = dir.join("child.matdesk");
    let leaf = dir.join("leaf.matdesk");
    let output = dir.join("out.png");
    fs::write(&root, "import \"child.matdesk\"; value=@Child()").unwrap();
    fs::write(
        &child,
        "graph Child(); import \"leaf.matdesk\"; out v=@Leaf()",
    )
    .unwrap();
    fs::write(&leaf, "graph Leaf(); out v=0").unwrap();
    let (opts, args, error) = crate::parse_options(vec![
        "--watch".into(),
        root.display().to_string(),
        "value".into(),
        "9".into(),
        "5".into(),
        output.display().to_string(),
    ]);
    assert!(error.is_none());
    let mut workspace = Workspace::default();
    render(&args, &opts, &mut workspace).unwrap();
    let original = fs::read(&output).unwrap();
    let mut overwrite = args.clone();
    *overwrite.last_mut().unwrap() = leaf.display().to_string();
    assert!(render(&overwrite, &opts, &mut workspace).is_err());
    assert!(!workspace.files.changed());
    fs::remove_file(&leaf).unwrap();
    assert!(workspace.files.changed());
    assert!(render(&args, &opts, &mut workspace).is_err());
    assert!(!workspace.files.changed());
    assert_eq!(fs::read(&output).unwrap(), original);
    fs::write(&leaf, "graph Leaf(); out v=1").unwrap();
    assert!(workspace.files.changed());
    render(&args, &opts, &mut workspace).unwrap();
    assert_ne!(fs::read(&output).unwrap(), original);
    fs::write(&child, "graph Child(); out v=.5").unwrap();
    assert!(workspace.files.changed());
    render(&args, &opts, &mut workspace).unwrap();
    fs::remove_file(&leaf).unwrap();
    assert!(!workspace.files.changed());
    fs::remove_dir_all(dir).unwrap();
}

pub struct Image {
    pub w: usize,
    pub h: usize,
    pub rgb: Vec<u8>,
}
impl Image {
    pub fn read(path: &Path) -> Result<Self> {
        let mut start = [0; 3];
        if fs::File::open(path)?.read(&mut start)? == 3 && start == [0xff, 0xd8, 0xff] {
            let ([w, h], rgb) = matdesk::decode_jpeg(&fs::read(path)?)?;
            return Ok(Self {
                w: w as usize,
                h: h as usize,
                rgb,
            });
        }
        let mut decoder = Decoder::new(BufReader::new(fs::File::open(path)?));
        decoder.set_transformations(Transformations::normalize_to_color8());
        let mut reader = decoder.read_info()?;
        let (w, h) = reader.info().size();
        if w > 8192 || h > 8192 || reader.info().animation_control.is_some() {
            return Err("expected still PNG up to 8192 per axis".into());
        }
        let mut buf = vec![0; reader.output_buffer_size().ok_or("image too large")?];
        let info = reader.next_frame(&mut buf)?;
        let rgb = match info.color_type {
            ColorType::Rgb => buf,
            ColorType::Grayscale => buf.into_iter().flat_map(|v| [v; 3]).collect(),
            _ => return Err("expected opaque grayscale or RGB reference".into()),
        };
        Ok(Self {
            w: w as usize,
            h: h as usize,
            rgb,
        })
    }
}

fn pair(path: &Path, reference: &Path, crop: Option<[u32; 4]>) -> Result<()> {
    let new = Image::read(path)?;
    let reference = Image::read(reference)?;
    let [x, y, w, h] = crop
        .map(|a| a.map(|n| n as usize))
        .unwrap_or([0, 0, new.w, new.h]);
    if w == 0 || h == 0 || x > new.w || y > new.h || w > new.w - x || h > new.h - y {
        return Err("crop outside render".into());
    }
    let panel = w.max(15);
    let stride = 2 * panel + 1;
    let mut pixels = vec![32; 3 * stride * (h + 9)];
    // Three-bit rows: NEW and REF.
    let labels = [
        [5, 7, 7, 7, 5, 7, 4, 6, 4, 7, 5, 5, 7, 7, 5],
        [6, 5, 6, 5, 5, 7, 4, 6, 4, 7, 7, 4, 6, 4, 4],
    ];
    for (side, img) in [&new, &reference].into_iter().enumerate() {
        let origin = side * (panel + 1);
        for (i, bits) in labels[side].iter().enumerate() {
            for j in 0..3 {
                if bits & (4 >> j) != 0 {
                    let k = 3 * ((2 + i % 5) * stride + origin + 2 + 4 * (i / 5) + j);
                    pixels[k..k + 3].fill(235);
                }
            }
        }
        for row in 0..h {
            let sy = ((y + row) * 2 + 1) * img.h / (new.h * 2);
            for col in 0..w {
                let sx = ((x + col) * 2 + 1) * img.w / (new.w * 2);
                let src = 3 * (sy * img.w + sx);
                let dst = 3 * ((row + 9) * stride + origin + col);
                pixels[dst..dst + 3].copy_from_slice(&img.rgb[src..src + 3]);
            }
        }
    }
    png(
        path,
        [stride as u32, h as u32 + 9],
        ColorType::Rgb,
        BitDepth::Eight,
        pixels,
    )
}
