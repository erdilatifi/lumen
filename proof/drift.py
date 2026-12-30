import subprocess
import sys
from pathlib import Path

FILE = Path("crates/lumen-stats/src/recipe.rs")
FOUND = "a_drop_in_quality_is_found_within_the_preregistered_delay_and_the_cut_goes_back"
STEADY = "steady_quality_at_the_limit_alarms_in_at_most_one_stream_of_twenty"
MUTATIONS = [
    ("        if process.alarm() {\n            alarm = Some(i);", "        if process.alarm() && i > CEILING {\n            alarm = Some(i);", FOUND),
    ("EProcess::new(s.alpha, s.delta)?;\n    let mut cut", "EProcess::new(s.alpha / 2.0, s.delta)?;\n    let mut cut", STEADY),
]


def run() -> str:
    command = ["cargo", "test", "-p", "lumen-stats", "--test", "drift_alarm", "--test", "horizon_off"]
    done = subprocess.run(command, capture_output=True, text=True)
    return done.stdout + done.stderr


green = run()
print(green[-2000:], flush=True)
bad = [name for name in (FOUND, STEADY) if f"{name} ... ok" not in green]
text = FILE.read_text()
for old, new, test in MUTATIONS:
    assert text.count(old) == 1, (old, text.count(old))
    FILE.write_text(text.replace(old, new) + "\nconst CEILING: usize = 550;\n")
    red = run()
    FILE.write_text(text)
    print(f"== {new}\n{red[-2500:]}", flush=True)
    if f"{test} ... FAILED" not in red:
        bad.append(f"{test} stays green with: {new}")
print("\n".join(bad))
sys.exit(bool(bad))
