use std::io::{BufRead, Write};

use lumen_stats::{Design, FixedBet, HorizonDesign, HorizonMonitor};

fn horizon(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let [null_mean, multiplier, gamma, window] = args else {
        return Err("usage: drift_monitor horizon <p0> <mult> <gamma> <horizon>".into());
    };
    let design = HorizonDesign::new(
        null_mean.parse()?,
        multiplier.parse()?,
        gamma.parse()?,
        window.parse()?,
    )?;
    let mut out = std::io::stdout().lock();
    writeln!(
        out,
        "{{\"p0\":{},\"alternative\":{},\"gamma\":{},\"horizon\":{},\"h\":{},\"window_bound\":{},\"tail_bound\":{},\"lifetime_bound\":{}}}",
        design.null_mean,
        design.alternative,
        design.gamma,
        design.horizon,
        design.h,
        design.window_bound,
        design.tail_bound,
        design.lifetime_bound()
    )?;
    for line in std::io::stdin().lock().lines() {
        let mut monitor = HorizonMonitor::new(&design);
        for outcome in line?.chars() {
            monitor.observe(outcome == '1');
        }
        writeln!(
            out,
            "{}",
            monitor.alarm().map_or(-1, |step| step as i64 - 1)
        )?;
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    if raw.first().is_some_and(|mode| mode == "horizon") {
        return horizon(&raw[1..]);
    }
    let args = raw
        .iter()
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
