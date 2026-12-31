//! Stamps that keep their distance: large ones first, small ones where room is left.
use super::Stamp;
use crate::mathlib::Math as _;
use crate::{Error, field::random};

pub(super) struct Plan {
    pub seed: u64,
    pub count: u32,
    pub min: f32,
    pub max: f32,
    pub degrees: f32,
    /// Free space between two stamps as a share of their radii. Below 0 they overlap.
    pub gap: f32,
    /// Share of small stamps: 0 spreads the sizes evenly.
    pub small: f32,
    /// 0 takes the first free place, 1 looks for the tightest.
    pub tight: f32,
}

/// Placed stamps of one range of sizes, in cells at least as large as the largest of them.
struct Shelf {
    /// Largest side in this range.
    largest: f64,
    cells: i64,
    stamps: Vec<Vec<[f64; 3]>>,
}

impl Shelf {
    fn new(largest: f64) -> Self {
        let cells = ((1. / largest).floor() as i64).clamp(1, 512);
        Self {
            largest,
            cells,
            stamps: vec![Vec::new(); (cells * cells) as usize],
        }
    }
    fn cell(&self, x: f64) -> i64 {
        ((x * self.cells as f64) as i64).min(self.cells - 1)
    }
    fn add(&mut self, at: [f64; 2], radius: f64) {
        let index = self.cell(at[1]) * self.cells + self.cell(at[0]);
        self.stamps[index as usize].push([at[0], at[1], radius]);
    }
    /// The largest radius at a place that still keeps the distance to these stamps, or
    /// `room` when none is nearer. `spread` is one plus the gap.
    fn room(&self, at: [f64; 2], mut room: f64, spread: f64) -> f64 {
        let reach = (self.largest * 0.5 + room) * spread;
        let steps = ((reach * self.cells as f64).ceil() as i64).min(self.cells / 2 + 1);
        let [x, y] = at.map(|x| self.cell(x));
        // In a small grid the same cell must not count from both sides.
        let span = if 2 * steps + 1 > self.cells {
            0..self.cells
        } else {
            -steps..steps + 1
        };
        for dy in span.clone() {
            for dx in span.clone() {
                let cell =
                    (y + dy).rem_euclid(self.cells) * self.cells + (x + dx).rem_euclid(self.cells);
                for [cx, cy, radius] in &self.stamps[cell as usize] {
                    let near = |a: f64, b: f64| {
                        let d = (a - b).abs();
                        d.min(1. - d)
                    };
                    let distance = near(at[0], *cx).m_hypot(near(at[1], *cy));
                    room = room.min(distance / spread - radius);
                    if room <= 0. {
                        return room;
                    }
                }
            }
        }
        room
    }
}

impl Plan {
    /// `place` gives the density and the share of the size at a place, both 0 to 1.
    pub fn stamps(
        &self,
        place: impl Fn([f64; 2]) -> Result<[f64; 2], Error>,
    ) -> Result<Vec<Stamp>, Error> {
        const TRIES: u64 = 48;
        let [min, max] = [self.min.min(self.max), self.max].map(f64::from);
        // Lanes of one candidate: 0 size, 1 turn, 2 choice, then three for each try.
        let lanes = 4 + 3 * TRIES;
        let draw = |i: u32, lane: u64| f64::from(random(self.seed, u64::from(i) * lanes + lane));
        let power = 1. + 4. * f64::from(self.small);
        let mut wanted: Vec<_> = (0..self.count)
            .map(|i| (min + (max - min) * draw(i, 0).m_powf(power), i))
            .collect();
        wanted.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        let spread = 1. + f64::from(self.gap);
        let looks = 1 + (f64::from(self.tight) * 15.).round() as usize;
        let mut shelves: Vec<Shelf> = Vec::new();
        let mut stamps = Vec::new();
        for (side, i) in wanted {
            let mut best: Option<([f64; 2], f64, f64)> = None;
            let mut found = 0;
            for t in 0..TRIES {
                let lane = 4 + 3 * t;
                let at = [draw(i, lane), draw(i, lane + 1)];
                let [density, share] = place(at)?;
                let radius = side * 0.5 * share;
                if draw(i, lane + 2) >= density || radius < min * 0.5 {
                    continue;
                }
                // Look a little further than needed, to tell a tight place from a wide one.
                let wide = radius * 2.;
                let mut room = wide;
                for shelf in &shelves {
                    room = shelf.room(at, room, spread);
                    if room < radius * 0.8 {
                        break;
                    }
                }
                // A little smaller than wanted is better than nothing.
                if room < radius * 0.8 || room < min * 0.5 {
                    continue;
                }
                let radius = radius.min(room);
                if best.is_none_or(|(_, _, other)| room / radius < other) {
                    best = Some((at, radius, room / radius));
                }
                found += 1;
                if found >= looks {
                    break;
                }
            }
            let Some((at, radius, _)) = best else {
                continue;
            };
            let largest = shelves.last().map_or(f64::MAX, |s| s.largest);
            if radius * 2. <= largest * 0.5 {
                shelves.push(Shelf::new(radius * 2.));
            }
            // A stamp that had to shrink may be smaller than those that follow.
            let shelf = shelves.iter_mut().rev().find(|s| s.largest >= radius * 2.);
            shelf.expect("sizes only fall").add(at, radius);
            let (sin, cos) = (f64::from(self.degrees) * draw(i, 1))
                .to_radians()
                .m_sin_cos();
            stamps.push(Stamp {
                sin,
                cos,
                choice: draw(i, 2),
                ..Stamp::new(i, at, radius * 2., [self.count, 1, self.count])
            });
        }
        Ok(stamps)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(gap: f32) -> Plan {
        Plan {
            seed: 5,
            count: 3000,
            min: 0.01,
            max: 0.12,
            degrees: 360.,
            gap,
            small: 0.5,
            tight: 0.5,
        }
    }
    #[test]
    fn stamps_keep_their_distance_across_the_border() {
        let stamps = plan(0.1).stamps(|_| Ok([1., 1.])).unwrap();
        assert!(stamps.len() > 400, "{}", stamps.len());
        let near = |a: f64, b: f64| (a - b).abs().min(1. - (a - b).abs());
        for (i, a) in stamps.iter().enumerate() {
            for b in &stamps[..i] {
                let distance =
                    near(a.center[0], b.center[0]).m_hypot(near(a.center[1], b.center[1]));
                assert!(distance >= (a.side + b.side) * 0.5 * 1.1 - 1e-9);
            }
        }
        let covered: f64 = stamps
            .iter()
            .map(|s| s.side * s.side * std::f64::consts::FRAC_PI_4)
            .sum();
        assert!(covered > 0.55, "{covered}");
    }
    #[test]
    fn overlap_and_maps_are_followed() {
        let area = |gap| -> f64 {
            let stamps = plan(gap).stamps(|_| Ok([1., 1.])).unwrap();
            stamps.iter().map(|s| s.side * s.side).sum()
        };
        assert!(area(-0.4) > 1.5 * area(0.));
        let half = plan(0.)
            .stamps(|[x, _]| Ok([f64::from(x < 0.5), 0.5]))
            .unwrap();
        assert!(half.iter().all(|s| s.center[0] < 0.5 && s.side <= 0.06));
    }
}
