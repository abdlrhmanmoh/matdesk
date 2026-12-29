use super::*;
use crate::Session;

fn run(session: &mut Session) -> Run<'_> {
    session.apply("height=gradient();base_color=rgb(.5,.2,.1);normal=normal(height,.02);ao=1;roughness=.4;metallic=0").unwrap();
    session.evaluate(&MAPS, 16, 7).unwrap()
}
#[test]
fn repeat_and_displace() {
    let mut session = Session::default();
    let run = run(&mut session);
    let mat = Material::new(&run).unwrap();
    let sample = |u, v| Taps::new([2, 3], u, v).scalar(Pixels::new(&[0., 0., 0., 0., 0., 1.], 6));
    assert_eq!(sample(0., 0.), 0.25);
    assert_eq!(sample(-0.25, 1.75), sample(0.75, -0.25));
    let left = mat.plane(0.25, 0.5, 1.);
    let right = mat.plane(0.75, 0.5, 1.);
    assert!(right.p[2] > left.p[2]);
    assert_eq!(mat.plane(0., 0., 3.).p[2], mat.plane(1., 1., 3.).p[2]);
    assert_eq!(left.mapped(Y), Y);
    let side = Vertex {
        n: X,
        t: mul(Z, -1.),
        ..left
    };
    assert_eq!(side.mapped(X), mul(Z, -1.));
    assert_eq!(side.mapped(Y), Y);
    assert_eq!(side.mapped(Z), X);
}
#[test]
fn near_wins_in_both_orders() {
    let mut session = Session::default();
    let run = run(&mut session);
    let mat = Material::new(&run).unwrap();
    for depths in [[1., 2.], [2., 1.]] {
        let mut rgb = vec![38; 48];
        let mut f = Frame::new(4, 0, &mut rgb);
        for z in depths {
            let mut vertex = mat.plane(0.5, 0.5, 1.);
            vertex.n = if z == 2. { Z } else { Y };
            f.triangle(
                [[0., 0., z], [0., 4., z], [4., 0., z]].map(|p| Vertex { p, ..vertex }),
                &mat,
            );
        }
        assert_eq!(f.depth[0], 2.);
        assert_eq!(f.rgb[0..3], mat.shade(mat.plane(0.5, 0.5, 1.)));
        assert_eq!(f.depth[15], f32::NEG_INFINITY);
    }
}
#[test]
fn sheet_matches_independent_views() {
    let mut session = Session::default();
    let run = run(&mut session);
    let mat = Material::new(&run).unwrap();
    let render = |v: View| mat.render(v, 48, v.camera()).unwrap();
    let sheet = render(View::Quad);
    for (k, v) in [View::Sphere, View::Cube, View::Plane, View::Tiled]
        .into_iter()
        .enumerate()
    {
        let image = render(v);
        assert!(image.iter().filter(|&&c| c != 38).count() > 1000);
        for (y, row) in image.as_chunks::<144>().0.iter().enumerate() {
            let start = (k / 2 * 48 + y) * 288 + k % 2 * 144;
            assert_eq!(row, &sheet[start..start + 144]);
        }
    }
    let mut cam = View::Cube.camera();
    cam.yaw += 20.;
    assert_ne!(render(View::Cube), mat.render(View::Cube, 48, cam).unwrap());
}
#[test]
fn bands_match_a_single_frame() {
    let mut session = Session::default();
    let run = run(&mut session);
    let mat = Material::new(&run).unwrap();
    // Two intersecting quads: visibility changes inside bands and across their edges.
    let quad = |z: [f32; 4]| {
        let corners = [[1., 1.], [15., 2.], [2., 14.], [13., 15.]];
        let vertex = |([x, y], z): ([f32; 2], f32)| Vertex {
            p: [x, y, z],
            u: x / 16.,
            ..mat.plane(0.5, y / 16., 1.)
        };
        (
            2,
            corners.into_iter().zip(z).map(vertex).collect::<Vec<_>>(),
        )
    };
    let patches = [quad([0., 2., 0., 2.]), quad([1.; 4])];
    let mut whole = vec![38; 3 * 16 * 16];
    mat.draw(&patches, Frame::new(16, 0, &mut whole));
    assert!(whole.iter().any(|&c| c != 38));
    for rows in [1, 3, 7] {
        let mut banded = vec![38; whole.len()];
        for (i, band) in banded.chunks_mut(3 * 16 * rows).enumerate() {
            mat.draw(&patches, Frame::new(16, i * rows, band));
        }
        assert_eq!(banded, whole);
    }
}
