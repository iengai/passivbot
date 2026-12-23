//! Minute prices of one pair, ordered by timestamp. Consecutive minutes share
//! one run, so a 90-day window costs 8 bytes a minute; every other operation
//! behaves as `BTreeMap<i64, f64>` does.

use std::collections::BTreeMap;
use std::ops::RangeInclusive;

const STEP: i64 = 60_000;

#[derive(Clone, Debug, PartialEq)]
struct Run {
    start: i64,
    values: Vec<f64>,
}

impl Run {
    fn at(&self, index: usize) -> i64 {
        self.start + index as i64 * STEP
    }
    fn last(&self) -> i64 {
        self.at(self.values.len() - 1)
    }
    /// The number of samples before `t`.
    fn before(&self, t: i64) -> usize {
        if t <= self.start {
            0
        } else {
            (((t - self.start - 1) / STEP + 1) as usize).min(self.values.len())
        }
    }
}

/// Runs are non-empty and strictly ordered: a run ends before the next starts.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct MinuteSeries {
    runs: Vec<Run>,
}

impl MinuteSeries {
    pub fn len(&self) -> usize {
        self.runs.iter().map(|r| r.values.len()).sum()
    }
    pub fn is_empty(&self) -> bool {
        self.runs.is_empty()
    }
    pub fn iter(&self) -> impl Iterator<Item = (i64, f64)> + '_ {
        self.range(i64::MIN..=i64::MAX)
    }
    pub fn range(&self, bounds: RangeInclusive<i64>) -> impl Iterator<Item = (i64, f64)> + '_ {
        let (from, to) = bounds.into_inner();
        let first = self.runs.partition_point(|r| r.last() < from);
        self.runs[first..]
            .iter()
            .take_while(move |r| r.start <= to)
            .flat_map(move |r| {
                let end = to
                    .checked_add(1)
                    .map_or(r.values.len(), |next| r.before(next));
                (r.before(from)..end).map(move |i| (r.at(i), r.values[i]))
            })
    }
    /// The last sample at or before `t`.
    pub fn at_or_before(&self, t: i64) -> Option<f64> {
        let run = &self.runs[self.runs.partition_point(|r| r.start <= t).checked_sub(1)?];
        let index = ((t - run.start) / STEP) as usize;
        Some(run.values[index.min(run.values.len() - 1)])
    }
    pub fn get(&self, t: i64) -> Option<f64> {
        let (run, index) = self.position(t)?;
        Some(self.runs[run].values[index])
    }
    fn position(&self, t: i64) -> Option<(usize, usize)> {
        let run = self.runs.partition_point(|r| r.start <= t).checked_sub(1)?;
        let offset = t - self.runs[run].start;
        let index = (offset / STEP) as usize;
        (offset % STEP == 0 && index < self.runs[run].values.len()).then_some((run, index))
    }
    fn append(&mut self, t: i64, price: f64) {
        match self.runs.last_mut() {
            Some(run) if run.last() + STEP == t => {
                if run.values.len() == run.values.capacity() {
                    // An hour at a time: doubling would hold twice the window.
                    run.values.reserve_exact(60);
                }
                run.values.push(price);
            }
            _ => self.runs.push(Run {
                start: t,
                values: vec![price],
            }),
        }
    }
    /// Insert or replace samples, later ones winning.
    pub fn extend(&mut self, samples: impl IntoIterator<Item = (i64, f64)>) {
        let mut samples = samples.into_iter();
        while let Some((t, price)) = samples.next() {
            if self.runs.last().is_none_or(|r| r.last() < t) {
                self.append(t, price);
            } else if let Some((run, index)) = self.position(t) {
                self.runs[run].values[index] = price;
            } else {
                // A sample between two held ones: rebuild once for the rest.
                let mut all: BTreeMap<i64, f64> = self.iter().collect();
                all.insert(t, price);
                all.extend(samples);
                *self = all.into_iter().collect();
                return;
            }
        }
        for run in &mut self.runs {
            if run.values.capacity() > run.values.len() + 60 {
                run.values.shrink_to_fit();
            }
        }
    }
    pub fn retain(&mut self, keep: impl Fn(i64) -> bool) {
        if !self.iter().all(|(t, _)| keep(t)) {
            *self = self.iter().filter(|(t, _)| keep(*t)).collect();
        }
    }
}

impl FromIterator<(i64, f64)> for MinuteSeries {
    /// From samples in timestamp order.
    fn from_iter<I: IntoIterator<Item = (i64, f64)>>(samples: I) -> Self {
        let mut series = Self::default();
        for (t, price) in samples {
            series.append(t, price);
        }
        for run in &mut series.runs {
            run.values.shrink_to_fit();
        }
        series
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn behaves_as_the_ordered_map_does() {
        let mut seed = 1u64;
        let mut next = |n: u64| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            (seed >> 33) % n
        };
        for _ in 0..300 {
            let (mut map, mut series) = (BTreeMap::new(), MinuteSeries::default());
            for _ in 0..next(12) {
                let base = next(40) as i64 * STEP - 5 * STEP;
                let off = if next(4) == 0 { next(60_000) as i64 } else { 0 };
                let mut batch: Vec<(i64, f64)> = Vec::new();
                for i in 0..next(30) as i64 {
                    if next(9) != 0 {
                        batch.push((base + off + i * STEP, next(1000) as f64));
                    }
                }
                map.extend(batch.iter().copied());
                series.extend(batch);
                if next(5) == 0 {
                    let (a, b) = (next(40) as i64 * STEP, next(50) as i64 * STEP + 1);
                    map.retain(|t, _| *t < a || *t > b);
                    series.retain(|t| t < a || t > b);
                }
                assert_eq!(
                    series.iter().collect::<Vec<_>>(),
                    map.clone().into_iter().collect::<Vec<_>>()
                );
                assert_eq!(
                    (series.len(), series.is_empty()),
                    (map.len(), map.is_empty())
                );
                for _ in 0..20 {
                    let t = next(80) as i64 * 30_000 - 6 * STEP + next(2) as i64;
                    assert_eq!(series.get(t), map.get(&t).copied());
                    assert_eq!(
                        series.at_or_before(t),
                        map.range(..=t).next_back().map(|(_, p)| *p)
                    );
                    let u = t + next(3_000_000) as i64;
                    assert!(series
                        .range(t..=u)
                        .eq(map.range(t..=u).map(|(t, p)| (*t, *p))));
                }
            }
        }
    }
}
