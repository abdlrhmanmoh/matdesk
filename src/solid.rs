//! Solid pieces that fall on a pile: each is turned in space, comes to rest on what lies
//! below it and is seen from above.
use crate::{
    Error, Field, Node, Regions, Run, parallel,
    pbr::{RgbField, Value},
};

mod form;
mod pile;
mod strand;

pub(crate) use form::Solid;
pub(crate) use pile::Pile;
pub use strand::Fibers;

type V3 = [f64; 3];
/// Rows of a rotation.
type Turn = [V3; 3];

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn apply(turn: &Turn, p: V3) -> V3 {
    turn.map(|row| dot(row, p))
}
fn then(first: &Turn, next: &Turn) -> Turn {
    next.map(|row| std::array::from_fn(|j| (0..3).map(|k| row[k] * first[k][j]).sum()))
}
/// Around an axis of length 1, by radians.
fn around(axis: V3, angle: f64) -> Turn {
    let (s, c) = angle.sin_cos();
    let [x, y, z] = axis;
    let k = 1. - c;
    [
        [c + x * x * k, x * y * k - z * s, x * z * k + y * s],
        [y * x * k + z * s, c + y * y * k, y * z * k - x * s],
        [z * x * k - y * s, z * y * k + x * s, c + z * z * k],
    ]
}

/// A solid as the graph describes it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SolidShape {
    Stone {
        faces: u32,
        soft: f32,
        rough: f32,
        lumps: f32,
        long: f32,
        flat: f32,
    },
    /// A thin sheet with the outline of a mask.
    Sheet {
        curl: f32,
        cup: f32,
        fold: f32,
        twist: f32,
        wave: f32,
        thick: f32,
    },
    Rod {
        thin: f32,
        bend: f32,
        taper: f32,
        knots: f32,
        shoots: u32,
        rough: f32,
    },
    /// A profile turned around the upright middle of the tile.
    Turned,
    /// An outline cut out of a plate.
    Cut { thick: f32, bevel: f32, hole: f32 },
}
impl SolidShape {
    pub(crate) fn valid(&self) -> bool {
        use crate::constraints::{POSITIVE, ROD_SHOOTS, ROD_WIDTH, SOLID_FACES, UNIT_INTERVAL};
        let shares = |values: &[f32]| values.iter().all(|x| UNIT_INTERVAL.contains(f64::from(*x)));
        match *self {
            Self::Stone { faces, .. } => {
                SOLID_FACES.contains(f64::from(faces)) && shares(&self.numbers())
            }
            Self::Sheet { .. } => shares(&self.numbers()),
            Self::Rod { thin, shoots, .. } => {
                ROD_WIDTH.contains(f64::from(thin))
                    && ROD_SHOOTS.contains(f64::from(shoots))
                    && shares(&self.numbers()[1..])
            }
            Self::Turned => true,
            Self::Cut { thick, bevel, hole } => {
                POSITIVE.contains(f64::from(thick)) && shares(&[bevel, hole])
            }
        }
    }
    pub(crate) fn numbers(&self) -> Vec<f32> {
        match *self {
            Self::Stone {
                soft,
                rough,
                lumps,
                long,
                flat,
                ..
            } => vec![soft, rough, lumps, long, flat],
            Self::Sheet {
                curl,
                cup,
                fold,
                twist,
                wave,
                thick,
            } => vec![curl, cup, fold, twist, wave, thick],
            Self::Rod {
                thin,
                bend,
                taper,
                knots,
                rough,
                ..
            } => vec![thin, bend, taper, knots, rough],
            Self::Turned => vec![],
            Self::Cut { thick, bevel, hole } => vec![thick, bevel, hole],
        }
    }
}

/// How pieces come to lie.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PilePlan {
    pub seed: u64,
    /// Height of the ground where its map is 1, in tile widths.
    pub scale: f32,
    /// Most degrees a piece leans to any side.
    pub tilt: f32,
    /// Share of a piece's footprint that sinks into what lies below.
    pub sink: f32,
    /// How surely a piece finds a side on which it stays down.
    pub steady: f32,
    /// How far a piece takes over the slope below it.
    pub lean: f32,
    /// How far a piece slides to a lower place, as a share of its size.
    pub settle: f32,
    /// Share of the pieces that lie upside down.
    pub flip: f32,
    /// Samples per texel along each side.
    pub samples: u32,
}

/// What `pile_map` reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PileShow {
    Height,
    /// Height over the level that leaves a share of the tile below it.
    Above,
    Mask,
    X,
    Y,
    Z,
    /// Number of the pile that the piece fell with, from 1.
    Layer,
    /// Number of its solid, from 1.
    Solid,
    /// Random numbers of each piece.
    Tone,
    Kind,
}

/// The size at which piles come to rest: that of the usual export, in the proportions of
/// the tile.
pub(crate) fn still_size(dims: [u32; 2]) -> [u32; 2] {
    const LONGEST: u64 = 2048;
    let most = u64::from(dims[0].max(dims[1]));
    dims.map(|n| ((u64::from(n) * LONGEST + most / 2) / most).max(1) as u32)
}

fn below<'a>(run: &'a Run, onto: &str) -> pile::Onto<'a> {
    match run.get(onto) {
        Some(ground) => pile::Onto::Ground(ground),
        None => pile::Onto::Pile(run.pile(onto)),
    }
}

