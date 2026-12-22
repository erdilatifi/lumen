use std::path::Path;

use lumen_stats::display::{DisplayLabel, look};
use lumen_stats::{
    ConfidenceSequence, beta_inc, binomial_cdf, cp_lower, cp_upper, ln_gamma, normal_quantile,
    ppi_mean, required_n,
};
use serde_json::Value;

const ABSOLUTE: f64 = 1e-9;
const RELATIVE: f64 = 1e-12;

fn load(name: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn rows<'a>(fixture: &'a Value, key: &str) -> &'a [Value] {
    fixture[key].as_array().unwrap()
}

fn num(row: &Value, key: &str) -> f64 {
    row[key].as_f64().unwrap()
}

fn int(row: &Value, key: &str) -> u64 {
    row[key].as_u64().unwrap()
}

fn floats(row: &Value, key: &str) -> Vec<f64> {
    row[key]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect()
}

fn close(label: &str, got: f64, want: f64) {
    assert!(
        (got - want).abs() <= ABSOLUTE,
        "{label}: got {got}, want {want}"
    );
}

#[test]
fn ln_gamma_matches_scipy() {
    let fixture = load("special.json");
    for row in rows(&fixture, "ln_gamma") {
        let (x, want) = (num(row, "x"), num(row, "value"));
        let got = ln_gamma(x).unwrap();
        let scale = want.abs().max(1.0);
        assert!(
            (got - want).abs() <= RELATIVE * scale,
            "ln_gamma({x}): got {got}, want {want}"
        );
    }
}

#[test]
fn beta_inc_matches_scipy() {
    let fixture = load("special.json");
    for row in rows(&fixture, "beta_inc") {
        let (a, b, x) = (num(row, "a"), num(row, "b"), num(row, "x"));
        close(
            &format!("beta_inc({a}, {b}, {x})"),
            beta_inc(a, b, x).unwrap(),
            num(row, "value"),
        );
    }
}

#[test]
fn normal_quantile_matches_scipy() {
    let fixture = load("special.json");
    for row in rows(&fixture, "normal_quantile") {
        let p = num(row, "p");
        close(
            &format!("normal_quantile({p})"),
            normal_quantile(p).unwrap(),
            num(row, "value"),
        );
    }
}

#[test]
fn clopper_pearson_and_cdf_match_scipy() {
    let fixture = load("binomial.json");
    for row in rows(&fixture, "rows") {
        let (k, n, delta, p) = (
            int(row, "k"),
            int(row, "n"),
            num(row, "delta"),
            num(row, "p"),
        );
        let label = format!("k={k} n={n} delta={delta}");
        close(
            &format!("cp_upper {label}"),
            cp_upper(k, n, delta).unwrap(),
            num(row, "upper"),
        );
        close(
            &format!("cp_lower {label}"),
            cp_lower(k, n, delta).unwrap(),
            num(row, "lower"),
        );
        close(
            &format!("cdf {label} p={p}"),
            binomial_cdf(k, n, p).unwrap(),
            num(row, "cdf"),
        );
    }
}

#[test]
fn required_n_matches_scipy() {
    let fixture = load("binomial.json");
    for row in rows(&fixture, "required_n") {
        let (errors, alpha, delta) = (int(row, "errors"), num(row, "alpha"), num(row, "delta"));
        assert_eq!(
            required_n(errors, alpha, delta).unwrap(),
            int(row, "n"),
            "errors={errors} alpha={alpha} delta={delta}"
        );
    }
}

#[test]
fn ppi_matches_reference() {
    let fixture = load("ppi.json");
    for (i, case) in rows(&fixture, "cases").iter().enumerate() {
        let got = ppi_mean(
            &floats(case, "y"),
            &floats(case, "f_labelled"),
            &floats(case, "f_unlabelled"),
            num(case, "level"),
        )
        .unwrap();
        for (field, value) in [
            ("estimate", got.estimate),
            ("lambda", got.lambda),
            ("std_error", got.std_error),
            ("lower", got.lower),
            ("upper", got.upper),
        ] {
            close(&format!("case {i} {field}"), value, num(case, field));
        }
    }
}

#[test]
fn hedged_capital_matches_reference() {
    let fixture = load("betting.json");
    for stream in rows(&fixture, "streams") {
        let points = int(stream, "points") as usize;
        let mut sequence = ConfidenceSequence::new(num(stream, "delta"), points).unwrap();
        for x in floats(stream, "xs") {
            sequence.observe(x).unwrap();
        }
        let p = num(stream, "p");
        for (i, (got, want)) in sequence
            .log_capital()
            .into_iter()
            .zip(floats(stream, "log_capital"))
            .enumerate()
        {
            close(&format!("p={p} candidate {i}"), got, want);
        }
    }
}

#[test]
fn displayed_probability_matches_the_python_reference() {
    let fixture = load("display.json");
    for (i, case) in rows(&fixture, "cases").iter().enumerate() {
        let scores = floats(case, "scores");
        let labels = floats(case, "labels");
        let answers = case["answers"].as_array().unwrap();
        let labels: Vec<DisplayLabel> = scores
            .iter()
            .zip(&labels)
            .zip(answers)
            .map(|((score, label), answer)| DisplayLabel {
                score: *score,
                label: *label == 1.0,
                answer: answer.as_str().unwrap(),
            })
            .collect();
        let got = look(&labels).unwrap();
        let gain = got.gain.unwrap();
        for (field, value) in [
            ("alpha", got.fit.alpha),
            ("beta", got.fit.beta),
            ("gain", gain.mean),
            ("standard_error", gain.standard_error),
        ] {
            let want = num(case, field);
            assert!(
                (value - want).abs() <= 1e-6,
                "case {i} {field}: got {value}, want {want}"
            );
        }
    }
}
