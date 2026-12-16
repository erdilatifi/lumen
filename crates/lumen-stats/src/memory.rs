use serde::{Deserialize, Serialize};

pub const TWO_LABELLERS: usize = 2;
pub const LOOSEN_TAU: f64 = 0.99;
pub const NEIGHBOURS: usize = 8;
pub const GATE_BET: f64 = 0.5;
pub const GATE_DELTA: f64 = 0.05;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub supported: bool,
    pub supporting_blind: usize,
    pub pessimistic: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    Confirms,
    Tightens,
    Loosens,
}

pub fn may_loosen(entry: &Entry, active_labellers: usize) -> bool {
    if active_labellers >= TWO_LABELLERS {
        entry.supporting_blind >= TWO_LABELLERS
    } else {
        entry.pessimistic >= LOOSEN_TAU
    }
}

pub fn apply(entry: &Entry, shipped_supported: bool, active_labellers: usize) -> Option<Effect> {
    match (shipped_supported, entry.supported) {
        (a, b) if a == b => Some(Effect::Confirms),
        (true, false) => Some(Effect::Tightens),
        _ => may_loosen(entry, active_labellers).then_some(Effect::Loosens),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Gate {
    pub applies: bool,
    pub wins: usize,
    pub losses: usize,
    pub e_value: f64,
    pub switches: usize,
}

pub fn gate(outcomes: &[bool]) -> Gate {
    let mut state = Gate {
        applies: false,
        wins: 0,
        losses: 0,
        e_value: 1.0,
        switches: 0,
    };
    for &right in outcomes {
        if right {
            state.wins += 1;
        } else {
            state.losses += 1;
        }
        let favours = right != state.applies;
        state.e_value *= if favours {
            1.0 + GATE_BET
        } else {
            1.0 - GATE_BET
        };
        if state.e_value >= 1.0 / GATE_DELTA {
            state.applies = !state.applies;
            state.e_value = 1.0;
            state.switches += 1;
        }
    }
    state
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct NearFeatures {
    pub support: f64,
    pub distance: f64,
    pub neighbours: usize,
}

pub fn cosine(a: &[f32], b: &[f32]) -> Option<f64> {
    if a.len() != b.len() || a.is_empty() {
        return None;
    }
    let (mut dot, mut na, mut nb) = (0.0_f64, 0.0_f64, 0.0_f64);
    for (&x, &y) in a.iter().zip(b) {
        let (x, y) = (f64::from(x), f64::from(y));
        dot += x * y;
        na += x * x;
        nb += y * y;
    }
    (na > 0.0 && nb > 0.0).then(|| dot / (na.sqrt() * nb.sqrt()))
}

pub fn near_features(mut scored: Vec<(f64, bool)>) -> Option<NearFeatures> {
    scored.retain(|(s, _)| s.is_finite());
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    scored.truncate(NEIGHBOURS);
    if scored.is_empty() {
        return None;
    }
    let weight: f64 = scored.iter().map(|(s, _)| s.max(0.0)).sum();
    let support = if weight > 0.0 {
        scored
            .iter()
            .filter(|(_, y)| *y)
            .map(|(s, _)| s.max(0.0))
            .sum::<f64>()
            / weight
    } else {
        0.5
    };
    let distance = 1.0 - scored.iter().map(|(s, _)| *s).sum::<f64>() / scored.len() as f64;
    Some(NearFeatures {
        support,
        distance,
        neighbours: scored.len(),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shown {
    Yes,
    Partly,
    No,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    Calibration,
    Retrieval,
    Alignment,
    Decomposition,
    Checker,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Disagreement {
    pub label_supported: bool,
    pub shipped_supported: bool,
    pub shown: Option<Shown>,
    pub several_claims: bool,
    pub near_threshold: bool,
}

pub fn route(d: &Disagreement) -> Vec<Target> {
    if d.label_supported == d.shipped_supported {
        return Vec::new();
    }
    if d.label_supported {
        match d.shown {
            Some(Shown::No) => return vec![Target::Retrieval],
            Some(Shown::Partly) => return vec![Target::Retrieval, Target::Alignment],
            _ => {}
        }
    }
    if d.several_claims && !d.label_supported {
        return vec![Target::Decomposition];
    }
    if d.near_threshold {
        return vec![Target::Calibration];
    }
    if d.shown == Some(Shown::Yes) || !d.label_supported {
        return vec![Target::Calibration, Target::Checker];
    }
    vec![Target::Calibration]
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Learner {
    pub name: &'static str,
    pub available: bool,
    pub gain_per_label: Option<f64>,
    pub routed: usize,
}

pub fn allocate(learners: &[Learner]) -> Option<&'static str> {
    learners
        .iter()
        .filter(|l| l.available && l.routed > 0)
        .filter_map(|l| {
            let gain = l.gain_per_label.filter(|g| *g > 0.0)?;
            Some((l.name, gain * l.routed as f64))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(name, _)| name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(supported: bool, blind: usize, pessimistic: f64) -> Entry {
        Entry {
            supported,
            supporting_blind: blind,
            pessimistic,
        }
    }

    #[test]
    fn tightening_applies_at_once_and_loosening_needs_two_labellers_or_a_higher_bar() {
        let tighten = entry(false, 0, 0.02);
        assert_eq!(apply(&tighten, true, 3), Some(Effect::Tightens));
        assert_eq!(apply(&entry(true, 1, 0.97), false, 3), None);
        assert_eq!(
            apply(&entry(true, 2, 0.97), false, 3),
            Some(Effect::Loosens)
        );
        assert_eq!(apply(&entry(true, 1, 0.985), false, 1), None);
        assert_eq!(
            apply(&entry(true, 1, 0.99), false, 1),
            Some(Effect::Loosens)
        );
        assert_eq!(apply(&entry(true, 1, 0.5), true, 3), Some(Effect::Confirms));
    }

    #[test]
    fn memory_applies_only_once_its_audited_flips_beat_the_checker_and_stops_when_they_lose() {
        let none = gate(&[]);
        assert!(!none.applies && none.e_value == 1.0);
        let seven = gate(&[true; 7]);
        assert!(!seven.applies, "{seven:?}");
        let eight = gate(&[true; 8]);
        assert!(eight.applies && eight.switches == 1 && eight.e_value == 1.0);
        let coin: Vec<bool> = (0..400).map(|i| i % 2 == 0).collect();
        assert!(!gate(&coin).applies);
        let mut worse = vec![true; 8];
        worse.extend([false; 8]);
        let back = gate(&worse);
        assert!(!back.applies && back.switches == 2 && back.wins == 8 && back.losses == 8);
        let mut mixed = vec![true; 8];
        mixed.extend([false, true, false, true]);
        assert!(gate(&mixed).applies);
    }

    #[test]
    fn near_features_weight_the_closest_eight() {
        let mut rows: Vec<(f64, bool)> = (0..8).map(|_| (0.9, true)).collect();
        rows.extend((0..5).map(|_| (0.1, false)));
        let f = near_features(rows).unwrap();
        assert_eq!(f.neighbours, 8);
        assert!((f.support - 1.0).abs() < 1e-12 && (f.distance - 0.1).abs() < 1e-9);
        assert_eq!(near_features(Vec::new()), None);
        assert!((cosine(&[1.0, 0.0], &[1.0, 0.0]).unwrap() - 1.0).abs() < 1e-12);
        assert_eq!(cosine(&[1.0], &[1.0, 0.0]), None);
    }

    fn case(label: bool, shown: Option<Shown>, near: bool, several: bool) -> Vec<Target> {
        route(&Disagreement {
            label_supported: label,
            shipped_supported: !label,
            shown,
            several_claims: several,
            near_threshold: near,
        })
    }

    #[test]
    fn a_supported_label_without_its_evidence_never_trains_the_checker() {
        for shown in [Some(Shown::No), Some(Shown::Partly), None] {
            for near in [false, true] {
                for several in [false, true] {
                    let targets = case(true, shown, near, several);
                    assert!(!targets.contains(&Target::Checker), "{shown:?} {near}");
                }
            }
        }
        assert_eq!(
            case(true, Some(Shown::No), false, false),
            vec![Target::Retrieval]
        );
        assert_eq!(
            case(true, Some(Shown::Partly), false, false),
            vec![Target::Retrieval, Target::Alignment]
        );
    }

    #[test]
    fn the_rest_of_the_table_routes_as_designed() {
        assert_eq!(
            case(true, Some(Shown::Yes), false, false),
            vec![Target::Calibration, Target::Checker]
        );
        assert_eq!(
            case(false, Some(Shown::Yes), false, false),
            vec![Target::Calibration, Target::Checker]
        );
        assert_eq!(
            case(false, Some(Shown::Yes), false, true),
            vec![Target::Decomposition]
        );
        assert_eq!(
            case(false, Some(Shown::Yes), true, false),
            vec![Target::Calibration]
        );
        assert!(
            route(&Disagreement {
                label_supported: true,
                shipped_supported: true,
                shown: None,
                several_claims: false,
                near_threshold: false,
            })
            .is_empty()
        );
    }

    #[test]
    fn the_night_goes_to_the_learner_with_most_routed_errors_times_its_measured_gain() {
        let learner = |name, available, gain, routed| Learner {
            name,
            available,
            gain_per_label: gain,
            routed,
        };
        let all = [
            learner("calibration", true, Some(0.0), 50),
            learner("retrieval", true, Some(0.1), 10),
            learner("checker", true, Some(0.05), 40),
        ];
        assert_eq!(allocate(&all), Some("checker"));
        assert_eq!(allocate(&all[..1]), None);
        assert_eq!(allocate(&[learner("checker", false, Some(1.0), 5)]), None);
        assert_eq!(allocate(&[learner("checker", true, None, 5)]), None);
    }
}
