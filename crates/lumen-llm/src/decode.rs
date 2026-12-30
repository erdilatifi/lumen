use serde_json::Value;

use crate::client::Message;
use crate::content::{Content, MADE_ID, Part, ToolCall, Turn, Usage};
use crate::wire::{ProviderKind, StreamLine};

const BYTES_PER_PART: usize = 32;

#[derive(Default)]
pub(crate) struct Decoder {
    kind: ProviderKind,
    parts: Vec<Part>,
    calls: Vec<Slot>,
    blocks: Vec<(u64, usize)>,
    usage: Usage,
    unseen: usize,
    stopped: Option<String>,
    complete: bool,
    closed: bool,
}

struct Slot {
    index: u64,
    part: usize,
}

impl Decoder {
    pub(crate) fn new(kind: ProviderKind) -> Self {
        Self {
            kind,
            ..Self::default()
        }
    }

    pub(crate) fn closed(&self) -> bool {
        self.closed
    }

    pub(crate) fn take_unseen(&mut self) -> usize {
        std::mem::take(&mut self.unseen)
    }

    pub(crate) fn usage(&self) -> Usage {
        self.usage
    }

    pub(crate) fn line(&mut self, line: &str) -> Result<Option<String>, String> {
        let parsed = self.kind.parse(line);
        if let StreamLine::Fail(message) = parsed {
            return Err(message);
        }
        let text = match parsed {
            StreamLine::Delta(text) => Some(text),
            StreamLine::Finish(text) => {
                self.complete = true;
                Some(text)
            }
            StreamLine::Done => {
                self.complete = true;
                None
            }
            _ => None,
        };
        let data = self.kind.data(line);
        if data == Some("[DONE]") {
            self.closed = true;
        }
        let Some(value) = data.and_then(|d| serde_json::from_str::<Value>(d).ok()) else {
            return Ok(text);
        };
        if let Some(reason) = self.kind.stop_reason(&value) {
            self.stopped = Some(reason.into());
        }
        match self.kind {
            ProviderKind::Openai | ProviderKind::Azure => {
                self.say(text.as_deref());
                self.openai(&value);
            }
            ProviderKind::Anthropic => {
                self.closed |= value["type"] == "message_stop";
                self.say(text.as_deref());
                self.anthropic(&value);
            }
            ProviderKind::Gemini => {
                self.closed |= self.stopped.is_some();
                self.gemini(&value);
            }
            ProviderKind::Ollama => {
                self.closed |= value["done"] == true;
                self.say(text.as_deref());
                self.ollama(&value);
            }
        }
        Ok(text)
    }

    pub(crate) fn finish(mut self) -> Option<Turn> {
        let called = !self.calls.is_empty();
        let allowed = match (self.kind, self.stopped.as_deref()) {
            (ProviderKind::Anthropic, reason) => reason == Some("tool_use"),
            (_, reason) => reason.is_some(),
        };
        if !self.complete || (called && !allowed) {
            return None;
        }
        self.order_calls();
        for slot in &self.calls {
            if let Part::ToolCall(call) = &mut self.parts[slot.part]
                && call.id.is_empty()
            {
                call.id = format!("{MADE_ID}{:016x}", fastrand::u64(..));
            }
        }
        let content = match self.parts.as_slice() {
            [] => Content::Text(String::new()),
            [Part::Text { text }] => Content::Text(text.clone()),
            _ => Content::Parts(self.parts),
        };
        Some(Turn {
            message: Message {
                role: "assistant".into(),
                content,
            },
            usage: self.usage,
        })
    }

    fn order_calls(&mut self) {
        let mut ordered: Vec<(u64, Part)> = self
            .calls
            .iter()
            .map(|slot| (slot.index, self.parts[slot.part].clone()))
            .collect();
        ordered.sort_by_key(|(index, _)| *index);
        for (slot, (_, part)) in self.calls.iter().zip(ordered) {
            self.parts[slot.part] = part;
        }
    }

    fn say(&mut self, text: Option<&str>) {
        let Some(text) = text else {
            return;
        };
        match self.parts.last_mut() {
            Some(Part::Text { text: last }) => last.push_str(text),
            _ => self.parts.push(Part::Text { text: text.into() }),
        }
    }

