use std::io::{BufRead, Write};

use lumen_stats::{Design, FixedBet};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args()
        .skip(1)
        .map(|a| a.parse::<f64>())
        .collect::<Result<Vec<_>, _>>()?;
    let [null_mean, alternative, delta] = args[..] else {
        return Err("usage: drift_monitor <null_mean> <alternative> <delta>".into());
    };
    let design = Design::new(null_mean, alternative, delta)?;
    let mut out = std::io::stdout().lock();
    writeln!(
        out,
        "{} {} {}",
        design.bet, design.log_threshold, design.false_alarm
    )?;
    for line in std::io::stdin().lock().lines() {
        let mut bet = FixedBet::new(&design);
        for outcome in line?.chars() {
            bet.observe(outcome == '1');
        }
        writeln!(out, "{}", bet.alarm().map_or(-1, |step| step as i64 - 1))?;
    }
    Ok(())
}
