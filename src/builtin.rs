//! Native operations: signature, documentation, example and constructor in one entry.
use crate::catalog::{ArgInfo, ArgKind, NodeInfo, Op, Parsed};
use crate::constraints::{
    AT_MOST_ONE, BLUR_SIGMA, CELL_PERIODS, DEGREES, FBM_OCTAVES, NONNEGATIVE, POSITIVE,
    SCATTER_COUNT, SLOPE_RADIUS, SLOPE_SAMPLES, SLOPE_WARP_AMOUNT, UNIT_INTERVAL,
};
use crate::{BevelProfile, BevelSide, Extremum, Node, Noise};

macro_rules! builtins {
    (@kind "integer") => { ArgKind::Integer };
    (@kind "number") => { ArgKind::Number };
    (@kind [$($choice:tt)*]) => { ArgKind::Integer };
    (@kind $field:literal) => { ArgKind::Field };
    (@accepts [$first:ident $(| $rest:ident)*]) => {
        concat!(stringify!($first) $(, "|", stringify!($rest))*)
    };
    (@accepts $kind:literal) => { $kind };
    (@choices [$($choice:ident)|*]) => { &[$(stringify!($choice)),*] };
    (@choices $kind:literal) => { &[] };
    (@default) => { None };
    (@default $value:literal) => { Some($value) };
    (@range) => { None };
    (@range ($range:expr)) => { Some($range) };
    (@args $($arg:ident : $kind:tt $(= $default:literal)? $(@ $range:tt)?),*) => {
        &[$(ArgInfo {
            name: stringify!($arg),
            kind: builtins!(@kind $kind),
            accepts: builtins!(@accepts $kind),
            choices: builtins!(@choices $kind),
            default: builtins!(@default $($default)?),
            range: builtins!(@range $($range)?),
        }),*]
    };
    // Arguments after a semicolon repeat as a group, at least once.
    ($($name:ident ($($arg:ident : $kind:tt $(= $default:literal)? $(@ $range:tt)?),*
        $(; $($rep:ident : $rep_kind:tt $(= $rep_default:literal)? $(@ $rep_range:tt)?),+)?) -> $out:literal,
        $category:literal, $summary:literal, $example:literal => |$a:pat_param| $build:expr; )*) => {
        pub(crate) static OPS: &[Op] = &[$(Op {
            info: NodeInfo {
                name: stringify!($name),
                category: $category,
                summary: $summary,
                output: $out,
                args: builtins!(@args $($arg : $kind $(= $default)? $(@ $range)?),*),
                repeat: builtins!(@args $($($rep : $rep_kind $(= $rep_default)? $(@ $rep_range)?),+)?),
                min_repeat: 0 $(+ { let _ = [$(stringify!($rep)),+]; 1 })?,
            },
            example: $example,
            build: |$a| Ok($build),
        }),*];
    }
}