pub(crate) fn evaluate(node: &Node, w: u32, h: u32, run: &Run) -> Result<Value, Error> {
    match node {
        Node::Solid {
            shape,
            seed,
            outline,
            relief,
        } => {
            let gray = |key: &Option<String>| key.as_deref().map(|k| run.get(k).unwrap());
            Ok(Value::Solid(Solid::new(
                *shape,
                *seed,
                |from| match from {
                    form::From::Mask => Ok(form::Outline::Mask(
                        gray(outline).unwrap().clone(),
                        gray(relief).cloned(),
                    )),
                    form::From::Path => {
                        let path = run.path(outline.as_deref().unwrap());
                        Ok(form::Outline::Line(path.points().to_vec()))
                    }
                },
            )?))
        }
        Node::SolidJoin { a, b, place } => Ok(Value::Solid(Solid::join(
            run.solid(a),
            run.solid(b),
            *place,
        ))),
        Node::Pile {
            layout,
            onto,
            solids,
            plan,
        } => {
            // Without a run at the one size this is that size, or a check of its own.
            let still = run.still.as_deref().unwrap_or(run);
            let drawn: Vec<_> = solids.iter().map(|key| run.solid(key)).collect();
            let still = pile::Still {
                stamps: still.layout(layout),
                solids: solids.iter().map(|key| still.solid(key)).collect(),
                onto: still.contains(onto).then(|| below(still, onto)),
            };
            Pile::new([w, h], &still, below(run, onto), &drawn, plan).map(Value::Pile)
        }
        Node::Fibers {
            onto,
            density,
            flow,
            long,
            plan,
            samples,
        } => {
            let onto = below(run, onto);
            let gray = |key: &'_ Option<String>| key.as_deref().map(|k| run.get(k).unwrap());
            let maps = strand::Maps {
                density: gray(density),
                flow: gray(flow),
                long: gray(long),
            };
            Pile::grow([w, h], onto, plan, &maps, *samples).map(Value::Pile)
        }
        Node::PileMap {
            pile,
            show,
            full,
            fill,
        } => {
            let pile = run.pile(pile);
            let full = f64::from(*full);
            let (floor, room) = match show {
                PileShow::Above => {
                    let (floor, top) = pile.levels(f64::from(*fill));
                    (floor, full.max(top - floor))
                }
                _ => (0., full),
            };
            // Mean over the samples of a texel, or over those that show a piece.
            let mean = |i: usize, all: bool, read: &dyn Fn(usize) -> f64| {
                let (mut sum, mut count) = (0., 0.);
                for k in pile.under(i).filter(|k| all || pile.labels[*k] != 0) {
                    sum += read(k);
                    count += 1.;
                }
                (sum / f64::max(count, 1.)) as f32
            };
            let piece = |k: usize| pile.pieces[pile.labels[k] as usize - 1];
            let random = |k: usize, seed| f64::from(crate::field::random(seed, piece(k).key));
            let place = |i, c: usize| mean(i, false, &|k| f64::from(pile.place(k)[c]));
            Field::parallel(w, h, |i| match show {
                PileShow::Height | PileShow::Above => {
                    mean(i, true, &|k| (f64::from(pile.height[k]) - floor) / room)
                }
                PileShow::Mask => mean(i, true, &|k| f64::from(u8::from(pile.labels[k] != 0))),
                PileShow::X => place(i, 0),
                PileShow::Y => place(i, 1),
                PileShow::Z => place(i, 2),
                PileShow::Tone => mean(i, false, &|k| random(k, 3)),
                PileShow::Kind => mean(i, false, &|k| random(k, 7)),
                PileShow::Layer | PileShow::Solid => {
                    let k = pile.middle(i);
                    match pile.labels[k] {
                        0 => 0.,
                        _ if *show == PileShow::Solid => 1. + piece(k).variant as f32,
                        _ => 1. + piece(k).layer as f32,
                    }
                }
            })
            .map(Value::Gray)
        }
        Node::PilePieces(pile) => {
            let pile = run.pile(pile);
            let key = |label: u32| pile.pieces[label as usize - 1].key;
            Ok(Value::Region(Regions::label(
                [w, h],
                (0..w as usize * h as usize)
                    .map(|i| pile.labels[pile.middle(i)])
                    .collect(),
                key,
            )))
        }
        Node::PilePaint {
            pile,
            back,
            pictures,
        } => {
            let pile = run.pile(pile);
            let choice = |i: usize| match pile.labels[i] {
                0 => None,
                label => Some(pile.pieces[label as usize - 1].variant as usize % pictures.len()),
            };
            if let Some(back) = run.get(back) {
                let fields: Vec<_> = pictures.iter().map(|key| run.get(key).unwrap()).collect();
                return Field::parallel(w, h, |i| {
                    let (mut sum, mut count) = (0., 0.);
                    for k in pile.under(i) {
                        sum += match choice(k) {
                            None => back.pixels()[i],
                            Some(n) => form::clamped(fields[n], pile.place(k)),
                        };
                        count += 1.;
                    }
                    sum / count
                })
                .map(Value::Gray);
            }
            let back = run.color(back).unwrap();
            let colors: Vec<_> = pictures.iter().map(|key| run.color(key).unwrap()).collect();
            RgbField::parallel(w, h, |i| {
                let (mut sum, mut count) = ([0.; 3], 0.);
                for k in pile.under(i) {
                    let color = match choice(k) {
                        None => back.pixels()[i],
                        Some(n) => {
                            let color = colors[n];
                            let read = |x: usize, y: usize| color.pixels()[y * w as usize + x];
                            form::between([w, h], pile.place(k), read)
                        }
                    };
                    sum = std::array::from_fn(|c| sum[c] + color[c]);
                    count += 1.;
                }
                sum.map(|c| c / count)
            })
            .map(Value::Color)
        }
        _ => unreachable!("not a solid"),
    }
}
