//! Read-only operations on labels. No extra planes retained by flood_fill.
use super::{RegionStatistic, Regions};
use crate::mathlib::Math as _;
use crate::{Error, Field, field::Filter, stone::neighbors};

impl Regions {
    fn paint(&self, mut value: impl FnMut(usize) -> f32) -> Result<Field, Error> {
        let [w, h] = self.dims;
        Field::generate(w, h, |i| match self.labels[i] {
            0 => 0.,
            label => value(label as usize - 1),
        })
    }

    /// One value per region, looked up by its identity.
    pub(crate) fn paint_keys(&self, value: impl Fn(u64) -> f32) -> Result<Field, Error> {
        let values: Vec<_> = self.keys.iter().map(|&key| value(key)).collect();
        self.paint(|k| values[k])
    }

    pub(crate) fn area(&self) -> Result<Field, Error> {
        let mut sizes = vec![0u32; self.count()];
        for &label in &self.labels {
            if label != 0 {
                sizes[label as usize - 1] += 1;
            }
        }
        self.paint(|k| (f64::from(sizes[k]) / self.labels.len() as f64) as f32)
    }

    pub(crate) fn stat(&self, source: &Field, mode: RegionStatistic) -> Result<Field, Error> {
        use RegionStatistic::*;
        let pixels = source.pixels();
        let mut totals = vec![(0_f64, 0_u32); self.count()];
        for (i, &label) in self.labels.iter().enumerate() {
            if label == 0 {
                continue;
            }
            let (acc, n) = &mut totals[label as usize - 1];
            let x = f64::from(pixels[i]);
            *acc = match mode {
                _ if *n == 0 => x,
                Mean => *acc + x,
                Min => acc.min(x),
                Max => acc.max(x),
                Middle => unreachable!("read at one place"),
            };
            *n += 1;
        }
        if mode == Mean {
            for (sum, n) in &mut totals {
                *sum /= f64::from(*n);
            }
        }
        self.paint(|k| totals[k].0 as f32)
    }

    pub(crate) fn gradient(&self, degrees: f32) -> Result<Field, Error> {
        let (dy, dx) = f64::from(degrees).to_radians().m_sin_cos();
        let span = dx.abs() + dy.abs();
        self.local(|u, v| Ok((0.5 + (dx * (u - 0.5) + dy * (v - 0.5)) / span) as f32))
    }

    pub(crate) fn map(&self, pattern: &Field, filter: Filter) -> Result<Field, Error> {
        self.local(|u, v| pattern.sample_with(u, v, filter))
    }

    // Walk each component in an unwrapped coordinate frame. A conflicting position
    // means a loop winds around that axis; use the tile frame on that axis only.
    fn local(&self, sample: impl Fn(f64, f64) -> Result<f32, Error>) -> Result<Field, Error> {
        let [width, height] = self.dims;
        if self.count() == 0 {
            return Field::constant(width, height, 0.);
        }
        let w = width as usize;
        let mut output = vec![0.; self.labels.len()];
        let mut pos = vec![[i64::MIN; 2]; self.labels.len()];
        let mut queue = Vec::new();
        for (start, &label) in self.labels.iter().enumerate() {
            if label == 0 || pos[start][0] != i64::MIN {
                continue;
            }
            let mut lo = [0; 2];
            let mut hi = [0; 2];
            let mut winds = [false; 2];
            queue.clear();
            queue.push(start);
            pos[start] = [0, 0];
            let mut head = 0;
            while head < queue.len() {
                let i = queue[head];
                head += 1;
                let [x, y] = pos[i];
                let steps = [[x - 1, y], [x + 1, y], [x, y - 1], [x, y + 1]];
                for (j, p) in neighbors(i, w, self.labels.len()).into_iter().zip(steps) {
                    if self.labels[j] != label {
                        continue;
                    }
                    if pos[j][0] == i64::MIN {
                        queue.push(j);
                        pos[j] = p;
                        for a in 0..2 {
                            lo[a] = lo[a].min(p[a]);
                            hi[a] = hi[a].max(p[a]);
                        }
                    } else {
                        for a in 0..2 {
                            winds[a] |= pos[j][a] != p[a];
                        }
                    }
                }
            }
            for &i in &queue {
                let coord = |a: usize, global: usize| {
                    if winds[a] {
                        (global as f64 + 0.5) / f64::from(self.dims[a])
                    } else {
                        ((pos[i][a] - lo[a]) as f64 + 0.5) / (hi[a] - lo[a] + 1) as f64
                    }
                };
                output[i] = sample(coord(0, i % w), coord(1, i / w))?;
            }
        }
        Field::new(width, height, output)
    }
}
