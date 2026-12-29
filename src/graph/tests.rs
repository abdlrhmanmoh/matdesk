use super::*;
use crate::Session;

fn bits(value: &Value) -> Vec<u32> {
    match value {
        Value::Gray(f) => f.pixels().iter().map(|x| x.to_bits()).collect(),
        Value::Color(f) | Value::Normal(f) => f
            .pixels()
            .iter()
            .flat_map(|p| p.map(f32::to_bits))
            .collect(),
        _ => panic!("not a field"),
    }
}

/// Every kernel must produce, at every texel, what its one-texel shortcut returns.
#[test]
fn one_texel_shortcut_matches_full_kernels() {
    const CALLS: &str = "a+b a-b a*b invert(a) clamp(a,-.2,.4) levels(a,-1,1,2) \
        histogram_scan(a,.3,.2) histogram_scan(a,.3,0) edge_detect(a) edge_detect(a,3,.1) blur(a,.02) blur(a,.25) \
        slope_blur(a,b,.1,3) slope_blur(a,b,.1,3,min) slope_blur(a,b,.1,3,max) \
        slope_warp(a,b,.2) nearest_source(a,b) nearest_source(a,c) distance(a,.2) bevel(a,.3) \
        bevel(a,.3,outward,round,.5,b) bevel(a,.3,inward,linear,0,b) warp(a,b,b,.3) \
        directional_blur(a,.1,35) directional_blur(a,.1,90,2,min) flow_warp(a,b,a,.1,3) \
        directional_warp(a,b,.3,30) gradient_map(a,c,d) blend(a,b,a) blend(c,d,a) normal(a,.3) \
        height_mask(a,b,a) normal_mix(normal(a,.2),normal(b,.4),a) \
        normal(a,.3,sobel) channel(c,blue) rgb_channels(a,b,a) normal_decode(c) \
        normal_encode(normal(a,.2),down) normal_combine(normal(a,.2),normal(b,.4)) \
        ao(a,.3) curvature(a,.3) divide(a,b) power(a,2) min(a,b) max(a,b) abs(a) sqrt(a) \
        modulo(a,b) fract(a) floor(a) ceil(a) round(a) smoothstep(a,.1,.6) remap(a,0,1,-1,2) \
        quantize(a,5) auto_levels(a) histogram_range(a,.1,.6) histogram_compress(a,.2,.8) histogram_band(a,.2,.4,.2) \
        histogram_select(a,.3,.4) \
        curve(a,.3,.1,.7,.9) gradient_stops(a,0,c,1,d) grayscale(c) blend_mode(a,b,a,3) \
        blend_mode(c,d,a,10) transform2d(a,.1,.2,30,1.2,.7) transform2d(c,.1,.2,30,1.2,.7,2) \
        translate(a,.13,.2,2) rotate(a,33) rotate(a,33,.5,.5,1) scale(c,.7,1.3) mirror(a) \
        symmetry(a,3,2) skew(a,.3) polar(a) cartesian(a) tile(c,3,2) crop(a,.1,.2,.5,.6)";
    let (w, h) = (37, 26);
    for (a, b) in [(0.3, 0.7), (1., 0.), (-0., 0.1), (0., -0.), (0.51, -0.3)] {
        let mut s = Session::default();
        s.apply(&format!("a={a:?};b={b:?};c=rgb(.2,-0,.7);d=rgb(1,.1,0)"))
            .unwrap();
        for call in CALLS.split_whitespace() {
            s.apply(&format!("z={call}")).unwrap();
            let graph = s.graph();
            let shortcut = graph.evaluate(&["z"], w, h).unwrap();
            let mut dense = graph.evaluate(&["z"], w, h).unwrap();
            for name in ["a", "b", "c", "d"] {
                let plane = match dense.fields.get(name).map(AsRef::as_ref) {
                    Some(Value::Gray(f)) => {
                        Value::Gray(Field::new(w, h, f.pixels().to_vec()).unwrap())
                    }
                    Some(Value::Color(f)) => {
                        let c = f.pixels()[0];
                        Value::Color(RgbField::generate(w, h, |_| c).unwrap())
                    }
                    _ => continue,
                };
                dense.fields.insert(name, Arc::new(plane));
            }
            let full = graph.kernel(graph.indices["z"], w, h, &dense).unwrap();
            assert_eq!(
                bits(&shortcut.fields["z"]),
                bits(&full),
                "{call} a={a} b={b}"
            );
        }
    }
}
