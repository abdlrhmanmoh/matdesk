//! Reusable metadata and compact discovery for extension operations.
//! The DSL parses every entry here through one generic parser path.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArgKind {
    Field,
    Number,
    Integer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArgInfo {
    pub name: &'static str,
    pub kind: ArgKind,
    pub default: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NodeInfo {
    pub name: &'static str,
    pub category: &'static str,
    pub summary: &'static str,
    pub output: &'static str,
    pub args: &'static [ArgInfo],
    /// Repeated trailing argument pattern, e.g. gradient stop position/color pairs.
    pub repeat: &'static [ArgInfo],
    pub min_repeat: u8,
}

impl NodeInfo {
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
        out.push_str(") -> ");
        out.push_str(self.output);
        out
    }
}

const fn field(name: &'static str) -> ArgInfo {
    ArgInfo {
        name,
        kind: ArgKind::Field,
        default: None,
    }
}
const fn number(name: &'static str) -> ArgInfo {
    ArgInfo {
        name,
        kind: ArgKind::Number,
        default: None,
    }
}
const fn number_default(name: &'static str, default: &'static str) -> ArgInfo {
    ArgInfo {
        name,
        kind: ArgKind::Number,
        default: Some(default),
    }
}
const fn integer(name: &'static str) -> ArgInfo {
    ArgInfo {
        name,
        kind: ArgKind::Integer,
        default: None,
    }
}
const fn integer_default(name: &'static str, default: &'static str) -> ArgInfo {
    ArgInfo {
        name,
        kind: ArgKind::Integer,
        default: Some(default),
    }
}

const fn info(
    name: &'static str,
    category: &'static str,
    summary: &'static str,
    output: &'static str,
    args: &'static [ArgInfo],
) -> NodeInfo {
    NodeInfo {
        name,
        category,
        summary,
        output,
        args,
        repeat: &[],
        min_repeat: 0,
    }
}

const BINARY: &[ArgInfo] = &[field("a"), field("b")];
const ONE_FIELD: &[ArgInfo] = &[field("input")];
const EDGES: &[ArgInfo] = &[field("input"), number("low"), number("high")];
const STOPS: &[ArgInfo] = &[number("position"), field("color")];
/// Trailing filter code shared by every transform: 0 bilinear, 1 nearest, 2 bicubic.
const RESAMPLE: ArgInfo = integer_default("resample", "0");
const CENTER: &[ArgInfo] = &[
    field("input"),
    number_default("cx", ".5"),
    number_default("cy", ".5"),
    RESAMPLE,
];

