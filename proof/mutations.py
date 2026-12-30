import subprocess
import sys
from pathlib import Path

STORE = Path("crates/lumen-store/src")
TESTS = {
    "all": "an_alarm_takes_back_the_order_of_every_project_that_uses_the_collection_and_says_so",
    "last": "an_alarm_returns_a_project_to_its_last_order_and_ends_the_trial",
    "once": "two_collections_that_alarm_together_take_back_one_step_only",
    "told": "a_project_without_an_order_is_told_as_well_until_it_is_reset",
}
MUTATIONS = [
    ("artefacts.rs", "            roll_back_projects(&tx, scope, now)?;\n", "            let _ = roll_back_projects;\n", "all"),
    ("project_ranking.rs", "e.kind = ?4 AND e.created_at = ?5)", "e.kind = ?4 AND e.created_at = ?5 AND 0)", "once"),
    ("project_ranking.rs", "AND coalesce('collection:' || r.collection_id, ?3) = ?2))", "AND coalesce('collection:' || r.collection_id, ?3) = ?2 AND 0))", "all"),
    ("project_ranking.rs", "            None => drop_trial(conn, &scope, now)?,", "            None => {}", "told"),
    ("project_learned.rs", "                SIGNALS_EVENT,\n                WORSE_EVENT\n", "                SIGNALS_EVENT,\n                SIGNALS_EVENT\n", "told"),
]


def run() -> str:
    command = ["cargo", "test", "-p", "lumen-store", "--lib", "--", *TESTS.values()]
    done = subprocess.run(command, capture_output=True, text=True)
    return done.stdout + done.stderr


green = run()
print(green[-3000:], flush=True)
bad = [name for name in TESTS.values() if f"{name} ... ok" not in green]
for name, old, new, test in MUTATIONS:
    file = STORE / name
    text = file.read_text()
    assert text.count(old) == 1, (name, old, text.count(old))
    file.write_text(text.replace(old, new))
    red = run()
    file.write_text(text)
    results = "\n".join(line for line in red.splitlines() if " ... " in line)
    print(f"== {name}: {old.strip()}\n{results or red[-3000:]}", flush=True)
    if f"{TESTS[test]} ... FAILED" not in red:
        bad.append(f"{TESTS[test]} stays green without: {old.strip()}")
print("\n".join(bad))
sys.exit(bool(bad))
