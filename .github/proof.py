import sys


def sub(path, old, new):
    t = open(path, encoding="utf-8").read()
    assert t.count(old) == 1, (path, old, t.count(old))
    open(path, "w", encoding="utf-8").write(t.replace(old, new))


c = "crates/lumen-server/src/agent_tasks/checked.rs"
a = "crates/lumen-server/src/api/agent_tasks.rs"
r = "crates/lumen-server/src/agent/run.rs"
j = "crates/lumen-server/src/agent_tasks.rs"
t = "crates/lumen-server/src/agent/tool.rs"
name = sys.argv[1]
if name == "unchecked":
    sub(c, "|| read.is_empty() ||", "|| true ||")
elif name == "read":
    sub(r, "self.evidence.read(backs, target, &text);", "let _ = (backs, target);")
elif name == "view":
    sub(a, "        checked,\n", "        checked: checked && false,\n")
elif name == "own":
    sub(r, "self.evidence.changed.push(target);", "let _ = target;")
elif name == "several":
    sub(r, "Backs::Several if self.changed.is_empty() => None,", "Backs::Several if true => None,")
elif name == "opt_in":
    sub(t, "        Backs::Nothing\n", "        Backs::OneItem\n")
elif name == "late":
    before = "    let answer = progress.answer(&guard, &mut ran, question).await;\n"
    broken = "    let broken = guard.broken();\n"
    sub(j, before + broken, broken + before)
elif name == "stop":
    sub(j, "() = guard.stop.pressed() => {", "() = std::future::pending::<()>() => {")
elif name == "error":
    sub(c, "            Vec::new()\n        }", "            return Vec::new();\n        }")
elif name == "source":
    q = "crates/lumen-server/src/agent/tools/sources.rs"
    head = "impl AgentTool for ReadSource {\n    fn backs(&self) -> Backs {\n        Backs::"
    sub(q, head + "Several", head + "OneItem")
elif name == "kind":
    sub(r, ".all(|change| matches!(change, Target::Project(_)))", ".all(|_| true)")
else:
    sys.exit(name)
