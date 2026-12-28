use futures::FutureExt;
use futures::future::BoxFuture;
use lumen_core::Result;
use lumen_core::types::LlmPolicy;
use lumen_llm::{ChatRequest, LlmClient, Tools, TurnStream};

pub trait Model: Send + Sync {
    fn turn<'a>(
        &'a self,
        request: ChatRequest,
        tools: &'a Tools,
    ) -> BoxFuture<'a, Result<TurnStream>>;
}

pub struct Connected<'c> {
    pub client: &'c LlmClient,
    pub provider: String,
    pub model: Option<String>,
    pub policy: LlmPolicy,
}

impl Model for Connected<'_> {
    fn turn<'a>(
        &'a self,
        request: ChatRequest,
        tools: &'a Tools,
    ) -> BoxFuture<'a, Result<TurnStream>> {
        async move {
            let request = ChatRequest {
                model: self.model.clone(),
                ..request
            };
            self.client
                .turn(&self.provider, self.policy, request, tools)
                .await
                .map(|generation| generation.events)
        }
        .boxed()
    }
}
