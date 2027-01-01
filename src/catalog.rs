//! Reusable metadata and compact discovery for extension operations.
//! Each operation is one `Op`: the parser and discovery read nothing else about it.
use crate::constraints::{
    AT_MOST_ONE, BLEND_MODES, CURVE_LAYOUT_COUNT, DEGREES, MIRROR_AXES, NONNEGATIVE, PATH_COORDS,
    POSITIVE, QUANTIZE_STEPS, REPEATS, RESAMPLE_CODES, SKEW_AXES, STAMP_SHIFT, UNIT_INTERVAL,
};
use crate::{Along, BinaryOp, Node, UnaryOp, asset::Asset};
use std::sync::LazyLock;

pub use crate::constraints::NumberRange;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArgKind {
    Field,
    Number,
    /// A number, or a gray field where the value differs from place to place.
    Level,
    Integer,
    /// Words in quotes, or a parameter of type text.
    Text,
    /// The name of a file in quotes, or something built in.
    File,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArgInfo {
    pub name: &'static str,
    pub kind: ArgKind,
    /// Displayed type, e.g. `gray|color`, or the names a choice accepts.
    pub accepts: &'static str,
    /// Names standing for 0, 1, 2... in an integer argument.
    pub choices: &'static [&'static str],
    /// DSL text, or the name of an earlier argument to copy.
    pub default: Option<&'static str>,
    /// Numeric bounds when this argument is constrained.
    pub range: Option<NumberRange>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NodeInfo {
    pub name: &'static str,
    pub category: &'static str,
    pub summary: &'static str,
    pub output: &'static str,
    pub args: &'static [ArgInfo],
    /// Repeated trailing argument pattern, e.g. gradient stop position/color pairs.
    pub repeat: &'static [ArgInfo],
    pub min_repeat: u8,
    /// Settings given by name only, anywhere in the call. Always have a default.
    pub options: &'static [ArgInfo],
}

impl NodeInfo {
    /// Cross-argument or count constraints that are not a single argument range.
    pub fn rules(&self) -> &'static str {
        match self.name {
            "min" | "max" => "2..=66 fields",
            "bits" => "to is 8, 16 or 32",
            "clamp" => "min <= max",
            "histogram_compress" | "histogram_band" => "low <= high",
            "smoothstep" => "low <= high for numbers",
            "remap" => "from_min != from_max",
            "histogram_range" => "low < high",
            "curve" => "x1 <= x2",
            "gradient_stops" => "2..=64 strictly increasing stops",
            "transform2d" | "scale" => "sx and sy nonzero",
            "path" => "2..=64 points; not all equal",
            "curve_layout" => "no stamp is larger than max; count * max² <= 256; from < to",
            "scatter_layout" => "no stamp is larger than max; count * max² <= 256",
            "packed_layout" => "no stamp is larger than max; those that find no room are left out",
            "runoff" => "count * length <= 8192, which takes some seconds",
            "ring_layout" => "rings * count * size² <= 256",
            "rounded_box" => "radius <= half the shorter side",
            "levels" => "black < white",
            "fbm" | "gradient_noise" => "periods fit u32 at every octave",
            "splatter" => "1..=16 pattern/mask variants",
            "region_map" => "1..=16 patterns, all gray or all color",
            "stamp_tops" => "1..=16 pattern/mask variants, the same as in splatter",
            "stamp_regions" => "1..=16 masks, the same as in splatter",
            _ => "",
        }
    }
    pub fn signature(&self) -> String {
        let mut out = String::from(self.name);
        out.push('(');
        let mut first = true;
        for arg in self.args {
            if !first {
                out.push_str(", ");
            }
            first = false;
            out.push_str(arg.name);
            if let Some(default) = arg.default {
                out.push('=');
                out.push_str(default);
            }
        }
        if !self.repeat.is_empty() {
            for arg in self.repeat {
                if !first {
                    out.push_str(", ");
                }
                first = false;
                out.push_str(arg.name);
            }
            out.push_str(", ...");
        }
        for option in self.options {
            out.push_str(", ");
            out.push_str(option.name);
            out.push('=');
            out.push_str(option.default.unwrap_or_default());
        }
        out.push_str(") -> ");
        out.push_str(self.output);
        out
    }
}

