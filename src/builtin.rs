//! The parser dispatches only names registered here. Generate binding and discovery metadata together.
use crate::catalog::{ArgInfo, ArgKind};
use crate::discovery::{Entry, Input, Origin};

macro_rules! builtins {
    (@kind "integer") => { ArgKind::Integer };
    (@kind "blur|min|max") => { ArgKind::Integer };
    (@kind "inward|outward") => { ArgKind::Integer };
    (@kind "linear|round|smooth|concave|convex") => { ArgKind::Integer };
    (@kind "number") => { ArgKind::Number };
    (@kind $field:literal) => { ArgKind::Field };
    (@default) => { None };
    (@default $value:literal) => { Some($value) };
    ($($name:ident ($($arg:ident : $kind:tt $(= $default:literal)?),*) -> $out:literal,
        $category:literal, $summary:literal, $example:literal; )*) => {
        #[allow(non_camel_case_types)]
        pub(crate) enum Builtin { $($name),* }
        impl Builtin {
            pub(crate) fn args(&self) -> &'static [ArgInfo] {
                match self {
                    $(Self::$name => &[$(ArgInfo {
                        name: stringify!($arg),
                        kind: builtins!(@kind $kind),
                        default: builtins!(@default $($default)?),
                    }),*],)*
                }
            }
            pub(crate) fn parse(name:&str) -> Option<Self> {
                match name {
                    $(stringify!($name) => Some(Self::$name),)*
                    _ => None,
                }
            }
        }
        pub(crate) fn entries() -> Vec<Entry> {
            vec![$(Entry {
                name:stringify!($name),
                category:$category,
                summary:$summary,
                origin: Origin::Builtin,
                inputs: vec![$(Input {
                    name: stringify!($arg),
                    kind: $kind,
                    default: builtins!(@default $($default)?),
                }),*],
                repeat:vec![],
                min_repeat:0,
                output:$out.into(),
                example:concat!("result=",stringify!($name),"(",$example,")").into(),
            }),*]
        }
    }
}

builtins! {
    gradient() -> "gray", "pattern", "Horizontal UV ramp", "";
    noise(seed:"integer",x:"integer",y:"integer"="x") -> "gray", "noise", "Periodic value noise; x,y cycles per tile", "47,6";
    fbm(seed:"integer",x:"integer",y:"integer",octaves:"integer") -> "gray", "noise", "Layered noise; x,y base cycles per tile", "47,6,6,4";
    cells(seed:"integer",x:"integer",y:"integer",jitter:"number") -> "gray", "noise", "Voronoi edge distance in lattice units; cells per axis, jitter 0..1", "47,7,5,.7";
    circle(x:"number",y:"number",radius:"number") -> "gray", "shape", "Signed UV distance to disc; negative inside", ".5,.5,.3";
    rounded_box(x:"number",y:"number",width:"number",height:"number",radius:"number") -> "gray", "shape", "Signed UV distance to rounded rectangle; full dimensions", ".5,.5,.7,.4,.1";
    add(a:"gray",b:"gray") -> "gray", "math", "Sum (+)", "gradient(),.1";
    subtract(a:"gray",b:"gray") -> "gray", "math", "Difference (-)", "1,gradient()";
    multiply(a:"gray",b:"gray") -> "gray", "math", "Product (*)", "gradient(),.5";
    invert(input:"gray") -> "gray", "adjust", "One minus input", "gradient()";
    clamp(input:"gray",min:"number",max:"number") -> "gray", "adjust", "Limit to interval", "gradient(),.2,.8";
    levels(input:"gray",black:"number",white:"number",gamma:"number") -> "gray", "adjust", "Normalize, clamp and apply inverse gamma", "gradient(),.1,.9,1";
    histogram_scan(input:"gray",position:"number",width:"number") -> "gray", "adjust", "Centered ramp; zero width thresholds", "gradient(),.5,.1";
    edge_detect(input:"gray") -> "gray", "filter", "Maximum axial neighbor difference", "noise(7,4)";
    blur(input:"gray",sigma:"number") -> "gray", "filter", "Wrapped Gaussian; sigma in UV per axis", "noise(1,8),.02";
    slope_blur(input:"gray",guide:"gray",radius:"number",samples:"integer",mode:"blur|min|max"="blur") -> "gray", "filter", "Center + 1–32 uphill taps; radius 0..0.25 of shorter side", "gradient(),noise(7,4),mode=min,samples=4,radius=.02";
    slope_warp(input:"gray",guide:"gray",amount:"number") -> "gray", "warp", "Sample uphill (+) or downhill (-); amount ±0.25 of shorter side", "gradient(),noise(7,4),.05";
    nearest_source(mask:"gray",source:"gray|color") -> "gray|color", "distance", "Copy nearest wrapped foreground (> .5); empty gives zero, ties favor down then right", "mask=noise(7,4),source=gradient()";
    distance(input:"gray",cap:"number") -> "gray", "distance", "Distance to foreground (> .5); cap and result in fractions of shorter side", "gradient(),.2";
    bevel(input:"gray",radius:"number",side:"inward|outward"="inward",profile:"linear|round|smooth|concave|convex"="smooth",smoothing:"number"="0",width_map:"gray"="1") -> "gray", "distance", "Radius > 0 in shorter-side units; smoothing and width map 0..1", "noise(7,4),.06,side=outward,profile=round";
    flood_fill(input:"gray") -> "gray", "region", "Label connected foreground (> .5); gray preview retains labels", "noise(7,4)";
    region_random(input:"gray(labels)",seed:"integer") -> "gray", "region", "Random shade per flood_fill label", "flood_fill(noise(7,4)),12";
    warp(input:"gray",x:"gray",y:"gray",amount:"number") -> "gray", "warp", "Displace by signed fields times UV amount", "gradient(),noise(1,4),0,.2";
    directional_warp(input:"gray",map:"gray",amount:"number",degrees:"number") -> "gray", "warp", "UV displacement clockwise from right in degrees", "gradient(),noise(7,5),.1,30";
    rgb(r:"number",g:"number",b:"number") -> "color", "color", "Constant linear RGB", ".2,.4,.6";
    gradient_map(input:"gray",low:"color",high:"color") -> "color", "color", "Interpolate linear colors by clamped input", "gradient(),rgb(0,0,0),rgb(1,.5,0)";
    blend(a:"gray|color",b:"gray|color",mask:"gray") -> "gray|color", "color", "Mix matching fields by clamped mask", "0,1,gradient()";
    normal(input:"gray",scale:"number") -> "normal", "pbr", "Tangent normal (+Y up); scale in tile widths per height unit", "noise(7,4),.02";
    ao(input:"gray",scale:"number") -> "gray", "pbr", "Ambient visibility; scale in tile widths per height unit", "noise(7,4),.02";
    curvature(input:"gray",scale:"number") -> "gray", "pbr", "Highlight ridges using scaled UV Laplacian", "noise(7,4),.001";
    scatter_layout(seed:"integer",count:"integer",min:"number",max:"number",degrees:"number",density:"gray"="1") -> "layout", "scatter", "Random stamps; UV sides, clockwise degrees, density probability", "7,20,.05,.2,360";
    splatter(layout:"layout",background:"gray|color",pattern:"gray|color",mask:"gray"="1") -> "gray|color", "scatter", "Stamp matching fields; for 2..16 variants repeat pattern,mask with every mask required", "scatter_layout(7,20,.05,.2,360),0,1";
}
