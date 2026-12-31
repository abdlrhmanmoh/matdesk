//! Changes to the placements of a finished layout. Each one is a step of its own with its
//! own seed and map, so they work on grids, scatters, rings and curves alike.
use super::{Stamp, turn};
use crate::constraints::{
    DEGREES, NONNEGATIVE, NumberRange, SIGNED_DEGREES, STAMP_SHIFT, STAMP_SIZE, UNIT_INTERVAL,
    VARIANT_COUNT,
};
use crate::mathlib::Math as _;
use crate::{Error, Field, LayoutChange, StampOrder, StampTest, StampValue, field::random};

/// How far apart, in tiles, a slope is measured.
const REACH: f64 = 1. / 64.;
/// Stamps that cover a tile more often than this are a mistake, and a slow one.
const COVER: f64 = 256.;

impl LayoutChange {
    pub(crate) fn numbers(&self) -> Vec<f32> {
        match *self {
            Self::Move {
                shift: [x, y],
                stagger: [rows, columns],
                jitter: [loose_x, loose_y],
                slide: [slide_x, slide_y],
                distance,
                degrees,
                descend,
            } => vec![
                x, y, rows, columns, loose_x, loose_y, slide_x, slide_y, distance, degrees, descend,
            ],
            Self::Size {
                scale: [x, y],
                random,
                random_axis: [random_x, random_y],
                ..
            } => vec![x, y, random, random_x, random_y],
            Self::Turn {
                degrees,
                random,
                step,
                map_degrees,
                flip: [flip_x, flip_y],
            } => vec![degrees, random, step, map_degrees, flip_x, flip_y],
            Self::Keep { above, random, .. } => vec![above, random],
            Self::Level { level, random, .. } => vec![level, random],
            Self::Pick { .. } | Self::Order { .. } => vec![],
        }
    }
    pub(crate) fn valid(&self) -> bool {
        let all = |range: NumberRange, values: &[f32]| {
            values.iter().all(|&v| range.contains(f64::from(v)))
        };
        match *self {
            Self::Move {
                shift,
                stagger,
                jitter,
                slide,
                distance,
                degrees,
                descend,
            } => {
                all(STAMP_SHIFT, &[shift, stagger, jitter, slide].concat())
                    && all(STAMP_SHIFT, &[distance, descend])
                    && all(SIGNED_DEGREES, &[degrees])
            }
            Self::Size {
                scale,
                random,
                random_axis: [x, y],
                axis,
                ..
            } => all(STAMP_SIZE, &scale) && all(UNIT_INTERVAL, &[random, x, y]) && axis <= 2,
            Self::Turn {
                degrees,
                random,
                step,
                map_degrees,
                flip,
            } => {
                all(SIGNED_DEGREES, &[degrees, map_degrees])
                    && all(DEGREES, &[random, step])
                    && all(UNIT_INTERVAL, &flip)
            }
            Self::Keep { random, .. } => all(UNIT_INTERVAL, &[random]),
            Self::Pick { by, count } => {
                !matches!(by, StampOrder::Reverse | StampOrder::Size)
                    && VARIANT_COUNT.contains(f64::from(count))
            }
            Self::Order { by } => !matches!(by, StampOrder::Column | StampOrder::Row),
            Self::Level { level, random, .. } => {
                all(NONNEGATIVE, &[level]) && all(UNIT_INTERVAL, &[random])
            }
        }
    }
}

/// Keeps the draws of each kind of change apart from the others and from the layout's.
fn salt(change: &LayoutChange) -> u64 {
    0x6164_6a75_7374_0000
        | match change {
            LayoutChange::Move { .. } => 1,
            LayoutChange::Size { .. } => 2,
            LayoutChange::Turn { .. } => 3,
            LayoutChange::Keep { .. } => 4,
            LayoutChange::Pick { .. } => 5,
            LayoutChange::Order { .. } => 6,
            LayoutChange::Level { .. } => 7,
        }
}

impl Stamp {
    /// Center in tile UV.
    fn uv(&self) -> [f64; 2] {
        [0, 1].map(|a| self.center[a] / f64::from(self.cells[a]))
    }
    /// Area in tiles.
    fn area(&self) -> f64 {
        self.side * self.side * self.stretch[0] * self.stretch[1]
            / (f64::from(self.cells[0]) * f64::from(self.cells[1]))
    }
    fn spin(&mut self, [sin, cos]: [f64; 2]) {
        (self.sin, self.cos) = (
            self.sin * cos + self.cos * sin,
            self.cos * cos - self.sin * sin,
        );
    }
}