pub(crate) type Parsed<T> = Result<T, String>;

pub(crate) struct Op {
    pub info: NodeInfo,
    /// Argument text of a standalone call.
    pub example: &'static str,
    pub build: fn(&Args) -> Parsed<Node>,
}

#[derive(Debug, Clone)]
pub(crate) enum Value {
    Field(String),
    Number(f32),
    Integer(u64),
    Text(String),
    File(Asset),
}

/// Values in signature order. Only omitted optional fields are `None`.
#[derive(Debug, Default)]
pub(crate) struct Args {
    pub values: Vec<Option<Value>>,
    pub repeat: Vec<Args>,
    /// Name-only settings in descriptor order.
    pub options: Vec<Option<Value>>,
}

impl Args {
    pub fn optional_field(&self, i: usize) -> Option<String> {
        match self.values.get(i) {
            Some(Some(Value::Field(value))) => Some(value.clone()),
            _ => None,
        }
    }
    /// A name-only field; `None` keeps what its default says.
    pub fn option_field(&self, i: usize) -> Option<String> {
        match self.options.get(i) {
            Some(Some(Value::Field(value))) => Some(value.clone()),
            _ => None,
        }
    }
    pub fn field(&self, i: usize) -> Parsed<String> {
        self.optional_field(i)
            .ok_or_else(|| format!("expected field argument {}", i + 1))
    }
    pub fn text(&self, i: usize) -> Parsed<&str> {
        match self.values.get(i) {
            Some(Some(Value::Text(value))) => Ok(value),
            _ => Err(format!("expected text argument {}", i + 1)),
        }
    }
    pub fn file(&self, i: usize) -> Parsed<&Asset> {
        match self.values.get(i) {
            Some(Some(Value::File(asset))) => Ok(asset),
            _ => Err("expected a file".into()),
        }
    }
    pub fn number(&self, i: usize) -> Parsed<f32> {
        match self.values.get(i) {
            Some(Some(Value::Number(value))) => Ok(*value),
            _ => Err(format!("expected numeric argument {}", i + 1)),
        }
    }
    pub fn integer(&self, i: usize) -> Parsed<u64> {
        match self.values.get(i) {
            Some(Some(Value::Integer(value))) => Ok(*value),
            _ => Err(format!("expected integer argument {}", i + 1)),
        }
    }
    /// Position of a name-only choice among its names.
    pub fn option(&self, i: usize) -> Parsed<u64> {
        match self.options.get(i) {
            Some(Some(Value::Integer(value))) => Ok(*value),
            _ => Err(format!("expected option {}", i + 1)),
        }
    }
    pub fn option_text(&self, i: usize) -> Parsed<&str> {
        match self.options.get(i) {
            Some(Some(Value::Text(value))) => Ok(value),
            _ => Err(format!("expected text option {}", i + 1)),
        }
    }
    pub fn option_file(&self, i: usize) -> Parsed<&Asset> {
        match self.options.get(i) {
            Some(Some(Value::File(asset))) => Ok(asset),
            _ => Err(format!("expected file option {}", i + 1)),
        }
    }
    pub fn option_number(&self, i: usize) -> Parsed<f32> {
        match self.options.get(i) {
            Some(Some(Value::Number(value))) => Ok(*value),
            _ => Err(format!("expected numeric option {}", i + 1)),
        }
    }
    pub fn u32(&self, i: usize) -> Parsed<u32> {
        u32::try_from(self.integer(i)?).map_err(|_| format!("argument {} out of range", i + 1))
    }
    pub fn u8(&self, i: usize) -> Parsed<u8> {
        u8::try_from(self.integer(i)?).map_err(|_| format!("argument {} out of range", i + 1))
    }
    pub fn pair(&self, i: usize) -> Parsed<[u32; 2]> {
        Ok([self.u32(i)?, self.u32(i + 1)?])
    }
}

