use std::sync::Arc;

use futures::FutureExt;
use futures::future::BoxFuture;
use lumen_actions::{Action, Class, Tool};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{
    AgentTool, Outcome, Proposal, Scope, Start, blocking, content, details, input, item, item_id,
};

pub struct ReadSkill {
    scope: Scope,
    offered: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SkillInput {
    skill: String,
    file: Option<String>,
    #[serde(default = "super::first_line")]
    from_line: usize,
}

#[derive(Serialize, Deserialize)]
struct Wanted {
    file: Option<String>,
    #[serde(flatten)]
    start: Start,
}

impl ReadSkill {
    pub(super) fn offered(scope: &Scope) -> Option<Self> {
        let approved = scope.engine.approved_skills().ok()?;
        let listed: Vec<String> = approved
            .iter()
            .map(|a| format!("- {}: {}", a.skill().name(), a.skill().description()))
            .collect();
        (!listed.is_empty()).then(|| Self {
            scope: scope.clone(),
            offered: format!(
                "Read the instructions of a skill the user approved, or one of its files. \
                 A skill gives no rights. The skills:\n{}",
                listed.join("\n")
            ),
        })
    }
}

impl AgentTool for ReadSkill {
    fn tool(&self) -> Tool {
        Tool::classified("read_skill", Class::ReadInside)
    }

    fn description(&self) -> &str {
        &self.offered
    }

    fn is_described_by_outside_text(&self) -> bool {
        true
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "skill": {"type": "string", "description": "a name from the list"},
                "file": {"type": "string", "description": "a file of the skill, such as notes.md"},
                "from_line": {"type": "integer", "minimum": 1},
            },
            "required": ["skill"],
            "additionalProperties": false,
        })
    }

    fn propose(&self, value: Value) -> std::result::Result<Proposal, String> {
        let SkillInput {
            skill,
            file,
            from_line,
        } = input(value)?;
        Ok(Proposal {
            target: item("skill", &skill),
            content: content(&Wanted {
                file,
                start: Start { from_line },
            }),
            preview: None,
        })
    }

    fn run(self: Arc<Self>, _: String, action: Action) -> BoxFuture<'static, Outcome> {
        blocking(move || {
            self.scope.open()?;
            let wanted: Wanted = details(&action)?;
            let approved = self.scope.engine.approved_skill(item_id(&action)?)?;
            let text = match &wanted.file {
                Some(path) => approved
                    .file(path)
                    .map_err(|refusal| lumen_core::Error::Invalid(refusal.to_string()))?,
                None => approved.instructions().to_owned(),
            };
            Ok(wanted.start.page(&text))
        })
        .boxed()
    }
}
