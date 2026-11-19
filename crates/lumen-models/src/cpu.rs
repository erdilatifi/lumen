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
        Self::split_with(total, 2)
    }

    pub fn split_with(total: usize, tokio_max: usize) -> Self {
        let total = total.max(1);
        let tokio = (total / 4).clamp(1, tokio_max.max(1));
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
    let settings = crate::profile::system().settings;
    let total = parsed("LUMEN_CPU_BUDGET").unwrap_or(settings.cpu_budget);
    let mut budget = CpuBudget::split_with(total, settings.tokio_max);
    if let Some(ort) = parsed("LUMEN_ONNX_THREADS") {
        budget.ort = ort;
    }
    budget
}

pub fn ort_pool() -> OrtPool {
    match std::env::var("LUMEN_ORT_POOL").as_deref() {
        Ok("session") => OrtPool::Session,
        Ok("global") => OrtPool::Global,
        _ => crate::profile::system().settings.ort_pool,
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

    #[test]
    fn big_tiers_give_tokio_up_to_four_threads() {
        assert_eq!(
            CpuBudget::split_with(30, 4),
            CpuBudget {
                total: 30,
                tokio: 4,
                rayon: 3,
                ort: 23
            }
        );
        assert_eq!(CpuBudget::split_with(8, 4).tokio, 2);
    }
}
