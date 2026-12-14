use std::sync::OnceLock;

use serde::Deserialize;

use crate::format::{Reason, VerdictName};

const FORMAT: &str = "lumen-combiner/1";
const SOURCES: &[(&str, &str)] = &[];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Signals {
    pub score: f64,
    pub novel_number: bool,
    pub novel_mass: f64,
}

#[derive(Debug, Deserialize)]
pub struct Model {
    format: String,
    pub backend: String,
    pub inputs: Vec<String>,
    mean: Vec<f64>,
    std: Vec<f64>,
    beta: Vec<f64>,
    pub t_low: f64,
    pub t_high: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    Kept,
    Raised,
    Lowered,
}

impl Model {
    pub fn probability(&self, signals: &Signals) -> f64 {
        let mut z = self.beta[0];
        for (i, name) in self.inputs.iter().enumerate() {
            let value = match name.as_str() {
                "score" => signals.score,
                "novel_number" => f64::from(u8::from(signals.novel_number)),
                "novel_mass" => signals.novel_mass,
                _ => 0.0,
            };
            z += self.beta[i + 1] * (value - self.mean[i]) / self.std[i];
        }
        1.0 / (1.0 + (-z.clamp(-30.0, 30.0)).exp())
    }

    pub fn decide(&self, verdict: VerdictName, p: f64) -> (VerdictName, Move) {
        match verdict {
            VerdictName::Supported if p < self.t_low => (VerdictName::Uncertain, Move::Lowered),
            VerdictName::Uncertain | VerdictName::Unsupported | VerdictName::Partial
                if p >= self.t_high =>
            {
                (VerdictName::Supported, Move::Raised)
            }
            other => (other, Move::Kept),
        }
    }

    pub fn apply(
        &self,
        signals: &Signals,
        verdict: VerdictName,
        reasons: &mut Vec<Reason>,
    ) -> (VerdictName, f64) {
        let p = self.probability(signals);
        let (next, moved) = self.decide(verdict, p);
        if moved == Move::Lowered {
            reasons.push(Reason::LowMargin);
            reasons.sort();
            reasons.dedup();
        }
        (next, (p * 10_000.0).round() / 10_000.0)
    }

    fn parse(text: &str) -> Result<Self, String> {
        let model: Self = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if model.valid() {
            Ok(model)
        } else {
            Err(format!(
                "combiner file for {} is inconsistent",
                model.backend
            ))
        }
    }

    fn valid(&self) -> bool {
        self.format == FORMAT
            && self.beta.len() == self.inputs.len() + 1
            && self.mean.len() == self.inputs.len()
            && self.std.len() == self.inputs.len()
            && self.std.iter().all(|s| *s > 0.0)
            && self.t_low <= self.t_high
    }
}

fn models() -> &'static [Model] {
    static MODELS: OnceLock<Vec<Model>> = OnceLock::new();
    MODELS.get_or_init(|| {
        SOURCES
            .iter()
            .map(|(_, text)| Model::parse(text).expect("committed combiner file"))
            .collect()
    })
}

pub fn for_backend(backend: &str) -> Option<&'static Model> {
    models().iter().find(|m| m.backend == backend)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model() -> Model {
        Model {
            format: FORMAT.into(),
            backend: "test".into(),
            inputs: vec!["score".into(), "novel_mass".into()],
            mean: vec![0.5, 0.3],
            std: vec![0.2, 0.1],
            beta: vec![0.0, 1.0, -0.5],
            t_low: 0.4,
            t_high: 0.8,
        }
    }

    #[test]
    fn probability_follows_the_logistic_formula() {
        let m = model();
        let at_mean = m.probability(&Signals {
            score: 0.5,
            novel_number: false,
            novel_mass: 0.3,
        });
        assert!((at_mean - 0.5).abs() < 1e-12);
        let z: f64 = (0.9 - 0.5) / 0.2 - 0.5 * (0.0 - 0.3) / 0.1;
        let p = m.probability(&Signals {
            score: 0.9,
            novel_number: true,
            novel_mass: 0.0,
        });
        assert!((p - 1.0 / (1.0 + (-z).exp())).abs() < 1e-12);
    }

    #[test]
    fn probability_falls_with_novelty_and_rises_with_score() {
        let m = model();
        let base = Signals {
            score: 0.6,
            novel_number: false,
            novel_mass: 0.2,
        };
        let higher = Signals { score: 0.8, ..base };
        let novel = Signals {
            novel_mass: 0.6,
            ..base
        };
        assert!(m.probability(&higher) > m.probability(&base));
        assert!(m.probability(&novel) < m.probability(&base));
    }

    #[test]
    fn two_cuts_move_only_the_verdicts_they_may() {
        let m = model();
        assert_eq!(
            m.decide(VerdictName::Supported, 0.3),
            (VerdictName::Uncertain, Move::Lowered)
        );
        assert_eq!(
            m.decide(VerdictName::Supported, 0.5),
            (VerdictName::Supported, Move::Kept)
        );
        assert_eq!(
            m.decide(VerdictName::Uncertain, 0.9),
            (VerdictName::Supported, Move::Raised)
        );
        assert_eq!(
            m.decide(VerdictName::Unsupported, 0.7),
            (VerdictName::Unsupported, Move::Kept)
        );
        assert_eq!(
            m.decide(VerdictName::Contradicted, 0.99),
            (VerdictName::Contradicted, Move::Kept)
        );
    }

    #[test]
    fn apply_adds_a_reason_only_when_it_lowers_a_verdict() {
        let m = model();
        let low = Signals {
            score: 0.1,
            novel_number: false,
            novel_mass: 0.6,
        };
        let mut reasons = vec![Reason::LowMargin, Reason::NumberMismatch];
        let (verdict, p) = m.apply(&low, VerdictName::Supported, &mut reasons);
        assert_eq!(verdict, VerdictName::Uncertain);
        assert_eq!(p, (p * 10_000.0).round() / 10_000.0);
        assert_eq!(
            reasons.iter().filter(|r| **r == Reason::LowMargin).count(),
            1
        );

        let high = Signals {
            score: 1.0,
            novel_number: false,
            novel_mass: 0.0,
        };
        let mut reasons = Vec::new();
        let (verdict, _) = m.apply(&high, VerdictName::Uncertain, &mut reasons);
        assert_eq!(verdict, VerdictName::Supported);
        assert!(reasons.is_empty());
    }

    #[test]
    fn a_fitted_weights_file_parses_and_a_broken_one_does_not() {
        let good = r#"{"format":"lumen-combiner/1","backend":"b","inputs":["score","novel_number"],
            "mean":[0.5,0.1],"std":[0.2,0.3],"beta":[0.1,1.0,-0.2],"t_low":0.2,"t_high":0.7}"#;
        assert_eq!(Model::parse(good).unwrap().backend, "b");
        for broken in [
            good.replace("lumen-combiner/1", "lumen-combiner/9"),
            good.replace("[0.1,1.0,-0.2]", "[0.1,1.0]"),
            good.replace("[0.2,0.3]", "[0.2,0.0]"),
            good.replace("\"t_low\":0.2", "\"t_low\":0.9"),
        ] {
            assert!(Model::parse(&broken).is_err(), "{broken}");
        }
    }

    #[test]
    fn an_unknown_backend_has_no_model() {
        assert!(for_backend("no-such-backend").is_none());
    }
}
