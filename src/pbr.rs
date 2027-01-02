use crate::mathlib::Math as _;
use crate::{
    Error, Field, Node, Regions, Run,
    field::{Filter, Pixels, bicubic, nearest, pointwise},
    layers::{Layers, Spot},
    studio,
};
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Path,
    Layout,
    /// One piece, or several to choose from, for `pile`.
    Solid,
    /// Pieces that lie on each other, seen from above.
    Pile,
    /// The surface of a model behind every texel of its UV layout.
    Model,
    /// Connected components from `flood_fill`. Gray inputs accept one as its preview.
    Region,
    Gray,
    Color,
    Normal,
}
#[derive(Debug)]
pub(crate) enum Value {
    Path(crate::path::PathData),
    Layout(Vec<crate::scatter::Stamp>),
    Solid(crate::solid::Solid),
    Pile(crate::solid::Pile),
    Model(crate::model::Atlas),
    Region(Regions),
    Gray(Field),
    Color(RgbField),
    Normal(RgbField),
}
impl Value {
    pub(crate) fn buffer_bytes(&self) -> usize {
        match self {
            Self::Path(p) => p.buffer_bytes(),
            Self::Layout(stamps) => stamps.capacity() * size_of::<crate::scatter::Stamp>(),
            Self::Solid(s) => s.buffer_bytes(),
            Self::Pile(p) => p.buffer_bytes(),
            Self::Model(a) => a.buffer_bytes(),
            Self::Region(r) => r.buffer_bytes(),
            Self::Gray(f) => f.buffer_bytes(),
            Self::Color(f) | Self::Normal(f) => f.data.capacity() * size_of::<[f32; 3]>(),
        }
    }
    /// The value of a uniform field on a one-texel domain.
    pub(crate) fn texel(&self) -> Option<Self> {
        Some(match self {
            Self::Gray(f) => Self::Gray(Field::constant(1, 1, f.pixels().uniform()?).ok()?),
            Self::Color(f) => Self::Color(RgbField::constant(1, 1, f.pixels().uniform()?).ok()?),
            Self::Normal(f) => Self::Normal(RgbField::constant(1, 1, f.pixels().uniform()?).ok()?),
            Self::Path(_)
            | Self::Layout(_)
            | Self::Region(_)
            | Self::Solid(_)
            | Self::Pile(_)
            | Self::Model(_) => {
                return None;
            }
        })
    }
    /// Why nothing is to be seen, for a value that should vary. Values stored as one texel
    /// follow from constants alone and are not checked.
    pub(crate) fn blank(&self) -> Option<String> {
        fn same<T: Copy + PartialEq>(pixels: Pixels<T>) -> Option<T> {
            let first = *pixels.get(0)?;
            let varied = pixels.uniform().is_some() || pixels.iter().any(|x| *x != first);
            (!varied).then_some(first)
        }
        match self {
            Self::Gray(f) => blank(Kind::Gray, same(f.pixels())?),
            Self::Color(f) => blank(Kind::Color, same(f.pixels())?[0]),
            Self::Normal(f) => blank(Kind::Normal, same(f.pixels())?[0]),
            Self::Region(r) => (r.count() == 0).then(|| "no regions found".into()),
            Self::Layout(stamps) => stamps.is_empty().then(|| "no stamps left".into()),
            Self::Pile(p) => (p.count() == 0).then(|| "no pieces".into()),
            Self::Path(_) | Self::Solid(_) | Self::Model(_) => None,
        }
    }
    /// Spread a one-texel value over a domain.
    pub(crate) fn spread(self, w: u32, h: u32) -> Result<Self, Error> {
        Ok(match self {
            Self::Gray(f) => Self::Gray(Field::constant(w, h, f.pixels()[0])?),
            Self::Color(f) => Self::Color(RgbField::constant(w, h, f.pixels()[0])?),
            Self::Normal(f) => Self::Normal(RgbField::constant(w, h, f.pixels()[0])?),
            Self::Path(_)
            | Self::Layout(_)
            | Self::Region(_)
            | Self::Solid(_)
            | Self::Pile(_)
            | Self::Model(_) => {
                unreachable!("not a field")
            }
        })
    }
    /// Whether this holds no plane, so keeping it costs next to nothing.
    pub(crate) fn compact(&self) -> bool {
        match self {
            Self::Path(_) | Self::Layout(_) => true,
            Self::Region(_) | Self::Solid(_) | Self::Pile(_) | Self::Model(_) => false,
            Self::Gray(f) => f.pixels().uniform().is_some(),
            Self::Color(f) | Self::Normal(f) => f.pixels().uniform().is_some(),
        }
    }
    pub fn gray(&self) -> Option<&Field> {
        if let Self::Gray(f) = self {
            Some(f)
        } else {
            None
        }
    }
    pub fn color(&self) -> Option<&RgbField> {
        if let Self::Color(f) = self {
            Some(f)
        } else {
            None
        }
    }
    pub fn normal(&self) -> Option<&RgbField> {
        if let Self::Normal(f) = self {
            Some(f)
        } else {
            None
        }
    }
}
/// How to call a map that has `value` at every texel.
pub(crate) fn blank(kind: Kind, value: f32) -> Option<String> {
    Some(match kind {
        // Adding 0 turns -0 into 0. Workers may meet either one first, and they are the same.
        Kind::Gray => format!("{} everywhere", (value * 1000.).round() / 1000. + 0.),
        Kind::Color => "one color everywhere".into(),
        _ => "flat everywhere".into(),
    })
}
#[test]
fn a_blank_map_of_zeros_has_one_name() {
    assert_eq!(blank(Kind::Gray, -0.), blank(Kind::Gray, 0.));
    assert_eq!(blank(Kind::Gray, -0.0001).unwrap(), "0 everywhere");
}
pub(crate) fn decode_normal(rgb: [f32; 3]) -> [f32; 3] {
    normals::decode(rgb, false)
}
/// Row-major finite triples: linear RGB or signed XYZ, distinguished by Run accessor.
#[derive(Debug, Clone)]
pub struct RgbField {
    dims: [u32; 2],
    /// One value stands for a uniform field.
    data: Vec<[f32; 3]>,
}
impl PartialEq for RgbField {
    fn eq(&self, other: &Self) -> bool {
        self.dims == other.dims && self.pixels() == other.pixels()
    }
}
impl RgbField {
    /// The same value at every texel, without storing a plane.
    pub(crate) fn constant(w: u32, h: u32, value: [f32; 3]) -> Result<Self, Error> {
        for x in value {
            Field::constant(w, h, x)?;
        }
        Ok(Self {
            dims: [w, h],
            data: vec![value],
        })
    }
    /// Finite values that a kernel has checked.
    pub(crate) fn finished(dims: [u32; 2], data: Vec<[f32; 3]>) -> Self {
        Self { dims, data }
    }
    /// Every texel, or one value for all of them.
    pub(crate) fn stored(&self) -> &[[f32; 3]] {
        &self.data
    }
    pub fn dimensions(&self) -> [u32; 2] {
        self.dims
    }
    pub fn pixels(&self) -> Pixels<'_, [f32; 3]> {
        let [w, h] = self.dims;
        Pixels::new(&self.data, w as usize * h as usize)
    }
    /// Every texel, expanding a uniform field first.
    pub(crate) fn pixels_mut(&mut self) -> &mut [[f32; 3]] {
        if let Some(value) = self.pixels().uniform() {
            self.data.resize(self.pixels().len(), value);
        }
        &mut self.data
    }
    /// Periodic bilinear lookup, matching `Field::sample` texel centers.
    pub fn sample(&self, u: f64, v: f64) -> Result<[f32; 3], Error> {
        if !u.is_finite() || !v.is_finite() {
            return Err(Error::NonFinite);
        }
        let axis = |uv: f64, n: u32| {
            let p = crate::turn(uv) * f64::from(n) - 0.5;
            let i = p.floor() as i64;
            let wrap = |k: i64| crate::wrap(k, i64::from(n)) as u32;
            (wrap(i), wrap(i + 1), p - p.floor())
        };
        let [w, h] = self.dims;
        let (x0, x1, tx) = axis(u, w);
        let (y0, y1, ty) = axis(v, h);
        let pixels = self.pixels();
        let at = |x: u32, y: u32| pixels[y as usize * w as usize + x as usize];
        Ok(std::array::from_fn(|j| {
            let row = |y| f64::from(at(x0, y)[j]) * (1. - tx) + f64::from(at(x1, y)[j]) * tx;
            (row(y0) * (1. - ty) + row(y1) * ty) as f32
        }))
    }
    pub(crate) fn sample_with(&self, u: f64, v: f64, filter: Filter) -> Result<[f32; 3], Error> {
        match filter {
            Filter::Bilinear => self.sample(u, v),
            Filter::Nearest => Ok(self.pixels()[nearest(self.dims, u, v)?]),
            Filter::Bicubic => {
                let pixels = self.pixels();
                bicubic(self.dims, u, v, |i| pixels[i])
            }
        }
    }
    pub(crate) fn generate(
        w: u32,
        h: u32,
        mut at: impl FnMut(usize) -> [f32; 3],
    ) -> Result<Self, Error> {
        let n = Self::texels(w, h)?;
        let mut pixels = Vec::new();
        pixels
            .try_reserve_exact(n)
            .map_err(|_| Error::InvalidExtent)?;
        for i in 0..n {
            let p = at(i);
            if !p.into_iter().all(f32::is_finite) {
                return Err(Error::NonFinite);
            }
            pixels.push(p)
        }
        Ok(Self {
            dims: [w, h],
            data: pixels,
        })
    }
}
impl RgbField {
    /// `generate` for arithmetic on the same texel of each input.
    pub(crate) fn pointwise<const M: usize, const N: usize>(
        w: u32,
        h: u32,
        colors: [Pixels<[f32; 3]>; M],
        grays: [Pixels<f32>; N],
        at: impl Fn([[f32; 3]; M], [f32; N]) -> [f32; 3] + Sync,
    ) -> Result<Self, Error> {
        let n = Self::texels(w, h)?;
        let finite = |p: &[f32; 3]| p.iter().all(|x| x.is_finite());
        Ok(Self {
            dims: [w, h],
            data: pointwise(n, colors, grays, finite, at)?,
        })
    }
    /// Finished texels, checked like generated ones.
    pub(crate) fn collected(w: u32, h: u32, data: Vec<[f32; 3]>) -> Result<Self, Error> {
        if Self::texels(w, h)? != data.len() {
            return Err(Error::WrongLength);
        }
        if !data.as_flattened().iter().all(|x| x.is_finite()) {
            return Err(Error::NonFinite);
        }
        Ok(Self { dims: [w, h], data })
    }
    fn texels(w: u32, h: u32) -> Result<usize, Error> {
        (w as usize)
            .checked_mul(h as usize)
            .filter(|n| *n > 0)
            .ok_or(Error::InvalidExtent)
    }
    /// `generate` for expensive pure kernels, spread over worker threads.
    pub(crate) fn parallel(
        w: u32,
        h: u32,
        at: impl Fn(usize) -> [f32; 3] + Sync,
    ) -> Result<Self, Error> {
        Self::scan(w, h, || (), |(), i| at(i))
    }
    /// Like `parallel`, with a memory for what neighbors share.
    pub(crate) fn scan<S>(
        w: u32,
        h: u32,
        memory: impl Fn() -> S + Sync,
        at: impl Fn(&mut S, usize) -> [f32; 3] + Sync,
    ) -> Result<Self, Error> {
        let n = Self::texels(w, h)?;
        let finite = |p: &[f32; 3]| p.iter().all(|x| x.is_finite());
        Ok(Self {
            dims: [w, h],
            data: crate::parallel::pixels_with(n, finite, memory, at)?,
        })
    }
}
pub(crate) mod normals;

