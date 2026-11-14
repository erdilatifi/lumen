use std::collections::BTreeMap;
use std::fmt::Write;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

const BUCKETS_MS: &[f64] = &[
    1.0, 2.5, 5.0, 10.0, 25.0, 50.0, 100.0, 250.0, 500.0, 1000.0, 2500.0, 5000.0, 10000.0,
];

#[derive(Default)]
struct Histogram {
    counts: Vec<u64>,
    sum: f64,
    total: u64,
}

#[derive(Default)]
pub struct Metrics {
    counters: Mutex<BTreeMap<String, u64>>,
    histograms: Mutex<BTreeMap<String, Histogram>>,
    pub in_flight: AtomicU64,
}

impl Metrics {
    pub fn inc(&self, name: &str, labels: &str) {
        let key = if labels.is_empty() {
            name.to_string()
        } else {
            format!("{name}{{{labels}}}")
        };
        *self
            .counters
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(key)
            .or_default() += 1;
    }

    pub fn observe(&self, stage: &str, ms: f64) {
        let mut hists = self.histograms.lock().unwrap_or_else(|e| e.into_inner());
        let h = hists.entry(stage.to_string()).or_insert_with(|| Histogram {
            counts: vec![0; BUCKETS_MS.len()],
            ..Default::default()
        });
        for (i, b) in BUCKETS_MS.iter().enumerate() {
            if ms <= *b {
                h.counts[i] += 1;
            }
        }
        h.sum += ms;
        h.total += 1;
    }

    pub fn render(&self, extra: &[(&str, f64)]) -> String {
        let mut out = String::new();
        for (key, value) in self
            .counters
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
        {
            let _ = writeln!(out, "lumen_{key} {value}");
        }
        let _ = writeln!(out, "# TYPE lumen_stage_duration_ms histogram");
        for (stage, h) in self
            .histograms
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
        {
            for (i, b) in BUCKETS_MS.iter().enumerate() {
                let _ = writeln!(
                    out,
                    "lumen_stage_duration_ms_bucket{{stage=\"{stage}\",le=\"{b}\"}} {}",
                    h.counts[i]
                );
            }
            let _ = writeln!(
                out,
                "lumen_stage_duration_ms_bucket{{stage=\"{stage}\",le=\"+Inf\"}} {}",
                h.total
            );
            let _ = writeln!(
                out,
                "lumen_stage_duration_ms_sum{{stage=\"{stage}\"}} {}",
                h.sum
            );
            let _ = writeln!(
                out,
                "lumen_stage_duration_ms_count{{stage=\"{stage}\"}} {}",
                h.total
            );
        }
        let _ = writeln!(
            out,
            "lumen_requests_in_flight {}",
            self.in_flight.load(Ordering::Relaxed)
        );
        for (name, value) in extra {
            let _ = writeln!(out, "lumen_{name} {value}");
        }
        out
    }
}