/// Unit vector down the steepest slope of a map, or nothing where it is level.
fn downhill(map: Option<&Field>, [u, v]: [f64; 2]) -> Result<Option<[f64; 2]>, Error> {
    let Some(map) = map else { return Ok(None) };
    let rise = |du: f64, dv: f64| -> Result<f64, Error> {
        let ahead = f64::from(map.sample(u + du, v + dv)?);
        Ok(ahead - f64::from(map.sample(u - du, v - dv)?))
    };
    let [x, y] = [rise(REACH, 0.)?, rise(0., REACH)?];
    let length = x.m_hypot(y);
    Ok((length > 1e-6).then(|| [-x / length, -y / length]))
}

/// Position in a series as a value from 0 to 1.
fn share(index: u32, count: u32) -> f64 {
    f64::from(index) / f64::from(count.max(2) - 1)
}

/// One number per stamp, all in 0..1 except the level.
pub(super) fn value(stamps: &[Stamp], what: StampValue) -> Vec<f32> {
    let widest = stamps.iter().map(Stamp::area).fold(0., f64::max);
    let read = |s: &Stamp| match what {
        StampValue::Order => share(s.id, s.series[2]),
        StampValue::Column => share(s.place[0], s.series[0]),
        StampValue::Row => share(s.place[1], s.series[1]),
        StampValue::X => s.uv()[0],
        StampValue::Y => s.uv()[1],
        StampValue::Size => (s.area() / widest).sqrt(),
        StampValue::Turn => (s.sin.m_atan2(s.cos).to_degrees() / 360.).rem_euclid(1.),
        StampValue::Level => s.level,
        StampValue::Variant => s.choice,
    };
    stamps.iter().map(|s| read(s) as f32).collect()
}

