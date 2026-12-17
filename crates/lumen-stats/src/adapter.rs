use serde::{Deserialize, Serialize};

use crate::StatsError;
use crate::gate::mcnemar_one_sided;
use crate::rerank::{DELTA, LocalRisk, TESTS, closed_by_noise, local_risk};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Held {
    pub label: bool,
    pub champion: bool,
    pub candidate: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AdapterGates {
    pub checked: u64,
    pub risk: LocalRisk,
    pub wins: u64,
    pub losses: u64,
    pub p: f64,
    pub g3: bool,
    pub g4: bool,
}

impl AdapterGates {
    pub fn passed(&self) -> bool {
        self.g3 && self.g4
    }
}

pub fn refused_by_noise(noise: f64, alpha: f64) -> bool {
    closed_by_noise(noise, alpha)
}

pub fn gates(rows: &[Held], noise: f64, alpha: f64) -> Result<AdapterGates, StatsError> {
    let (mut released, mut errors, mut wins, mut losses) = (0_u64, 0_u64, 0_u64, 0_u64);
    for row in rows {
        if row.candidate {
            released += 1;
            errors += u64::from(!row.label);
        }
        let candidate_right = row.candidate == row.label;
        let champion_right = row.champion == row.label;
        wins += u64::from(candidate_right && !champion_right);
        losses += u64::from(champion_right && !candidate_right);
    }
    let risk = local_risk(errors, released, noise, alpha)?;
    let p = mcnemar_one_sided(wins, losses)?;
    Ok(AdapterGates {
        checked: rows.len() as u64,
        risk,
        wins,
        losses,
        p,
        g3: risk.passed,
        g4: p < DELTA / TESTS,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(right: usize, wrong: usize, both: usize) -> Vec<Held> {
        let mut out = Vec::new();
        out.extend((0..right).map(|_| Held {
            label: true,
            champion: false,
            candidate: true,
        }));
        out.extend((0..wrong).map(|_| Held {
            label: true,
            champion: true,
            candidate: false,
        }));
        out.extend((0..both).map(|_| Held {
            label: true,
            champion: true,
            candidate: true,
        }));
        out
    }

    #[test]
    fn a_candidate_that_wins_clearly_with_no_released_errors_passes_both_gates() {
        let g = gates(&rows(30, 0, 200), 0.0, 0.05).unwrap();
        assert_eq!((g.wins, g.losses, g.risk.errors), (30, 0, 0));
        assert!(g.g3 && g.g4 && g.passed());
    }

    #[test]
    fn the_noise_floor_keeps_g3_from_passing_however_clean_the_candidate_is() {
        let g = gates(&rows(30, 0, 5000), 0.055, 0.05).unwrap();
        assert!(g.g4 && !g.g3 && !g.passed());
        assert!(refused_by_noise(0.055, 0.05));
    }

    #[test]
    fn a_candidate_that_only_ties_or_loses_does_not_pass_g4() {
        assert!(!gates(&rows(0, 0, 300), 0.0, 0.05).unwrap().g4);
        assert!(!gates(&rows(5, 10, 300), 0.0, 0.05).unwrap().g4);
    }

    #[test]
    fn released_errors_raise_the_upper_bound() {
        let mut held = rows(30, 0, 200);
        held.extend((0..20).map(|_| Held {
            label: false,
            champion: false,
            candidate: true,
        }));
        let g = gates(&held, 0.0, 0.05).unwrap();
        assert_eq!(g.risk.errors, 20);
        assert!(!g.g3);
    }
}
