//! Native operations: signature, documentation, example and constructor in one entry.
use crate::asset::Asset;
use crate::catalog::{ArgInfo, ArgKind, Args, NodeInfo, Op, Parsed};
use crate::constraints::{
    AT_MOST_ONE, BLUR_SIGMA, BYTE, CELL_PERIODS, CLUMP_SIZE, CUBE_TILT, DEGREES, DROP_SIZE,
    EDGE_WIDTH, EXTEND_LENGTH, FBM_OCTAVES, FIBER_COUNT, FIBER_LENGTH, FIBER_TWIST, FIBER_WIDTH,
    FLOW_STEPS, GRID_COUNT, HALF_TURN, KNIT_BOW, KNIT_GAUGE, KNIT_REACH, KNIT_YARN, LINE_RADIUS,
    LINE_SAMPLES, NONNEGATIVE, PACKED_GAP, PILE_SAMPLES, POSITIVE, RAYS, RELIEF_RADIUS, REPEATS,
    RESAMPLE_CODES, RING_COUNT, ROD_SHOOTS, ROD_WIDTH, RUN_LENGTH, SCATTER_COUNT, SETTLE,
    SHAPE_HOLLOW, SHAPE_INNER, SHAPE_SIDES, SHAPE_SIZE, SIGNED_DEGREES, SLOPE_RADIUS,
    SLOPE_SAMPLES, SLOPE_WARP_AMOUNT, SOLID_FACES, SOLID_SHIFT, SPLATTER_RESAMPLE_CODES,
    STAMP_RESAMPLE_CODES, STAMP_SHIFT, STAMP_SIZE, STREAK_LENGTH, TEXEL_SAMPLES, TEXT_LEADING,
    TEXT_SPACING, TWIST, UNIT_INTERVAL, UV_MAPS, VARIANT_COUNT, WAVE_CYCLES,
};
use crate::vector::{
    layout::{self, Align},
    svg::{self, Fit},
};
use crate::{
    BevelProfile, BevelSide, Drawing, DrawingOutput, Extremum, FractalStyle, KnitOutput, Laying,
    LayoutChange, Loops, Model, ModelAxes, ModelBend, ModelColor, ModelIds, ModelNumber, ModelRead,
    ModelRelief, Node, Noise, PictureFit, PictureOutput, PictureUse, PilePlan, PileShow, Placement,
    Sets, SolidShape, StampBlend, StampFilter, StampOrder, StampTest, StampValue, VoronoiOutput,
};
use std::sync::Arc;

macro_rules! builtins {
    (@kind "integer") => { ArgKind::Integer };
    (@kind "number") => { ArgKind::Number };
    (@kind "text") => { ArgKind::Text };
    (@kind "font") => { ArgKind::File };
    (@kind "svg") => { ArgKind::File };
    (@kind "png") => { ArgKind::File };
    (@kind "glb") => { ArgKind::File };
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
    // Arguments after a semicolon repeat as a group, at least once. Those after a slash
    // are settings given by name only.
    ($($name:ident ($($arg:ident : $kind:tt $(= $default:literal)? $(@ $range:tt)?),*
        $(; $($rep:ident : $rep_kind:tt $(= $rep_default:literal)? $(@ $rep_range:tt)?),+)?
        $(/ $($opt:ident : $opt_kind:tt = $opt_default:literal $(@ $opt_range:tt)?),+)?) -> $out:literal,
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
                options: builtins!(@args $($($opt : $opt_kind = $opt_default $(@ $opt_range)?),+)?),
            },
            example: $example,
            build: |$a| Ok($build),
        }),*];
    }
}

fn stamp_filter(a: &Args) -> Parsed<StampFilter> {
    use StampFilter::*;
    let filters = [Bilinear, Nearest, Bicubic, Area, Fine];
    let filter = filters.get(a.option(0)? as usize);
    filter
        .copied()
        .ok_or_else(|| "resample must be 0..=4".into())
}
/// The filter of an operation that takes it by name only, as its first setting.
fn resample(a: &Args) -> Parsed<u8> {
    u8::try_from(a.option(0)?).map_err(|_| "resample must be 0..=2".into())
}
/// Where a drawing or picture goes: `x, y, degrees` from argument `at` on, and the settings
/// `across, down, shift, aspect`.
fn placement(a: &Args, size: f32, at: usize, width: f32) -> Parsed<Placement> {
    let count = |i| u32::try_from(a.option(i)?).map_err(|_| "too many copies".to_owned());
    Ok(Placement {
        size,
        width,
        center: [a.number(at)?, a.number(at + 1)?],
        degrees: a.number(at + 2)?,
        aspect: a.option_number(3)?,
        copies: [count(0)?, count(1)?],
        shift: a.option_number(2)?,
    })
}
fn read_model(a: &Args, read: ModelRead) -> Parsed<Node> {
    Ok(Node::ModelRead {
        model: a.field(0)?,
        input: None,
        read,
    })
}
fn drawing(a: &Args, fit: usize) -> Parsed<Arc<Drawing>> {
    let fit = [Fit::Page, Fit::Drawing][a.integer(fit)? as usize];
    match a.file(0)? {
        Asset::Drawing(text) => Ok(Arc::new(svg::parse(text, fit)?)),
        _ => Err("expected an SVG file".into()),
    }
}

