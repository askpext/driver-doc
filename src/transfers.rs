//! Session-only transfer receipts and bounded rate samples.
use crate::file_ops::{Job, Outcome, Progress};
use std::time::Instant;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Queued,
    Running,
    Complete,
    Failed,
    Cancelled,
}
pub struct Transfer {
    pub id: u64,
    pub job: Job,
    pub status: Status,
    pub progress: Progress,
    pub outcome: Option<Outcome>,
    pub meter: Meter,
    pub started: Option<Instant>,
}
impl Transfer {
    pub fn new(id: u64, job: Job) -> Self {
        Self {
            id,
            job,
            status: Status::Queued,
            progress: Progress::default(),
            outcome: None,
            meter: Meter::default(),
            started: None,
        }
    }
    pub fn title(&self) -> String {
        if self.job.sources.len() == 1 {
            self.job.sources[0]
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        } else {
            format!("{} items", self.job.sources.len())
        }
    }
    pub fn update(&mut self, progress: Progress) {
        self.meter.update(
            self.started.map_or(0.0, |t| t.elapsed().as_secs_f64()),
            &progress,
        );
        self.progress = progress;
    }
}
#[derive(Default)]
pub struct Meter {
    pub speed: Option<f64>,
    pub eta: Option<u64>,
    pub samples: Vec<f64>,
    anchor: Option<(f64, u64)>,
    total: Option<u64>,
}
impl Meter {
    pub fn update(&mut self, time: f64, p: &Progress) {
        let Some(bytes) = p.bytes_done else {
            self.speed = None;
            self.eta = None;
            return;
        };
        if self.total != p.bytes_total || self.anchor.is_some_and(|(t, b)| bytes < b || time < t) {
            self.anchor = None;
            self.samples.clear();
            self.speed = None;
            self.eta = None;
        }
        self.total = p.bytes_total;
        if let Some((t, b)) = self.anchor {
            let elapsed = time - t;
            if elapsed < 0.5 {
                return;
            }
            let speed = bytes.saturating_sub(b) as f64 / elapsed;
            self.speed = Some(speed);
            self.eta = if elapsed >= 0.5 && speed > 0.0 {
                p.bytes_total
                    .filter(|n| *n >= bytes)
                    .map(|n| ((n - bytes) as f64 / speed).ceil() as u64)
            } else {
                None
            };
            self.samples.push(speed);
            if self.samples.len() > 30 {
                self.samples.remove(0);
            }
        }
        self.anchor = Some((time, bytes));
    }
    pub fn chart(&self) -> String {
        let peak = self.samples.iter().copied().fold(1.0, f64::max);
        let levels = b" .:-=+*#%@";
        let mut result = String::from("[");
        for i in 0..30 {
            result.push(if i < self.samples.len() {
                levels[((self.samples[i] / peak * 9.0).round() as usize).min(9)] as char
            } else {
                ' '
            });
        }
        result.push(']');
        result
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn meter_never_interprets_work_units_as_bytes_and_resets_revised_counters() {
        let mut m = Meter::default();
        m.update(
            0.0,
            &Progress {
                total: 100,
                done: 50,
                ..Progress::default()
            },
        );
        assert!(m.speed.is_none());
        let p = |b, total| Progress {
            bytes_done: Some(b),
            bytes_total: Some(total),
            ..Progress::default()
        };
        m.update(1.0, &p(100, 1000));
        assert!(m.speed.is_none());
        m.update(2.0, &p(300, 1000));
        assert_eq!(m.speed, Some(200.0));
        assert_eq!(m.eta, Some(4));
        m.update(3.0, &p(50, 1200));
        assert!(m.speed.is_none());
        assert!(m.samples.is_empty());
        for i in 4..50 {
            m.update(i as f64, &p(50 + i * 10, 1200));
        }
        assert_eq!(m.samples.len(), 30);
        assert_eq!(m.chart().len(), 32);
    }
}