builtins! {
    gradient() -> "gray", "pattern", "Horizontal UV ramp", ""
        => |_| Node::Gradient;
    noise(seed:"integer",x:"integer"@(POSITIVE),y:"integer"="x"@(POSITIVE)) -> "gray", "noise", "Periodic value noise; x,y cycles per tile", "47,6"
        => |a| Node::Noise(Noise::new(a.integer(0)?, a.pair(1)?).map_err(|e| e.to_string())?);
    fbm(seed:"integer",x:"integer"@(POSITIVE),y:"integer"@(POSITIVE),octaves:"integer"@(FBM_OCTAVES)) -> "gray", "noise", "Layered noise; x,y base cycles per tile", "47,6,6,4"
        => |a| Node::Fbm {
            seed: a.integer(0)?,
            periods: a.pair(1)?,
            octaves: a.u8(3)?,
        };
    cells(seed:"integer",x:"integer"@(CELL_PERIODS),y:"integer"@(CELL_PERIODS),jitter:"number"@(UNIT_INTERVAL)) -> "gray", "noise", "Voronoi edge distance in lattice units; cells per axis, jitter 0..1", "47,7,5,.7"
        => |a| Node::Cells {
            seed: a.integer(0)?,
            periods: a.pair(1)?,
            jitter: a.number(3)?,
        };
    circle(x:"number",y:"number",radius:"number"@(POSITIVE)) -> "gray", "shape", "Signed UV distance to disc; negative inside", ".5,.5,.3"
        => |a| Node::Circle {
            center: [a.number(0)?, a.number(1)?],
            radius: a.number(2)?,
        };
    rounded_box(x:"number",y:"number",width:"number"@(POSITIVE),height:"number"@(POSITIVE),radius:"number"@(NONNEGATIVE)) -> "gray", "shape", "Signed UV distance to rounded rectangle; full dimensions", ".5,.5,.7,.4,.1"
        => |a| Node::RoundedBox {
            center: [a.number(0)?, a.number(1)?],
            size: [a.number(2)?, a.number(3)?],
            radius: a.number(4)?,
        };
    add(a:"gray",b:"gray") -> "gray", "math", "Sum (+)", "gradient(),.1"
        => |a| Node::Add(a.field(0)?, a.field(1)?);
    subtract(a:"gray",b:"gray") -> "gray", "math", "Difference (-)", "1,gradient()"
        => |a| Node::Subtract(a.field(0)?, a.field(1)?);
    multiply(a:"gray",b:"gray") -> "gray", "math", "Product (*)", "gradient(),.5"
        => |a| Node::Multiply(a.field(0)?, a.field(1)?);
    invert(input:"gray") -> "gray", "adjust", "One minus input", "gradient()"
        => |a| Node::Invert(a.field(0)?);
    clamp(input:"gray",min:"number",max:"number") -> "gray", "adjust", "Limit to interval", "gradient(),.2,.8"
        => |a| Node::Clamp {
            input: a.field(0)?,
            min: a.number(1)?,
            max: a.number(2)?,
        };
    levels(input:"gray",black:"number",white:"number",gamma:"number"@(POSITIVE)) -> "gray", "adjust", "Normalize, clamp and apply inverse gamma", "gradient(),.1,.9,1"
        => |a| Node::Levels {
            input: a.field(0)?,
            black: a.number(1)?,
            white: a.number(2)?,
            gamma: a.number(3)?,
        };
    histogram_scan(input:"gray",position:"number",width:"number"@(NONNEGATIVE)) -> "gray", "adjust", "Centered ramp; zero width thresholds", "gradient(),.5,.1"
        => |a| Node::HistogramScan {
            input: a.field(0)?,
            position: a.number(1)?,
            width: a.number(2)?,
        };
    edge_detect(input:"gray") -> "gray", "filter", "Maximum axial neighbor difference", "noise(7,4)"
        => |a| Node::EdgeDetect { input: a.field(0)? };
    blur(input:"gray",sigma:"number"@(BLUR_SIGMA)) -> "gray", "filter", "Wrapped Gaussian; sigma in UV per axis", "noise(1,8),.02"
        => |a| Node::Blur {
            input: a.field(0)?,
            sigma: a.number(1)?,
        };
    slope_blur(input:"gray",guide:"gray",radius:"number"@(SLOPE_RADIUS),samples:"integer"@(SLOPE_SAMPLES),mode:[blur|min|max]="blur") -> "gray", "filter", "Center + 1–32 uphill taps; radius 0..0.25 of shorter side", "gradient(),noise(7,4),mode=min,samples=4,radius=.02"
        => |a| {
            let (input, guide) = (a.field(0)?, a.field(1)?);
            let (radius, samples) = (a.number(2)?, a.u8(3)?);
            let mode = match a.integer(4)? {
                0 => return Ok(Node::SlopeBlur { input, guide, radius, samples }),
                1 => Extremum::Min,
                _ => Extremum::Max,
            };
            Node::SlopeExtrema { input, guide, radius, samples, mode }
        };
    slope_warp(input:"gray",guide:"gray",amount:"number"@(SLOPE_WARP_AMOUNT)) -> "gray", "warp", "Sample uphill (+) or downhill (-); amount ±0.25 of shorter side", "gradient(),noise(7,4),.05"
        => |a| Node::SlopeWarp {
            input: a.field(0)?,
            guide: a.field(1)?,
            amount: a.number(2)?,
        };
    nearest_source(mask:"gray",source:"gray|color") -> "gray|color", "distance", "Copy nearest wrapped foreground (> .5); empty gives zero, ties favor down then right", "mask=noise(7,4),source=gradient()"
        => |a| Node::NearestSource {
            mask: a.field(0)?,
            source: a.field(1)?,
        };
    distance(input:"gray",cap:"number"@(POSITIVE)) -> "gray", "distance", "Distance to foreground (> .5); cap and result in fractions of shorter side", "gradient(),.2"
        => |a| Node::Distance {
            input: a.field(0)?,
            cap: a.number(1)?,
        };
    bevel(input:"gray",radius:"number"@(POSITIVE),side:[inward|outward]="inward",profile:[linear|round|smooth|concave|convex]="smooth",smoothing:"number"="0"@(UNIT_INTERVAL),width_map:"gray"="1") -> "gray", "distance", "Radius > 0 in shorter-side units; smoothing and width map 0..1", "noise(7,4),.06,side=outward,profile=round"
        => |a| {
            use {BevelProfile::*, BevelSide::*};
            let input = a.field(0)?;
            let radius = a.number(1)?;
            let side = [Inward, Outward][a.integer(2)? as usize];
            let profile = [Linear, Round, Smooth, Concave, Convex][a.integer(3)? as usize];
            let smoothing = a.number(4)?;
            let width_map = a.optional_field(5);
            if side == Inward && profile == Smooth && smoothing == 0. && width_map.is_none() {
                Node::Bevel { input, radius }
            } else {
                Node::AdvancedBevel {
                    input,
                    radius,
                    side,
                    profile,
                    smoothing,
                    width_map,
                }
            }
        };
    flood_fill(input:"gray") -> "region", "region", "Label connected foreground (> .5); gray inputs read a random preview shade per region", "noise(7,4)"
        => |a| Node::FloodFill { input: a.field(0)? };
    region_random(input:"region",seed:"integer") -> "gray", "region", "Random shade per flood_fill region, keyed by its center so it survives resolution changes", "flood_fill(noise(7,4)),12"
        => |a| Node::RegionRandom {
            input: a.field(0)?,
            seed: a.integer(1)?,
        };
    warp(input:"gray",x:"gray",y:"gray",amount:"number") -> "gray", "warp", "Displace by signed fields times UV amount", "gradient(),noise(1,4),0,.2"
        => |a| Node::Warp {
            input: a.field(0)?,
            x: a.field(1)?,
            y: a.field(2)?,
            amount: a.number(3)?,
        };
    directional_warp(input:"gray",map:"gray",amount:"number",degrees:"number") -> "gray", "warp", "UV displacement clockwise from right in degrees", "gradient(),noise(7,5),.1,30"
        => |a| Node::DirectionalWarp {
            input: a.field(0)?,
            map: a.field(1)?,
            amount: a.number(2)?,
            degrees: a.number(3)?,
        };
    rgb(r:"number",g:"number",b:"number") -> "color", "color", "Constant linear RGB", ".2,.4,.6"
        => |a| Node::Rgb([a.number(0)?, a.number(1)?, a.number(2)?]);
    gradient_map(input:"gray",low:"color",high:"color") -> "color", "color", "Interpolate linear colors by clamped input", "gradient(),rgb(0,0,0),rgb(1,.5,0)"
        => |a| Node::GradientMap {
            input: a.field(0)?,
            low: a.field(1)?,
            high: a.field(2)?,
        };
    blend(a:"gray|color",b:"gray|color",mask:"gray") -> "gray|color", "color", "Mix matching fields by clamped mask", "0,1,gradient()"
        => |a| Node::Blend {
            a: a.field(0)?,
            b: a.field(1)?,
            mask: a.field(2)?,
        };
    normal(input:"gray",scale:"number"@(NONNEGATIVE)) -> "normal", "pbr", "Tangent normal (+Y up); scale in tile widths per height unit", "noise(7,4),.02"
        => |a| Node::Normal {
            input: a.field(0)?,
            scale: a.number(1)?,
        };
    ao(input:"gray",scale:"number"@(NONNEGATIVE)) -> "gray", "pbr", "Ambient visibility; scale in tile widths per height unit", "noise(7,4),.02"
        => |a| Node::Ao {
            input: a.field(0)?,
            scale: a.number(1)?,
        };
    curvature(input:"gray",scale:"number"@(NONNEGATIVE)) -> "gray", "pbr", "Highlight ridges using scaled UV Laplacian", "noise(7,4),.001"
        => |a| Node::Curvature {
            input: a.field(0)?,
            scale: a.number(1)?,
        };
    scatter_layout(seed:"integer",count:"integer"@(SCATTER_COUNT),min:"number"@(POSITIVE),max:"number"@(AT_MOST_ONE),degrees:"number"@(DEGREES),density:"gray"="1") -> "layout", "scatter", "Random stamps; UV sides, clockwise degrees, density probability", "7,20,.05,.2,360"
        => |a| Node::ScatterLayout {
            seed: a.integer(0)?,
            count: a.u32(1)?,
            min: a.number(2)?,
            max: a.number(3)?,
            degrees: a.number(4)?,
            density: a.optional_field(5),
        };
    splatter(layout:"layout",background:"gray|color"; pattern:"gray|color",mask:"gray"="1") -> "gray|color", "scatter", "Stamp 1..16 matching variants; for multiple variants repeat pattern,mask with every mask required", "scatter_layout(7,20,.05,.2,360),0,1"
        => |a| Node::Splatter {
            layout: a.field(0)?, background: a.field(1)?,
            patterns: a.repeat.iter().map(|p| Ok((p.field(0)?, p.optional_field(1)))).collect::<Parsed<_>>()?,
        };
}