builtins! {
 pixel_processor(input:"gray",seed:"integer";op:[add|mul|u|v|wave|random|tap_x|tap_y],value:"number" / resample:[bilinear|nearest|bicubic]="bilinear"@(RESAMPLE_CODES)) -> "gray","processor","At texel centers run 1..32 scalar steps on gray; wrapped additive taps in UV, wave in cycles","gradient(),7,random,.1,wave,3"
 => |a| Node::PixelProcessor{input:a.field(0)?, seed:a.integer(1)?,program:crate::processor::parse(a)?,resample:resample(a)?};
 pattern_processor(input:"gray",columns:"integer"@(GRID_COUNT),rows:"integer"@(GRID_COUNT),seed:"integer";op:[add|mul|u|v|wave|random|tap_x|tap_y],value:"number") -> "layout","processor","Run 1..32 scalar steps at grid centers; clamp side to 0..1 cells, skip zero, row-major","0,8,5,7,random,.8,add,.2"
 => |a| Node::PatternProcessor{input:a.field(0)?, counts:a.pair(1)?,seed:a.integer(3)?,program:crate::processor::parse(a)?};
   bits(input:"gray|color|normal",to:"integer"/data:[off|on]="off") -> "gray|color|normal","precision","Round to what an 8- or 16-bit file holds and cut to 0..1; 32 leaves everything as it is. The same as bits= on a call, for expressions. Colors round as sRGB, or as they are with data=on","noise(7,5),8"
 => |a| Node::Precision{input:a.field(0)?,depth:crate::Depth::new(a.integer(1)?).ok_or("bits is 8, 16 or 32")?,data:a.option(0)?==1};
    u() -> "gray","pattern","Horizontal texel-center UV coordinate",""
 => |_| Node::Gradient;
 v() -> "gray","pattern","Vertical texel-center UV coordinate",""
 => |_| Node::Vertical;
 random(x:"gray",y:"gray",seed:"integer") -> "gray","pattern","Hash floored signed 32-bit coordinates to [0,1); wrap indices first","u()*8,v()*6,47"
 => |a| Node::Random{x:a.field(0)?,y:a.field(1)?,seed:a.integer(2)?};
 gradient_noise(seed:"integer",x:"integer"@(POSITIVE),y:"integer"@(POSITIVE),octaves:"integer"="1"@(FBM_OCTAVES)) -> "gray","noise","Periodic gradient noise with alternating lattice orientations; base cycles per tile","47,6,6,4"
 => |a| Node::GradientNoise{seed:a.integer(0)?,periods:a.pair(1)?,octaves:a.u8(3)?};
 srgb(r:"integer"@(BYTE),g:"integer"@(BYTE),b:"integer"@(BYTE)) -> "color","color","Constant sRGB bytes (0..255) converted to linear RGB","180,105,75"
 => |a| Node::Rgb([a.u8(0)?,a.u8(1)?,a.u8(2)?].map(crate::srgb_byte));
    gradient() -> "gray", "pattern", "Horizontal UV ramp", ""
        => |_| Node::Gradient;
    wave(x:"integer"@(WAVE_CYCLES),y:"integer"@(WAVE_CYCLES),phase:"number"="0") -> "gray", "pattern", "Periodic cosine gradient; x,y cycles per tile, phase in turns; starts black", "3,2,phase=.125"
        => |a| Node::Wave { cycles: a.pair(0)?, phase: a.number(2)? };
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
    fractal(seed:"integer",x:"integer"@(POSITIVE),y:"integer"="x"@(POSITIVE),octaves:"integer"="8"@(FBM_OCTAVES),roughness:"number"=".5"@(UNIT_INTERVAL),style:[smooth|billow|ridged]="smooth") -> "gray", "noise", "Natural layered noise without square or axis-aligned patches; prefer it over noise and fbm. x,y base cycles per tile; higher roughness keeps more fine detail", "47,6,octaves=7,style=ridged"
        => |a| Node::Fractal {
            seed: a.integer(0)?,
            periods: a.pair(1)?,
            octaves: a.u8(3)?,
            roughness: a.number(4)?,
            style: [FractalStyle::Smooth, FractalStyle::Billow, FractalStyle::Ridged][a.integer(5)? as usize],
        };
    voronoi(seed:"integer",x:"integer"@(CELL_PERIODS),y:"integer"="x"@(CELL_PERIODS),jitter:"number"="1"@(UNIT_INTERVAL),output:[near|second|gap|smooth|shade|facet|border|id|x|y]="near") -> "gray", "noise", "Random cells: distance to the nearest or second point or to the border in cell units, one shade per cell, or tilted facets. id is the whole number of each cell, the same at every size, and x and y the place beside its point in cell units; id_regions(id) makes the cells regions without gaps", "47,7,5,output=shade"
        => |a| {
            use VoronoiOutput::*;
            Node::Voronoi {
                seed: a.integer(0)?,
                periods: a.pair(1)?,
                jitter: a.number(3)?,
                output: [Near, Second, Gap, Smooth, Shade, Facet, Border, Id, X, Y][a.integer(4)? as usize],
            }
        };
    shape(kind:[disc|square|capsule|polygon|star|cross|crescent|drop],size:"number"=".9"@(SHAPE_SIZE),top:[flat|slope|dome|parabola|bell|wedge]="flat",width:"number"="1"@(SHAPE_SIZE),height:"number"="1"@(SHAPE_SIZE),degrees:"number"="0"@(SIGNED_DEGREES),sides:"integer"="0"@(SHAPE_SIDES),inner:"number"=".5"@(SHAPE_INNER),hollow:"number"="0"@(SHAPE_HOLLOW),soft:"number"="0"@(UNIT_INTERVAL),x:"number"=".5",y:"number"=".5",output:[relief|mask]="relief") -> "gray", "shape", "White shape on black with a clean edge, ready as a stamp, and with relief: top=dome makes a disc a ball or hemisphere, slope a cone, and a square a pyramid; parabola, bell (gaussian) and wedge (a ramp from left to right) work on every outline. sides counts the corners of a polygon (6) or star (5), inner is the waist of a star, the arms of a cross or the thickness of a capsule or crescent, hollow cuts out the middle and leaves a ring or frame, whose top then runs over its rim, soft fades the edge inwards. size, width and height are shares of the tile", "star,.8,slope,sides=6"
        => |a| {
            use crate::{Outline::*, Top::*};
            Node::Shape(crate::Shape {
                outline: [Disc, Square, Capsule, Polygon, Star, Cross, Crescent, Drop][a.integer(0)? as usize],
                size: a.number(1)?,
                top: [Flat, Slope, Dome, Parabola, Bell, Wedge][a.integer(2)? as usize],
                stretch: [a.number(3)?, a.number(4)?], degrees: a.number(5)?, sides: a.u32(6)?,
                inner: a.number(7)?, hollow: a.number(8)?, soft: a.number(9)?,
                center: [a.number(10)?, a.number(11)?], mask: a.integer(12)? == 1,
            })
        };
    cube(degrees:"number"="45"@(SIGNED_DEGREES),tilt:"number"="35"@(CUBE_TILT),size:"number"="1"@(SHAPE_SIZE),bevel:"number"="0"@(UNIT_INTERVAL),top:"number"="1",left:"number"=".35",right:"number"=".65",top_ramp:"number"="0",left_ramp:"number"="0",right_ramp:"number"="0",roll:"number"="0"@(SIGNED_DEGREES),x:"number"=".5",y:"number"=".5",output:[shade|mask|face|u|v|height]="shade") -> "gray", "shape", "Cube in three dimensions, drawn on black: turned by degrees, seen from tilt degrees above, 0 from the side and 90 from the top. Each face has its shade at the upper edge and a ramp added towards the lower one; bevel rounds the edges. size is the width of the ball around it, so no turn leaves it. output=mask is its outline, face is 1/3 on top, 2/3 left and 1 right, u and v run from 0 to 1 over each face to place patterns, height is how far it comes forward", "45,35,bevel=.15,left_ramp=-.2"
        => |a| {
            use crate::CubeOutput::*;
            Node::Cube(crate::Cube {
                degrees: a.number(0)?, tilt: a.number(1)?, size: a.number(2)?, bevel: a.number(3)?,
                shades: [a.number(4)?, a.number(5)?, a.number(6)?], ramps: [a.number(7)?, a.number(8)?, a.number(9)?],
                roll: a.number(10)?, center: [a.number(11)?, a.number(12)?],
                output: [Shade, Mask, Face, U, V, Height][a.integer(13)? as usize],
            })
        };
    text(words:"text",size:"number"=".2"@(SHAPE_SIZE),font:"font"="bold",align:[center|left|right]="center",x:"number"=".5",y:"number"=".5",degrees:"number"="0"@(SIGNED_DEGREES),spacing:"number"="0"@(TEXT_SPACING),leading:"number"="1"@(TEXT_LEADING),width:"number"=".9"@(NONNEGATIVE) / across:"integer"="1"@(REPEATS),down:"integer"="1"@(REPEATS),shift:"number"="0"@(UNIT_INTERVAL),aspect:"number"="1"@(POSITIVE),output:[mask|id]="mask") -> "gray", "drawing", "Words in any font, white on black with clean edges, ready as a mask or stamp. font is bold (Latin and Arabic), stencil (Latin) or any .ttf copied next to the graph, such as \"naskh.ttf\"; Arabic is joined and runs right to left. A variable font has its standard weight, so copy a bold file for bold. size is the height of a capital letter in tile heights; words that would be wider than width, a share of the tile, shrink to fit, and width=0 lets them run on around the tile. x and y are the middle of the block, or its left or right edge with align; \\n starts a new line, spacing opens the letters and leading the lines, both relative to their size. across and down repeat the words over the tile, shift moves every second row like brickwork, aspect is the width of the tile over its height. output=id gives every letter a gray of its own", "\"A1\",.4,stencil"
        => |a| {
            let Asset::Font(font) = a.file(2)? else {
                return Err("expected a font".into());
            };
            let align = [Align::Center, Align::Left, Align::Right][a.integer(3)? as usize];
            let (spacing, leading) = (f64::from(a.number(7)?), f64::from(a.number(8)?));
            let ranges = [(TEXT_SPACING, spacing), (TEXT_LEADING, leading)];
            if ranges.iter().any(|(range, x)| !range.contains(*x)) {
                return Err("text: spacing -.5..=4, leading .2..=8".into());
            }
            let drawing = layout::text(a.text(0)?, font, align, spacing, leading)?;
            let place = placement(a, a.number(1)?, 4, a.number(9)?)?;
            Node::Drawn {
                drawing: Arc::new(drawing), place,
                output: [DrawingOutput::Mask, DrawingOutput::Id][a.option(4)? as usize],
            }
        };
    svg(file:"svg",size:"number"=".9"@(SHAPE_SIZE),x:"number"=".5",y:"number"=".5",degrees:"number"="0"@(SIGNED_DEGREES),fit:[page|drawing]="page",output:[mask|paint|id]="mask" / across:"integer"="1"@(REPEATS),down:"integer"="1"@(REPEATS),shift:"number"="0"@(UNIT_INTERVAL),aspect:"number"="1"@(POSITIVE)) -> "gray|color", "drawing", "Shapes of an SVG file next to the graph, or of markup written in place, sharp at every size. size is the longer side of its page in tile heights, or of the shapes themselves with fit=drawing. output=mask is white wherever something is painted, whatever its color; paint is its colors, to blend over a material with that mask; id gives every shape a gray of its own. Fills, strokes, dashes, groups, transforms and style sheets are read; text, filters and links to other files are left out with a warning. The rest is as in text", "\"<svg viewBox='0 0 4 2'><path d='M0 2 2 0 4 2z' fill='gold'/><circle cx='2' cy='1.4' r='.4'/></svg>\",.8"
        => |a| Node::Drawn {
            drawing: drawing(a, 5)?, place: placement(a, a.number(1)?, 2, 0.)?,
            output: [DrawingOutput::Mask, DrawingOutput::Color, DrawingOutput::Id][a.integer(6)? as usize],
        };
    image(file:"png"="board",size:"number"="1"@(SHAPE_SIZE),x:"number"=".5",y:"number"=".5",degrees:"number"="0"@(SIGNED_DEGREES),fit:[whole|stretch]="whole",output:[paint|value|alpha]="paint" / across:"integer"="1"@(REPEATS),down:"integer"="1"@(REPEATS),shift:"number"="0"@(UNIT_INTERVAL),aspect:"number"="1"@(POSITIVE),values:[auto|srgb|linear]="auto",resample:[area|nearest]="area") -> "gray|color", "drawing", "PNG or JPEG picture next to the graph, put on the tile like a sticker. size is its longer side in tile heights, and fit=stretch bends it to the shape of the tile, so 1 fills it. output=paint is its colors, to blend over a material with output=alpha, its opacity; value is its brightness on black, as stored, for heights and masks. Copies that touch on all sides, such as size=.25,across=4,down=4, go on into each other without a joint. values=auto reads color as sRGB and value as plain numbers; resample=nearest keeps texels as blocks. Without a file it shows a test board", "board,.8,output=alpha"
        => |a| {
            let Asset::Picture(picture) = a.file(0)? else {
                return Err("expected a PNG or JPEG file".into());
            };
            let output = [PictureOutput::Color, PictureOutput::Value, PictureOutput::Alpha][a.integer(6)? as usize];
            Node::Picture {
                picture: picture.clone(), place: placement(a, a.number(1)?, 2, 0.)?,
                plan: PictureUse {
                    fit: [PictureFit::Whole, PictureFit::Stretch][a.integer(5)? as usize],
                    output,
                    srgb: match a.option(4)? { 0 => output == PictureOutput::Color, n => n == 1 },
                    nearest: a.option(5)? == 1,
                },
            }
        };
    svg_path(file:"svg",index:"integer"="1"@(POSITIVE),size:"number"=".9"@(SHAPE_SIZE),x:"number"=".5",y:"number"=".5",degrees:"number"="0"@(SIGNED_DEGREES),fit:[page|drawing]="page",aspect:"number"="1"@(POSITIVE)) -> "path", "path", "One curve of an SVG file, for stroke, curve_layout and curve_map: index counts them from 1 in the order of the file. Placed as in svg, so both lie on each other", "\"<svg viewBox='0 0 4 2'><path d='M0 2C1-2 3 4 4 0'/></svg>\""
        => |a| {
            let drawing = drawing(a, 6)?;
            let index = a.u32(1)?;
            if index as usize > drawing.lines().len() {
                return Err(format!("index {index}: the drawing has {} curves", drawing.lines().len()));
            }
            Node::DrawnPath {
                drawing, index,
                place: Placement {
                    size: a.number(2)?, width: 0., center: [a.number(3)?, a.number(4)?],
                    degrees: a.number(5)?, aspect: a.number(7)?, copies: [1; 2], shift: 0.,
                },
            }
        };
    bezier(data:"text") -> "path", "path", "Curve with handles, written like the d of an SVG path in tile coordinates: M x y starts, C takes two handles and a point, S one handle and a point, Q, T, A, L, H and V work too, lowercase is relative, Z closes it", "\"M.1 .7C.2 .2 .4 .2 .5 .5S.8 .8 .9 .3\""
        => |a| Node::DrawnPath {
            drawing: Arc::new(Drawing::curve(a.text(0)?)?), index: 1,
            place: Placement { size: 1., width: 0., center: [0.; 2], degrees: 0., aspect: 1., copies: [1; 2], shift: 0. },
        };
    fill(path:"path") -> "gray", "path", "White inside a path, black outside, with a clean edge; an open path is closed by a straight line. A path may cross the border of the tile and goes on at the other side", "path(1,1,.2,.3,.8,.2,.7,.8,.3,.7)"
        => |a| Node::FillPath { path: a.field(0)? };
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
    edge_detect(input:"gray",width:"integer"="1"@(EDGE_WIDTH),tolerance:"number"="0"@(NONNEGATIVE)) -> "gray", "filter", "Maximum axial difference within 1–32 texels; discard values at or below tolerance", "noise(7,4),width=2,tolerance=.05"
        => |a| {
            let (input,width,tolerance) = (a.field(0)?,a.u8(1)?,a.number(2)?);
            if width == 1 && tolerance == 0. {
                return Ok(Node::EdgeDetect { input });
            }
            Node::AxialEdges { input,width,tolerance }
        };
    convexity(input:"gray",radius:"number"@(RELIEF_RADIUS),scale:"number"@(NONNEGATIVE),aspect:"number"="1"@(POSITIVE)) -> "gray", "pbr", "Worn edges above .5 and hollows below it, about radius wide and free of fine grain; radius in tile heights, scale and aspect as in normal", "noise(7,4),.02,.1"
        => |a| Node::Convexity {
            input: a.field(0)?,
            radius: a.number(1)?,
            scale: a.number(2)?,
            aspect: a.number(3)?,
        };
    runoff(input:"gray",scale:"number"@(NONNEGATIVE),seed:"integer"="1",count:"integer"="1500"@(SCATTER_COUNT),length:"number"="0.5"@(RUN_LENGTH),drop:"number"="0.006"@(DROP_SIZE),fall:"number"="1"@(UNIT_INTERVAL),degrees:"number"="90"@(SIGNED_DEGREES),join:"number"="0.5"@(UNIT_INTERVAL),source:"gray"="1",aspect:"number"="1"@(POSITIVE)) -> "color", "filter", "Drops that run over a height field and go around what sticks out: red is where water ran, green where it stood on ledges and in hollows, blue where it dried and left its dirt. fall=1 is a wall, 0 a level floor, between them a slope; degrees is the way down. length is how far a drop gets, drop its size, below which relief does not steer it, join how much drops follow each other into streams, source where the drops start, more of them where it is brighter. scale and aspect as in normal. WaterPaths gives the three as masks", "noise(7,4),.1,count=60"
        => |a| Node::Runoff {
            input: a.field(0)?, source: a.optional_field(9),
            plan: crate::Runoff {
                scale: a.number(1)?, seed: a.integer(2)?, count: a.u32(3)?, length: a.number(4)?, drop: a.number(5)?,
                fall: a.number(6)?, degrees: a.number(7)?, join: a.number(8)?, aspect: a.number(10)?,
            },
        };
    occlusion(input:"gray",radius:"number"@(RELIEF_RADIUS),scale:"number"@(NONNEGATIVE),aspect:"number"="1"@(POSITIVE)) -> "gray", "pbr", "Soft ambient occlusion from sixteen directions within radius; white is open. Prefer it over ao; radius in tile heights, scale and aspect as in normal", "noise(7,4),.1,.1"
        => |a| Node::Occlusion {
            input: a.field(0)?,
            radius: a.number(1)?,
            scale: a.number(2)?,
            aspect: a.number(3)?,
        };
    streak(input:"gray",length:"number"@(STREAK_LENGTH),degrees:"number"="90"@(DEGREES)) -> "gray", "filter", "Drag bright marks one way; degrees are clockwise from right, so 90 is down. White fades to black over length, in fractions of the shorter side, and a .5 mark over half of it. The marks stay: multiply by 1-mask for the run alone", "noise(7,9)-.4,.3"
        => |a| Node::Streak {
            input: a.field(0)?,
            length: a.number(1)?,
            degrees: a.number(2)?,
        };
    blur(input:"gray",sigma:"number"@(BLUR_SIGMA)) -> "gray", "filter", "Wrapped Gaussian; sigma in UV per axis", "noise(1,8),.02"
        => |a| Node::Blur {
            input: a.field(0)?,
            sigma: a.number(1)?,
        };
    slope_blur(input:"gray",guide:"gray",radius:"number"@(SLOPE_RADIUS),samples:"integer"@(SLOPE_SAMPLES),mode:[blur|min|max]="blur" / resample:[bilinear|nearest|bicubic]="bilinear"@(RESAMPLE_CODES)) -> "gray", "filter", "Center + 1–32 uphill taps; radius 0..0.25 of shorter side", "gradient(),noise(7,4),mode=min,samples=4,radius=.02"
        => |a| {
            let (input, guide) = (a.field(0)?, a.field(1)?);
            let (radius, samples) = (a.number(2)?, a.u8(3)?);
            let mode = match a.integer(4)? {
                0 => return Ok(Node::SlopeBlur { input, guide, radius, samples, resample: resample(a)? }),
                1 => Extremum::Min,
                _ => Extremum::Max,
            };
            Node::SlopeExtrema { input, guide, radius, samples, mode, resample: resample(a)? }
        };
    slope_warp(input:"gray",guide:"gray",amount:"number"@(SLOPE_WARP_AMOUNT) / resample:[bilinear|nearest|bicubic]="bilinear"@(RESAMPLE_CODES)) -> "gray", "warp", "Sample uphill (+) or downhill (-); amount ±0.25 of shorter side", "gradient(),noise(7,4),.05"
        => |a| Node::SlopeWarp {
            input: a.field(0)?,
            guide: a.field(1)?,
            amount: a.number(2)?,
            resample: resample(a)?,
        };
    nearest_source(mask:"gray",source:"gray|color") -> "gray|color", "distance", "Copy nearest wrapped foreground (> .5); empty gives zero, ties favor down then right", "mask=noise(7,4),source=gradient()"
        => |a| Node::NearestSource {
            mask: a.field(0)?,
            source: a.field(1)?,
        };
    distance(input:"gray",cap:"number"@(POSITIVE)) -> "gray", "distance", "0 inside the mask (> .5), then the distance to it, up to cap; both in fractions of the shorter side. Use 1-mask for the distance inwards", "gradient(),.2"
        => |a| Node::Distance {
            input: a.field(0)?,
            cap: a.number(1)?,
        };
    line_distance(input:"gray",cap:"number"="0.05"@(POSITIVE)) -> "gray", "distance", "Distance to the line where a field touches or crosses 0, measured from its slope there, up to cap in fractions of the shorter side. Warped cell borders, ridges and coordinates give lines of an even width this way: 1-smoothstep(line_distance(x),.001,.003)", "warp(voronoi(7,6,output=border),noise(3,4)-.5,0,.1),.05"
        => |a| Node::LineDistance {
            input: a.field(0)?,
            cap: a.number(1)?,
        };
    knit_loops(x:"gray",y:"gray" / purl:"gray"="0",gauge:"number"=".75"@(KNIT_GAUGE),yarn:"number"=".42"@(KNIT_YARN),bow:"number"=".3"@(KNIT_BOW),reach:"number"="1.9"@(KNIT_REACH),deep:"number"=".16"@(UNIT_INTERVAL),lean:"number"=".05"@(UNIT_INTERVAL),output:[height|across|along|row|stitch]="height") -> "gray", "shape", "The yarn of a knitted fabric as it runs in loops through each other. x counts stitches and y rows downward, so u()*40 and v()*52 make 40 by 52, and warped or turned coordinates a fabric that is pulled or a cable. purl 0 shows the V of the front, 1 the ridges of the back, and a map mixes them as ribs do. Sizes are in widths of a stitch: gauge is the height of a row, yarn its width, deep how far it goes in and out; bow makes the head of a loop wider than its foot, so that the legs lean: near .3 the V is clear, below .25 it closes to a slit, reach is the height of a loop in rows, lean lifts its foot over the row below. height is 0 where no yarn lies, across runs from -1 to 1 over the yarn and along counts stitches along it, for twist and fibers; row and stitch number it, for colors", "u()*8,v()*10"
        => |a| Node::KnitLoops {
            x: a.field(0)?,
            y: a.field(1)?,
            purl: a.option_field(0),
            loops: Loops { gauge: a.option_number(1)?, yarn: a.option_number(2)?, bow: a.option_number(3)?, reach: a.option_number(4)?, deep: a.option_number(5)?, lean: a.option_number(6)? },
            output: [KnitOutput::Height, KnitOutput::Across, KnitOutput::Along, KnitOutput::Row, KnitOutput::Stitch][a.option(7)? as usize],
        };
    smooth_min(a:"gray",b:"gray",soft:"number"@(POSITIVE)) -> "gray", "math", "The smaller of two fields, with a round join where they differ by less than soft. Joins two shapes given as distances, or the edges of a relief, without a crease", "u(),v(),.2"
        => |a| Node::SmoothExtremum { a: a.field(0)?, b: a.field(1)?, soft: a.number(2)?, larger: false };
    smooth_max(a:"gray",b:"gray",soft:"number"@(POSITIVE)) -> "gray", "math", "The larger of two fields, with a round join where they differ by less than soft", "u(),v(),.2"
        => |a| Node::SmoothExtremum { a: a.field(0)?, b: a.field(1)?, soft: a.number(2)?, larger: true };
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
    flood_fill(input:"gray" / diagonal:[off|on]="off") -> "region", "region", "Label connected foreground (> .5), one region per piece, also across the edges of the tile; diagonal=on joins pieces that touch at a corner. Gray inputs read a random preview shade per region", "noise(7,4)"
        => |a| Node::FloodFill { input: a.field(0)?, diagonal: a.option(0)? == 1 };
    id_regions(id:"gray") -> "region", "region", "One region for each whole number of a field, such as the id of voronoi, Tiles, Scales or any formula. They touch without a gap, and each keeps its random values at every size, because its number names it; below -.5 is background. Parts with the same number are one region", "voronoi(7,6,output=id)"
        => |a| Node::IdRegions { input: a.field(0)? };
    region_area(input:"region") -> "gray", "region", "Component area as a fraction of the whole tile; background zero", "flood_fill(noise(7,4))"
        => |a| Node::RegionArea { input:a.field(0)? };
    region_stat(input:"region",source:"gray|color",mode:[mean|min|max|middle]="mean") -> "gray|color", "region", "One value of a picture per region: its mean, least or most there, or what it shows at the middle of the region; background zero. Colors take mean and middle", "flood_fill(noise(7,4)),gradient(),mode=max"
        => |a| Node::RegionStat {
            input:a.field(0)?, source:a.field(1)?,
            mode:match a.integer(2)? {0=>crate::RegionStatistic::Mean,1=>crate::RegionStatistic::Min,2=>crate::RegionStatistic::Max,_=>crate::RegionStatistic::Middle}
        };
    region_value(input:"region",what:[x|y|width|height|index|order]="x") -> "gray", "region", "A number of each region: x and y of its middle and the width and height of its box as shares of the tile, its index 1, 2, 3... in reading order, or that order from 0 to 1; background zero", "flood_fill(noise(7,4)),what=width"
        => |a| {
            use crate::RegionNumber::*;
            Node::RegionValue {
                input: a.field(0)?,
                what: [X, Y, Width, Height, Index, Order][a.integer(1)? as usize],
            }
        };
    region_color(input:"region",seed:"integer",color:"color"="srgb(180,105,75)",hue:"number"="1"@(UNIT_INTERVAL),saturation:"number"=".3"@(UNIT_INTERVAL),brightness:"number"=".3"@(UNIT_INTERVAL)) -> "color", "region", "Random color per region around one color, or the mean of a picture there: hue is the share of the color circle to draw from, saturation and brightness go up or down by up to that share; background black", "flood_fill(noise(7,4)),12,hue=.1"
        => |a| Node::RegionColor {
            input: a.field(0)?, color: a.optional_field(2),
            plan: crate::RegionColors { seed: a.integer(1)?, hue: a.number(3)?, saturation: a.number(4)?, brightness: a.number(5)? },
        };
    region_gradient(input:"region",degrees:"number"="0"@(DEGREES) / random:"number"="0"@(DEGREES),map:"gray"="0",map_degrees:"number"="360"@(SIGNED_DEGREES),slope:"gray"="1",fit:[box|even]="box",seed:"integer"="0") -> "gray", "region", "Ramp across each region; clockwise from right, 0 for U and 90 for V. Each region turns within a random range of degrees and by map_degrees times map; slope is a number or a map that flattens the ramp to .5 at 0. fit=box runs from 0 to 1 across every region, even rises the same per distance on all of them. Maps count by their mean on the region", "flood_fill(noise(7,4)),45"
        => |a| {
            let (input, degrees) = (a.field(0)?, a.number(1)?);
            let (map, slope) = (a.option_field(1), a.option_field(3));
            let (random, even) = (a.option_number(0)?, a.option(4)? == 1);
            if random == 0. && map.is_none() && slope.is_none() && !even {
                Node::RegionGradient { input, degrees }
            } else {
                Node::RegionTilt {
                    input, map, slope,
                    steer: crate::RegionSteer { degrees, random, map_degrees: a.option_number(2)?, even, seed: a.option(5)? },
                }
            }
        };
    region_map(input:"region"; pattern:"gray|color" / resample:[bilinear|nearest|bicubic|area]="bilinear"@(STAMP_RESAMPLE_CODES),fit:[box|cover|tile]="box",turn:"gray"="0",random_turn:"number"="0"@(DEGREES),scale:"gray"="1",random_scale:"number"="0"@(UNIT_INTERVAL),shift_x:"gray"="0",shift_y:"gray"="0",random_shift:"number"="0"@(UNIT_INTERVAL),flip:[off|x|y|both]="off",pick:"gray"="0",vary:"number"="0"@(UNIT_INTERVAL),lift:"gray"="0",seed:"integer"="0") -> "gray|color", "region", "Lay a pattern on each region: stretched to its box, covering it in its own proportions, or at the size it has on the tile. turn is in degrees, scale a factor, shift a share of the pattern, lift is added; each is a number or a map that counts by its mean on the region, so region_random works. The random settings add a range of their own; vary takes up to that share of the brightness away and flip mirrors half of them. Of several patterns each region gets a random one, or the one that the map pick says from 0 to 1. The pattern wraps; resample=area keeps shrunken patterns clean", "flood_fill(noise(7,4)),wave(2,1)"
        => |a| {
            use crate::RegionLay::*;
            let input = a.field(0)?;
            let mut patterns = a.repeat.iter().map(|p| p.field(0)).collect::<Parsed<Vec<_>>>()?;
            let plan = crate::RegionFit {
                filter: stamp_filter(a)?, fit: [Box, Cover, Tile][a.option(1)? as usize],
                random_turn: a.option_number(3)?, random_scale: a.option_number(5)?, random_shift: a.option_number(8)?,
                flip: [a.option(9)? % 2 == 1, a.option(9)? >= 2], vary: a.option_number(11)?, seed: a.option(13)?,
            };
            let maps = [2, 4, 6, 7, 10, 12].map(|i| a.option_field(i));
            let plain = crate::RegionFit { filter: StampFilter::Bilinear, seed: 0, ..plan } == crate::RegionFit::PLAIN;
            if plain && patterns.len() == 1 && maps.iter().all(Option::is_none) && plan.filter != StampFilter::Area {
                Node::RegionMap { input, pattern: patterns.remove(0), resample: resample(a)? }
            } else {
                Node::RegionLaid { input, patterns, maps: maps.into(), plan }
            }
        };
    region_random(input:"region",seed:"integer") -> "gray", "region", "Random shade per flood_fill region, keyed by its center so it survives resolution changes", "flood_fill(noise(7,4)),12"
        => |a| Node::RegionRandom {
            input: a.field(0)?,
            seed: a.integer(1)?,
        };
    warp(input:"gray",x:"gray",y:"gray",amount:"number" / resample:[bilinear|nearest|bicubic]="bilinear"@(RESAMPLE_CODES)) -> "gray", "warp", "Displace by signed fields times UV amount", "gradient(),noise(1,4),0,.2"
        => |a| Node::Warp {
            input: a.field(0)?,
            x: a.field(1)?,
            y: a.field(2)?,
            amount: a.number(3)?,
            resample: resample(a)?,
        };
    directional_blur(input:"gray|color",radius:"number"@(LINE_RADIUS),degrees:"number"@(DEGREES),samples:"integer"="8"@(LINE_SAMPLES),mode:[blur|min|max]="blur" / resample:[bilinear|nearest|bicubic]="bilinear"@(RESAMPLE_CODES),way:[both|one]="both",map:"gray"="1") -> "gray|color", "filter", "Blur both ways along a line, or with way=one only ahead, like a wipe; radius in shorter-side units, degrees clockwise from right (90 is down), samples per side plus center. map from 0 to 1 is the share of the radius at each place", "noise(7,4),.08,30,samples=6"
        => |a| {
            let (input, radius, degrees, samples) = (a.field(0)?, a.number(1)?, a.number(2)?, a.u8(3)?);
            let (one_way, map) = (a.option(1)? == 1, a.option_field(2));
            let extrema = [None, Some(Extremum::Min), Some(Extremum::Max)][a.integer(4)? as usize];
            if !one_way && map.is_none() {
                Node::DirectionalBlur { input, radius, degrees, samples, extrema, resample: resample(a)? }
            } else if extrema.is_some() {
                return Err("way=one and map need mode=blur; extend pulls a shape one way".into());
            } else {
                Node::Smear { input, map, plan: crate::Smear { radius, degrees, samples, one_way }, resample: resample(a)? }
            }
        };
    extend(input:"gray|color",length:"number"@(EXTEND_LENGTH),degrees:"number"="0"@(DEGREES),falloff:[none|linear|smooth]="none" / map:"gray"="1",mask:"gray"="1",output:[shape|distance]="shape") -> "gray|color", "filter", "Stretch what is bright one way by an exact length, at full strength or fading to nothing. length is in shorter-side units, degrees are clockwise from right, so 90 is down. Each place shows the strongest one behind it and keeps its gray or color. map is the share of the length that each part of the shape gets; outside mask the input counts as empty. output=distance gives the way travelled, from 0 on the shape to 1 at its end and beyond", "circle(.3,.5,.1)|smoothstep(-.004,.004)|invert(),.4,20,smooth"
        => |a| Node::Extend {
            input: a.field(0)?, map: a.option_field(0), mask: a.option_field(1),
            plan: crate::Extend {
                length: a.number(1)?, degrees: a.number(2)?,
                falloff: [crate::Falloff::None, crate::Falloff::Linear, crate::Falloff::Smooth][a.integer(3)? as usize],
                distance: a.option(2)? == 1,
            },
        };
    flow_warp(input:"gray",x:"gray",y:"gray",amount:"number",steps:"integer"="4"@(FLOW_STEPS) / resample:[bilinear|nearest|bicubic]="bilinear"@(RESAMPLE_CODES)) -> "gray", "warp", "Follow signed XY velocity in UV for 1–32 steps; sample input once at the end", "gradient(),noise(7,4)-.5,noise(9,4)-.5,.15,steps=6"
        => |a| Node::FlowWarp {
            input:a.field(0)?, x:a.field(1)?, y:a.field(2)?, amount:a.number(3)?, steps:a.u8(4)?, resample:resample(a)?
        };
    directional_warp(input:"gray",map:"gray",amount:"number",degrees:"number" / resample:[bilinear|nearest|bicubic]="bilinear"@(RESAMPLE_CODES)) -> "gray", "warp", "UV displacement clockwise from right in degrees", "gradient(),noise(7,5),.1,30"
        => |a| Node::DirectionalWarp {
            input: a.field(0)?,
            map: a.field(1)?,
            amount: a.number(2)?,
            degrees: a.number(3)?,
            resample: resample(a)?,
        };
    rgb(r:"number",g:"number",b:"number") -> "color", "color", "Constant linear RGB", ".2,.4,.6"
        => |a| Node::Rgb([a.number(0)?, a.number(1)?, a.number(2)?]);
    gradient_map(input:"gray",low:"color",high:"color") -> "color", "color", "Interpolate linear colors by clamped input", "gradient(),rgb(0,0,0),rgb(1,.5,0)"
        => |a| Node::GradientMap {
            input: a.field(0)?,
            low: a.field(1)?,
            high: a.field(2)?,
        };
    color_adjust(input:"color",hue:"gray"="0",saturation:"gray"="1",temperature:"gray"="0",contrast:"gray"="1",lightness:"gray"="0") -> "color", "color", "Turn, strengthen, warm or grade a finished color, each by a number or a map. hue is in degrees, saturation and contrast are factors, temperature runs from -1 (bluer) to 1 (yellower), lightness is added. Contrast keeps the mean brightness. Steps look even for every color", "gradient_map(gradient(),srgb(60,50,40),srgb(200,150,90)),hue=20,saturation=1.4"
        => |a| Node::ColorAdjust {
            input: a.field(0)?, by: [1, 2, 3, 4, 5].map(|i| a.optional_field(i)),
        };
    equalize(input:"gray") -> "gray", "adjust", "The share of the tile that is darker than each place, so every value covers the same area. gradient_stops then gives each color the share between its stops, and a mask cut at .3 covers 30%", "noise(7,4)"
        => |a| Node::Equalize { input: a.field(0)? };
    match_color(input:"gray|color",to:"color",amount:"gray"="1") -> "color", "color", "Give a field the colors of another one by order: its darkest places get the darkest colors of to, its brightest the brightest, in the same shares. to can be a material or an image() of a photo; only its colors count, not where they are", "noise(7,4),gradient_map(gradient(),srgb(60,40,30),srgb(200,150,90))"
        => |a| Node::MatchColor { input: a.field(0)?, to: a.field(1)?, amount: a.optional_field(2) };
    height_mask(a:"gray",b:"gray",mask:"gray",contrast:"number"="4"@(NONNEGATIVE)) -> "gray", "blend", "Bias coverage toward taller input; contrast in stops per height unit, endpoints preserved", "noise(7,4),noise(8,5),gradient()"
        => |a| Node::HeightMask {a:a.field(0)?,b:a.field(1)?,mask:a.field(2)?,contrast:a.number(3)?};
    normal_mix(a:"normal",b:"normal",mask:"gray") -> "normal", "blend", "Interpolate unit normals by clamped mask and renormalize; cancellation gives +Z", "normal(gradient(),.2),normal(noise(7,4),.03),gradient()"
        => |a| Node::NormalMix {a:a.field(0)?,b:a.field(1)?,mask:a.field(2)?};
    blend(a:"gray|color",b:"gray|color",mask:"gray") -> "gray|color", "color", "Mix matching fields by clamped mask", "0,1,gradient()"
        => |a| Node::Blend {
            a: a.field(0)?,
            b: a.field(1)?,
            mask: a.field(2)?,
        };
    channel(input:"color",component:[red|green|blue]) -> "gray", "color", "Extract one linear RGB component without clamping", "rgb(.1,.2,.3),green"
        => |a| Node::Channel {input:a.field(0)?,component:a.u8(1)?};
    rgb_channels(red:"gray",green:"gray",blue:"gray") -> "color", "color", "Assemble three gray fields as linear RGB", "gradient(),.25,noise(7,4)"
        => |a| Node::RgbChannels {red:a.field(0)?,green:a.field(1)?,blue:a.field(2)?};
    normal(input:"gray",scale:"number"@(NONNEGATIVE),filter:[central|sobel]="central",aspect:"number"="1"@(POSITIVE)) -> "normal", "pbr", "Tangent normal (+Y up); scale in tile heights; aspect is physical width/height", "noise(7,4),.02,filter=sobel"
        => |a| {
            let (input,scale)=(a.field(0)?,a.number(1)?);
            let aspect=a.number(3)?;
 if aspect!=1. {return Ok(Node::AspectNormal{input,scale,aspect,sobel:a.integer(2)?!=0})}
 if a.integer(2)?==0 {return Ok(Node::Normal {input,scale});}
            Node::SobelNormal {input,scale}
        };
    normal_encode(input:"normal",green:[up|down]="up") -> "color", "pbr", "Map tangent components to linear RGB in [0,1]; down reverses green", "normal(gradient(),.2),green=down"
        => |a| Node::NormalEncode {input:a.field(0)?,flip_y:a.integer(1)?!=0};
    normal_decode(input:"color",green:[up|down]="up") -> "normal", "pbr", "Decode linear RGB to a unit tangent normal; zero vector gives +Z", "rgb(.5,.5,1)"
        => |a| Node::NormalDecode {input:a.field(0)?,flip_y:a.integer(1)?!=0};
    normal_combine(base:"normal",detail:"normal") -> "normal", "pbr", "Rotate detail from flat +Z to the base tangent normal", "normal(gradient(),.2),normal(noise(7,4),.03)"
        => |a| Node::NormalCombine {base:a.field(0)?,detail:a.field(1)?};
    ao(input:"gray",scale:"number"@(NONNEGATIVE),aspect:"number"="1"@(POSITIVE)) -> "gray", "pbr", "Ambient visibility; scale in tile heights, aspect is physical width/height", "noise(7,4),.02,aspect=1.5"
        => |a| {
            let (input,scale,aspect)=(a.field(0)?,a.number(1)?,a.number(2)?);
            if aspect==1. {Node::Ao{input,scale}} else {Node::AspectRelief{input,scale,aspect,ao:true}}
        };
    curvature(input:"gray",scale:"number"@(NONNEGATIVE),aspect:"number"="1"@(POSITIVE)) -> "gray", "pbr", "Highlight ridges by physical Laplacian; aspect is physical width/height", "noise(7,4),.001,aspect=1.5"
        => |a| {
            let (input,scale,aspect)=(a.field(0)?,a.number(1)?,a.number(2)?);
            if aspect==1. {Node::Curvature{input,scale}} else {Node::AspectRelief{input,scale,aspect,ao:false}}
        };
    grid_layout(columns:"integer"@(GRID_COUNT),rows:"integer"@(GRID_COUNT),seed:"integer"="0",stagger:"number"="0"@(UNIT_INTERVAL),jitter:"number"="0"@(UNIT_INTERVAL),scale:"number"="1"@(UNIT_INTERVAL),degrees:"number"="0"@(DEGREES),density:"gray"="1",size_map:"gray"="1",rotation_map:"gray"="1") -> "layout", "scatter", "Row-major grid; stagger odd rows in cells, jitter within cells, clockwise rotation in cell space; maps sampled at centers", "6,4,stagger=.5,scale=.9"
        => |a| Node::GridLayout {
            counts:a.pair(0)?, seed:a.integer(2)?, stagger:a.number(3)?, jitter:a.number(4)?, scale:a.number(5)?, degrees:a.number(6)?,
            density:a.optional_field(7),size_map:a.optional_field(8),rotation_map:a.optional_field(9),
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
    packed_layout(seed:"integer",count:"integer"@(SCATTER_COUNT),min:"number"@(POSITIVE),max:"number"@(AT_MOST_ONE),degrees:"number"="360"@(DEGREES),gap:"number"="0"@(PACKED_GAP),density:"gray"="1",size_map:"gray"="1",small:"number"="0.5"@(UNIT_INTERVAL),tight:"number"="0.5"@(UNIT_INTERVAL)) -> "layout", "scatter", "Random stamps that do not cover each other: large ones first, small ones in the gaps, also across the border of the tile. Each counts as a disc as wide as its side. gap is the free space as a share of their size, below 0 they overlap by that much; small is the share of small ones, tight=1 seeks the closest fit, density and size_map say where stamps go and how large they get", "7,400,.03,.2"
        => |a| Node::PackedLayout {
            seed: a.integer(0)?, count: a.u32(1)?, min: a.number(2)?, max: a.number(3)?, degrees: a.number(4)?,
            gap: a.number(5)?, density: a.optional_field(6), size_map: a.optional_field(7),
            small: a.number(8)?, tight: a.number(9)?,
        };
    solid_stone(seed:"integer"="1",faces:"integer"="11"@(SOLID_FACES),soft:"number"="0.4"@(UNIT_INTERVAL),rough:"number"="0.4"@(UNIT_INTERVAL),lumps:"number"="0.4"@(UNIT_INTERVAL),long:"number"="0.5"@(UNIT_INTERVAL),flat:"number"="0.35"@(UNIT_INTERVAL)) -> "solid", "solid", "A stone for pile, a new one for every stamp: a ball cut by faces, whose edges are round with soft=1 and broken with 0. rough is the grain of the surface, lumps bend the whole, long and flat draw it out and press it. Few faces, soft=0 and much flat give chips and splinters, faces=0 a pebble", ""
        => |a| Node::Solid { seed: a.integer(0)?, outline: None, relief: None, shape: SolidShape::Stone {
            faces: a.u32(1)?, soft: a.number(2)?, rough: a.number(3)?, lumps: a.number(4)?, long: a.number(5)?, flat: a.number(6)?,
        } };
    solid_sheet(outline:"gray",relief:"gray"="0",thick:"number"="0.02"@(UNIT_INTERVAL),curl:"number"="0.3"@(UNIT_INTERVAL),cup:"number"="0.25"@(UNIT_INTERVAL),fold:"number"="0.15"@(UNIT_INTERVAL),twist:"number"="0.1"@(UNIT_INTERVAL),wave:"number"="0.3"@(UNIT_INTERVAL),seed:"integer"="1") -> "solid", "solid", "A thin bent sheet for pile, such as a leaf, a petal, a flake of paint or a scrap of paper. outline is a mask on the whole tile with the tip up, relief raises veins or creases by thick. curl bends it from tip to stem, cup from side to side, fold along the middle, twist turns the tip, wave lifts the rim; each piece bends by its own share", "shape(disc,.8)"
        => |a| Node::Solid { seed: a.integer(8)?, outline: Some(a.field(0)?), relief: a.optional_field(1), shape: SolidShape::Sheet {
            thick: a.number(2)?, curl: a.number(3)?, cup: a.number(4)?, fold: a.number(5)?, twist: a.number(6)?, wave: a.number(7)?,
        } };
    solid_rod(seed:"integer"="1",thin:"number"="0.05"@(ROD_WIDTH),bend:"number"="0.2"@(UNIT_INTERVAL),taper:"number"="0.5"@(UNIT_INTERVAL),knots:"number"="0.3"@(UNIT_INTERVAL),shoots:"integer"="2"@(ROD_SHOOTS),rough:"number"="0.2"@(UNIT_INTERVAL)) -> "solid", "solid", "A round rod for pile, from left to right: a twig, a root, a straw or a needle. thin is its width as a share of its length, taper makes the end thinner, knots swell it here and there, shoots are side branches", ""
        => |a| Node::Solid { seed: a.integer(0)?, outline: None, relief: None, shape: SolidShape::Rod {
            thin: a.number(1)?, bend: a.number(2)?, taper: a.number(3)?, knots: a.number(4)?, shoots: a.u32(5)?, rough: a.number(6)?,
        } };
    solid_turned(profile:"path") -> "solid", "solid", "Turn an open path around the upright line in the middle of the tile, for a rivet, a shank, a bead, a bowl or an acorn. The distance to x=.5 is the radius, up in the tile is up; start and end at x=.5 to close it", "path(0,1,.5,.3,.8,.4,.7,.6,.5,.6)"
        => |a| Node::Solid { seed: 0, outline: Some(a.field(0)?), relief: None, shape: SolidShape::Turned };
    solid_cut(outline:"path",thick:"number"="0.2"@(POSITIVE),bevel:"number"="0.3"@(UNIT_INTERVAL),hole:"number"="0"@(UNIT_INTERVAL)) -> "solid", "solid", "Cut a closed path out of a plate: a nut, a bolt head, a tile chip, a coin, a letter. thick is in the width of the tile, bevel the rounded share of its edges, hole the width of a round hole in the middle", "path(1,0,.1,.1,.9,.2,.5,.9),.2"
        => |a| Node::Solid { seed: 0, outline: Some(a.field(0)?), relief: None, shape: SolidShape::Cut { thick: a.number(1)?, bevel: a.number(2)?, hole: a.number(3)? } };
    solid_join(a:"solid",b:"solid",x:"number"="0"@(SOLID_SHIFT),y:"number"="0"@(SOLID_SHIFT),z:"number"="0"@(SOLID_SHIFT),size:"number"="1"@(POSITIVE),degrees:"number"="0"@(SIGNED_DEGREES)) -> "solid", "solid", "Two solids as one piece. b is scaled by size, tipped by degrees around the line from left to right and moved, z is up; a shank under a head makes a bolt", "solid_stone(),solid_rod(),z=.3"
        => |a| Node::SolidJoin { a: a.field(0)?, b: a.field(1)?, place: [a.number(2)?, a.number(3)?, a.number(4)?, a.number(5)?, a.number(6)?] };
    pile(layout:"layout",onto:"gray|pile";solid:"solid" / seed:"integer"="1",scale:"number"="0.1"@(NONNEGATIVE),tilt:"number"="15"@(HALF_TURN),sink:"number"="0.1"@(UNIT_INTERVAL),lean:"number"="0.6"@(UNIT_INTERVAL),settle:"number"="0.3"@(SETTLE),flip:"number"="0"@(UNIT_INTERVAL),steady:"number"="0.6"@(UNIT_INTERVAL),samples:"integer"="1"@(PILE_SAMPLES)) -> "pile", "solid", "Let one solid per stamp fall in the order of the layout, each turned in space until it rests on what lies below, and look at them from above. onto is a gray ground, scale tile widths high where it is 1, or an earlier pile. Several solids are drawn from at random. tilt is how many degrees pieces lean at random, 180 for any side up, lean how far they follow the slope below, sink the share of their base that goes into it, settle how far they slide into a hollow, in their own size, so that small ones roll off large ones with 4, flip the share that lies upside down, steady how surely a leaning piece finds a side to lie on instead of standing on an edge, samples=2 smooths the rims of small pieces and takes four times the memory. pile_map, pile_pieces and pile_paint read it", "packed_layout(7,60,.1,.3),0,solid_stone()"
        => |a| Node::Pile {
            layout: a.field(0)?, onto: a.field(1)?,
            solids: a.repeat.iter().map(|s| s.field(0)).collect::<Parsed<_>>()?,
            plan: PilePlan {
                seed: a.option(0)?, scale: a.option_number(1)?, tilt: a.option_number(2)?, sink: a.option_number(3)?,
                lean: a.option_number(4)?, settle: a.option_number(5)?, flip: a.option_number(6)?, steady: a.option_number(7)?, samples: a.option(8)? as u32,
            },
        };
    fibers(onto:"gray|pile",count:"integer"@(FIBER_COUNT),length:"number"@(FIBER_LENGTH),width:"number"@(FIBER_WIDTH),seed:"integer"="1",density:"gray"="1",flow:"gray"="0",long:"gray"="1" / scale:"number"="0.1"@(NONNEGATIVE),degrees:"number"="90"@(SIGNED_DEGREES),spread:"number"="0.15"@(UNIT_INTERVAL),stand:"number"="0.3"@(UNIT_INTERVAL),droop:"number"="0.5"@(UNIT_INTERVAL),curl:"number"="0.3"@(UNIT_INTERVAL),kink:"number"="0.1"@(UNIT_INTERVAL),clump:"number"="0.3"@(UNIT_INTERVAL),bundle:"number"="0"@(UNIT_INTERVAL),clumps:"number"="0.05"@(CLUMP_SIZE),even:"number"="0"@(UNIT_INTERVAL),twist:"number"="0"@(FIBER_TWIST),vary:"number"="0.4"@(UNIT_INTERVAL),taper:"number"="0.6"@(UNIT_INTERVAL),depth:"number"="0"@(UNIT_INTERVAL),stiff:"number"="0"@(UNIT_INTERVAL),samples:"integer"="2"@(PILE_SAMPLES)) -> "pile", "solid", "Many thin strands on a gray ground, scale tile widths high, or on an earlier pile: hair, wool, straw, grass, loose threads. length and width are shares of the tile. degrees is where they point, clockwise from right, spread how far each turns from it, 1 for every way; flow turns them by whole circles, density thins them, long shortens them. stand=0 lies flat, 1 stands up, droop bends the tips back down, depth stacks lying strands in a layer, stiff=1 lets them lie straight over hollows like stalks. curl bows each strand, kink makes it crooked. Tips gather in clumps by clump, roots by bundle; clumps is their distance, even=1 sets them in rows, twist winds them like yarn. pile_map reads it: mask is the opacity, x runs from root to tip, y across, z is a random value per clump, tone and kind per strand", "0,3000,.15,.003"
        => |a| Node::Fibers {
            onto: a.field(0)?, density: a.optional_field(5), flow: a.optional_field(6), long: a.optional_field(7),
            samples: a.option(16)? as u32,
            plan: crate::Fibers {
                count: a.u32(1)?, length: a.number(2)?, width: a.number(3)?, seed: a.integer(4)?,
                scale: a.option_number(0)?, degrees: a.option_number(1)?, spread: a.option_number(2)?,
                stand: a.option_number(3)?, droop: a.option_number(4)?, curl: a.option_number(5)?,
                kink: a.option_number(6)?, clump: a.option_number(7)?, bundle: a.option_number(8)?,
                clumps: a.option_number(9)?, even: a.option_number(10)?, twist: a.option_number(11)?,
                vary: a.option_number(12)?, taper: a.option_number(13)?, depth: a.option_number(14)?, stiff: a.option_number(15)?,
            },
        };
    pile_map(pile:"pile",show:[height|mask|x|y|z|layer|solid|above|tone|kind]="height",full:"number"="0.1"@(POSITIVE),fill:"number"="0"@(UNIT_INTERVAL)) -> "gray", "solid", "Read a pile: its height, 1 at full tile widths, the mask of its pieces, or x, y and z on each piece before it was turned, .5 in its middle, for grain and bands that go through a stone. layer counts from 1 which pile a piece fell with, solid which of the solids it is; both are 0 on the ground. tone and kind are two random values per piece, clean also on strands thinner than a texel. above is the height over the level that a share fill of the tile lies below, for dust or soil between the pieces; 1 is full above that level, or the highest place if that is higher. On rods and turned solids x runs along, y around and z out from the middle", "pile(packed_layout(7,60,.1,.3),0,solid_stone())"
        => |a| Node::PileMap {
            pile: a.field(0)?, full: a.number(2)?, fill: a.number(3)?,
            show: [PileShow::Height, PileShow::Mask, PileShow::X, PileShow::Y, PileShow::Z, PileShow::Layer, PileShow::Solid, PileShow::Above, PileShow::Tone, PileShow::Kind][a.integer(1)? as usize],
        };
    pile_pieces(pile:"pile") -> "region", "solid", "Every visible piece of a pile as a region, for region_random, region_color and the like", "pile(packed_layout(7,60,.1,.3),0,solid_stone())"
        => |a| Node::PilePieces(a.field(0)?);
    pile_paint(pile:"pile",back:"gray|color";picture:"gray|color") -> "gray|color", "solid", "Lay a picture on the pieces of a pile, bent and turned with them, such as the veins of a leaf; one for all solids or one for each in their order. back shows between the pieces", "pile(packed_layout(7,60,.1,.3),0,solid_sheet(shape(disc))),0,noise(3,9)"
        => |a| Node::PilePaint { pile: a.field(0)?, back: a.field(1)?, pictures: a.repeat.iter().map(|p| p.field(0)).collect::<Parsed<_>>()? };
    model(file:"glb"="block" / uv:"integer"="1"@(UV_MAPS),sets:[auto|one|slots]="auto",parts:"text"="\"\"",high:"glb"="none",distance:"number"="0"@(NONNEGATIVE),pairs:[names|all]="names",names:"text"="\"\"") -> "model", "model", "A model from another program, next to the graph: .glb, .gltf or .obj with UVs, in meters. The maps of a graph that opens one fill its UV layout instead of a tile. uv is the UV map to use. Slots that share a layout get one set of maps; slots that lie over each other, each with a texture of its own, get a set each from the same graph, and so do UV tiles from 1001 on. sets=one or slots decides it by hand. parts=\"Cup,Handle\" takes only the objects or slots with these names and leaves out the rest of the scene. look on the file itself shows the model and names its slots, objects and UV problems. high=\"crate_high.glb\" is a dense model of the same thing in the same place: shadow, edges, dirt and wear then follow its bolts and grooves, model_detail and model_relief bake it. Objects look at the one with their name, Knob_low at Knob_high, or with pairs=all at everything; distance in meters is how far it is looked for, 0 finds out. names=\"Metal=Steel+Bolts,Rope=\" gives its parts the names that a graph for another model asks for, Rope= says that it has none. Another model takes the place of this whole call with set model=FILE.glb from outside", ""
        => |a| {
            let Asset::Model(mesh) = a.file(0)? else {
                return Err("expected a model".into());
            };
            let sets = [Sets::Auto, Sets::One, Sets::Slots][a.option(1)? as usize];
            let model = Model::new(&mesh.only(a.option_text(2)?)?, a.option(0)? as u32, sets)?;
            let model = model.with_names(a.option_text(6)?)?;
            let (distance, by) = (a.option_number(4)?, a.option(5)?);
            if !(0. ..=1e6).contains(&distance) {
                return Err("distance is 0 or more meters".into());
            }
            Node::Model(Arc::new(match a.option_file(3)? {
                Asset::Model(dense) => model.with_detail(dense, distance, by == 0, mesh),
                _ if distance > 0. || by > 0 => return Err("distance and pairs belong to a high poly; name it with high=\"high.glb\"".into()),
                _ => model,
            }))
        };
    model_part(model:"model",name:"text") -> "gray", "model", "Mask of one material slot or object by its name: 1 there, 0 on the rest. Add masks to join parts", "model(block),\"Trim\""
        => |a| read_model(a, ModelRead::Part(a.text(1)?.into()))?;
    model_ids(model:"model",by:[slot|object|piece|island|paint]="slot") -> "region", "model", "Parts of a model as regions, for region_random, region_color and the like: material slots, objects, loose pieces of the mesh such as single boards and bolts, pieces of the UV layout, or vertex colors", "model(block),object"
        => |a| read_model(a, ModelRead::Ids([ModelIds::Slot, ModelIds::Object, ModelIds::Piece, ModelIds::Island, ModelIds::Paint][a.integer(1)? as usize]))?;
    model_map(model:"model",show:[level|up|x|y|z|cover|wire]="level") -> "gray", "model", "Read the shape of a model: level runs from its lowest place to its highest, up is 1 where the surface looks at the sky and 0 on walls, for dust, snow and rain; x, y and z run through its box, y up. cover is the part of the layout that is used, wire the lines of the triangles", "model(block),up"
        => |a| read_model(a, ModelRead::Number([ModelNumber::Level, ModelNumber::Up, ModelNumber::X, ModelNumber::Y, ModelNumber::Z, ModelNumber::Cover, ModelNumber::Wire][a.integer(1)? as usize]))?;
    model_color(model:"model",show:[position|normal|paint]="position") -> "color", "model", "Place in the box of a model, direction of its surface in the scene, or its vertex colors. With color_mask painted colors become masks", "model(block),normal"
        => |a| read_model(a, ModelRead::Color([ModelColor::Position, ModelColor::Normal, ModelColor::Paint][a.integer(1)? as usize]))?;
    model_ao(model:"model",reach:"number"="0"@(NONNEGATIVE) / rays:"integer"="32"@(RAYS)) -> "gray", "model", "Shadow that a model casts into its own corners, all parts together: 1 in the open, 0 closed in. reach is how far it looks in meters; 0 takes a third of the size of the model, a small one keeps to joints and contacts. rays is per texel of a map of 1024 pixels, larger maps share them; more take longer and leave less grain", "model(block),.3,rays=8"
        => |a| read_model(a, ModelRead::Occlusion { reach: a.number(1)?, rays: a.option(0)? as u32 })?;
    model_edges(model:"model",width:"number"="0"@(NONNEGATIVE),show:[edges|hollows|both]="edges" / scale:"number"="1"@(POSITIVE)) -> "gray", "model", "Where a model bends: edges is 1 on a right-angled edge and fades over width, in meters, for wear; hollows is the same for inner corners and places where parts touch, for dirt. both is one field with .5 on flat ground. It reads the real shape, so it goes on over UV seams. 0 takes a width that fits the size. scale multiplies either: at 4, corners of the whole shape stay and the lips of narrow grooves vanish", "model(block),.03"
        => |a| read_model(a, ModelRead::Bend { width: a.number(1)?, scale: a.option_number(0)?, show: [ModelBend::Edges, ModelBend::Hollows, ModelBend::Both][a.integer(2)? as usize] })?;
    model_detail(model:"model" / samples:"integer"="4"@(TEXEL_SAMPLES)) -> "normal", "model", "Normal map that carries the shape of the high poly of a model, opened with high=, to the model itself, in its MikkTSpace tangents. samples per texel smooth fine details. Add relief of your own with normal_combine(model_detail(m),model_normal(height,m,.001))", "model(block,high=block)"
        => |a| read_model(a, ModelRead::Detail { samples: a.option(0)? as u32 })?;
    model_relief(model:"model",show:[height|missed]="height",range:"number"="0"@(NONNEGATIVE) / samples:"integer"="4"@(TEXEL_SAMPLES)) -> "gray", "model", "How far the high poly of a model, opened with high=, lies above or below it: .5 is on the model, 1 is range meters above, 0 as far below. range=0 takes the largest distance. missed is 1 where rays from the model meet nothing of the high poly and the nearest place is taken instead", "model(block,high=block)"
        => |a| read_model(a, ModelRead::Rise { show: [ModelRelief::Height, ModelRelief::Missed][a.integer(1)? as usize], range: a.number(2)?, samples: a.option(0)? as u32 })?;
    model_normal(height:"gray",model:"model",depth:"number"="0.01"@(NONNEGATIVE) / share:"number"="0"@(NONNEGATIVE),of:"number"="0"@(NONNEGATIVE)) -> "normal", "model", "Normal map of a height made for a model, depth meters from 0 to 1. share adds depth as a part of the longest side of the model, for one of unknown size, or of so many meters with of=. Slopes follow the surface over the seams of round parts, and the tangents are those of Blender, Unreal, Unity and glTF (MikkTSpace). normal() knows nothing of a model and belongs to tiles", "noise(7,9),model(block),.01"
        => |a| Node::ModelRead { input: Some(a.field(0)?), model: a.field(1)?, read: ModelRead::Relief { depth: a.number(2)?, share: a.option_number(0)?, of: a.option_number(1)? } };
    on_model(tile:"gray|color|normal",model:"model",width:"number"="1"@(NONNEGATIVE),height:"number"="width"@(NONNEGATIVE) / by:[box|uv]="box",axes:[object|piece|world]="object",degrees:"number"="0"@(SIGNED_DEGREES),blend:"number"="0.2"@(UNIT_INTERVAL),vary:[none|slot|object|piece|island|paint]="none",seed:"integer"="1") -> "gray|color|normal", "model", "Lay a tile on a model at its real size, width and height in meters; 0 takes the size of the model. box projects it from six sides, so UV seams do not show; blend is how far the sides run into each other on slopes. by=uv follows the UV layout at one scale for every piece of it, for grain that was laid out by hand, and shows the seams. axes turns the box with each object, with the longest side of each loose piece upright, as grain runs in boards, or not at all; degrees turns the tile clockwise. vary gives every part its own cut of the tile. A normal map comes out in the tangents of the model", "noise(7,4),model(block),.4"
        => |a| {
            let vary = [None, Some(ModelIds::Slot), Some(ModelIds::Object), Some(ModelIds::Piece), Some(ModelIds::Island), Some(ModelIds::Paint)];
            Node::ModelRead {
                input: Some(a.field(0)?), model: a.field(1)?,
                read: ModelRead::Lay(Laying {
                    size: [a.number(2)?, a.number(3)?], by_uv: a.option(0)? == 1,
                    axes: [ModelAxes::Object, ModelAxes::Piece, ModelAxes::World][a.option(1)? as usize],
                    degrees: a.option_number(2)?, blend: a.option_number(3)?, vary: vary[a.option(4)? as usize], seed: a.option(5)?,
                }),
            }
        };
    color_mask(color:"color",pick:"color",tolerance:"number"="0.1"@(UNIT_INTERVAL),soft:"number"="0.05"@(UNIT_INTERVAL)) -> "gray", "color", "Where a color is close to another: 1 within tolerance of pick, as a share of the range of a channel as seen, 0 beyond, with an edge soft wide. For ID maps painted in plain colors and for vertex colors", "rgb_channels(noise(7,4),0,0),rgb(.5,0,0)"
        => |a| Node::ColorMask { input: a.field(0)?, pick: a.field(1)?, tolerance: a.number(2)?, soft: a.number(3)? };
    ring_layout(rings:"integer"@(REPEATS),count:"integer"@(RING_COUNT),size:"number"@(AT_MOST_ONE),inner:"number"="0.15"@(UNIT_INTERVAL),outer:"number"="0.4"@(UNIT_INTERVAL),even:"number"="0"@(UNIT_INTERVAL),stagger:"number"="0"@(UNIT_INTERVAL),spiral:"number"="0"@(UNIT_INTERVAL),twist:"number"="0"@(TWIST),start:"number"="0"@(SIGNED_DEGREES),arc:"number"="360"@(DEGREES),facing:[out|up]="out",seed:"integer"="0") -> "layout", "scatter", "Stamps on rings around the middle; count is that of the outer ring, even=1 thins the inner ones to match, spiral=1 joins the rings, twist turns the outer ones, degrees clockwise from the top", "3,16,.1,even=1"
        => |a| Node::RingLayout {
            rings: a.u32(0)?, count: a.u32(1)?, size: a.number(2)?, radius: [a.number(3)?, a.number(4)?],
            even: a.number(5)?, stagger: a.number(6)?, spiral: a.number(7)?, twist: a.number(8)?,
            start: a.number(9)?, arc: a.number(10)?, upright: a.integer(11)? != 0, seed: a.integer(12)?,
        };
    stamp_move(layout:"layout",x:"number"="0"@(STAMP_SHIFT),y:"number"="0"@(STAMP_SHIFT),stagger_x:"number"="0"@(STAMP_SHIFT),stagger_y:"number"="0"@(STAMP_SHIFT),random_x:"number"="0"@(STAMP_SHIFT),random_y:"number"="0"@(STAMP_SHIFT),slide_x:"number"="0"@(STAMP_SHIFT),slide_y:"number"="0"@(STAMP_SHIFT),map:"gray"="0",distance:"number"="0"@(STAMP_SHIFT),degrees:"number"="0"@(SIGNED_DEGREES),slope:"gray"="0",downhill:"number"="0"@(STAMP_SHIFT),seed:"integer"="0") -> "layout", "scatter", "Move stamps, in cells of a grid or else in tiles: all by x,y, odd rows by stagger_x, odd columns by stagger_y, each at random within random_x,random_y, whole rows and columns at random by slide_x,slide_y, by distance times map towards degrees, or down the slope of a height map", "grid_layout(6,4),slide_x=1,random_y=.2"
        => |a| Node::AdjustLayout {
            layout: a.field(0)?, map: a.optional_field(9), slope: a.optional_field(12), seed: a.integer(14)?,
            change: LayoutChange::Move {
                shift: [a.number(1)?, a.number(2)?], stagger: [a.number(3)?, a.number(4)?],
                jitter: [a.number(5)?, a.number(6)?], slide: [a.number(7)?, a.number(8)?],
                distance: a.number(10)?, degrees: a.number(11)?, descend: a.number(13)?,
            },
        };
    stamp_size(layout:"layout",x:"number"="1"@(STAMP_SIZE),y:"number"="1"@(STAMP_SIZE),random:"number"="0"@(UNIT_INTERVAL),random_x:"number"="0"@(UNIT_INTERVAL),random_y:"number"="0"@(UNIT_INTERVAL),map:"gray"="1",axis:[both|x|y]="both",fit:[keep|square]="keep",seed:"integer"="0") -> "layout", "scatter", "Scale stamps by x and y; the random settings take up to that share away, together or per side; map scales both sides or one; fit=square undoes the stretch of wide or tall cells", "grid_layout(6,4),random=.5,fit=square"
        => |a| Node::AdjustLayout {
            layout: a.field(0)?, map: a.optional_field(6), slope: None, seed: a.integer(9)?,
            change: LayoutChange::Size {
                scale: [a.number(1)?, a.number(2)?], random: a.number(3)?, random_axis: [a.number(4)?, a.number(5)?],
                axis: a.u8(7)?, square: a.integer(8)? != 0,
            },
        };
    stamp_turn(layout:"layout",degrees:"number"="0"@(SIGNED_DEGREES),random:"number"="0"@(DEGREES),step:"number"="0"@(DEGREES),map:"gray"="0",map_degrees:"number"="360"@(SIGNED_DEGREES),slope:"gray"="0",flip_x:"number"="0"@(UNIT_INTERVAL),flip_y:"number"="0"@(UNIT_INTERVAL),seed:"integer"="0") -> "layout", "scatter", "Turn stamps clockwise: all by degrees, each within a random range of degrees in steps, by map_degrees times map, or with their foot down the slope of a height map; flip_x and flip_y mirror that share of them", "grid_layout(6,4),random=360,step=90,flip_x=.5"
        => |a| Node::AdjustLayout {
            layout: a.field(0)?, map: a.optional_field(4), slope: a.optional_field(6), seed: a.integer(9)?,
            change: LayoutChange::Turn {
                degrees: a.number(1)?, random: a.number(2)?, step: a.number(3)?, map_degrees: a.number(5)?,
                flip: [a.number(7)?, a.number(8)?],
            },
        };
    stamp_keep(layout:"layout",map:"gray"="1",above:"number"="0",test:[center|inside|touching]="center",random:"number"="0"@(UNIT_INTERVAL),seed:"integer"="0") -> "layout", "scatter", "Keep stamps where map is above a value at their center, everywhere inside them or anywhere they touch; random removes that share", "grid_layout(6,4),circle(.5,.5,.4),test=inside"
        => |a| Node::AdjustLayout {
            layout: a.field(0)?, map: a.optional_field(1), slope: None, seed: a.integer(5)?,
            change: LayoutChange::Keep {
                above: a.number(2)?, random: a.number(4)?,
                test: [StampTest::Center, StampTest::Inside, StampTest::Touching][a.integer(3)? as usize],
            },
        };
    stamp_pick(layout:"layout",by:[random|order|column|row|map]="random",count:"integer"="2"@(VARIANT_COUNT),map:"gray"="0",seed:"integer"="0") -> "layout", "scatter", "Choose which variant of splatter each stamp shows: at random, in turn by order, column or row, or by a map from the first at 0 to the last at 1; count is the number of variants, needed to take turns", "grid_layout(6,4),by=column,count=3"
        => |a| {
            use StampOrder::*;
            Node::AdjustLayout {
                layout: a.field(0)?, map: a.optional_field(3), slope: None, seed: a.integer(4)?,
                change: LayoutChange::Pick { by: [Random, Order, Column, Row, Map][a.integer(1)? as usize], count: a.u32(2)? },
            }
        };
    stamp_order(layout:"layout",by:[reverse|random|size|map]="reverse",map:"gray"="0",seed:"integer"="0") -> "layout", "scatter", "Choose what lies on top: the first ones, random ones, the small ones, or those where a map is high", "scatter_layout(7,20,.05,.2,360),by=size"
        => |a| {
            use StampOrder::*;
            Node::AdjustLayout {
                layout: a.field(0)?, map: a.optional_field(2), slope: None, seed: a.integer(3)?,
                change: LayoutChange::Order { by: [Reverse, Random, Size, Map][a.integer(1)? as usize] },
            }
        };
    stamp_level(layout:"layout",level:"number"="1"@(NONNEGATIVE),random:"number"="0"@(UNIT_INTERVAL),map:"gray"="1",by:[same|order|column|row|size|x|y]="same",seed:"integer"="0") -> "layout", "scatter", "Brightness of each stamp, or height: times level, less a random share, times map, and times a ramp from 0 to 1 by order, column, row, size or place", "grid_layout(6,4),random=.5,map=v()"
        => |a| {
            use StampValue::*;
            Node::AdjustLayout {
                layout: a.field(0)?, map: a.optional_field(3), slope: None, seed: a.integer(5)?,
                change: LayoutChange::Level {
                    level: a.number(1)?, random: a.number(2)?,
                    by: [None, Some(Order), Some(Column), Some(Row), Some(Size), Some(X), Some(Y)][a.integer(4)? as usize],
                },
            }
        };
    stamp_value(layout:"layout",pieces:"region",what:[order|column|row|x|y|size|turn|level|variant]="order") -> "gray", "scatter", "A number of each stamp from 0 to 1, painted on its piece; pieces come from stamp_regions or stamp_tops of the same layout. Size is relative to the largest stamp, turn is a share of a full circle", "grid_layout(6,4),stamp_regions(grid_layout(6,4),1),what=column"
        => |a| {
            use StampValue::*;
            Node::ReadStamps {
                layout: a.field(0)?, pieces: a.field(1)?,
                what: [Order, Column, Row, X, Y, Size, Turn, Level, Variant][a.integer(2)? as usize],
            }
        };
    splatter(layout:"layout",background:"gray|color"; pattern:"gray|color",mask:"gray"="1" / resample:[bilinear|nearest|bicubic|area|fine]="bilinear"@(SPLATTER_RESAMPLE_CODES),blend:[over|max|add|min|subtract]="over",vary:"number"="0"@(UNIT_INTERVAL)) -> "gray|color", "scatter", "Stamp 1..16 matching variants; for multiple variants repeat pattern,mask with every mask required; resample=area keeps shrunken patterns clean, fine does so too and keeps stamps smaller than a pixel as fainter ones instead of losing them, nearest keeps masks and IDs exact, blend=max piles heights, min and subtract cut dents, vary dims each stamp at random", "scatter_layout(7,20,.05,.2,360),0,1"
        => |a| Node::Splatter {
            layout: a.field(0)?, background: a.field(1)?,
            patterns: a.repeat.iter().map(|p| Ok((p.field(0)?, p.optional_field(1)))).collect::<Parsed<_>>()?,
            filter: stamp_filter(a)?,
            blend: [StampBlend::Over, StampBlend::Max, StampBlend::Add, StampBlend::Min, StampBlend::Subtract][a.option(1)? as usize],
            vary: a.option_number(2)?,
        };
    stamp_tops(layout:"layout"; pattern:"gray",mask:"gray"="1" / resample:[bilinear|nearest|bicubic|area]="bilinear"@(STAMP_RESAMPLE_CODES),vary:"number"="0"@(UNIT_INTERVAL)) -> "region", "scatter", "Highest stamp at each place as a region; give the heights, masks, resample and vary of a splatter with blend=max", "scatter_layout(7,20,.05,.2,360),.2+u()*.8"
        => |a| Node::StampTops {
            layout: a.field(0)?,
            patterns: a.repeat.iter().map(|p| Ok((p.field(0)?, p.optional_field(1)))).collect::<Parsed<_>>()?,
            filter: stamp_filter(a)?,
            vary: a.option_number(1)?,
        };
    stamp_regions(layout:"layout"; mask:"gray"="1" / resample:[bilinear|nearest|bicubic|area]="bilinear"@(STAMP_RESAMPLE_CODES)) -> "region", "scatter", "Visible part of each stamp as a region with a stable identity; give splatter's masks in the same order", "scatter_layout(7,20,.05,.2,360),1"
        => |a| Node::StampRegions {
            layout: a.field(0)?,
            masks: a.repeat.iter().map(|m| m.optional_field(0)).collect(),
            filter: stamp_filter(a)?,
        };
}
