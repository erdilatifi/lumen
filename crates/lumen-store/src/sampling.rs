#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sampling {
    pub audit_p: f64,
    pub beta: f64,
    pub disagreement_weight: f64,
    pub uncertainty_weight: f64,
    pub dispute_weight: f64,
    pub feedback_weight: f64,
}

impl Default for Sampling {
    fn default() -> Self {
        Self {
            audit_p: 0.02,
            beta: 0.1,
            disagreement_weight: 1.0,
            uncertainty_weight: 1.0,
            dispute_weight: 1.0,
            feedback_weight: 1.0,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Priority {
    pub disagreement: bool,
    pub uncertainty: f64,
    pub dispute: bool,
    pub feedback: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Draw {
    Audit,
    Active,
}

impl Priority {
    pub fn uncertainty_of(probability: f64) -> f64 {
        if probability.is_finite() {
            1.0 - (2.0 * probability.clamp(0.0, 1.0) - 1.0).abs()
        } else {
            0.0
        }
    }
}

impl Sampling {
    pub fn audit_probability(&self) -> f64 {
        probability(self.audit_p)
    }

    pub fn active_probability(&self, p: &Priority) -> f64 {
        let flag = |set: bool, weight: f64| if set { weight } else { 0.0 };
        let q = flag(p.disagreement, self.disagreement_weight)
            + self.uncertainty_weight * p.uncertainty
            + flag(p.dispute, self.dispute_weight)
            + flag(p.feedback, self.feedback_weight);
        probability(self.beta * q)
    }
}

fn probability(p: f64) -> f64 {
    if p.is_finite() {
        p.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

pub fn unit(domain: &str, parts: &[&str]) -> f64 {
    let mut hasher = blake3::Hasher::new();
    hasher.update(domain.as_bytes());
    for part in parts {
        hasher.update(&[0]);
        hasher.update(part.as_bytes());
    }
    let mut head = [0u8; 8];
    head.copy_from_slice(&hasher.finalize().as_bytes()[..8]);
    (u64::from_le_bytes(head) >> 11) as f64 / (1u64 << 53) as f64
}

pub fn drawn(claim_id: &str, stream: Draw, p: f64) -> bool {
    let domain: &[u8] = match stream {
        Draw::Audit => b"audit",
        Draw::Active => b"active",
    };
    let mut hasher = blake3::Hasher::new();
    hasher.update(domain);
    hasher.update(&[0]);
    hasher.update(claim_id.as_bytes());
    let mut head = [0u8; 8];
    head.copy_from_slice(&hasher.finalize().as_bytes()[..8]);
    let uniform = (u64::from_le_bytes(head) >> 11) as f64 / (1u64 << 53) as f64;
    uniform < p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_are_reproducible_and_follow_their_probability() {
        let ids: Vec<String> = (0..20_000).map(|i| format!("claim-{i}")).collect();
        let first: Vec<bool> = ids.iter().map(|i| drawn(i, Draw::Audit, 0.02)).collect();
        let again: Vec<bool> = ids.iter().map(|i| drawn(i, Draw::Audit, 0.02)).collect();
        assert_eq!(first, again);
        let share = first.iter().filter(|d| **d).count() as f64 / ids.len() as f64;
        assert!((share - 0.02).abs() < 0.005, "{share}");
        assert!(ids.iter().all(|i| !drawn(i, Draw::Active, 0.0)));
        assert!(ids.iter().all(|i| drawn(i, Draw::Active, 1.0)));
        assert!(
            ids.iter()
                .any(|i| drawn(i, Draw::Audit, 0.5) != drawn(i, Draw::Active, 0.5))
        );
    }

    #[test]
    fn a_higher_probability_only_adds_claims() {
        for i in 0..2_000 {
            let id = format!("claim-{i}");
            if drawn(&id, Draw::Active, 0.1) {
                assert!(drawn(&id, Draw::Active, 0.3));
            }
        }
    }

    #[test]
    fn active_probability_is_beta_times_the_weighted_signals() {
        let s = Sampling::default();
        assert_eq!(s.audit_probability(), 0.02);
        let near = Priority {
            uncertainty: Priority::uncertainty_of(0.5),
            ..Priority::default()
        };
        assert!((s.active_probability(&near) - 0.1).abs() < 1e-12);
        let all = Priority {
            disagreement: true,
            dispute: true,
            feedback: true,
            ..near
        };
        assert!((s.active_probability(&all) - 0.4).abs() < 1e-12);
        let eager = Sampling { beta: 5.0, ..s };
        assert_eq!(eager.active_probability(&near), 1.0);
        assert_eq!(Priority::uncertainty_of(1.0), 0.0);
        assert_eq!(Priority::uncertainty_of(f64::NAN), 0.0);
    }
}