pub(super) fn apply(
    stamps: &[Stamp],
    change: &LayoutChange,
    seed: u64,
    map: Option<&Field>,
    slope: Option<&Field>,
) -> Result<Vec<Stamp>, Error> {
    let seed = seed ^ salt(change);
    let draw = |s: &Stamp, lane: u64| f64::from(random(seed, u64::from(s.id) * 8 + lane));
    let read = |s: &Stamp, neutral: f64| -> Result<f64, Error> {
        let [u, v] = s.uv();
        map.map_or(Ok(neutral), |m| Ok(f64::from(m.sample(u, v)?)))
    };
    let mut out = stamps.to_vec();
    match *change {
        LayoutChange::Move {
            shift,
            stagger,
            jitter,
            slide,
            distance,
            degrees,
            descend,
        } => {
            let (sin, cos) = turn(f64::from(degrees));
            for s in &mut out {
                let push = f64::from(distance) * read(s, 0.)?;
                let fall = downhill(slope, s.uv())?.unwrap_or([0.; 2]);
                for (a, way) in [cos, sin].into_iter().enumerate() {
                    // The row decides about sideways moves, the column about vertical ones.
                    let line = s.place[1 - a];
                    let key = 1 << 40 | u64::from(line) << 1 | a as u64;
                    let by = f64::from(shift[a])
                        + f64::from(stagger[a]) * f64::from(line % 2)
                        + f64::from(jitter[a]) * (draw(s, a as u64) - 0.5)
                        + f64::from(slide[a]) * (f64::from(random(seed, key)) - 0.5)
                        + push * way
                        + f64::from(descend) * fall[a];
                    let cells = f64::from(s.cells[a]);
                    let unit = cells / f64::from(s.unit[a]);
                    s.center[a] = (s.center[a] + by * unit).rem_euclid(cells);
                }
            }
        }
        LayoutChange::Size {
            scale,
            random,
            random_axis,
            axis,
            square,
        } => {
            for s in &mut out {
                let map = read(s, 1.)?.max(0.);
                let all = 1. - f64::from(random) * draw(s, 0);
                for (a, &random) in random_axis.iter().enumerate() {
                    let mapped = axis == 0 || usize::from(axis) == a + 1;
                    s.stretch[a] *= f64::from(scale[a])
                        * all
                        * (1. - f64::from(random) * draw(s, 1 + a as u64))
                        * if mapped { map } else { 1. };
                }
                if square && s.cells != [1, 1] {
                    s.side /= f64::from(s.cells[0].max(s.cells[1]));
                    s.center = s.uv();
                    s.cells = [1, 1];
                }
            }
        }
        LayoutChange::Turn {
            degrees,
            random,
            step,
            map_degrees,
            flip,
        } => {
            for s in &mut out {
                if let Some([x, y]) = downhill(slope, s.uv())? {
                    (s.sin, s.cos) = (-x, y);
                }
                let mut loose = f64::from(random) * (draw(s, 0) - 0.5);
                if step > 0. {
                    loose = (loose / f64::from(step)).round() * f64::from(step);
                }
                let mapped = f64::from(map_degrees) * read(s, 0.)?;
                let (sin, cos) = turn(f64::from(degrees) + loose + mapped);
                s.spin([sin, cos]);
                for (a, &share) in flip.iter().enumerate() {
                    s.flip[a] ^= draw(s, 1 + a as u64) < f64::from(share);
                }
            }
        }
        LayoutChange::Keep {
            above,
            random,
            test,
        } => {
            let inside = |s: &Stamp| -> Result<bool, Error> {
                let Some(map) = map else { return Ok(true) };
                let high = |u: f64, v: f64| Ok(map.sample(u, v)? > above);
                if test == StampTest::Center {
                    let [u, v] = s.uv();
                    return high(u, v);
                }
                let whole = test == StampTest::Inside;
                for i in 0..25 {
                    let [x, y] = [0, 1].map(|a| {
                        let at = f64::from([i % 5, i / 5][a]) / 4. - 0.5;
                        at * s.side * s.stretch[a]
                    });
                    let at = [x * s.cos - y * s.sin, x * s.sin + y * s.cos];
                    let [u, v] = [0, 1].map(|a| (s.center[a] + at[a]) / f64::from(s.cells[a]));
                    if high(u, v)? != whole {
                        return Ok(!whole);
                    }
                }
                Ok(whole)
            };
            let mut kept = Vec::new();
            for s in out {
                if draw(&s, 0) >= f64::from(random) && inside(&s)? {
                    kept.push(s);
                }
            }
            return Ok(kept);
        }
        LayoutChange::Pick { by, count } => {
            for s in &mut out {
                let turn = |i: u32| (f64::from(i % count) + 0.5) / f64::from(count);
                s.choice = match by {
                    StampOrder::Random => draw(s, 0),
                    StampOrder::Order => turn(s.id),
                    StampOrder::Column => turn(s.place[0]),
                    StampOrder::Row => turn(s.place[1]),
                    StampOrder::Map => read(s, 0.)?.clamp(0., 1. - f64::EPSILON),
                    StampOrder::Reverse | StampOrder::Size => unreachable!("not a way to pick"),
                };
            }
        }
        LayoutChange::Order { by } => match by {
            StampOrder::Reverse => out.reverse(),
            // Small ones end up on top.
            StampOrder::Size => out.sort_by(|a, b| b.area().total_cmp(&a.area())),
            StampOrder::Random => out.sort_by(|a, b| draw(a, 0).total_cmp(&draw(b, 0))),
            _ => {
                let keys: Vec<_> = out.iter().map(|s| read(s, 0.)).collect::<Result<_, _>>()?;
                let mut keyed: Vec<_> = keys.into_iter().zip(out).collect();
                keyed.sort_by(|a, b| a.0.total_cmp(&b.0));
                out = keyed.into_iter().map(|(_, s)| s).collect();
            }
        },
        LayoutChange::Level { level, random, by } => {
            let ramp = by.map(|by| value(stamps, by));
            for (i, s) in out.iter_mut().enumerate() {
                let ramp = ramp.as_ref().map_or(1., |r| f64::from(r[i]));
                let loose = 1. - f64::from(random) * draw(s, 0);
                s.level *= f64::from(level) * loose * ramp * read(s, 1.)?;
            }
        }
    }
    out.retain(|s| s.side * s.stretch[0] * s.stretch[1] > 0.);
    if out.iter().map(Stamp::area).sum::<f64>() > COVER {
        return Err(Error::InvalidParameter(
            "the stamps would cover the tile more than 256 times; make them smaller or fewer",
        ));
    }
    Ok(out)
}