const fn arg(name: &'static str, kind: ArgKind, accepts: &'static str) -> ArgInfo {
    ArgInfo {
        name,
        kind,
        accepts,
        choices: &[],
        default: None,
        range: None,
    }
}
const fn with_range(arg: ArgInfo, range: NumberRange) -> ArgInfo {
    ArgInfo {
        range: Some(range),
        ..arg
    }
}
const fn typed(name: &'static str, accepts: &'static str) -> ArgInfo {
    arg(name, ArgKind::Field, accepts)
}
const fn field(name: &'static str) -> ArgInfo {
    typed(name, "gray")
}
const fn image(name: &'static str) -> ArgInfo {
    typed(name, "gray|color")
}
const fn number(name: &'static str) -> ArgInfo {
    arg(name, ArgKind::Number, "number")
}
const fn number_default(name: &'static str, default: &'static str) -> ArgInfo {
    ArgInfo {
        default: Some(default),
        ..number(name)
    }
}
const fn integer(name: &'static str) -> ArgInfo {
    arg(name, ArgKind::Integer, "integer")
}
const fn integer_default(name: &'static str, default: &'static str) -> ArgInfo {
    ArgInfo {
        default: Some(default),
        ..integer(name)
    }
}

const fn info(
    name: &'static str,
    category: &'static str,
    summary: &'static str,
    output: &'static str,
    args: &'static [ArgInfo],
    example: &'static str,
    build: fn(&Args) -> Parsed<Node>,
) -> Op {
    Op {
        info: NodeInfo {
            name,
            category,
            summary,
            output,
            args,
            repeat: &[],
            min_repeat: 0,
            options: &[],
        },
        example,
        build,
    }
}

const BINARY: &[ArgInfo] = &[field("a"), field("b")];
const ONE_FIELD: &[ArgInfo] = &[field("input")];
const EDGES: &[ArgInfo] = &[field("input"), number("low"), number("high")];
const LEVELS: &[ArgInfo] = &[
    field("input"),
    arg("low", ArgKind::Level, "number|gray"),
    arg("high", ArgKind::Level, "number|gray"),
];
const STOPS: &[ArgInfo] = &[
    with_range(number("position"), UNIT_INTERVAL),
    typed("color", "color"),
];
/// Trailing filter shared by every transform.
const RESAMPLE: ArgInfo = ArgInfo {
    accepts: "bilinear|nearest|bicubic",
    choices: &["bilinear", "nearest", "bicubic"],
    range: Some(RESAMPLE_CODES),
    ..integer_default("resample", "bilinear")
};
const BLEND_MODE: ArgInfo = ArgInfo {
    accepts: "integer|name",
    choices: &[
        "normal",
        "multiply",
        "screen",
        "overlay",
        "darken",
        "lighten",
        "add",
        "subtract",
        "difference",
        "exclusion",
        "soft_light",
        "hard_light",
    ],
    range: Some(BLEND_MODES),
    ..integer("mode")
};
const CENTER: &[ArgInfo] = &[
    image("input"),
    number_default("cx", ".5"),
    number_default("cy", ".5"),
    RESAMPLE,
];