    fn call(&mut self, index: u64, id: &str, name: &str, arguments: &str, seal: Option<&str>) {
        self.unseen +=
            BYTES_PER_PART + id.len() + name.len() + arguments.len() + seal.map_or(0, str::len);
        self.calls.push(Slot {
            index,
            part: self.parts.len(),
        });
        self.parts.push(Part::ToolCall(ToolCall {
            id: id.into(),
            name: name.into(),
            arguments: arguments.into(),
            seal: seal.map(String::from),
        }));
    }

    fn next_index(&self) -> u64 {
        self.calls.len() as u64
    }

    fn openai(&mut self, value: &Value) {
        count(self.kind, value, &mut self.usage);
        let delta = &value["choices"][0]["delta"];
        self.unseen += ["reasoning_content", "reasoning"]
            .iter()
            .find_map(|field| delta[*field].as_str())
            .map_or(0, str::len);
        for piece in pieces(&delta["tool_calls"]) {
            let id = piece["id"].as_str().unwrap_or_default();
            let name = piece["function"]["name"].as_str().unwrap_or_default();
            let arguments = piece["function"]["arguments"].as_str().unwrap_or_default();
            match self.open_call(piece["index"].as_u64(), id) {
                Some(part) => {
                    if let Part::ToolCall(call) = &mut self.parts[part] {
                        if call.name.is_empty() {
                            call.name = name.into();
                            self.unseen += name.len();
                        }
                        self.unseen += arguments.len();
                        call.arguments.push_str(arguments);
                    }
                }
                None => {
                    let index = piece["index"].as_u64().unwrap_or(self.next_index());
                    self.call(index, id, name, arguments, None);
                }
            }
        }
    }

    fn open_call(&self, index: Option<u64>, id: &str) -> Option<usize> {
        let slot = match index {
            Some(index) => self.calls.iter().rev().find(|slot| slot.index == index),
            None => self.calls.last(),
        }?;
        match &self.parts[slot.part] {
            Part::ToolCall(call) if id.is_empty() || call.id.is_empty() || call.id == id => {
                Some(slot.part)
            }
            _ => None,
        }
    }

    fn anthropic(&mut self, value: &Value) {
        let index = value["index"].as_u64().unwrap_or_default();
        match value["type"].as_str() {
            Some("message_start" | "message_delta") => {
                count(self.kind, value, &mut self.usage);
            }
            Some("content_block_start") => {
                let block = &value["content_block"];
                match block["type"].as_str() {
                    Some("tool_use") => {
                        self.blocks.push((index, self.parts.len()));
                        let id = block["id"].as_str().unwrap_or_default();
                        let name = block["name"].as_str().unwrap_or_default();
                        self.call(index, id, name, "", None);
                    }
                    Some("thinking" | "redacted_thinking") => {
                        self.blocks.push((index, self.parts.len()));
                        self.unseen += BYTES_PER_PART + block.to_string().len();
                        self.parts.push(Part::Sealed {
                            provider: ProviderKind::Anthropic,
                            block: block.clone(),
                        });
                    }
                    _ => {}
                }
            }
            Some("content_block_delta") => self.anthropic_delta(index, &value["delta"]),
            _ => {}
        }
    }

