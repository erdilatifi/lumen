use std::sync::Arc;

use futures::FutureExt;
use futures::future::BoxFuture;
use lumen_actions::{Action, Class, Target, Tool, WebAddress};
use lumen_core::{Error, Result};
use lumen_ingest::load::web_doc;
use lumen_ingest::net::{Fetched, fetch_public_on_site};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{AgentTool, Backs, Outcome, Proposal, Start, blocking, content, details, input};

pub struct OpenWebPage;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PageInput {
    address: String,
    #[serde(default = "super::first_line")]
    from_line: usize,
}

impl AgentTool for OpenWebPage {
    fn backs(&self) -> Backs {
        Backs::OneItem
    }

    fn tool(&self) -> Tool {
        Tool::classified("open_web_page", Class::ReadOutside)
    }

    fn description(&self) -> &str {
        "Open a public web page and read its text. Long pages come in parts."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "address": {"type": "string", "description": "full address with http or https"},
                "from_line": {"type": "integer", "minimum": 1},
            },
            "required": ["address"],
            "additionalProperties": false,
        })
    }

    fn propose(&self, value: Value) -> std::result::Result<Proposal, String> {
        let PageInput { address, from_line } = input(value)?;
        Ok(Proposal {
            target: Target::Web(WebAddress::new(&address).map_err(|error| error.to_string())?),
            content: content(&Start { from_line }),
            preview: None,
        })
    }

    fn run(self: Arc<Self>, _: String, action: Action) -> BoxFuture<'static, Outcome> {
        async move {
            let Target::Web(address) = action.target() else {
                return Outcome::Failed("not a web address".into());
            };
            let address = address.as_str().to_owned();
            match fetch_public_on_site(&address).await {
                Ok(fetched) => blocking(move || shown(address, fetched, details(&action)?)).await,
                Err(error) => Outcome::Failed(error.to_string()),
            }
        }
        .boxed()
    }
}

pub(super) fn shown(address: String, fetched: Fetched, start: Start) -> Result<String> {
    match fetched {
        Fetched::Page { content_type, body } => {
            let page = web_doc(address, &content_type, &body)?;
            Ok(start.page(&format!("{}\n\n{}", page.title, page.text)))
        }
        Fetched::Moved(to) => Err(Error::Upstream(format!(
            "the page moved to another site and was not opened there: {to}"
        ))),
    }
}