const fn variadic(mut op: Op) -> Op {
    const EXTRA: &[ArgInfo] = &[field("extra")];
    op.info.repeat = EXTRA;
    op
}
const fn with_options(mut op: Op, options: &'static [ArgInfo]) -> Op {
    op.info.options = options;
    op
}
pub(crate) static OPS: &[Op] = &[
    info(
        "sample",
        "sampling",
        "Wrapped lookup at absolute tile UV",
        "gray|color",
        &[image("input"), field("x"), field("y"), RESAMPLE],
        "noise(47,5),v(),u()",
        |a| {
            Ok(Node::Sample {
                input: a.field(0)?,
                x: a.field(1)?,
                y: a.field(2)?,
                resample: a.u8(3)?,
            })
        },
    ),
    // Phase 1I: math and adjustments
    info(
        "divide",
        "math",
        "a / b; exact zero denominator returns 0",
        "gray",
        BINARY,
        "gradient(),.5",
        |a| {
            Ok(Node::Binary {
                op: BinaryOp::Divide,
                a: a.field(0)?,
                b: a.field(1)?,
            })
        },
    ),
    info(
        "power",
        "math",
        "a raised to finite power b",
        "gray",
        BINARY,
        "gradient(),.5",
        |a| {
            Ok(Node::Binary {
                op: BinaryOp::Power,
                a: a.field(0)?,
                b: a.field(1)?,
            })
        },
    ),
    variadic(info(
        "min",
        "math",
        "component minimum of two or more fields",
        "gray",
        BINARY,
        "gradient(),.5",
        |a| {
            Ok(Node::Binary {
                op: BinaryOp::Min,
                a: a.field(0)?,
                b: a.field(1)?,
            })
        },
    )),
    variadic(info(
        "max",
        "math",
        "component maximum of two or more fields",
        "gray",
        BINARY,
        "gradient(),.5",
        |a| {
            Ok(Node::Binary {
                op: BinaryOp::Max,
                a: a.field(0)?,
                b: a.field(1)?,
            })
        },
    )),
    info(
        "abs",
        "math",
        "absolute value",
        "gray",
        ONE_FIELD,
        "gradient()",
        |a| {
            Ok(Node::Unary {
                op: UnaryOp::Abs,
                input: a.field(0)?,
            })
        },
    ),
    info(
        "sqrt",
        "math",
        "square root; negatives become 0",
        "gray",
        ONE_FIELD,
        "gradient()",
        |a| {
            Ok(Node::Unary {
                op: UnaryOp::Sqrt,
                input: a.field(0)?,
            })
        },
    ),
    info(
        "sin",
        "math",
        "sine of an angle in radians; one turn is 6.2831853, so sin(u()*6.2831853*3) is three whole waves over the tile",
        "gray",
        ONE_FIELD,
        "gradient()*6.2831853",
        |a| {
            Ok(Node::Unary {
                op: UnaryOp::Sin,
                input: a.field(0)?,
            })
        },
    ),
    info(
        "cos",
        "math",
        "cosine of an angle in radians; one turn is 6.2831853, a degree .01745329",
        "gray",
        ONE_FIELD,
        "gradient()*6.2831853",
        |a| {
            Ok(Node::Unary {
                op: UnaryOp::Cos,
                input: a.field(0)?,
            })
        },
    ),
    info(
        "atan2",
        "math",
        "angle in radians from -3.1415927 to 3.1415927 of the way x to the right and y down, clockwise from right as all degrees here; 0 where both are 0. atan2(y,x)*.15915494 counts in turns, and sin or cos of whole multiples hide its jump",
        "gray",
        &[field("y"), field("x")],
        "v()-.5,u()-.5",
        |a| {
            Ok(Node::Binary {
                op: BinaryOp::Atan2,
                a: a.field(0)?,
                b: a.field(1)?,
            })
        },
    ),
    info(
        "modulo",
        "math",
        "Euclidean-style floor modulo; zero denominator returns 0",
        "gray",
        BINARY,
        "gradient(),.5",
        |a| {
            Ok(Node::Binary {
                op: BinaryOp::Modulo,
                a: a.field(0)?,
                b: a.field(1)?,
            })
        },
    ),
    info(
        "fract",
        "math",
        "fractional part in [0,1)",
        "gray",
        ONE_FIELD,
        "gradient()",
        |a| {
            Ok(Node::Unary {
                op: UnaryOp::Fract,
                input: a.field(0)?,
            })
        },
    ),
    info(
        "floor",
        "math",
        "round down",
        "gray",
        ONE_FIELD,
        "gradient()",
        |a| {
            Ok(Node::Unary {
                op: UnaryOp::Floor,
                input: a.field(0)?,
            })
        },
    ),
    info(
        "ceil",
        "math",
        "round up",
        "gray",
        ONE_FIELD,
        "gradient()",
        |a| {
            Ok(Node::Unary {
                op: UnaryOp::Ceil,
                input: a.field(0)?,
            })
        },
    ),
    info(
        "round",
        "math",
        "nearest integer, midpoint away from zero",
        "gray",
        ONE_FIELD,
        "gradient()",
        |a| {
            Ok(Node::Unary {
                op: UnaryOp::Round,
                input: a.field(0)?,
            })
        },
    ),
    info(
        "smoothstep",
        "math",
        "smooth Hermite ramp from low to high; equal edges are a step. low and high are numbers, or fields where the edge differs from place to place: smoothstep(near,size-.01,size+.01) with a size of its own for each cell. Where fields meet or cross it is a step at low",
        "gray",
        LEVELS,
        "gradient(),.2,.8",
        |a| {
            if let (Some(low), Some(high)) = (a.optional_field(1), a.optional_field(2)) {
                return Ok(Node::SmoothstepBy {
                    input: a.field(0)?,
                    low,
                    high,
                });
            }
            Ok(Node::Smoothstep {
                input: a.field(0)?,
                low: a.number(1)?,
                high: a.number(2)?,
            })
        },
    ),
    info(
        "remap",
        "math",
        "clamped affine remap from input range to output range",
        "gray",
        &[
            field("input"),
            number("from_min"),
            number("from_max"),
            number("to_min"),
            number("to_max"),
        ],
        "gradient(),0,1,.2,.8",
        |a| {
            Ok(Node::Remap {
                input: a.field(0)?,
                from_min: a.number(1)?,
                from_max: a.number(2)?,
                to_min: a.number(3)?,
                to_max: a.number(4)?,
            })
        },
    ),
    with_options(
        info(
            "quantize",
            "adjust",
            "clamp to [0,1] and snap to steps evenly spaced levels, for terraces and posters; soft is the share of each step that its edge takes, 0 hard and 1 one smooth wave after the other. Colors snap per channel, in steps that look even",
            "gray|color",
            &[image("input"), with_range(integer("steps"), QUANTIZE_STEPS)],
            "gradient(),5",
            |a| {
                Ok(Node::Quantize {
                    input: a.field(0)?,
                    steps: a.u32(1)?,
                    soft: a.option_number(0)?,
                })
            },
        ),
        &[with_range(number_default("soft", "0"), UNIT_INTERVAL)],
    ),
    info(
        "auto_levels",
        "adjust",
        "stretch current field minimum and maximum to [0,1]; constant returns 0",
        "gray",
        ONE_FIELD,
        "gradient()",
        |a| Ok(Node::AutoLevels { input: a.field(0)? }),
    ),
    info(
        "histogram_range",
        "adjust",
        "clamp and stretch [low, high] to [0,1]",
        "gray",
        EDGES,
        "gradient(),.2,.8",
        |a| {
            Ok(Node::HistogramRange {
                input: a.field(0)?,
                low: a.number(1)?,
                high: a.number(2)?,
            })
        },
    ),
    info(
        "histogram_compress",
        "adjust",
        "clamp input to [0,1] then map into [low,high]; equal bounds give a constant",
        "gray",
        &[
            field("input"),
            with_range(number("low"), UNIT_INTERVAL),
            with_range(number("high"), UNIT_INTERVAL),
        ],
        "gradient(),.25,.75",
        |a| {
            Ok(Node::HistogramCompress {
                input: a.field(0)?,
                low: a.number(1)?,
                high: a.number(2)?,
            })
        },
    ),
    info(
        "histogram_band",
        "adjust",
        "select inclusive [low,high]; linear fade outside each edge over feather input units",
        "gray",
        &[
            field("input"),
            number("low"),
            number("high"),
            with_range(number_default("feather", "0"), NONNEGATIVE),
        ],
        "gradient(),.35,.65,feather=.1",
        |a| {
            Ok(Node::HistogramBand {
                input: a.field(0)?,
                low: a.number(1)?,
                high: a.number(2)?,
                feather: a.number(3)?,
            })
        },
    ),
    info(
        "histogram_select",
        "adjust",
        "triangular band centered at position with full width; width 0 tests equality",
        "gray",
        &[
            field("input"),
            number("position"),
            with_range(number("width"), NONNEGATIVE),
        ],
        "gradient(),.5,.3",
        |a| {
            Ok(Node::HistogramSelect {
                input: a.field(0)?,
                position: a.number(1)?,
                width: a.number(2)?,
            })
        },
    ),
    info(
        "curve",
        "adjust",
        "cubic Bezier tone curve from (0,0) to (1,1) with two handles",
        "gray",
        &[
            field("input"),
            with_range(number("x1"), UNIT_INTERVAL),
            number("y1"),
            with_range(number("x2"), UNIT_INTERVAL),
            number("y2"),
        ],
        "gradient(),.3,.1,.7,.9",
        |a| {
            Ok(Node::Curve {
                input: a.field(0)?,
                points: [a.number(1)?, a.number(2)?, a.number(3)?, a.number(4)?],
            })
        },
    ),
    Op {
        info: NodeInfo {
            name: "gradient_stops",
            category: "adjust",
            summary: "linear multistop RGB map; 2..=64 strictly increasing positions in 0..=1 and color fields",
            output: "color",
            args: ONE_FIELD,
            repeat: STOPS,
            min_repeat: 2,
            options: &[],
        },
        example: "gradient(),0,rgb(0,0,0),1,rgb(1,.5,0)",
        build: |a| {
            Ok(Node::GradientStops {
                input: a.field(0)?,
                stops: a
                    .repeat
                    .iter()
                    .map(|p| Ok((p.number(0)?, p.field(1)?)))
                    .collect::<Parsed<_>>()?,
            })
        },
    },
    info(
        "grayscale",
        "adjust",
        "linear Rec.709 luminance of a color field",
        "gray",
        &[typed("input", "color")],
        "rgb(.3,.5,.7)",
        |a| Ok(Node::Grayscale { input: a.field(0)? }),
    ),
    // Phase 1J: 2D transformations
    info(
        "transform2d",
        "transform",
        "scale, rotate clockwise in degrees and translate in UV around tile center",
        "gray|color",
        &[
            image("input"),
            number("tx"),
            number("ty"),
            number("degrees"),
            number("sx"),
            number("sy"),
            RESAMPLE,
        ],
        "gradient(),.1,0,30,1,1",
        |a| {
            Ok(Node::Transform2D {
                input: a.field(0)?,
                tx: a.number(1)?,
                ty: a.number(2)?,
                degrees: a.number(3)?,
                sx: a.number(4)?,
                sy: a.number(5)?,
                resample: a.u8(6)?,
            })
        },
    ),
    info(
        "translate",
        "transform",
        "translate features by (tx, ty) tile widths, wrapping edges",
        "gray|color",
        &[image("input"), number("tx"), number("ty"), RESAMPLE],
        "gradient(),.2,0",
        |a| {
            Ok(Node::Translate {
                input: a.field(0)?,
                x: a.number(1)?,
                y: a.number(2)?,
                resample: a.u8(3)?,
            })
        },
    ),
    info(
        "rotate",
        "transform",
        "clockwise rotate in degrees around optional UV center, wrapping edges",
        "gray|color",
        &[
            image("input"),
            number("degrees"),
            number_default("cx", ".5"),
            number_default("cy", ".5"),
            RESAMPLE,
        ],
        "gradient(),45,resample=nearest",
        |a| {
            Ok(Node::Rotate {
                input: a.field(0)?,
                degrees: a.number(1)?,
                center: [a.number(2)?, a.number(3)?],
                resample: a.u8(4)?,
            })
        },
    ),
    info(
        "scale",
        "transform",
        "scale around optional UV center; factors must be nonzero; negative mirrors",
        "gray|color",
        &[
            image("input"),
            number("sx"),
            number("sy"),
            number_default("cx", ".5"),
            number_default("cy", ".5"),
            RESAMPLE,
        ],
        "gradient(),.5,1",
        |a| {
            Ok(Node::Scale {
                input: a.field(0)?,
                factor: [a.number(1)?, a.number(2)?],
                center: [a.number(3)?, a.number(4)?],
                resample: a.u8(5)?,
            })
        },
    ),
    info(
        "mirror",
        "transform",
        "mirror axis 0=x flip, 1=y flip, 2=both",
        "gray|color",
        &[
            image("input"),
            with_range(integer_default("axis", "0"), MIRROR_AXES),
            RESAMPLE,
        ],
        "gradient()",
        |a| {
            Ok(Node::Mirror {
                input: a.field(0)?,
                axis: a.u8(1)?,
                resample: a.u8(2)?,
            })
        },
    ),
    info(
        "symmetry",
        "transform",
        "seamless mirror-fold repeat x by y times; integers 1..=64",
        "gray|color",
        &[
            image("input"),
            with_range(integer("x"), REPEATS),
            with_range(integer("y"), REPEATS),
            RESAMPLE,
        ],
        "gradient(),3,2",
        |a| {
            Ok(Node::Symmetry {
                input: a.field(0)?,
                repeats: [a.u32(1)?, a.u32(2)?],
                resample: a.u8(3)?,
            })
        },
    ),
    info(
        "skew",
        "transform",
        "skew amount on axis 0=horizontal or 1=vertical",
        "gray|color",
        &[
            image("input"),
            number("amount"),
            with_range(integer_default("axis", "0"), SKEW_AXES),
            RESAMPLE,
        ],
        "gradient(),.3",
        |a| {
            Ok(Node::Skew {
                input: a.field(0)?,
                amount: a.number(1)?,
                axis: a.u8(2)?,
                resample: a.u8(3)?,
            })
        },
    ),
    info(
        "polar",
        "transform",
        "sample input in polar coordinates (angle, radius); inverse of cartesian",
        "gray|color",
        CENTER,
        "gradient()",
        |a| {
            Ok(Node::Polar {
                input: a.field(0)?,
                center: [a.number(1)?, a.number(2)?],
                resample: a.u8(3)?,
            })
        },
    ),
    info(
        "cartesian",
        "transform",
        "sample input disk at (center + radius*(cos,sin)); inverse of polar",
        "gray|color",
        CENTER,
        "gradient()",
        |a| {
            Ok(Node::Cartesian {
                input: a.field(0)?,
                center: [a.number(1)?, a.number(2)?],
                resample: a.u8(3)?,
            })
        },
    ),
    info(
        "tile",
        "transform",
        "repeat input x by y times with optional UV offsets",
        "gray|color",
        &[
            image("input"),
            with_range(integer("x"), REPEATS),
            with_range(integer("y"), REPEATS),
            number_default("offset_x", "0"),
            number_default("offset_y", "0"),
            RESAMPLE,
        ],
        "gradient(),3,2",
        |a| {
            Ok(Node::Tile {
                input: a.field(0)?,
                repeats: [a.u32(1)?, a.u32(2)?],
                offset: [a.number(3)?, a.number(4)?],
                resample: a.u8(5)?,
            })
        },
    ),
    info(
        "crop",
        "transform",
        "sample UV sub-rectangle (x,y,width,height) stretched to full tile",
        "gray|color",
        &[
            image("input"),
            number("x"),
            number("y"),
            with_range(number("width"), POSITIVE),
            with_range(number("height"), POSITIVE),
            RESAMPLE,
        ],
        "gradient(),.1,.2,.5,.5",
        |a| {
            Ok(Node::Crop {
                input: a.field(0)?,
                origin: [a.number(1)?, a.number(2)?],
                size: [a.number(3)?, a.number(4)?],
                resample: a.u8(5)?,
            })
        },
    ),
    // Phase 1K: paths
    Op {
        info: NodeInfo {
            name: "path",
            category: "path",
            summary: "2..=64 unwrapped UV points in -1..=2; closed 0=open, 1=loop; smooth 0=polyline, 1=centripetal Catmull-Rom",
            output: "path",
            args: &[
                with_range(integer("closed"), UNIT_INTERVAL),
                with_range(integer("smooth"), UNIT_INTERVAL),
            ],
            repeat: &[
                with_range(number("x"), PATH_COORDS),
                with_range(number("y"), PATH_COORDS),
            ],
            min_repeat: 2,
            options: &[],
        },
        example: "0,0,.1,.2,.9,.8",
        build: |a| {
            Ok(Node::Path {
                closed: a.u8(0)?,
                smooth: a.u8(1)?,
                points: a
                    .repeat
                    .iter()
                    .map(|p| Ok([p.number(0)?, p.number(1)?]))
                    .collect::<Parsed<_>>()?,
            })
        },
    },
    with_options(
        info(
            "stroke",
            "path",
            "periodic signed distance to a round-capped path of full UV width; negative inside. start and end are shares of the width at both ends, so end=0 runs out in a point, for cracks, roots and hairs",
            "gray",
            &[typed("path", "path"), with_range(number("width"), POSITIVE)],
            "path(0,0,.1,.2,.9,.8),.05",
            |a| {
                Ok(Node::Stroke {
                    path: a.field(0)?,
                    width: a.number(1)?,
                    ends: [a.option_number(0)?, a.option_number(1)?],
                })
            },
        ),
        &[
            with_range(number_default("start", "1"), UNIT_INTERVAL),
            with_range(number_default("end", "1"), UNIT_INTERVAL),
        ],
    ),
    info(
        "curve_map",
        "path",
        "Wrap a pattern by arc length along a round-capped path; full UV width, whole repeats, zero outside",
        "gray|color",
        &[
            typed("path", "path"),
            image("pattern"),
            with_range(number("width"), POSITIVE),
            with_range(integer_default("repeats", "1"), REPEATS),
        ],
        "path(0,1,0,.5,.4,.2,1,.5),gradient(),.1,8",
        |a| {
            Ok(Node::CurveMap {
                path: a.field(0)?,
                pattern: a.field(1)?,
                width: a.number(2)?,
                repeats: a.u32(3)?,
            })
        },
    ),
    with_options(
        info(
            "curve_layout",
            "path",
            "splatter layout of count stamps (min/max UV sides) evenly spaced by arc length; align 1=follow tangent, 0=axis-aligned. step spaces them by a distance in tiles instead, with count as the most, and a loop still closes evenly. from and to use a part of the path, scale_start and scale_end shrink towards an end, side moves them to the right of the path, random_side to either side, random_turn turns them by up to that many degrees either way",
            "layout",
            &[
                typed("path", "path"),
                integer("seed"),
                with_range(integer("count"), CURVE_LAYOUT_COUNT),
                with_range(number("min"), POSITIVE),
                with_range(number("max"), AT_MOST_ONE),
                with_range(integer_default("align", "1"), UNIT_INTERVAL),
            ],
            "path(0,0,.1,.2,.9,.8),7,10,.05,.1",
            |a| {
                Ok(Node::CurveLayout {
                    path: a.field(0)?,
                    seed: a.integer(1)?,
                    count: a.u32(2)?,
                    min: a.number(3)?,
                    max: a.number(4)?,
                    align: a.u8(5)?,
                    along: Along {
                        step: a.option_number(0)?,
                        part: [a.option_number(1)?, a.option_number(2)?],
                        scale: [a.option_number(3)?, a.option_number(4)?],
                        side: a.option_number(5)?,
                        random_side: a.option_number(6)?,
                        random_turn: a.option_number(7)?,
                    },
                })
            },
        ),
        &[
            with_range(number_default("step", "0"), UNIT_INTERVAL),
            with_range(number_default("from", "0"), UNIT_INTERVAL),
            with_range(number_default("to", "1"), UNIT_INTERVAL),
            with_range(number_default("scale_start", "1"), UNIT_INTERVAL),
            with_range(number_default("scale_end", "1"), UNIT_INTERVAL),
            with_range(number_default("side", "0"), STAMP_SHIFT),
            with_range(number_default("random_side", "0"), UNIT_INTERVAL),
            with_range(number_default("random_turn", "0"), DEGREES),
        ],
    ),
    // Additional color pack
    info(
        "blend_mode",
        "color",
        "masked component blend: 0 normal, 1 multiply, 2 screen, 3 overlay, 4 darken, 5 lighten, 6 add, 7 subtract, 8 difference, 9 exclusion, 10 soft_light, 11 hard_light",
        "gray|color",
        &[image("a"), image("b"), field("mask"), BLEND_MODE],
        "gradient(),mode=overlay,b=.5,mask=1",
        |a| {
            Ok(Node::BlendMode {
                a: a.field(0)?,
                b: a.field(1)?,
                mask: a.field(2)?,
                mode: a.u8(3)?,
            })
        },
    ),
];

pub fn catalog() -> &'static [NodeInfo] {
    static INFO: LazyLock<Vec<NodeInfo>> = LazyLock::new(|| OPS.iter().map(|op| op.info).collect());
    &INFO
}

pub fn describe_node(name: &str) -> Option<&'static NodeInfo> {
    catalog().iter().find(|info| info.name == name)
}

/// Any operation callable by name, native or cataloged.
pub(crate) fn op(name: &str) -> Option<&'static Op> {
    crate::builtin::OPS
        .iter()
        .chain(OPS)
        .find(|op| op.info.name == name)
}