    fn anthropic_delta(&mut self, index: u64, delta: &Value) {
        let Some(&(_, part)) = self.blocks.iter().find(|(open, _)| *open == index) else {
            return;
        };
        match &mut self.parts[part] {
            Part::ToolCall(call) => {
                if let Some(json) = delta["partial_json"].as_str() {
                    self.unseen += json.len();
                    call.arguments.push_str(json);
                }
            }
            Part::Sealed { block, .. } => {
                for field in ["thinking", "signature"] {
                    if let Some(piece) = delta[field].as_str() {
                        self.unseen += piece.len();
                        match &mut block[field] {
                            Value::String(whole) => whole.push_str(piece),
                            empty => *empty = piece.into(),
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn gemini(&mut self, value: &Value) {
        count(self.kind, value, &mut self.usage);
        for part in pieces(&value["candidates"][0]["content"]["parts"]) {
            self.say(part["text"].as_str().filter(|text| !text.is_empty()));
            let function = &part["functionCall"];
            if let Some(name) = function["name"].as_str() {
                let arguments = match &function["args"] {
                    Value::Null => String::new(),
                    args => args.to_string(),
                };
                self.call(
                    self.next_index(),
                    function["id"].as_str().unwrap_or_default(),
                    name,
                    &arguments,
                    part["thoughtSignature"].as_str(),
                );
            }
        }
    }

    fn ollama(&mut self, value: &Value) {
        count(self.kind, value, &mut self.usage);
        let thinking = value["message"]["thinking"].as_str();
        self.unseen += thinking.map_or(0, str::len);
        for piece in pieces(&value["message"]["tool_calls"]) {
            let function = &piece["function"];
            let arguments = match &function["arguments"] {
                Value::Null => String::new(),
                Value::String(raw) => raw.clone(),
                arguments => arguments.to_string(),
            };
            self.call(
                self.next_index(),
                piece["id"].as_str().unwrap_or_default(),
                function["name"].as_str().unwrap_or_default(),
                &arguments,
                None,
            );
        }
    }
}

pub(crate) fn carries_call(kind: ProviderKind, line: &str) -> bool {
    let Some(value) = kind
        .data(line)
        .and_then(|d| serde_json::from_str::<Value>(d).ok())
    else {
        return false;
    };
    match kind {
        ProviderKind::Openai | ProviderKind::Azure => {
            !pieces(&value["choices"][0]["delta"]["tool_calls"]).is_empty()
        }
        ProviderKind::Anthropic => value["content_block"]["type"] == "tool_use",
        ProviderKind::Gemini => pieces(&value["candidates"][0]["content"]["parts"])
            .iter()
            .any(|part| part["functionCall"].is_object()),
        ProviderKind::Ollama => !pieces(&value["message"]["tool_calls"]).is_empty(),
    }
}

fn pieces(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

pub(crate) fn count_line(kind: ProviderKind, line: &str, usage: &mut Usage) {
    if let Some(value) = kind
        .data(line)
        .and_then(|data| serde_json::from_str::<Value>(data).ok())
    {
        count(kind, &value, usage);
    }
}

pub(crate) fn count(kind: ProviderKind, value: &Value, usage: &mut Usage) {
    match kind {
        ProviderKind::Openai | ProviderKind::Azure => {
            let told = &value["usage"];
            keep(&mut usage.input, told["prompt_tokens"].as_u64());
            keep(&mut usage.output, told["completion_tokens"].as_u64());
        }
        ProviderKind::Anthropic => match value["type"].as_str() {
            Some("message_start") => {
                let told = &value["message"]["usage"];
                if let Some(input) = told["input_tokens"].as_u64() {
                    let cached = ["cache_read_input_tokens", "cache_creation_input_tokens"]
                        .iter()
                        .filter_map(|field| told[*field].as_u64())
                        .sum::<u64>();
                    usage.input = Some(input + cached);
                    usage.cache_write = told["cache_creation_input_tokens"].as_u64().unwrap_or(0);
                }
            }
            Some("message_delta") => {
                keep(&mut usage.output, value["usage"]["output_tokens"].as_u64());
            }
            _ => {}
        },
        ProviderKind::Gemini => {
            let told = &value["usageMetadata"];
            keep(&mut usage.input, told["promptTokenCount"].as_u64());
            let answered = told["candidatesTokenCount"].as_u64();
            let thought = told["thoughtsTokenCount"].as_u64();
            if answered.is_some() || thought.is_some() {
                usage.output = Some(answered.unwrap_or(0) + thought.unwrap_or(0));
            }
        }
        ProviderKind::Ollama => {
            keep(&mut usage.input, value["prompt_eval_count"].as_u64());
            keep(&mut usage.output, value["eval_count"].as_u64());
        }
    }
}

fn keep(slot: &mut Option<u64>, seen: Option<u64>) {
    *slot = seen.or(*slot);
}

#[cfg(test)]
mod tests;