static SPECS: &[NodeInfo] = &[
    // Phase 1I: math and adjustments
    info(
        "divide",
        "math",
        "a / b; exact zero denominator returns 0",
        "gray",
        BINARY,
    ),
    info(
        "power",
        "math",
        "a raised to finite power b",
        "gray",
        BINARY,
    ),
    info(
        "min",
        "math",
        "component minimum of a and b",
        "gray",
        BINARY,
    ),
    info(
        "max",
        "math",
        "component maximum of a and b",
        "gray",
        BINARY,
    ),
    info("abs", "math", "absolute value", "gray", ONE_FIELD),
    info(
        "sqrt",
        "math",
        "square root; negatives become 0",
        "gray",
        ONE_FIELD,
    ),
    info(
        "modulo",
        "math",
        "Euclidean-style floor modulo; zero denominator returns 0",
        "gray",
        BINARY,
    ),
    info(
        "fract",
        "math",
        "fractional part in [0,1)",
        "gray",
        ONE_FIELD,
    ),
    info("floor", "math", "round down", "gray", ONE_FIELD),
    info("ceil", "math", "round up", "gray", ONE_FIELD),
    info(
        "round",
        "math",
        "nearest integer, midpoint away from zero",
        "gray",
        ONE_FIELD,
    ),
    info(
        "smoothstep",
        "math",
        "smooth Hermite ramp from low to high; equal edges are a step",
        "gray",
        EDGES,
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
    ),
    info(
        "quantize",
        "adjust",
        "clamp to [0,1] and snap to steps evenly spaced levels",
        "gray",
        &[field("input"), integer("steps")],
    ),
    info(
        "auto_levels",
        "adjust",
        "stretch current field minimum and maximum to [0,1]; constant returns 0",
        "gray",
        ONE_FIELD,
    ),
    info(
        "histogram_range",
        "adjust",
        "clamp and stretch [low, high] to [0,1]",
        "gray",
        EDGES,
    ),
    info(
        "histogram_select",
        "adjust",
        "triangular band centered at position with full width; width 0 tests equality",
        "gray",
        &[field("input"), number("position"), number("width")],
    ),
    info(
        "curve",
        "adjust",
        "cubic Bezier tone curve from (0,0) to (1,1) with two handles",
        "gray",
        &[
            field("input"),
            number("x1"),
            number("y1"),
            number("x2"),
            number("y2"),
        ],
    ),
    NodeInfo {
        name: "gradient_stops",
        category: "adjust",
        summary: "linear multistop RGB map; 2..=64 strictly increasing positions in 0..=1 and color fields",
        output: "color",
        args: ONE_FIELD,
        repeat: STOPS,
        min_repeat: 2,
    },
    info(
        "grayscale",
        "adjust",
        "linear Rec.709 luminance of a color field",
        "gray",
        ONE_FIELD,
    ),
    // Phase 1J: 2D transformations
    info(
        "transform2d",
        "transform",
        "scale, rotate clockwise in degrees and translate in UV around tile center; resample 0=bilinear, 1=nearest, 2=bicubic",
        "gray|color",
        &[
            field("input"),
            number("tx"),
            number("ty"),
            number("degrees"),
            number("sx"),
            number("sy"),
            RESAMPLE,
        ],
    ),
    info(
        "translate",
        "transform",
        "translate features by (tx, ty) tile widths, wrapping edges; resample 0=bilinear, 1=nearest, 2=bicubic",
        "gray|color",
        &[field("input"), number("tx"), number("ty"), RESAMPLE],
    ),
    info(
        "rotate",
        "transform",
        "clockwise rotate in degrees around optional UV center, wrapping edges; resample 0=bilinear, 1=nearest, 2=bicubic",
        "gray|color",
        &[
            field("input"),
            number("degrees"),
            number_default("cx", ".5"),
            number_default("cy", ".5"),
            RESAMPLE,
        ],
    ),
    info(
        "scale",
        "transform",
        "scale around optional UV center; factors must be nonzero; negative mirrors; resample 0=bilinear, 1=nearest, 2=bicubic",
        "gray|color",
        &[
            field("input"),
            number("sx"),
            number("sy"),
            number_default("cx", ".5"),
            number_default("cy", ".5"),
            RESAMPLE,
        ],
    ),
    info(
        "mirror",
        "transform",
        "mirror axis 0=x flip, 1=y flip, 2=both; resample 0=bilinear, 1=nearest, 2=bicubic",
        "gray|color",
        &[field("input"), integer_default("axis", "0"), RESAMPLE],
    ),
    info(
        "symmetry",
        "transform",
        "seamless mirror-fold repeat x by y times; integers 1..=64; resample 0=bilinear, 1=nearest, 2=bicubic",
        "gray|color",
        &[field("input"), integer("x"), integer("y"), RESAMPLE],
    ),
    info(
        "skew",
        "transform",
        "skew amount on axis 0=horizontal or 1=vertical; resample 0=bilinear, 1=nearest, 2=bicubic",
        "gray|color",
        &[
            field("input"),
            number("amount"),
            integer_default("axis", "0"),
            RESAMPLE,
        ],
    ),
    info(
        "polar",
        "transform",
        "sample input in polar coordinates (angle, radius); inverse of cartesian; resample 0=bilinear, 1=nearest, 2=bicubic",
        "gray|color",
        CENTER,
    ),
    info(
        "cartesian",
        "transform",
        "sample input disk at (center + radius*(cos,sin)); inverse of polar; resample 0=bilinear, 1=nearest, 2=bicubic",
        "gray|color",
        CENTER,
    ),
    info(
        "tile",
        "transform",
        "repeat input x by y times with optional UV offsets; resample 0=bilinear, 1=nearest, 2=bicubic",
        "gray|color",
        &[
            field("input"),
            integer("x"),
            integer("y"),
            number_default("offset_x", "0"),
            number_default("offset_y", "0"),
            RESAMPLE,
        ],
    ),
    info(
        "crop",
        "transform",
        "sample UV sub-rectangle (x,y,width,height) stretched to full tile; resample 0=bilinear, 1=nearest, 2=bicubic",
        "gray|color",
        &[
            field("input"),
            number("x"),
            number("y"),
            number("width"),
            number("height"),
            RESAMPLE,
        ],
    ),
    // Phase 1K: paths
    NodeInfo {
        name: "path",
        category: "path",
        summary: "2..=64 unwrapped UV points in -1..=2; closed 0=open, 1=loop; smooth 0=polyline, 1=centripetal Catmull-Rom",
        output: "path",
        args: &[integer("closed"), integer("smooth")],
        repeat: &[number("x"), number("y")],
        min_repeat: 2,
    },
    info(
        "stroke",
        "path",
        "periodic signed distance to a round-capped path of full UV width; negative inside",
        "gray",
        &[field("path"), number("width")],
    ),
    info(
        "curve_layout",
        "path",
        "splatter layout of count stamps (min/max UV sides) evenly spaced by arc length; align 1=follow tangent, 0=axis-aligned",
        "layout",
        &[
            field("path"),
            integer("seed"),
            integer("count"),
            number("min"),
            number("max"),
            integer_default("align", "1"),
        ],
    ),
    // Additional color pack
    info(
        "blend_mode",
        "color",
        "masked component blend: 0 normal, 1 multiply, 2 screen, 3 overlay, 4 darken, 5 lighten, 6 add, 7 subtract, 8 difference, 9 exclusion, 10 soft_light, 11 hard_light",
        "gray|color",
        &[field("a"), field("b"), field("mask"), integer("mode")],
    ),
];

pub fn catalog() -> &'static [NodeInfo] {
    SPECS
}

pub fn describe_node(name: &str) -> Option<&'static NodeInfo> {
    SPECS.iter().find(|info| info.name == name)
}

pub(crate) fn spec(name: &str) -> Option<&'static NodeInfo> {
    describe_node(name)
}