impl Node {
    pub(crate) fn kind(&self, k: impl Fn(&str) -> Kind) -> Result<Kind, Error> {
        use Kind::*;
        match self {
            Self::PatternProcessor { input, .. } if k(input) == Gray => Ok(Layout),
            Self::PixelProcessor { input, .. } if k(input) == Gray => Ok(Gray),
            Self::PixelProcessor { .. } | Self::PatternProcessor { .. } => {
                Err(Error::InvalidParameter("processor expects gray input"))
            }
            Self::Path { .. } | Self::DrawnPath { .. } => Ok(Path),
            Self::FillPath { path } if k(path) == Path => Ok(Gray),
            Self::FillPath { .. } => Err(Error::InvalidParameter("fill expects a path")),
            Self::Drawn { output, .. } => Ok(match output {
                crate::DrawingOutput::Color => Color,
                _ => Gray,
            }),
            Self::Picture { plan, .. } => Ok(match plan.output {
                crate::PictureOutput::Color => Color,
                _ => Gray,
            }),
            Self::CurveMap { path, pattern, .. } => match (k(path), k(pattern)) {
                (Path, kind @ (Gray | Color)) => Ok(kind),
                _ => Err(Error::InvalidParameter(
                    "curve_map expects a path and a gray or color pattern",
                )),
            },
            Self::Stroke { path, .. } if k(path) == Path => Ok(Gray),
            Self::CurveLayout { path, .. } if k(path) == Path => Ok(Layout),
            Self::Stroke { .. } | Self::CurveLayout { .. } => Err(Error::InvalidParameter(
                "stroke and curve_layout expect a path input",
            )),
            Self::GridLayout { .. } if self.inputs().all(|i| k(i) == Gray) => Ok(Layout),
            Self::GridLayout { .. } => Err(Error::InvalidParameter(
                "grid_layout expects gray density, size and rotation maps",
            )),
            Self::RingLayout { .. } => Ok(Layout),
            Self::AdjustLayout {
                layout, map, slope, ..
            } if k(layout) == Layout
                && [map, slope].into_iter().flatten().all(|m| k(m) == Gray) =>
            {
                Ok(Layout)
            }
            Self::AdjustLayout { .. } => Err(Error::InvalidParameter(
                "expected a layout from grid_layout, scatter_layout, ring_layout or curve_layout, and gray maps",
            )),
            Self::ReadStamps { layout, pieces, .. }
                if k(layout) == Layout && k(pieces) == Region =>
            {
                Ok(Gray)
            }
            Self::ReadStamps { .. } => Err(Error::InvalidParameter(
                "stamp_value expects a layout and its pieces from stamp_regions or stamp_tops",
            )),
            Self::ScatterLayout { density, .. }
                if density.as_ref().is_none_or(|d| k(d) == Gray) =>
            {
                Ok(Layout)
            }
            Self::PackedLayout {
                density, size_map, ..
            } if [density, size_map]
                .into_iter()
                .flatten()
                .all(|m| k(m) == Gray) =>
            {
                Ok(Layout)
            }
            Self::PackedLayout { .. } => Err(Error::InvalidParameter(
                "packed_layout takes gray maps for density and size",
            )),
            Self::Splatter {
                layout,
                background,
                patterns,
                ..
            } if k(layout) == Layout
                && matches!(k(background), Gray | Color)
                && crate::constraints::SPLATTER_VARIANTS.contains(patterns.len() as f64)
                && patterns.iter().all(|(p, m)| {
                    k(p) == k(background) && m.as_ref().is_none_or(|m| k(m) == Gray)
                }) =>
            {
                Ok(k(background))
            }
            Self::StampRegions { layout, masks, .. }
                if k(layout) == Layout
                    && crate::constraints::SPLATTER_VARIANTS.contains(masks.len() as f64)
                    && masks.iter().flatten().all(|m| k(m) == Gray) =>
            {
                Ok(Region)
            }
            Self::StampTops {
                layout, patterns, ..
            } if k(layout) == Layout
                && crate::constraints::SPLATTER_VARIANTS.contains(patterns.len() as f64)
                && patterns
                    .iter()
                    .all(|(p, m)| k(p) == Gray && m.as_ref().is_none_or(|m| k(m) == Gray)) =>
            {
                Ok(Region)
            }
            Self::StampTops { .. } => Err(Error::InvalidParameter(
                "stamp_tops expects a layout and 1..16 gray patterns with gray masks",
            )),
            Self::StampRegions { .. } => Err(Error::InvalidParameter(
                "stamp_regions expects a layout and 1..16 gray masks",
            )),
            Self::ScatterLayout { .. } | Self::Splatter { .. } => Err(Error::InvalidParameter(
                "expected layout, matching Gray or Color background and 1..16 patterns; masks and density must be Gray",
            )),
            Self::NearestSource { mask, source }
                if k(mask) == Gray && matches!(k(source), Gray | Color) =>
            {
                Ok(k(source))
            }
            Self::NearestSource { .. } => Err(Error::InvalidParameter(
                "nearest_source expects a gray mask and gray or color source",
            )),
            Self::FloodFill { input, .. } | Self::IdRegions { input } if k(input) == Gray => {
                Ok(Region)
            }
            Self::RegionArea { input }
            | Self::RegionGradient { input, .. }
            | Self::RegionValue { input, .. }
                if k(input) == Region =>
            {
                Ok(Gray)
            }
            Self::RegionTilt {
                input, map, slope, ..
            } if k(input) == Region && [map, slope].into_iter().flatten().all(|m| k(m) == Gray) => {
                Ok(Gray)
            }
            Self::RegionColor { input, color, .. }
                if k(input) == Region && color.as_ref().is_none_or(|c| k(c) == Color) =>
            {
                Ok(Color)
            }
            Self::RegionColor { .. } => Err(Error::InvalidParameter(
                "expected a region and a color to start from",
            )),
            Self::RegionLaid {
                input,
                patterns,
                maps,
                ..
            } if k(input) == Region
                && crate::constraints::SPLATTER_VARIANTS.contains(patterns.len() as f64)
                && matches!(k(&patterns[0]), Gray | Color)
                && patterns.iter().all(|p| k(p) == k(&patterns[0]))
                && maps.iter().flatten().all(|m| k(m) == Gray) =>
            {
                Ok(k(&patterns[0]))
            }
            Self::RegionLaid { .. } => Err(Error::InvalidParameter(
                "region_map expects a region, 1..16 patterns that are all gray or all color, and gray maps",
            )),
            Self::RegionArea { .. }
            | Self::RegionGradient { .. }
            | Self::RegionValue { .. }
            | Self::RegionTilt { .. } => Err(Error::InvalidParameter(
                "expected a region from flood_fill, stamp_regions or stamp_tops, and gray maps",
            )),
            Self::RegionStat {
                input,
                source,
                mode: crate::RegionStatistic::Mean | crate::RegionStatistic::Middle,
            }
            | Self::RegionMap {
                input,
                pattern: source,
                ..
            } if k(input) == Region && k(source) == Color => Ok(Color),
            Self::RegionStat { input, source, .. }
            | Self::RegionMap {
                input,
                pattern: source,
                ..
            } if k(input) == Region && k(source) == Gray => Ok(Gray),
            Self::RegionStat { .. } | Self::RegionMap { .. } => Err(Error::InvalidParameter(
                "expected a region and a gray field; region_stat also takes a color for mean and middle",
            )),
            Self::RegionRandom { input, .. } if k(input) == Region => Ok(Gray),
            Self::RegionRandom { .. } => Err(Error::InvalidParameter(
                "region_random expects a region from flood_fill; declare graph inputs that carry one as region",
            )),
            Self::Copy(a) => Ok(k(a)),
            Self::Precision { input, .. } if crate::precision::applies(k(input)) => Ok(k(input)),
            Self::Precision { .. } => Err(Error::InvalidParameter(
                "bits is for gray, color and normal results; set it on the step that draws this one",
            )),
            Self::Bitmap(bitmap) => Ok(bitmap.kind()),
            Self::Input(kind) | Self::Socket(_, kind) => Ok(*kind),
            Self::Rgb(_) => Ok(Color),
            Self::GradientMap {
                low: a,
                high: b,
                input: mask,
            }
            | Self::Blend { a, b, mask }
                if k(a) == Color && k(b) == Color && k(mask) == Gray =>
            {
                Ok(Color)
            }
            Self::Solid {
                shape,
                outline,
                relief,
                ..
            } => {
                let kind = outline.as_deref().map(&k);
                let fits = match shape {
                    crate::SolidShape::Stone { .. } | crate::SolidShape::Rod { .. } => {
                        kind.is_none()
                    }
                    crate::SolidShape::Sheet { .. } => kind == Some(Gray),
                    crate::SolidShape::Turned | crate::SolidShape::Cut { .. } => kind == Some(Path),
                };
                if fits && relief.as_deref().map(&k).is_none_or(|r| r == Gray) {
                    Ok(Solid)
                } else {
                    Err(Error::InvalidParameter(
                        "solid_sheet takes a gray outline and relief, solid_turned and solid_cut a path",
                    ))
                }
            }
            Self::SolidJoin { a, b, .. } if k(a) == Solid && k(b) == Solid => Ok(Solid),
            Self::SolidJoin { .. } => Err(Error::InvalidParameter("solid_join takes two solids")),
            Self::Pile {
                layout,
                onto,
                solids,
                ..
            } if k(layout) == Layout
                && matches!(k(onto), Gray | Pile)
                && crate::constraints::SPLATTER_VARIANTS.contains(solids.len() as f64)
                && solids.iter().all(|s| k(s) == Solid) =>
            {
                Ok(Pile)
            }
            Self::Pile { .. } => Err(Error::InvalidParameter(
                "pile takes a layout, a gray ground or an earlier pile, and 1..=16 solids",
            )),
            Self::Fibers {
                onto,
                density,
                flow,
                long,
                ..
            } if matches!(k(onto), Gray | Pile)
                && [density, flow, long]
                    .into_iter()
                    .flatten()
                    .all(|m| k(m) == Gray) =>
            {
                Ok(Pile)
            }
            Self::Fibers { .. } => Err(Error::InvalidParameter(
                "fibers takes a gray ground or an earlier pile, and gray maps",
            )),
            Self::ColorMask { input, pick, .. } if k(input) == Color && k(pick) == Color => {
                Ok(Gray)
            }
            Self::ColorMask { .. } => {
                Err(Error::InvalidParameter("color_mask compares two colors"))
            }
            Self::Model(_) => Ok(Model),
            Self::ModelRead { model, input, read } => match k(model) {
                Model => read.kind(input.as_deref().map(&k)),
                _ => Err(Error::InvalidParameter(
                    "expected a model, as from model(\"crate.glb\")",
                )),
            },
            Self::PileMap { pile, .. } if k(pile) == Pile => Ok(Gray),
            Self::PilePieces(pile) if k(pile) == Pile => Ok(Region),
            Self::PilePaint {
                pile,
                back,
                pictures,
            } if k(pile) == Pile
                && matches!(k(back), Gray | Color)
                && pictures.iter().all(|p| k(p) == k(back)) =>
            {
                Ok(k(back))
            }
            Self::PileMap { .. } | Self::PilePieces(_) | Self::PilePaint { .. } => {
                Err(Error::InvalidParameter(
                    "expected a pile, and pictures that are all gray or all color",
                ))
            }
            Self::Runoff { input, source, .. }
                if k(input) == Gray && source.as_ref().is_none_or(|s| k(s) == Gray) =>
            {
                Ok(Color)
            }
            Self::Runoff { .. } => Err(Error::InvalidParameter(
                "runoff takes a gray height and a gray source",
            )),
            Self::ColorAdjust { input, by }
                if k(input) == Color && by.iter().flatten().all(|g| k(g) == Gray) =>
            {
                Ok(Color)
            }
            Self::MatchColor { input, to, amount }
                if matches!(k(input), Gray | Color)
                    && k(to) == Color
                    && amount.as_ref().is_none_or(|m| k(m) == Gray) =>
            {
                Ok(Color)
            }
            Self::ColorAdjust { .. } => Err(Error::InvalidParameter(
                "color_adjust changes a color by numbers or gray maps",
            )),
            Self::MatchColor { .. } => Err(Error::InvalidParameter(
                "match_color takes a gray or color input, the color picture to follow and a gray amount",
            )),
            Self::Channel { input, .. } if k(input) == Color => Ok(Gray),
            Self::Channel { .. } => Err(Error::InvalidParameter("channel expects color input")),
            Self::RgbChannels { .. } if self.inputs().all(|s| k(s) == Gray) => Ok(Color),
            Self::RgbChannels { .. } => Err(Error::InvalidParameter(
                "rgb_channels expects three gray fields",
            )),
            Self::NormalEncode { input, .. } if k(input) == Normal => Ok(Color),
            Self::NormalDecode { input, .. } if k(input) == Color => Ok(Normal),
            Self::NormalCombine { base, detail } if k(base) == Normal && k(detail) == Normal => {
                Ok(Normal)
            }
            Self::NormalEncode { .. } => {
                Err(Error::InvalidParameter("normal_encode expects a normal"))
            }
            Self::NormalDecode { .. } => {
                Err(Error::InvalidParameter("normal_decode expects linear RGB"))
            }
            Self::NormalCombine { .. } => Err(Error::InvalidParameter(
                "normal_combine expects two normals",
            )),
            Self::AspectNormal { input, .. }
            | Self::SobelNormal { input, .. }
            | Self::Normal { input, .. }
                if k(input) == Gray =>
            {
                Ok(Normal)
            }
            Self::AspectNormal { .. }
            | Self::GradientMap { .. }
            | Self::SobelNormal { .. }
            | Self::Normal { .. } => Err(Error::InvalidParameter(
                "expected scalar input and RGB gradient endpoints",
            )),
            Self::Grayscale { input } if k(input) == Color => Ok(Gray),
            Self::Grayscale { .. } => {
                Err(Error::InvalidParameter("grayscale expects a color input"))
            }
            Self::GradientStops { input, stops }
                if k(input) == Gray
                    && stops.len() >= 2
                    && stops.iter().all(|(_, color)| k(color) == Color) =>
            {
                Ok(Color)
            }
            Self::GradientStops { .. } => Err(Error::InvalidParameter(
                "gradient_stops expects gray input and color stop fields",
            )),
            Self::Quantize { input, .. } if k(input) == Color => Ok(Color),
            Self::Unary { .. }
            | Self::Binary { .. }
            | Self::Smoothstep { .. }
            | Self::SmoothstepBy { .. }
            | Self::Remap { .. }
            | Self::Quantize { .. }
            | Self::AutoLevels { .. }
            | Self::Equalize { .. }
            | Self::HistogramRange { .. }
            | Self::HistogramCompress { .. }
            | Self::HistogramBand { .. }
            | Self::HistogramSelect { .. }
            | Self::Curve { .. }
                if self.inputs().all(|x| k(x) == Gray) =>
            {
                Ok(Gray)
            }
            Self::Unary { .. }
            | Self::Binary { .. }
            | Self::Smoothstep { .. }
            | Self::SmoothstepBy { .. }
            | Self::Remap { .. }
            | Self::Quantize { .. }
            | Self::AutoLevels { .. }
            | Self::Equalize { .. }
            | Self::HistogramRange { .. }
            | Self::HistogramCompress { .. }
            | Self::HistogramBand { .. }
            | Self::HistogramSelect { .. }
            | Self::Curve { .. } => Err(Error::InvalidParameter(
                "math and adjustment inputs must be gray",
            )),
            Self::Sample { input, x, y, .. }
                if matches!(k(input), Gray | Color) && k(x) == Gray && k(y) == Gray =>
            {
                Ok(k(input))
            }
            Self::Sample { .. } => Err(Error::InvalidParameter(
                "sample expects gray or color and two gray coordinates",
            )),
            Self::Transform2D { input, .. }
            | Self::Translate { input, .. }
            | Self::Rotate { input, .. }
            | Self::Scale { input, .. }
            | Self::Mirror { input, .. }
            | Self::Symmetry { input, .. }
            | Self::Skew { input, .. }
            | Self::Polar { input, .. }
            | Self::Cartesian { input, .. }
            | Self::Tile { input, .. }
            | Self::Crop { input, .. }
                if matches!(k(input), Gray | Color) =>
            {
                Ok(k(input))
            }
            Self::Transform2D { .. }
            | Self::Translate { .. }
            | Self::Rotate { .. }
            | Self::Scale { .. }
            | Self::Mirror { .. }
            | Self::Symmetry { .. }
            | Self::Skew { .. }
            | Self::Polar { .. }
            | Self::Cartesian { .. }
            | Self::Tile { .. }
            | Self::Crop { .. } => Err(Error::InvalidParameter(
                "transformation expects a gray or color input",
            )),
            Self::NormalMix { a, b, mask }
                if k(a) == Normal && k(b) == Normal && k(mask) == Gray =>
            {
                Ok(Normal)
            }
            Self::NormalMix { .. } => Err(Error::InvalidParameter(
                "normal_mix expects two normals and a gray mask",
            )),
            Self::BlendMode { a, b, mask, .. }
                if k(a) == k(b) && matches!(k(a), Gray | Color) && k(mask) == Gray =>
            {
                Ok(k(a))
            }
            Self::BlendMode { .. } => Err(Error::InvalidParameter(
                "blend_mode expects matching gray or color inputs and a gray mask",
            )),
            Self::Smear { input, map, .. }
                if matches!(k(input), Gray | Color)
                    && map.as_ref().is_none_or(|m| k(m) == Gray) =>
            {
                Ok(k(input))
            }
            Self::DirectionalBlur {
                input,
                extrema: None,
                ..
            } if k(input) == Color => Ok(Color),
            Self::Smear { .. } | Self::DirectionalBlur { .. }
                if k(self.inputs().next().unwrap()) != Gray =>
            {
                Err(Error::InvalidParameter(
                    "directional_blur expects a gray or color input and a gray map; min and max need a gray one",
                ))
            }
            Self::Smear { .. } => Err(Error::InvalidParameter(
                "directional_blur expects a gray map",
            )),
            Self::Extend {
                input,
                map,
                mask,
                plan,
            } if matches!(k(input), Gray | Color)
                && [map, mask].into_iter().flatten().all(|m| k(m) == Gray) =>
            {
                Ok(if plan.distance { Gray } else { k(input) })
            }
            Self::Extend { .. } => Err(Error::InvalidParameter(
                "extend expects a gray or color input, and gray maps",
            )),
            Self::Constant(_)
            | Self::Gradient
            | Self::Vertical
            | Self::Noise(_)
            | Self::GradientNoise { .. }
            | Self::Fractal { .. }
            | Self::Voronoi { .. }
            | Self::Fbm { .. }
            | Self::Wave { .. }
            | Self::Cells { .. }
            | Self::Circle { .. }
            | Self::Shape(_)
            | Self::Cube(_)
            | Self::RoundedBox { .. } => Ok(Gray),
            Self::Blend { .. }
            | Self::HeightMask { .. }
            | Self::SmoothExtremum { .. }
            | Self::Random { .. }
            | Self::Invert(_)
            | Self::Subtract(..)
            | Self::Add(..)
            | Self::Multiply(..)
            | Self::Clamp { .. }
            | Self::Levels { .. }
            | Self::AspectRelief { .. }
            | Self::Ao { .. }
            | Self::Curvature { .. }
            | Self::Convexity { .. }
            | Self::Occlusion { .. }
            | Self::Streak { .. }
            | Self::Distance { .. }
            | Self::LineDistance { .. }
            | Self::KnitLoops { .. }
            | Self::Bevel { .. }
            | Self::AdvancedBevel { .. }
            | Self::EdgeDetect { .. }
            | Self::AxialEdges { .. }
            | Self::HistogramScan { .. }
            | Self::SlopeWarp { .. }
            | Self::SlopeExtrema { .. }
            | Self::SlopeBlur { .. }
            | Self::Blur { .. }
            | Self::DirectionalBlur { .. }
            | Self::Warp { .. }
            | Self::FlowWarp { .. }
            | Self::DirectionalWarp { .. }
                if self.inputs().all(|x| k(x) == Gray) =>
            {
                Ok(Gray)
            }
            Self::FloodFill { .. }
            | Self::IdRegions { .. }
            | Self::Blend { .. }
            | Self::HeightMask { .. }
            | Self::SmoothExtremum { .. }
            | Self::Random { .. }
            | Self::Invert(_)
            | Self::Subtract(..)
            | Self::Add(..)
            | Self::Multiply(..)
            | Self::Clamp { .. }
            | Self::Levels { .. }
            | Self::AspectRelief { .. }
            | Self::Ao { .. }
            | Self::Curvature { .. }
            | Self::Convexity { .. }
            | Self::Occlusion { .. }
            | Self::Streak { .. }
            | Self::Distance { .. }
            | Self::LineDistance { .. }
            | Self::KnitLoops { .. }
            | Self::Bevel { .. }
            | Self::AdvancedBevel { .. }
            | Self::EdgeDetect { .. }
            | Self::AxialEdges { .. }
            | Self::HistogramScan { .. }
            | Self::SlopeWarp { .. }
            | Self::SlopeExtrema { .. }
            | Self::SlopeBlur { .. }
            | Self::Blur { .. }
            | Self::DirectionalBlur { .. }
            | Self::Warp { .. }
            | Self::FlowWarp { .. }
            | Self::DirectionalWarp { .. } => Err(Error::InvalidParameter(
                "expected scalar inputs or two colors and scalar blend mask",
            )),
        }
    }
    pub(crate) fn rgb_value(&self, w: u32, h: u32, run: &Run) -> Result<Value, Error> {
        let aspect = match self {
            Self::AspectNormal { aspect, .. } => f64::from(*aspect),
            _ => 1.,
        };
        let field = match self {
            Self::Rgb(c) => RgbField::generate(w, h, |_| *c)?,
            Self::DirectionalBlur {
                input,
                radius,
                degrees,
                samples,
                ..
            } => {
                let picture = run.color(input).unwrap();
                let plan = crate::Smear {
                    radius: *radius,
                    degrees: *degrees,
                    samples: *samples,
                    one_way: false,
                };
                let read = |u, v| picture.sample_with(u, v, self.filter());
                let out = crate::drag::smear(picture.dims, read, None, &plan)?;
                RgbField::generate(picture.dims[0], picture.dims[1], |i| out[i])?
            }
            Self::AspectNormal {
                input,
                scale,
                sobel: true,
                ..
            }
            | Self::SobelNormal { input, scale } => {
                return Ok(Value::Normal(normals::sobel(
                    run.get(input).unwrap(),
                    *scale,
                    aspect,
                )?));
            }
            Self::AspectNormal {
                input,
                scale,
                sobel: false,
                ..
            }
            | Self::Normal { input, scale } => {
                let f = run.get(input).unwrap();
                let p = &f.pixels().to_slice();
                return Ok(Value::Normal(RgbField::parallel(w, h, |i| {
                    let [l, r, u, d] = neighbors(p, f.dimensions(), i, 1, 1);
                    let x = (l - r) * w as f64 * 0.5 * *scale as f64 / aspect;
                    let y = (d - u) * h as f64 * 0.5 * *scale as f64;
                    let len = (x * x + y * y + 1.).sqrt();
                    [x, y, 1.].map(|v| (v / len) as f32)
                })?));
            }
            _ => unreachable!(),
        };
        Ok(Value::Color(field))
    }
}
fn neighbors(p: &[f32], dims: [u32; 2], i: usize, dx: usize, dy: usize) -> [f64; 4] {
    let [w, h] = dims.map(|x| x as usize);
    let (x, y) = (i % w, i / w);
    [
        i - x + (x + w - dx) % w,
        i - x + (x + dx) % w,
        ((y + h - dy) % h) * w + x,
        ((y + dy) % h) * w + x,
    ]
    .map(|j| p[j] as f64)
}
pub(crate) fn relief(f: &Field, scale: f32, aspect: f32, ao: bool) -> Result<Field, Error> {
    let [w, h] = f.dimensions();
    let p = &f.pixels().to_slice();
    let s = scale as f64;
    // Horizontal texels per physical tile height. Don't count a wrapped
    // obstacle in the opposite direction on a very narrow tile.
    let density_x = f64::from(w) / f64::from(aspect);
    let steps = [128, 64, 32, 16].map(|div| {
        let dx = (density_x / f64::from(div)) as u32;
        (
            dx.clamp(1, (w / 2).max(1)) as usize,
            (h / div).max(1) as usize,
        )
    });
    Field::parallel(w, h, |i| {
        let c = p[i] as f64;
        if !ao {
            let [l, r, u, d] = neighbors(p, [w, h], i, 1, 1);
            return (0.5
                + s * ((2. * c - l - r) * density_x.m_powi(2)
                    + (2. * c - u - d) * (h as f64).m_powi(2)))
            .clamp(0., 1.) as f32;
        }
        let mut slopes = [0_f64; 4];
        for (dx, dy) in steps {
            for (j, z) in neighbors(p, [w, h], i, dx, dy).into_iter().enumerate() {
                let rate = if j < 2 {
                    density_x / dx as f64
                } else {
                    h as f64 / dy as f64
                };
                slopes[j] = slopes[j].max((z - c) * rate * s)
            }
        }
        (1. - slopes
            .into_iter()
            .map(|x| x / (1. + x * x).sqrt())
            .sum::<f64>()
            / 4.) as f32
    })
}
pub fn linear_to_srgb(x: f32) -> f32 {
    if x <= 0.0031308 {
        12.92 * x
    } else {
        1.055 * x.m_powf(1. / 2.4) - 0.055
    }
}
pub(crate) fn srgb_byte(x: u8) -> f32 {
    srgb_to_linear(f32::from(x) / 255.)
}
pub fn srgb_to_linear(x: f32) -> f32 {
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).m_powf(2.4)
    }
}
/// Linear preview of a plane, lit from the upper left. Reflections are those of a floor seen
/// at an angle, the same for every texel, so that the picture of a tile still repeats.
pub fn shade(base: [f32; 3], n: [f32; 3], ao: f32, roughness: f32, metallic: f32) -> [f32; 3] {
    let light = studio::Light::Front.into();
    shade_glass(base, n, ao, [roughness, metallic], More::default(), light)
}
/// What only some materials have at a texel.
#[derive(Default)]
pub(crate) struct More {
    pub grain: Option<studio::Grain>,
    pub glass: Option<studio::Glass>,
    pub layers: Option<Layers>,
    /// Normal of a film in the surface.
    pub film: [f32; 3],
    /// Share of the matte light that comes through the body, and its color.
    pub passed: Option<(f32, [f32; 3])>,
}
/// The same with a share of the diffuse light replaced by what lies behind.
pub(crate) fn shade_glass(
    base: [f32; 3],
    n: [f32; 3],
    ao: f32,
    [roughness, metallic]: [f32; 2],
    more: More,
    light: studio::Lighting,
) -> [f32; 3] {
    let dot = |v: [f32; 3]| (v[0] * n[0] + v[1] * n[1] + v[2] * n[2]).clamp(0., 1.);
    let More {
        grain,
        glass,
        layers,
        film,
        passed,
    } = more;
    const WINDOW: [f32; 3] = [-0.6, 0.48, 0.64];
    let nl = dot(WINDOW);
    let upright = n;
    let r = roughness.clamp(0., 1.);
    let m = metallic.clamp(0., 1.);
    let a = ao.clamp(0., 1.);
    let base = base.map(|x| x.clamp(0., 1.));
    let along = grain.map(|g| studio::lay(g.along(n, [1., 0., 0.], [0., 1., 0.])));
    let [n, eye] = [n, studio::ABOVE].map(studio::lay);
    let straight = glass.map_or(0.04, |g| studio::mirror(g.ior));
    let mirrored = match (grain, along) {
        (Some(g), Some(along)) => studio::brushed(
            n,
            eye,
            (along, g.strength),
            base,
            [r, m],
            straight,
            light.light,
        ),
        _ => studio::reflection(n, eye, base, r, m, straight, light.light),
    };
    let clear = glass.map_or(0., |g| g.clear);
    let [all, key, _] = light.light.matte([0.23, 1.18, 0.]);
    let seen = layers.map(|l| {
        let spot = Spot {
            smooth: studio::lay([0., 0., 1.]),
            eye,
            normal: upright,
            view: [0., 0., 1.],
            film: studio::lay(film),
            rough: r,
        };
        let lamps = [(WINDOW, [key; 3]), (WINDOW, [0.; 3])];
        l.seen(&spot, all, lamps, light.light)
    });
    let rear = passed.zip(light.light.rear());
    std::array::from_fn(|i| {
        let body = base[i] * (1. - m);
        let through = glass.map_or(0., |g| clear * body * g.behind[i]);
        let mut matte = body * (1. - clear) * (all + key * nl);
        let mut through = through;
        if let Some(((share, color), rear)) = rear {
            matte *= 1. - share;
            through += share * color[i] * (1. - m) * (1. - clear) * rear[i];
        }
        let front = matte + mirrored[i];
        let Some(seen) = &seen else {
            return light.expose(light.light.front() * a * front + through);
        };
        let front = a * front * seen.under[i] + seen.coat[i] + a * seen.fiber[i];
        light.expose(light.light.front() * front + through * seen.under[i])
    })
}
