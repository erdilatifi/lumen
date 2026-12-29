import sys


def sub(path, old, new):
    t = open(path, encoding="utf-8").read()
    assert t.count(old) == 1, (path, old, t.count(old))
    open(path, "w", encoding="utf-8").write(t.replace(old, new))


c = "crates/lumen-server/src/agent_tasks/checked.rs"
a = "crates/lumen-server/src/api/agent_tasks.rs"
r = "crates/lumen-server/src/agent/run.rs"
name = sys.argv[1]
if name == "unchecked":
    sub(c, "|| read.is_empty() ||", "|| true ||")
elif name == "read":
    sub(r, "self.read.push(kept(&text).to_owned());", "let _ = &self.read;")
elif name == "view":
    sub(a, "        checked,\n", "        checked: checked && false,\n")
elif name == "acted":
    sub(r, "tracked.record.brings_outside_text && state", "state")
