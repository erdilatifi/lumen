#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CpuBudget {
    pub total: usize,
    pub tokio: usize,
    pub rayon: usize,
    pub ort: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrtPool {
    Global,
    Session,
}

impl CpuBudget {
    pub fn split(total: usize) -> Self {
        let total = total.max(1);
        let tokio = (total / 4).clamp(1, 2);
        let rayon = (total / 8).max(1);
        Self {
            total,
            tokio,
            rayon,
            ort: total.saturating_sub(tokio + rayon).max(1),
        }
    }
}

fn parsed(name: &str) -> Option<usize> {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .filter(|&n| n > 0)
}

pub fn cpu_budget() -> CpuBudget {
    let total = parsed("LUMEN_CPU_BUDGET")
        .unwrap_or_else(|| std::thread::available_parallelism().map_or(4, |n| n.get() / 2));
    let mut budget = CpuBudget::split(total);
    if let Some(ort) = parsed("LUMEN_ONNX_THREADS") {
        budget.ort = ort;
    }
    budget
}

pub fn ort_pool() -> OrtPool {
    match std::env::var("LUMEN_ORT_POOL").as_deref() {
        Ok("session") => OrtPool::Session,
        _ => OrtPool::Global,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_never_exceed_the_budget_beyond_one_thread_each() {
        for total in 1..=64 {
            let b = CpuBudget::split(total);
            assert!(b.tokio >= 1 && b.rayon >= 1 && b.ort >= 1);
            if total >= 3 {
                assert_eq!(b.tokio + b.rayon + b.ort, total, "{b:?}");
            }
        }
    }

    #[test]
    fn most_of_a_laptop_goes_to_onnx() {
        assert_eq!(
            CpuBudget::split(16),
            CpuBudget {
                total: 16,
                tokio: 2,
                rayon: 2,
                ort: 12
            }
        );
        assert_eq!(CpuBudget::split(4).ort, 2);
    }
}
