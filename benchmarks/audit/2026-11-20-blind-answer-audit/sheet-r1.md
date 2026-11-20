# Answer audit, reviewer 1

Source corpora at the pinned revisions:

- rust-book: https://github.com/rust-lang/book at `2771df165f092a4fbb9f46b5b2e7450f19010adb`
- rust-reference: https://github.com/rust-lang/reference at `bcd62f35e8bf480ec5b0fa569b6d12ea5924030c`
- rmcp: https://github.com/modelcontextprotocol/rust-sdk at `c644b75aafa0a437e5d814b5672d82ed6b4899ca`

## Rubric

Label every item on its own. Judge against the source corpus at the pinned revision, not against the reference.

Correct:
- correct: answers the question asked, and every statement is true according to the corpus.
- partial: answers the question asked and is true, but leaves out part of what was asked, or adds a minor detail the corpus does not state.
- wrong: answers a different question or names a different item than the one asked about, states something the corpus contradicts, or the corpus does not answer the question at all.

Supported (do the cited passages, as shown, state everything the answer says?):
- yes: every statement is stated by the cited passages.
- partly: at least one statement is supported and at least one is not.
- no: no statement is supported, or nothing is cited.

Fill in the labels file that comes with this sheet: one row per item, `correct` and `supported` from the lists above, and an optional note. Do not open the key file, `python/runs/` or `benchmarks/labels/` until both reviewers have finished, and do not discuss items with the other reviewer before then.

## A001

**Question**

```text
Does a transport built from a config use the same HTTP client defaults as one built from a URI?
```

**Reference answer**

```text
Build this transport form a config  # Arguments  * `config` - The config to use with this transport  Uses the same default client as [`from_uri`](Self::from_uri), including its redirect handling.
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/common/reqwest/streamable_http_client.rs`

```text
/// Build this transport form a config
    ///
    /// # Arguments
    ///
    /// * `config` - The config to use with this transport
    ///
    /// Uses the same default client as [`from_uri`](Self::from_uri), including
    /// its redirect handling.
    pub fn from_config(config: StreamableHttpClientTransportConfig) -> Self {
```

**Answer**

```text
Yes, a transport built from a config uses the same default client as `from_uri`, including its redirect handling [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/transport/common/reqwest/streamable_http_client.rs`

````text
impl StreamableHttpClientTransport<reqwest::Client> {
    /// Creates a new transport using reqwest with the specified URI.
    ///
    /// This is a convenience method that creates a transport using the default
    /// reqwest client. This method is only available when the
    /// `transport-streamable-http-client-reqwest` feature is enabled.
    ///
    /// # Arguments
    ///
    /// * `uri` - The server URI to connect to
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// use rmcp::transport::StreamableHttpClientTransport;
    ///
    /// // Enable the reqwest feature in Cargo.toml:
    /// // rmcp = { version = "0.5", features = ["transport-streamable-http-client-reqwest"] }
    ///
    /// let transport = StreamableHttpClientTransport::from_uri("http://localhost:8000/mcp");
    /// ```
    ///
    /// # Redirects
    ///
    /// The default client follows same-origin 307 and 308 redirects, up to 10
/// hops. A 301, 302 or 303, or a redirect to another origin, returns an
    /// error. A 308 does not change the stored URI; each followed redirect is
    /// logged at `debug` level with its old and new path. To use another redirect
    /// policy, pass your own `reqwest::Client` to [`with_client`](Self::with_client).
    ///
    /// # Feature requirement
    ///
    /// This method requires the `transport-streamable-http-client-reqwest` feature.
    pub fn from_uri(uri: impl Into<Arc<str>>) -> Self {
        StreamableHttpClientTransport::with_client(
            Self::default_http_client(),
            StreamableHttpClientTransportConfig {
                uri: uri.into(),
                auth_header: None,
                ..Default::default()
            },
        )
    }

    /// Build this transport form a config
    ///
    /// # Arguments
    ///
    /// * `config` - The config to use with this transport
    ///
    /// Uses the same default client as [`from_uri`](Self::from_uri), including
    /// its redirect handling.
pub fn from_config(config: StreamableHttpClientTransportConfig) -> Self {
        StreamableHttpClientTransport::with_client(Self::default_http_client(), config)
    }

    /// Build the default reqwest client for this transport.
    ///
    /// Disables idle connection pooling to avoid ~40 ms stalls caused by
    /// TCP Delayed ACK on Linux when the previous response body was not
    /// fully consumed before the pool attempts to reuse the connection.
    ///
    /// Redirects follow [`same_origin_redirect_policy`].
````

## A002

**Question**

```text
What function is used to convert a JSON object into a specific owned type?
```

**Reference answer**

```text
Deserialize a JSON object into a type
```

**Gold evidence**

`rmcp/crates/rmcp/src/handler/server/tool.rs`

```text
/// Deserialize a JSON object into a type
```

**Answer**

```text
The `parse_json_object` function is used to deserialize a JSON object into a type [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/handler/server/tool.rs`

```text
use std::{
    borrow::Cow,
    future::{Future, Ready},
    marker::PhantomData,
};

#[cfg(not(feature = "local"))]
use futures::future::BoxFuture;
use serde::de::DeserializeOwned;

use super::common::{AsRequestContext, FromContextPart};
pub use super::{
    common::{Extension, RequestId, schema_for_input, schema_for_output, schema_for_type},
    router::tool::{ToolRoute, ToolRouter},
};
use crate::{
    RoleServer,
    handler::server::wrapper::Parameters,
    model::{
        CallToolRequestParams, CallToolResponse, CallToolResult, InputRequiredResult, IntoContents,
        JsonObject,
    },
    service::{MaybeBoxFuture, MaybeSend, MaybeSendFuture, RequestContext},
};

/// Deserialize a JSON object into a type
pub fn parse_json_object<T: DeserializeOwned>(input: JsonObject) -> Result<T, crate::ErrorData> {
    serde_json::from_value(serde_json::Value::Object(input)).map_err(|e| {
        crate::ErrorData::invalid_params(
            format!("failed to deserialize parameters: {error}", error = e),
            None,
        )
    })
}
#[non_exhaustive]
```

## A003

**Question**

```text
What method can be used to retrieve the progress token from a ProgressSubscriber instance?
```

**Reference answer**

```text
The progress_token method returns a reference to the progress token stored within the ProgressSubscriber.
```

**Gold evidence**

`rmcp/crates/rmcp/src/handler/client/progress.rs`

```text
pub fn progress_token(&self) -> &ProgressToken {
```

**Answer**

```text
The `progress_token` method can be used to retrieve the progress token from a `ProgressSubscriber` instance [S3].
```

**Cited passages**

[S3] `rmcp/crates/rmcp/src/handler/client/progress.rs`

```text
pub fn progress_token(&self) -> &ProgressToken {
        &self.progress_token
    }
}
impl Stream for ProgressSubscriber {
    type Item = ProgressNotificationParam;
```

## A004

**Question**

```text
Which specific extension support can be declared using the builder implementation for ClientCapabilities?
```

**Reference answer**

```text
The ClientCapabilities builder implementation provides a method to declare support for the tasks extension in the extensions capability map.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/capabilities.rs`

```text
pub fn enable_tasks(mut self) -> Self {
```

**Answer**

```text
Using the builder implementation for ClientCapabilities, support can be declared for the `io.modelcontextprotocol/tasks` extension [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model/capabilities.rs`

```text
fn enable_skills_with(mut self, skills: SkillsCapability) -> Self {
        let Ok(Value::Object(settings)) = serde_json::to_value(skills) else {
            unreachable!("SkillsCapability serializes to an object")
        };
        self.extensions
            .get_or_insert_with(ExtensionCapabilities::new)
            .insert(super::SKILLS_EXTENSION_ID.to_string(), settings);
        self
    }
}

#[cfg(any(feature = "server", feature = "macros"))]
builder! {
    ClientCapabilities{
        experimental: ExperimentalCapabilities,
        extensions: ExtensionCapabilities,
        #[deprecated(
            since = "1.8.0",
            note = "Roots is deprecated by SEP-2577 and will be removed in a future release. See https://github.com/modelcontextprotocol/modelcontextprotocol/pull/2577"
        )]
        roots: RootsCapabilities,
        #[deprecated(
            since = "1.8.0",
            note = "Sampling is deprecated by SEP-2577 and will be removed in a future release. See https://github.com/modelcontextprotocol/modelcontextprotocol/pull/2577"
        )]
        sampling: SamplingCapability,
        elicitation: ElicitationCapability,
    }
}

#[cfg(any(feature = "server", feature = "macros"))]
impl<S> ClientCapabilitiesBuilder<S> {
    /// Declare support for the `io.modelcontextprotocol/tasks` extension
    /// (SEP-2663) in the `extensions` capability map.
pub fn enable_tasks(mut self) -> Self {
        self.extensions
            .get_or_insert_with(ExtensionCapabilities::new)
            .insert(super::TASKS_EXTENSION_ID.to_string(), JsonObject::new());
        self
    }
}

#[cfg(any(feature = "server", feature = "macros"))]
```

## A005

**Question**

```text
What kind of suggestions do model hints provide for clients choosing models?
```

**Reference answer**

```text
Model hints are advisory suggestions that help clients choose appropriate models.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
Model hints are advisory suggestions that help clients choose appropriate
/// mod
```

**Answer**

```text
Model hints provide advisory suggestions that help clients choose appropriate models, and they can be specific model names or general families like "claude" or "gpt" [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model.rs`

```text
impl Default for ModelPreferences {
fn default() -> Self {
        Self::new()
    }
}

/// A hint suggesting a preferred model name or family.
///
/// Model hints are advisory suggestions that help clients choose appropriate
/// models. They can be specific model names or general families like "claude" or "gpt".
#[derive(Default, Debug, Serialize, Deserialize, Clone, PartialEq)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
#[deprecated(
    since = "2.0.0",
    note = "Sampling is deprecated by SEP-2577 and will be removed in a future release. See https://github.com/modelcontextprotocol/modelcontextprotocol/pull/2577"
)]
pub struct ModelHint {
    /// The suggested model name or family identifier
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}
```

## A006

**Question**

```text
What is the default maximum complete JSON response body size for StreamableHttpClientTransportConfig?
```

**Reference answer**

```text
Maximum complete JSON response body (default: 16 MiB).
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
Maximum complete JSON response body (default: 16 MiB).
```

**Answer**

```text
The default maximum complete JSON response body size for StreamableHttpClientTransportConfig is 16 MiB [S5][S6].
```

**Cited passages**

[S5] `rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
fn default() -> Self {
        Self {
            max_sse_event_size: DEFAULT_MAX_SSE_EVENT_SIZE,
            max_json_response_size: 16 * 1024 * 1024,
            max_error_response_size: 64 * 1024,
        }
    }
}

/// HTTP backend used by [`StreamableHttpClientTransport`].
///
/// The built-in reqwest and Unix socket clients enforce [`StreamableHttpResponseLimits`]
/// (defaulting to 16 MiB per complete JSON response, 64 KiB per HTTP diagnostic
/// prefix, and 16 MiB per SSE event). Limits count bytes before parsing (after
/// decompression, when enabled in reqwest). Oversized
/// JSON bodies are rejected rather than truncated and parsed (reqwest JSON 5xx
/// failures retain HTTP status metadata), while non-JSON error bodies retain at
/// most the diagnostic prefix so legacy discovery fallback still succeeds.
/// These are size limits, not timeouts for servers that stop sending data.
///
/// Custom implementations that parse SSE responses must override
/// [`Self::post_message_with_max_sse_event_size`] and
/// [`Self::get_stream_with_max_sse_event_size`] to enforce the transport's
/// configured event-size limit.
/// Implementations that buffer JSON or HTTP error responses must also override
/// [`Self::post_message_with_response_limits`] to enforce the body-size limits.
///
/// For legacy http, the transport keeps an open response stream alive until
/// its cancellation send finishes or is dropped. This lets a custom client
/// handle the cancellation using state owned by that stream.
pub trait StreamableHttpClient: Clone + Send + 'static {
    type Error: std::error::Error + Send + Sync + 'static;
```

[S6] `rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
fn default() -> Self {
        Self {
            uri: "localhost".into(),
            retry_config: Arc::new(ExponentialBackoff::default()),
            channel_buffer_capacity: 16,
            max_concurrent_requests: 16,
            control_request_timeout: Duration::from_secs(5),
            session_recovery_timeout: Duration::from_secs(5),
            allow_stateless: true,
            auth_header: None,
            custom_headers: HashMap::new(),
            max_sse_event_size: DEFAULT_MAX_SSE_EVENT_SIZE,
            max_json_response_size: StreamableHttpResponseLimits::default().max_json_response_size,
            max_error_response_size: StreamableHttpResponseLimits::default()
                .max_error_response_size,
            reinit_on_expired_session: true,
        }
    }
}

#[cfg(test)]
```

## A007

**Question**

```text
Can the task status message be shown to the end user?
```

**Reference answer**

```text
Optional message describing the current task state. This MAY be exposed to the end-user or model.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/task.rs`

```text
/// Optional message describing the current task state.
    /// This MAY be exposed to the end-user or model.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status_message: Option<String>,
```

**Answer**

```text
Yes, the optional message describing the current task state may be exposed to the end-user or model [S2].
```

**Cited passages**

[S2] `rmcp/crates/rmcp/src/model/task.rs`

```text
pub struct Task {
    /// Stable identifier for this task, generated by the server.
    pub task_id: String,
    /// Current task status.
    pub status: TaskStatus,
    /// Optional message describing the current task state.
    /// This MAY be exposed to the end-user or model.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status_message: Option<String>,
    /// ISO 8601 timestamp when the task was created.
    pub created_at: String,
    /// ISO 8601 timestamp when the task was last updated.
    pub last_updated_at: String,
    /// Time-to-live duration from creation in integer milliseconds; `None`
    /// (serialized as `null`) means unlimited. The server may discard the task
    /// after the TTL elapses. This value MAY change over the lifetime of a task.
    pub ttl_ms: Option<u64>,
    /// Suggested polling interval in integer milliseconds. Clients SHOULD honor
    /// this value to avoid overwhelming the server. This value MAY change over
    /// the lifetime of a task.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub poll_interval_ms: Option<u64>,
}
```

## A008

**Question**

```text
What method can be used to instantiate ReadResourceRequestParams by supplying a URI?
```

**Reference answer**

```text
You can instantiate ReadResourceRequestParams with a specified URI by using the new function.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
/// Create a new ReadResourceRequestParams with the given URI.
    pub fn new(uri: impl Into<String>) -> Self {
```

**Answer**

```text
The `ReadResourceRequestParams::new` method can be used to instantiate `ReadResourceRequestParams` with a given URI [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model.rs`

```text
paginated_result!(ListResourceTemplatesResult {
    resource_templates: Vec<ResourceTemplate>
});

const_string!(ReadResourceRequestMethod = "resources/read");
/// Parameters for reading a specific resource
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
pub struct ReadResourceRequestParams {
    /// Protocol-level metadata for this request (SEP-1319)
    #[serde(rename = "_meta", default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<RequestMetaObject>,
    /// The URI of the resource to read
    pub uri: String,
    /// Client responses to server-initiated input requests from a previous
    /// [`InputRequiredResult`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_responses: Option<InputResponses>,
    /// Opaque request state echoed back from a previous [`InputRequiredResult`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_state: Option<String>,
}
impl ReadResourceRequestParams {
    /// Create a new ReadResourceRequestParams with the given URI.
pub fn new(uri: impl Into<String>) -> Self {
        Self {
            meta: None,
            uri: uri.into(),
            input_responses: None,
            request_state: None,
        }
    }

    /// Set the metadata for this request.
```

## A009

**Question**

```text
What requirement must be met before EventStore::store_event returns?
```

**Reference answer**

```text
Events must be committed before EventStore::store_event returns so the returned ID is safe to send to a client.
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/streamable_http_server/session/store.rs`

```text
events must be committed before [`EventStore::store_event`] returns so the
/// returned ID is safe to send to a cli
```

**Answer**

```text
Events must be committed before `EventStore::store_event` returns so the returned ID is safe to send to a client [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/transport/streamable_http_server/session/store.rs`

```text
use std::pin::Pin;

use futures::Stream;

use crate::{
    model::InitializeRequestParams, transport::common::server_side_http::ServerSseMessage,
};

/// An opaque identifier for a persisted SSE event.
pub type EventId = String;

/// An opaque identifier for an SSE stream.
pub type StreamId = String;

/// A stream of persisted SSE events in delivery order.
pub type EventStream = Pin<Box<dyn Stream<Item = ServerSseMessage> + Send + Sync + 'static>>;

/// Type alias for boxed event store errors.
pub type EventStoreError = Box<dyn std::error::Error + Send + Sync + 'static>;

/// Persistent storage for resumable Streamable HTTP events.
///
/// Implementations typically use a database or distributed log shared by all
/// server instances. Event IDs must be globally unique across all streams, and
/// events must be committed before [`EventStore::store_event`] returns so the
/// returned ID is safe to send to a client.
#[async_trait::async_trait]
pub trait EventStore: Send + Sync + 'static {
    /// Persist an event and return the opaque ID clients should receive.
///
    /// The store assigns a globally unique ID and must retain its association
    /// with `stream_id` so a later replay only returns events from that stream.
    async fn store_event(
        &self,
        stream_id: &str,
        event: &ServerSseMessage,
    ) -> Result<EventId, EventStoreError>;

    /// Return events strictly after `last_event_id` in delivery order.
    ///
    /// Implementations must locate the stream from the globally unique event
    /// ID and yield only later events from that stream, with their originally
    /// assigned event IDs.
    ///
    /// A finite stream enables reconnect-and-poll behavior. Implementations
    /// backed by a distributed log may keep the stream open to deliver new
    /// events as they are appended by any server instance.
async fn replay_events_after(
        &self,
        last_event_id: &str,
    ) -> Result<EventStream, EventStoreError>;
}
impl std::fmt::Debug for dyn EventStore {
fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("<EventStore>")
    }
}

/// State persisted to an external store for cross-instance session recovery.
///
/// When a client reconnects to a different server instance, the new instance
/// loads this state to transparently replay the `initialize` handshake without
/// the client needing to re-initialize.
#[non_exhaustive]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
```

## A010

**Question**

```text
What is the designation of the initial message transmitted across a newly opened subscription connection?
```

**Reference answer**

```text
First notification sent on an established subscription stream.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
First notification sent on an established subscription stream.
```

**Answer**

```text
The initial notification sent on an established subscription stream is the SubscriptionsAcknowledgedNotification [S9].
```

**Cited passages**

[S9] `rmcp/crates/rmcp/src/model.rs`

```text
pub fn with_meta(mut self, meta: NotificationMetaObject) -> Self {
        self.meta = Some(meta);
        self
    }
}

/// First notification sent on an established subscription stream.
pub type SubscriptionsAcknowledgedNotification = Notification<
    SubscriptionsAcknowledgedNotificationMethod,
    SubscriptionsAcknowledgedNotificationParams,
>;

// =============================================================================
// PROMPT MANAGEMENT
// =============================================================================

const_string!(ListPromptsRequestMethod = "prompts/list");
/// Request to list all available prompts from a server
pub type ListPromptsRequest =
    RequestOptionalParam<ListPromptsRequestMethod, PaginatedRequestParams>;
```

## A011

**Question**

```text
What is the specific command to rebuild the Dev Container in Visual Studio Code?
```

**Reference**: no reference.

**Answer**

```text
The specific command to rebuild the Dev Container in Visual Studio Code is `Dev Containers: Reopen in Container` [S1].
```

**Cited passages**

[S1] `rmcp/docs/DEVCONTAINER.md`

```text
## Development with Dev Container and GitHub Codespaces

This repository provides a Dev Container to easily set up a development environment. Using Dev Container allows you to work in a consistent development environment with pre-configured dependencies and tools, whether locally or in the cloud with GitHub Codespaces.

### Prerequisites

**For Local Development:**

* [Docker Desktop](https://www.docker.com/products/docker-desktop/) or any other compatible container runtime (e.g., Podman, OrbStack) installed.
* [Visual Studio Code](https://code.visualstudio.com/) with the [Remote - Containers extension](https://marketplace.visualstudio.com/items?itemName=ms-vscode-remote.remote-containers) installed.

**For GitHub Codespaces:**

* A GitHub account.

### Starting Dev Container

**Using Visual Studio Code (Local):**

1.  Clone the repository.
2.  Open the repository in Visual Studio Code.
3.  Open the command palette in Visual Studio Code (`Ctrl + Shift + P` or `Cmd + Shift + P`) and execute `Dev Containers: Reopen in Container`.

**Using GitHub Codespaces (Cloud):**

1.  Navigate to the repository on GitHub.
2.  Click the "<> Code" button.
3.  Select the "Codespaces" tab.
4.  Click "Create codespace on main" (or your desired branch).

### Dev Container Configuration

Dev Container settings are configured in `.devcontainer/devcontainer.json`. In this file, you can set the Docker image to use, extensions to install, port forwarding, and more. This configuration is used both for local development and GitHub Codespaces.

### Development

Once the Dev Container is started, you can proceed with development as usual. The container already has the necessary tools and libraries installed. In GitHub Codespaces, you will have a fully configured VS Code in your browser or desktop application.

### Stopping Dev Container

**Using Visual Studio Code (Local):**

To stop the Dev Container, open the command palette in Visual Studio Code and execute `Remote: Close Remote Connection`.

**Using GitHub Codespaces (Cloud):**

GitHub Codespaces will automatically stop after a period of inactivity. You can also manually stop the codespace from the Codespaces menu in GitHub.

### More Information

* [Visual Studio Code Dev Containers](https://code.visualstudio.com/docs/remote/containers)
* [Dev Container Specification](https://containers.dev/implementors/json_reference/)
* [GitHub Codespaces](https://github.com/features/codespaces)

This document describes the basic usage of Dev Container and GitHub Codespaces. Add project-specific settings and procedures as needed.
```

## A012

**Question**

```text
What is the description of the slow_sum tool in the TaskDemo struct?
```

**Reference answer**

```text
Sum two numbers after a 2-second delay
```

**Gold evidence**

`rmcp/examples/servers/src/common/task_demo.rs`

```text
#[tool(description = "Sum two numbers after a 2-second delay")]
```

**Answer**

```text
The description of the slow_sum tool is "Sum two numbers after a 2-second delay" [S1].
```

**Cited passages**

[S1] `rmcp/examples/servers/src/common/task_demo.rs`

```text
pub fn new() -> Self {
        Self {
            tool_router: Self::tool_router(),
            tasks: TaskManager::new(),
        }
    }

    /// Long-running tool. Run as a task when the client supports tasks.
    #[tool(description = "Sum two numbers after a 2-second delay")]
async fn slow_sum(
        &self,
        Parameters(SumArgs { a, b }): Parameters<SumArgs>,
    ) -> Result<CallToolResult, McpError> {
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        Ok(CallToolResult::success(vec![ContentBlock::text(
            (a + b).to_string(),
        )]))
    }

    /// Synchronous tool.
    #[tool(description = "Echo a message back immediately")]
```

## A013

**Question**

```text
Why are proxy hosts exempted by the metadata address resolver?
```

**Reference answer**

```text
Exempts the hosts of proxy URLs, since a proxied request resolves only the proxy's name and the proxy resolves the target.
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/auth/metadata_resolver.rs`

```text
/// Exempts the hosts of proxy URLs, since a proxied request resolves only
    /// the proxy's name and the proxy resolves the target.
    pub(super) fn with_proxy_hosts(mut self, proxies: impl IntoIterator<Item = String>) -> Self {
```

**Answer**

```text
Proxy hosts are exempted because a proxied request resolves only the proxy's name and the proxy resolves the target [S2].
```

**Cited passages**

[S2] `rmcp/crates/rmcp/src/transport/auth/metadata_resolver.rs`

```text
impl MetadataAddressResolver {
pub(super) fn new(base_url: &Url) -> Self {
        Self::with_lookup(base_url, Arc::new(SystemResolver)).with_proxy_hosts(
            PROXY_ENV_VARS
                .iter()
                .filter_map(|var| std::env::var(var).ok()),
        )
    }
pub(super) fn with_lookup(base_url: &Url, lookup: Arc<dyn Resolve>) -> Self {
        let base_ip = literal_ip(base_url);
        let base_classes = match base_url.host() {
            Some(Host::Ipv4(v4)) => vec![AddressClass::of(IpAddr::V4(v4))],
            Some(Host::Ipv6(v6)) => vec![AddressClass::of(IpAddr::V6(v6))],
            Some(Host::Domain(domain))
                if AuthorizationManager::is_loopback_metadata_host(Host::Domain(domain)) =>
            {
                vec![AddressClass::Loopback]
            }
            _ => Vec::new(),
        };
        Self {
            base_ip,
            unfiltered_hosts: Arc::new([]),
            base_classes: base_classes.into(),
            lookup,
        }
    }

    /// Exempts the hosts of proxy URLs, since a proxied request resolves only
    /// the proxy's name and the proxy resolves the target.
pub(super) fn with_proxy_hosts(mut self, proxies: impl IntoIterator<Item = String>) -> Self {
        let proxy_hosts = proxies.into_iter().filter_map(|proxy| {
            let proxy = if proxy.contains("://") {
                proxy
            } else {
                format!("http://{proxy}")
            };
            Url::parse(&proxy).ok()?.host_str().map(normalize_host)
        });
        self.unfiltered_hosts = self
            .unfiltered_hosts
            .iter()
            .cloned()
            .chain(proxy_hosts)
            .collect();
        self
    }

    /// Also allows private addresses, whatever the base URL names.
```

## A014

**Question**

```text
What are the constraints on the alignment value specified in `#[repr(align(x))]` or `#[repr(packed(x))]`?
```

**Reference answer**

```text
The alignment value must be a power of two from 1 up to 2^29.
```

**Gold evidence**

`rust-reference/src/type-layout.md`

```text
The alignment value must be a power of two from 1 up to 2<sup>29</sup>.
```

**Answer**

```text
The alignment value must be a power of two from 1 up to 2<sup>29</sup> [S1].
```

**Cited passages**

[S1] `rust-reference/src/type-layout.md`

````text
, 4);
```

[`repr(C)`]: #reprc-enums-with-fields

r[layout.repr.alignment]
### The alignment modifiers

r[layout.repr.alignment.intro]
The `align` and `packed` modifiers can be used to respectively raise or lower the alignment of `struct`s and `union`s. `packed` may also alter the padding between fields (although it will not alter the padding inside of any field). On their own, `align` and `packed` do not provide guarantees about the order of fields in the layout of a struct or the layout of an enum variant, although they may be combined with representations (such as `C`) which do provide such guarantees.

r[layout.repr.alignment.constraint-alignment]
The alignment is specified as an integer parameter in the form of `#[repr(align(x))]` or `#[repr(packed(x))]`. The alignment value must be a power of two from 1 up to 2<sup>29</sup>. For `packed`, if no value is given, as in `#[repr(packed)]`, then the value is 1.

r[layout.repr.alignment.align]
For `align`, if the specified alignment is less than the alignment of the type without the `align` modifier, then the alignment is unaffected.

r[layout.repr.alignment.packed]
For `packed`, if the specified alignment is greater than the type's alignment without the `packed` modifier, then the alignment and layout is unaffected.

r[layout.repr.alignment.packed-fields]
The alignments of each field, for the purpose of positioning fields, is the smaller of the specified alignment and the alignment of the field's type.

r[layout.repr.alignment.packed-padding]
Inter-field padding is guaranteed to be the minimum required in order to satisfy each field's (possibly altered) alignment (although note that, on its own, `packed` does not provide any guarantee about field ordering). An important consequence of these rules is that a type with `#[repr(packed(1))]` (or `#[repr(packed)]`) will have no inter-field padding.

r[layout.repr.alignment.constraint-exclusive]
The `align` and `packed` modifiers cannot be applied on the same type and a `packed` type cannot transitively contain another `align`ed type. `align` and `packed` may only be applied to the [`Rust`] and [`C`] representations.

r[layout.repr.alignment.enum]
The `align` modifier can also be applied on an `enum`. When it is, the effect on the `enum`'s alignment is the same as if the `enum` was wrapped in a newtype `struct` with the same `align` modifier.
````

## A015

**Question**

```text
Which protocol version eliminated the elicitation identifier field for URL elicitations?
```

**Reference answer**

```text
Protocol `2026-07-28` removed this field, making it empty when not present.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
Protocol `2026-07-28` removed this field: it is empty when absent.
```

**Answer**

```text
Protocol version `2026-07-28` removed the elicitation identifier field, making it empty when absent [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model.rs`

```text
/// This should be clear and provide sufficient context for the user to understand
        /// what information they need to provide.
        message: String,

        /// The URL where the user can provide the requested information.
        /// The client should direct the user to this URL to complete the elicitation.
        url: String,
        /// The unique identifier for this elicitation request.
        /// Protocol `2026-07-28` removed this field: it is empty when absent.
        elicitation_id: String,
    },
}
```

## A016

**Question**

```text
How is the LAST set defined for a macro pattern that is a singleton complex NT repeating zero or more times?
```

**Reference answer**

```text
if ε ∈ LAST(`tt ...`) then LAST(M) = LAST(`tt ...`) ∪ sep_set
```

**Gold evidence**

`rust-reference/src/macro-ambiguity.md`

```text
if ε ∈ LAST(`tt ...`) then LAST(M) = LAST(`tt ...`) ∪ sep_set
```

**Answer**

```text
For a singleton complex NT repeating zero or more times, if $\varepsilon \in \text{LAST}(\text{tt} \dots)$, then $\text{LAST}(M) = \text{LAST}(\text{tt} \dots) \cup \text{sep\_set}$ [S1]. 
Otherwise, the sequence $\text{tt} \dots$ must be non-empty, and $\text{LAST}(M) = \text{LAST}(\text{tt} \dots) \cup \{\varepsilon\}$ [S1]. 
Here, `sep_set` is equal to $\{\text{SEP}\}$ if a separator is present, and empty otherwise [S1].
```

**Cited passages**

[S1] `rust-reference/src/macro-ambiguity.md`

```text
thus FIRST(M) = { `OPEN` }.)

    (Note: this critically relies on the property that no simple NT matches the empty fragment.)

r[macro.ambiguity.sets.def.first.complex]
  * Otherwise, M is a token-tree sequence starting with a complex NT: `M = $( tt ... ) OP α`, or `M = $( tt ... ) SEP OP α`, (where `α` is the (potentially empty) sequence of token trees for the rest of the matcher).

      * Let SEP\_SET(M) = { SEP } if SEP is present and ε ∈ FIRST(`tt ...`); otherwise SEP\_SET(M) = {}.

  * Let ALPHA\_SET(M) = FIRST(`α`) if OP = `*` or `?` and ALPHA\_SET(M) = {} if OP = `+`.
  * FIRST(M) = (FIRST(`tt ...`) \\ {ε}) ∪ SEP\_SET(M) ∪ ALPHA\_SET(M).

The definition for complex NTs deserves some justification. SEP\_SET(M) defines the possibility that the separator could be a valid first token for M, which happens when there is a separator defined and the repeated fragment could be empty. ALPHA\_SET(M) defines the possibility that the complex NT could be empty, meaning that M's valid first tokens are those of the following token-tree sequences `α`. This occurs when either `*` or `?` is used, in which case there could be zero repetitions. In theory, this could also occur if `+` was used with a potentially-empty repeating fragment, but this is forbidden by the third invariant.

From there, clearly FIRST(M) can include any token from SEP\_SET(M) or ALPHA\_SET(M), and if the complex NT match is nonempty, then any token starting FIRST(`tt ...`) could work too. The last piece to consider is ε. SEP\_SET(M) and FIRST(`tt ...`) \ {ε} cannot contain ε, but ALPHA\_SET(M) could. Hence, this definition allows M to accept ε if and only if ε ∈ ALPHA\_SET(M) does. This is correct because for M to accept ε in the complex NT case, both the complex NT and α must accept it. If OP = `+`, meaning that the complex NT cannot be empty, then by definition ε ∉ ALPHA\_SET(M). Otherwise, the complex NT can accept zero repetitions, and then ALPHA\_SET(M) = FOLLOW(`α`). So this definition is correct with respect to \varepsilon as well.

r[macro.ambiguity.sets.def.last]
#### LAST

r[macro.ambiguity.sets.def.last.intro]
LAST(M), defined by case analysis on M itself (a sequence of token-trees):

r[macro.ambiguity.sets.def.last.empty]
  * if M is the empty sequence, then LAST(M) = { ε }

r[macro.ambiguity.sets.def.last.token]
  * if M is a singleton token t, then LAST(M) = { t }

r[macro.ambiguity.sets.def.last.rep-star]
  * if M is the singleton complex NT repeating zero or more times, `M = $( tt ... ) *`, or `M = $( tt ... ) SEP *`

      * Let sep_set = { SEP } if SEP present; otherwise sep_set = {}.

      * if ε ∈ LAST(`tt ...`) then LAST(M) = LAST(`tt ...`) ∪ sep_set

      * otherwise, the sequence `tt ...` must be non-empty; LAST(M) = LAST(`tt ...`) ∪ {ε}.

r[macro.ambiguity.sets.def.last.rep-plus]
  * if M is the singleton complex NT repeating one or more times, `M = $( tt ... ) +`, or `M = $( tt ... ) SEP +`

      * Let sep_set = { SEP } if SEP present; otherwise sep_set = {}.

      * if ε ∈ LAST(`tt ...`) then LAST(M) = LAST(`tt ...`) ∪ sep_set

      * otherwise, the sequence `tt ...` must be non-empty; LAST(M) = LAST(`tt ...`)

r[macro.ambiguity.sets.def.last.rep-question]
  * if M is the singleton complex NT repeating zero or one time, `M = $( tt ...) ?`, then LAST(M) = LAST(`tt ...`) ∪ {ε}.

r[macro.ambiguity.sets.def.last.delim]
  * if M is a delimited token-tree sequence `OPEN tt ... CLOSE`, then LAST(M) = { `CLOSE` }.

r[macro.ambiguity.sets.def.last.sequence]
  * if M is a non-empty sequence of token-trees `tt uu ...`,

      * If ε ∈ LAST(`uu ...`), then LAST(M) = LAST(`tt`) ∪ (LAST(`uu ...`) \ { ε }).

      * Otherwise, the sequence `uu ...` must be non-empty; then LAST(M) = LAST(`uu ...`).
```

## A017

**Question**

```text
Where does the CIMD example get the client metadata document?
```

**Reference answer**

```text
Fetch and validate the client metadata document from the client_id URL. Implements MUST / MUST NOT rules from CIMD section 4.1.
```

**Gold evidence**

`rmcp/examples/servers/src/cimd_auth_streamhttp.rs`

```text
/// Fetch and validate the client metadata document from the client_id URL.
/// Implements MUST / MUST NOT rules from CIMD section 4.1.
async fn fetch_and_validate_client_metadata(client_id_url: &str) -> Result<Value, String> {
```

**Answer**

```text
The CIMD example fetches the client metadata document from the `client_id` URL [S2].
```

**Cited passages**

[S2] `rmcp/examples/servers/src/cimd_auth_streamhttp.rs`

```text
"invalid_client_id: client_id URL MUST NOT contain a fragment component".to_string(),
        );
    }

    // MUST NOT contain a username or password
    if !url.username().is_empty() || url.password().is_some() {
        return Err(
            "invalid_client_id: client_id URL MUST NOT contain a username or password component"
                .to_string(),
        );
    }

    Ok(url.to_string())
}

/// Fetch and validate the client metadata document from the client_id URL.
/// Implements MUST / MUST NOT rules from CIMD section 4.1.
async fn fetch_and_validate_client_metadata(client_id_url: &str) -> Result<Value, String> {
    let client = reqwest::Client::new();
    let res = client
        .get(client_id_url)
        .header(
            reqwest::header::ACCEPT,
            "application/json, application/*+json",
        )
        .send()
        .await
        .map_err(|_| "invalid_client: failed to fetch client metadata document".to_string())?;

    if !res.status().is_success() {
        return Err("invalid_client: failed to fetch client metadata document".to_string());
    }

    let json: Value = res
        .json()
        .await
        .map_err(|_| "invalid_client: client metadata document is not valid JSON".to_string())?;

    if !json.is_object() {
        return Err("invalid_client: client metadata document must be a JSON object".to_string());
    }

    // MUST contain a client_id property equal to the URL of the document
    let client_id_value = json.get("client_id").ok_or_else(|| {
        "invalid_client: client metadata document MUST contain client_id".to_string()
    })?;
    if client_id_value != client_id_url {
        return Err(
"invalid_client: client_id property in metadata document MUST match the document URL"
                .to_string(),
        );
    }

    // token_endpoint_auth_method MUST NOT be any shared secret based method
    if let Some(method) = json.get("token_endpoint_auth_method")
        && let Some(method_str) = method.as_str()
    {
        let forbidden = [
            "client_secret_post",
            "client_secret_basic",
            "client_secret_jwt",
        ];
        if forbidden.contains(&method_str) || method_str.starts_with("client_secret_") {
            return Err("invalid_client: token_endpoint_auth_method MUST NOT be a shared secret based method".to_string());
        }
    }

    // client_secret and client_secret_expires_at MUST NOT be used
    if json.get("client_secret").is_some() {
        return Err(
            "invalid_client: client_secret MUST NOT be present in client metadata".to_string(),
        );
    }
    if json.get("client_secret_expires_at").is_some() {
        return Err(
            "invalid_client: client_secret_expires_at MUST NOT be present in client metadata"
                .to_string(),
        );
    }

    Ok(json)
}

/// Validate redirect_uri against metadata.redirect_uris (exact match).
```

## A018

**Question**

```text
What URL is used in the test case for URL-based elicitation parameters?
```

**Reference answer**

```text
The URL used in the test case for URL elicitation parameters is https://example.com/form.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
url": "https://example.com/form",
```

**Answer**

```text
The URL used in the test case for URL-based elicitation parameters is `https://example.com/form` [S2][S5].
```

**Cited passages**

[S2] `rmcp/crates/rmcp/src/model.rs`

```text
let json_data_url = json!({
                "_meta": { "meta_url_key_1": "meta url value 1" },
            "mode": "url",
            "message": "Please fill out the form at the following URL.",
            "url": "https://example.com/form",
            "elicitationId": "elicitation-123"
        });
        let elicitation_url: ElicitRequestParams =
            serde_json::from_value(json_data_url).expect("Deserialization failed");
        if let ElicitRequestParams::UrlElicitationParams {
            meta,
            message,
            url,
            elicitation_id,
        } = elicitation_url
        {
            assert_eq!(
                meta,
                Some(RequestMetaObject(MetaObject(
                    object!({ "meta_url_key_1": "meta url value 1" })
                )))
            );
            assert_eq!(message, "Please fill out the form at the following URL.");
            assert_eq!(url, "https://example.com/form");
            assert_eq!(elicitation_id, "elicitation-123");
        } else {
            panic!("Expected UrlElicitationParams");
        }
    }

    #[test]
```

[S5] `rmcp/crates/rmcp/src/model.rs`

```text
message: "Please fill out the form at the following URL.".to_string(),
            url: "https://example.com/form".to_string(),
            elicitation_id: "elicitation-123".to_string(),
        };
        let json_url = serde_json::to_value(&url_elicitation).expect("Serialization failed");
        let expected_url_json = json!({
            "_meta": { "meta_url_key_1": "meta url value 1" },
            "mode": "url",
            "message": "Please fill out the form at the following URL.",
            "url": "https://example.com/form",
            "elicitationId": "elicitation-123"
        });
        assert_eq!(json_url, expected_url_json);
    }

    #[test]
fn test_url_elicitation_without_elicitation_id() {
        let params: ElicitRequestParams = serde_json::from_value(json!({
            "mode": "url",
            "url": "https://mcp.example.com/ui/set_api_key",
            "message": "Please provide your API key to continue."
        }))
        .expect("Deserialization failed");
        assert_eq!(serde_json::to_value(&params).unwrap()["elicitationId"], "");
    }

    #[test]
```

## A019

**Question**

```text
What should a client do if the result_type field is absent on the wire?
```

**Reference answer**

```text
Per the spec 'the client MUST treat the absent field as "complete"'.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
per the spec "the client MUST treat the absent field as
    /// `"co
```

**Answer**

```text
Per the spec, the client must treat the absent field as `"complete"`. [S1][S2][S3][S4][S5][S6]
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model.rs`

```text
pub struct CompleteResult {
    /// Result type discriminator (SEP-2322). Required by the [spec schema]
    /// for servers implementing protocol version `2026-07-28`, but optional
    /// here because this type also models results from older protocol
    /// versions, which do not carry the field: `None` means absent on the
    /// wire, and per the spec "the client MUST treat the absent field as
    /// `"complete"`". Constructors default to `Some(ResultType::COMPLETE)`;
    /// the server handler clears the field when responding to peers that
    /// negotiated an older version.
    ///
    /// [spec schema]: https://github.com/modelcontextprotocol/modelcontextprotocol/blob/271ecc9accafdd9b83a3c869fa67c22953b2af80/schema/2026-07-28/schema.ts#L219-L235
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result_type: Option<ResultType>,
    pub completion: CompletionInfo,
    #[serde(rename = "_meta", skip_serializing_if = "Option::is_none")]
    pub meta: Option<MetaObject>,
}
```

[S2] `rmcp/crates/rmcp/src/model.rs`

```text
pub struct GetPromptResult {
    /// Result type discriminator (SEP-2322). Required by the [spec schema]
    /// for servers implementing protocol version `2026-07-28`, but optional
    /// here because this type also models results from older protocol
    /// versions, which do not carry the field: `None` means absent on the
    /// wire, and per the spec "the client MUST treat the absent field as
    /// `"complete"`". Constructors default to `Some(ResultType::COMPLETE)`;
    /// the server handler clears the field when responding to peers that
    /// negotiated an older version.
    ///
    /// [spec schema]: https://github.com/modelcontextprotocol/modelcontextprotocol/blob/271ecc9accafdd9b83a3c869fa67c22953b2af80/schema/2026-07-28/schema.ts#L219-L235
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result_type: Option<ResultType>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub messages: Vec<PromptMessage>,
    #[serde(rename = "_meta", skip_serializing_if = "Option::is_none")]
```

[S3] `rmcp/crates/rmcp/src/model.rs`

```text
fn from(_value: EmptyResult) {}
}

/// Indicates the type of a result object, allowing the client to
/// determine how to parse the response.
///
/// The spec defines this as an open string (`"complete" | "input_required" | string`),
/// so unknown values are preserved rather than rejected. Servers implementing this
/// protocol version MUST include `resultType` in every result. For backward
/// compatibility, clients MUST treat an absent field as `"complete"`.
///
/// Ordinary results model the field as `Option<ResultType>`: `None` means the
/// field is absent on the wire. Constructors default to `Some(COMPLETE)`, and
/// the server handler strips the `"complete"` discriminator before responding
/// to peers that negotiated a protocol version older than `2026-07-28`, so
/// legacy sessions keep their historical wire shape (see
/// [`ServerResult::strip_result_type_for_legacy_peer`]).
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
```

[S4] `rmcp/crates/rmcp/src/model.rs`

```text
pub struct CallToolResult {
    /// Result type discriminator (SEP-2322). Required by the [spec schema]
    /// for servers implementing protocol version `2026-07-28`, but optional
    /// here because this type also models results from older protocol
    /// versions, which do not carry the field: `None` means absent on the
    /// wire, and per the spec "the client MUST treat the absent field as
    /// `"complete"`". Constructors default to `Some(ResultType::COMPLETE)`;
    /// the server handler clears the field when responding to peers that
    /// negotiated an older version.
    ///
    /// [spec schema]: https://github.com/modelcontextprotocol/modelcontextprotocol/blob/271ecc9accafdd9b83a3c869fa67c22953b2af80/schema/2026-07-28/schema.ts#L219-L235
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result_type: Option<ResultType>,
    /// The content returned by the tool (text, images, etc.)
    #[serde(default)]
    pub content: Vec<ContentBlock>,
    /// An optional JSON value that represents the structured result of the tool call.
```

[S5] `rmcp/crates/rmcp/src/model.rs`

```text
pub struct ReadResourceResult {
    /// Result type discriminator (SEP-2322). Required by the [spec schema]
    /// for servers implementing protocol version `2026-07-28`, but optional
    /// here because this type also models results from older protocol
    /// versions, which do not carry the field: `None` means absent on the
    /// wire, and per the spec "the client MUST treat the absent field as
    /// `"complete"`". Constructors default to `Some(ResultType::COMPLETE)`;
    /// the server handler clears the field when responding to peers that
    /// negotiated an older version.
    ///
    /// [spec schema]: https://github.com/modelcontextprotocol/modelcontextprotocol/blob/271ecc9accafdd9b83a3c869fa67c22953b2af80/schema/2026-07-28/schema.ts#L219-L235
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result_type: Option<ResultType>,
    /// Time, in milliseconds, that this result may be treated as fresh (SEP-2549).
    /// Required by spec version 2026-07-28, but optional here to maintain compatibility
    /// with older spec versions.
    #[serde(
```

[S6] `rmcp/crates/rmcp/src/model.rs`

```text
macro_rules! paginated_result {
    ($t:ident {
        $i_item: ident: $t_item: ty
    }) => {
        #[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
        #[serde(rename_all = "camelCase")]
        #[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
        #[expect(clippy::exhaustive_structs, reason = "intentionally exhaustive")]
        pub struct $t {
            /// Result type discriminator (SEP-2322). Required by the [spec schema]
            /// for servers implementing protocol version `2026-07-28`, but optional
            /// here because this type also models results from older protocol
            /// versions, which do not carry the field: `None` means absent on the
            /// wire, and per the spec "the client MUST treat the absent field as
            /// `"complete"`". Constructors default to `Some(ResultType::COMPLETE)`;
            /// the server handler clears the field when responding to peers that
            /// negotiated an older version.
            ///
```

## A020

**Question**

```text
What resources are listed by the Counter server's `list_resources` method?
```

**Reference answer**

```text
The Counter server lists two resources: "str:////Users/to/some/path/" named "cwd" and "memo://insights" named "memo-name".
```

**Gold evidence**

`rmcp/examples/servers/src/common/counter.rs`

```text
resources: vec![
                self._create_resource_text("str:////Users/to/some/path/", "cwd"),
                self._create_resource_text("memo://insights", "memo-name"),
            ],
```

**Answer**

```text
The Counter server's `list_resources` method lists resources with the URIs `"str:////Users/to/some/path/"` named `"cwd"` and `"memo://insights"` named `"memo-name"` [S1].
```

**Cited passages**

[S1] `rmcp/examples/servers/src/common/counter.rs`

```text
async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, McpError> {
        Ok(ListResourcesResult {
            resources: vec![
                self._create_resource_text("str:////Users/to/some/path/", "cwd"),
                self._create_resource_text("memo://insights", "memo-name"),
            ],
            ..Default::default()
        })
    }
```

## A021

**Question**

```text
Which tool in the counter example returns the current session id, and on which transport does it work?
```

**Reference answer**

```text
Returns the `Mcp-Session-Id` of the current session (streamable HTTP only).
```

**Gold evidence**

`rmcp/examples/servers/src/common/counter.rs`

```text
/// Returns the `Mcp-Session-Id` of the current session (streamable HTTP only).
    #[tool(description = "Get the session ID for this connection")]
    fn get_session_id(&self, ctx: RequestContext<RoleServer>) -> Result<CallToolResult, McpError> {
```

**Answer**

```text
The `get_session_id` tool returns the session ID in the counter example [S1]. It works on streamable HTTP only [S1].
```

**Cited passages**

[S1] `rmcp/examples/servers/src/common/counter.rs`

```text
fn sum(
        &self,
        Parameters(StructRequest { a, b }): Parameters<StructRequest>,
    ) -> Result<CallToolResult, McpError> {
        Ok(CallToolResult::success(vec![ContentBlock::text(
            (a + b).to_string(),
        )]))
    }

    /// Returns the `Mcp-Session-Id` of the current session (streamable HTTP only).
    #[tool(description = "Get the session ID for this connection")]
fn get_session_id(&self, ctx: RequestContext<RoleServer>) -> Result<CallToolResult, McpError> {
        let session_id = ctx
            .extensions
            .get::<axum::http::request::Parts>()
            .and_then(|parts| parts.headers.get("mcp-session-id"))
            .map(|v| v.to_str().unwrap_or("(non-ascii)").to_owned());

        match session_id {
            Some(id) => Ok(CallToolResult::success(vec![ContentBlock::text(id)])),
            None => Ok(CallToolResult::success(vec![ContentBlock::text(
                "no session (not running over streamable HTTP?)",
            )])),
        }
    }
}

#[prompt_router]
```

## A022

**Question**

```text
What is the primary purpose of integration tests in Rust?
```

**Reference answer**

```text
To verify that various components of a library function correctly when combined.
```

**Gold evidence**

`rust-book/src/ch11-03-test-organization.md`

```text
Their purpose is to test
whether many parts of your library work together correctly.
```

**Answer**

```text
The purpose of integration tests is to test whether many parts of your library work together correctly [S1][S3]. They check that many parts of the library work correctly in the same way any other external code would, using only the library's public API [S1][S3][S5].
```

**Cited passages**

[S1] `rust-book/src/ch11-03-test-organization.md`

````text
can call `internal_adder`. If you
don’t think private functions should be tested, there’s nothing in Rust that
will compel you to do so.

### Integration Tests

In Rust, integration tests are entirely external to your library. They use your
library in the same way any other code would, which means they can only call
functions that are part of your library’s public API. Their purpose is to test
whether many parts of your library work together correctly. Units of code that
work correctly on their own could have problems when integrated, so test
coverage of the integrated code is important as well. To create integration
tests, you first need a _tests_ directory.

#### The _tests_ Directory

We create a _tests_ directory at the top level of our project directory, next
to _src_. Cargo knows to look for integration test files in this directory. We
can then make as many test files as we want, and Cargo will compile each of the
files as an individual crate.

Let’s create an integration test. With the code in Listing 11-12 still in the
_src/lib.rs_ file, make a _tests_ directory, and create a new file named
_tests/integration_test.rs_. Your directory structure should look like this:

```text
adder
├── Cargo.lock
├── Cargo.toml
├── src
│   └── lib.rs
└── tests
    └── integration_test.rs
```

Enter the code in Listing 11-13 into the _tests/integration_test.rs_ file.

<Listing number="11-13" file-name="tests/integration_test.rs" caption="An integration test of a function in the `adder` crate">

```rust,ignore
{{#rustdoc_include ../listings/ch11-writing-automated-tests/listing-11-13/tests/integration_test.rs}}
```

</Listing>

Each file in the _tests_ directory is a separate crate, so we need to bring our
library into each test crate’s scope. For that reason, we add `use
adder::add_two;` at the top of the code, which we didn’t need in the unit tests.

We don’t need to annotate any code in _tests/integration_test.rs_ with
`#[cfg(test)]`. Cargo treats the _tests_ directory specially and compiles files
in this directory only when we run `cargo test`. Run `cargo test` now:

```console
{{#include ../listings/ch11-writing-automated-tests/listing-11-13/output.txt}}
```
````

[S3] `rust-book/src/ch11-03-test-organization.md`

````text
src
│   └── lib.rs
└── tests
    ├── common
    │   └── mod.rs
    └── integration_test.rs
```

This is the older naming convention that Rust also understands that we mentioned
in [“Alternate File Paths”][alt-paths]<!-- ignore --> in Chapter 7. Naming the
file this way tells Rust not to treat the `common` module as an integration test
file. When we move the `setup` function code into _tests/common/mod.rs_ and
delete the _tests/common.rs_ file, the section in the test output will no longer
appear. Files in subdirectories of the _tests_ directory don’t get compiled as
separate crates or have sections in the test output.

After we’ve created _tests/common/mod.rs_, we can use it from any of the
integration test files as a module. Here’s an example of calling the `setup`
function from the `it_adds_two` test in _tests/integration_test.rs_:

<span class="filename">Filename: tests/integration_test.rs</span>

```rust,ignore
{{#rustdoc_include ../listings/ch11-writing-automated-tests/no-listing-13-fix-shared-test-code-problem/tests/integration_test.rs}}
```

Note that the `mod common;` declaration is the same as the module declaration
we demonstrated in Listing 7-21. Then, in the test function, we can call the
`common::setup()` function.

#### Integration Tests for Binary Crates

If our project is a binary crate that only contains a _src/main.rs_ file and
doesn’t have a _src/lib.rs_ file, we can’t create integration tests in the
_tests_ directory and bring functions defined in the _src/main.rs_ file into
scope with a `use` statement. Only library crates expose functions that other
crates can use; binary crates are meant to be run on their own.

This is one of the reasons Rust projects that provide a binary have a
straightforward _src/main.rs_ file that calls logic that lives in the
_src/lib.rs_ file. Using that structure, integration tests _can_ test the
library crate with `use` to make the important functionality available. If the
important functionality works, the small amount of code in the _src/main.rs_
file will work as well, and that small amount of code doesn’t need to be tested.

## Summary

Rust’s testing features provide a way to specify how code should function to
ensure that it continues to work as you expect, even as you make changes. Unit
tests exercise different parts of a library separately and can test private
implementation details. Integration tests check that many parts of the library
work together correctly, and they use the library’s public API to test the code
in the same way external code will use it. Even though Rust’s type system and
ownership rules help prevent some kinds of bugs, tests are still important to
reduce logic bugs having to do with how your code is expected to behave.

Let’s combine the knowledge you learned in this chapter and in previous
chapters to work on a project!
````

[S5] `rust-book/src/ch11-03-test-organization.md`

```text
## Test Organization

As mentioned at the start of the chapter, testing is a complex discipline, and
different people use different terminology and organization. The Rust community
thinks about tests in terms of two main categories: unit tests and integration
tests. _Unit tests_ are small and more focused, testing one module in isolation
at a time, and can test private interfaces. _Integration tests_ are entirely
external to your library and use your code in the same way any other external
code would, using only the public interface and potentially exercising multiple
modules per test.

Writing both kinds of tests is important to ensure that the pieces of your
library are doing what you expect them to, separately and together.
```

## A023

**Question**

```text
What does a `None` value (or `null` when serialized) represent for the `ttl_ms` field in the `Task` struct?
```

**Reference answer**

```text
A `None` value (serialized as `null`) for `ttl_ms` means unlimited time-to-live duration.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/task.rs`

```text
Time-to-live duration from creation in integer milliseconds; `None`
    /// (serialized as `null`) means unlimi
```

**Answer**

```text
A `None` value (or `null` when serialized) for the `ttl_ms` field in the `Task` struct represents unlimited retention [S1][S3]. Tasks with `ttl_ms: None` are retained for the lifetime of the manager [S10].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model/task.rs`

```text
fn ttl_ms_null_means_unlimited() {
        let mut task = base_task(TaskStatus::Working);
        task.ttl_ms = None;
        let value = serde_json::to_value(&task).unwrap();
        assert_eq!(value["ttlMs"], serde_json::Value::Null);
        let roundtrip: Task = serde_json::from_value(value).unwrap();
        assert_eq!(roundtrip.ttl_ms, None);
    }

    #[test]
```

[S3] `rmcp/crates/rmcp/src/model/task.rs`

```text
pub struct Task {
    /// Stable identifier for this task, generated by the server.
    pub task_id: String,
    /// Current task status.
    pub status: TaskStatus,
    /// Optional message describing the current task state.
    /// This MAY be exposed to the end-user or model.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status_message: Option<String>,
    /// ISO 8601 timestamp when the task was created.
    pub created_at: String,
    /// ISO 8601 timestamp when the task was last updated.
    pub last_updated_at: String,
    /// Time-to-live duration from creation in integer milliseconds; `None`
    /// (serialized as `null`) means unlimited. The server may discard the task
    /// after the TTL elapses. This value MAY change over the lifetime of a task.
    pub ttl_ms: Option<u64>,
    /// Suggested polling interval in integer milliseconds. Clients SHOULD honor
    /// this value to avoid overwhelming the server. This value MAY change over
    /// the lifetime of a task.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub poll_interval_ms: Option<u64>,
}
```

[S10] `rmcp/crates/rmcp/src/task_manager.rs`

```text
/// SEP-2663 lets servers delete expired tasks *at any time* after the TTL,
/// so retaining them longer as an observation grace period is a server-side
/// policy choice, not a wire-contract change. Clients may treat the task as
/// unusable after `createdAt + ttlMs` regardless.
///
/// Tasks with `ttl_ms: None` are retained for the lifetime of the manager
/// (spec: unlimited retention) — bound task creation or call
/// [`Self::shutdown`] yourself if you spawn such tasks in a long-lived
/// server. There is no background sweeper; an idle manager holds its entries
/// until the next call.
#[derive(Clone, Default)]
pub struct TaskManager {
    inner: Arc<Mutex<TaskManagerInner>>,
}
```

## A024

**Question**

```text
What is the designation of the initial message transmitted across a newly opened subscription connection?
```

**Reference answer**

```text
First notification sent on an established subscription stream.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
First notification sent on an established subscription stream.
```

**Answer**

```text
The initial message sent on an established subscription stream is the SubscriptionsAcknowledgedNotification [S9].
```

**Cited passages**

[S9] `rmcp/crates/rmcp/src/model.rs`

```text
pub fn with_meta(mut self, meta: NotificationMetaObject) -> Self {
        self.meta = Some(meta);
        self
    }
}

/// First notification sent on an established subscription stream.
pub type SubscriptionsAcknowledgedNotification = Notification<
    SubscriptionsAcknowledgedNotificationMethod,
    SubscriptionsAcknowledgedNotificationParams,
>;

// =============================================================================
// PROMPT MANAGEMENT
// =============================================================================

const_string!(ListPromptsRequestMethod = "prompts/list");
/// Request to list all available prompts from a server
pub type ListPromptsRequest =
    RequestOptionalParam<ListPromptsRequestMethod, PaginatedRequestParams>;
```

## A025

**Question**

```text
What struct is used to pull the opaque state generated by the server in the prior MRTR cycle?
```

**Reference answer**

```text
The RequestState struct extracts the opaque state returned by the server during the previous MRTR round.
```

**Gold evidence**

`rmcp/crates/rmcp/src/handler/server/tool.rs`

```text
/// Extracts the opaque state returned by the server during the previous MRTR round.
```

**Answer**

```text
The `ToolCallContext` struct contains the opaque state returned by the server during the previous MRTR round [S3].
```

**Cited passages**

[S3] `rmcp/crates/rmcp/src/handler/server/tool.rs`

```text
pub struct ToolCallContext<'s, S> {
    /// The request-specific context for this tool call.
    pub request_context: RequestContext<RoleServer>,
    /// The server handling this tool call.
    pub service: &'s S,
    /// The name of the tool being called.
    pub name: Cow<'static, str>,
    /// The arguments supplied for the tool call.
    pub arguments: Option<JsonObject>,
    /// Client responses to input requests from the previous MRTR round.
    pub input_responses: Option<crate::model::InputResponses>,
    /// Opaque state returned by the server during the previous MRTR round.
    pub request_state: Option<String>,
}
```

## A026

**Question**

```text
What happens if a type implements both `Drop` and `Copy`?
```

**Reference**: no reference.

**Answer**

```text
Rust will not let you annotate a type with `Copy` if the type, or any of its parts, has implemented the `Drop` trait [S1][S2]. If you add the `Copy` annotation to a type that implements `Drop`, you will get a compile-time error [S2]. `Copy` can only be implemented for types which do not implement `Drop` [S1].
```

**Cited passages**

[S1] `rust-reference/src/special-types-and-traits.md`

```text
::cmp`] are used to overload [operators], [indexing expressions], and [call expressions].

r[lang-types.deref]
## `Deref` and `DerefMut`

As well as overloading the unary `*` operator, [`Deref`] and [`DerefMut`] are also used in [method resolution] and [deref coercions].

r[lang-types.drop]
## `Drop`

The [`Drop`] trait provides a [destructor], to be run whenever a value of this type is to be destroyed.

r[lang-types.copy]
## `Copy`

r[lang-types.copy.intro]
The [`Copy`] trait changes the semantics of a type implementing it.

r[lang-types.copy.behavior]
Values whose type implements `Copy` are copied rather than moved upon assignment.

r[lang-types.copy.constraint]
`Copy` can only be implemented for types which do not implement `Drop`, and whose fields are all `Copy`. For enums, this means all fields of all variants have to be `Copy`. For unions, this means all variants have to be `Copy`.

r[lang-types.copy.builtin-types]
`Copy` is implemented by the compiler for

r[lang-types.copy.tuple]
* [Tuples] of `Copy` types

r[lang-types.copy.fn-pointer]
* [Function pointers]

r[lang-types.copy.fn-item]
* [Function items]
```

[S2] `rust-book/src/ch04-01-what-is-ownership.md`

```text
difference
between deep and shallow copying here, so calling `clone` wouldn’t do anything
different from the usual shallow copying, and we can leave it out.

Rust has a special annotation called the `Copy` trait that we can place on
types that are stored on the stack, as integers are (we’ll talk more about
traits in [Chapter 10][traits]<!-- ignore -->). If a type implements the `Copy`
trait, variables that use it do not move, but rather are trivially copied,
making them still valid after assignment to another variable.

Rust won’t let us annotate a type with `Copy` if the type, or any of its parts,
has implemented the `Drop` trait. If the type needs something special to happen
when the value goes out of scope and we add the `Copy` annotation to that type,
we’ll get a compile-time error. To learn about how to add the `Copy` annotation
to your type to implement the trait, see [“Derivable
Traits”][derivable-traits]<!-- ignore --> in Appendix C.

So, what types implement the `Copy` trait? You can check the documentation for
the given type to be sure, but as a general rule, any group of simple scalar
values can implement `Copy`, and nothing that requires allocation or is some
form of resource can implement `Copy`. Here are some of the types that
implement `Copy`:

- All the integer types, such as `u32`.
- The Boolean type, `bool`, with values `true` and `false`.
- All the floating-point types, such as `f64`.
- The character type, `char`.
- Tuples, if they only contain types that also implement `Copy`. For example,
  `(i32, i32)` implements `Copy`, but `(i32, String)` does not.
```

## A027

**Question**

```text
What fallback polling interval is applied if none is specified by the task creation response?
```

**Reference answer**

```text
If the task creation response does not specify a poll interval, a default of 500 milliseconds is used.
```

**Gold evidence**

`rmcp/examples/clients/src/task_stdio.rs`

```text
let poll_ms = create.task.poll_interval_ms.unwrap_or(500);
```

**Answer**

```text
The default suggested polling interval applied when none is specified is `DEFAULT_POLL_INTERVAL_MS`, which is 1,000 milliseconds [S8][S11].
```

**Cited passages**

[S8] `rmcp/crates/rmcp/src/task_manager.rs`

```text
//! before `tasks/get` for that id would resolve.

use std::{
    collections::HashMap,
    pin::Pin,
    sync::{Arc, Mutex},
    time::Instant,
};

use futures::Future;
use tokio::sync::oneshot;

use crate::{
    error::ErrorData as McpError,
    model::{
        CallToolResult, DetailedTask, InputRequest, InputRequests, JsonObject, Task, TaskPayload,
        TaskStatus,
    },
};

/// Default TTL (5 minutes, in milliseconds) applied when none is specified.
pub const DEFAULT_TASK_TTL_MS: u64 = 300_000;

/// Default suggested polling interval, in milliseconds.
pub const DEFAULT_POLL_INTERVAL_MS: u64 = 1_000;

/// Helper to generate an ISO 8601 timestamp for task metadata.
pub fn current_timestamp() -> String {
    chrono::Utc::now().to_rfc3339()
}

/// Handle passed to a running task operation, allowing it to surface
/// server-to-client requests (elicitation, sampling, roots) mid-task and
/// await the client's `tasks/update` response.
#[derive(Clone)]
```

[S11] `rmcp/crates/rmcp/src/task_manager.rs`

```text
fn default() -> Self {
        Self {
            ttl_ms: Some(DEFAULT_TASK_TTL_MS),
            poll_interval_ms: Some(DEFAULT_POLL_INTERVAL_MS),
            status_message: None,
        }
    }
}
```

## A028

**Question**

```text
What happens to temporaries if an expression's evaluation is interrupted, and how do C-string literal expressions handle their represented bytes and trailing bytes?
```

**Reference answer**

```text
When an operand to an expression breaks out, returns, or panics, the temporaries (which are associated with the expression's scope and normally moved from after evaluation) are dropped in reverse order. Meanwhile, a C-string literal expression's represented bytes are followed by a null byte to produce a reference to a statically allocated CStr.
```

**Gold evidence**

`rust-reference/src/destructors.md`

```text
Since the temporaries are moved from once the expression is evaluated, dropping them has no effect unless one of the operands to an expression breaks out of the expression, returns, or [panics][panic].
```

`rust-reference/src/expressions/literal-expr.md`

```text
The expression's value is a reference to a statically allocated [CStr] whose array of bytes contains the represented bytes followed by a null byte.
```

**Answer**

```text
Dropping temporaries has no effect unless one of the operands to an expression breaks out of the expression, returns, or panics [S3]. C string literal expressions produce a reference to a statically allocated `CStr` whose array of bytes contains the represented bytes followed by a null byte [S1].
```

**Cited passages**

[S1] `rust-reference/src/expressions/literal-expr.md`

````text
expression's value is a reference to a statically allocated array containing the [Unicode scalar values] of the characters in the represented string, in the same order.

> [!NOTE]
> The permitted forms of [BYTE_STRING_LITERAL] and [RAW_BYTE_STRING_LITERAL] tokens ensure that these rules always produce array element values in the range of [`u8`][numeric types].

Examples of byte string literal expressions:

```rust
b"foo"; br"foo";                     // foo
b"\"foo\""; br#""foo""#;             // "foo"

b"foo #\"# bar";
br##"foo #"# bar"##;                 // foo #"# bar

b"\x52"; b"R"; br"R";                // R
b"\\x52"; br"\x52";                  // \x52
```

r[expr.literal.c-string]
## C string literal expressions

r[expr.literal.c-string.intro]
A C string literal expression consists of a single [C_STRING_LITERAL] or [RAW_C_STRING_LITERAL] token.

r[expr.literal.c-string.type]
The expression's type is a shared reference (with `static` lifetime) to the standard library [CStr] type. That is, the type is `&'static core::ffi::CStr`.

r[expr.literal.c-string.no-suffix]
The token must not have a suffix.

r[expr.literal.c-string.literal-content]
The token's _literal content_ is the sequence of characters following the first `"` and preceding the last `"` in the string representation of the token.

r[expr.literal.c-string.represented]
The literal expression's _represented bytes_ are a sequence of bytes derived from the literal content as follows:

r[expr.literal.c-string.escape]
* If the token is a [C_STRING_LITERAL], the literal content is treated as a sequence of items, each of which is either a single Unicode character other than `\` or an [escape]. The sequence of items is converted to a sequence of bytes as follows:
  * Each single Unicode character contributes its UTF-8 representation.
  * Each [simple escape] contributes the [Unicode scalar value] of its escaped value.
  * Each [8-bit escape] contributes a single byte containing the [Unicode scalar value] of its escaped value.
  * Each [unicode escape] contributes the UTF-8 representation of its escaped value.
  * Each [string continuation escape] contributes no bytes.

r[expr.literal.c-string.raw]
* If the token is a [RAW_C_STRING_LITERAL], the represented bytes are the UTF-8 encoding of the literal content.

> [!NOTE]
> The permitted forms of [C_STRING_LITERAL] and [RAW_C_STRING_LITERAL] tokens ensure that the represented bytes never include a null byte.

r[expr.literal.c-string.result]
The expression's value is a reference to a statically allocated [CStr] whose array of bytes contains the represented bytes followed by a null byte.

Examples of C string literal expressions:

```rust
c"foo"; cr"foo";                     // foo
c"\"foo\""; cr#""foo""#;             // "foo"

c"foo #\"# bar";
cr##"foo #"# bar"##;                 // foo #"# bar

c"\x52"; c"R"; cr"R";                // R
c"\\x52"; cr"\x52";                  // \x52

c"æ";                                // LATIN SMALL LETTER AE (U+00E6)
c"\u{00E6}";                         // LATIN SMALL LETTER AE (U+00E6)
c"\xC3\xA6";                         // LATIN SMALL LETTER AE (U+00E6)
````

[S3] `rust-reference/src/destructors.md`

````text
` is dropped here
    }
    // `guard scrutinee` is dropped here
    _ => (),
}
```

r[destructors.scope.operands]
### Operands

Temporaries are also created to hold the result of operands to an expression while the other operands are evaluated. The temporaries are associated to the scope of the expression with that operand. Since the temporaries are moved from once the expression is evaluated, dropping them has no effect unless one of the operands to an expression breaks out of the expression, returns, or [panics][panic].

```rust
# struct PrintOnDrop(&'static str);
# impl Drop for PrintOnDrop {
#     fn drop(&mut self) {
#         println!("drop({})", self.0);
#     }
# }
loop {
    // Tuple expression doesn't finish evaluating so operands drop in reverse order
    (
        PrintOnDrop("Outer tuple first"),
        PrintOnDrop("Outer tuple second"),
        (
            PrintOnDrop("Inner tuple first"),
            PrintOnDrop("Inner tuple second"),
            break,
        ),
        PrintOnDrop("Never created"),
    );
}
```

r[destructors.scope.const-promotion]
````

## A029

**Question**

```text
What error is returned if a response has a status of NOT_FOUND and a session was attached?
```

**Reference answer**

```text
If the response status is NOT_FOUND and a session was attached, the function returns a StreamableHttpError::SessionExpired error.
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/common/reqwest/streamable_http_client.rs`

```text
if status == reqwest::StatusCode::NOT_FOUND && session_was_attached {
            return Err(StreamableHttpError::SessionExpired);
        }
```

**Answer**

```text
If a response has a status of NOT_FOUND and a session was attached, a `StreamableHttpError::SessionExpired` error is returned [S1][S6].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/transport/common/unix_socket.rs`

```text
return Err(StreamableHttpError::InsufficientScope(
                InsufficientScopeError {
                    www_authenticate_header: header_str.to_string(),
                    required_scope: scope,
                },
            ));
        }

        if matches!(status, StatusCode::ACCEPTED | StatusCode::NO_CONTENT) {
            return Ok(StreamableHttpPostResponse::Accepted);
        }

        if status == StatusCode::NOT_FOUND && session_was_attached {
            return Err(StreamableHttpError::SessionExpired);
        }

        let content_length = response
            .headers()
            .get(http::header::CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse::<u64>().ok());
        let content_type = response.headers().get(http::header::CONTENT_TYPE).cloned();
        let session_id = response
            .headers()
            .get(HEADER_SESSION_ID)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string());

        if !status.is_success() {
            let is_json = content_type
                .as_ref()
                .is_some_and(|ct| ct.as_bytes().starts_with(JSON_MIME_TYPE.as_bytes()));
            // Match reqwest: preserve 401/403 status without buffering a full
```

[S6] `rmcp/crates/rmcp/src/transport/common/reqwest/streamable_http_client.rs`

```text
return Err(StreamableHttpError::AuthRequired(AuthRequiredError {
                www_authenticate_header: header,
            }));
        }
        if response.status() == reqwest::StatusCode::FORBIDDEN
            && let Some(header) = response.headers().get(WWW_AUTHENTICATE)
        {
            let header_str = header.to_str().map_err(|_| {
                StreamableHttpError::UnexpectedServerResponse(Cow::from(
                    "invalid www-authenticate header value",
                ))
            })?;
            let scope = extract_scope_from_header(header_str);
            return Err(StreamableHttpError::InsufficientScope(
                InsufficientScopeError {
                    www_authenticate_header: header_str.to_string(),
                    required_scope: scope,
                },
            ));
        }
        let status = response.status();
        if matches!(
            status,
            reqwest::StatusCode::ACCEPTED | reqwest::StatusCode::NO_CONTENT
        ) {
            return Ok(StreamableHttpPostResponse::Accepted);
        }
        if status == reqwest::StatusCode::NOT_FOUND && session_was_attached {
            return Err(StreamableHttpError::SessionExpired);
        }
        let content_type = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .map(|ct| String::from_utf8_lossy(ct.as_bytes()).to_string());
        let is_json_response = content_type
            .as_deref()
```

## A030

**Question**

```text
What does the custom deserializer for CreateTaskResult require the resultType to be?
```

**Reference answer**

```text
The custom deserializer for CreateTaskResult requires the resultType to be "task".
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/task.rs`

```text
Custom deserializer that requires `resultType: "task"`.
```

**Answer**

```text
The custom deserializer for `CreateTaskResult` requires `resultType` to be `"task"` [S1][S2].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model/task.rs`

```text
impl<'de> Deserialize<'de> for CreateTaskResult {
fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Helper {
            result_type: ResultType,
            #[serde(flatten)]
            task: Task,
            #[serde(rename = "_meta", default)]
            meta: Option<MetaObject>,
        }
        let helper = Helper::deserialize(deserializer)?;
        if !helper.result_type.is_task() {
            return Err(serde::de::Error::custom(
                "CreateTaskResult requires resultType to be \"task\"",
            ));
        }
        Ok(CreateTaskResult {
            result_type: helper.result_type,
            task: helper.task,
            meta: helper.meta,
        })
    }
}
impl CreateTaskResult {
    /// Create a new `CreateTaskResult` from the seed task state.
```

[S2] `rmcp/crates/rmcp/src/model/task.rs`

```text
pub struct CreateTaskResult {
    /// Always `"task"`.
    pub result_type: ResultType,
    /// Seed state of the newly created task, flattened at the top level.
    #[serde(flatten)]
    pub task: Task,
    #[serde(rename = "_meta", default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<MetaObject>,
}

// Custom deserializer that requires `resultType: "task"`. Without this,
// `CreateTaskResult` would greedily match other task-shaped results (e.g.
// `tasks/get` responses, which also carry `taskId`/`status` at the top level
// but use `resultType: "complete"`) inside `#[serde(untagged)]` unions such
// as `ServerResult`.
```

## A031

**Question**

```text
Why does the Rust Book choose not to use async and await in the final project chapter?
```

**Reference answer**

```text
Building a thread pool is a big enough challenge on its own, without adding in building an async runtime!
```

**Gold evidence**

`rust-book/src/ch21-00-final-project-a-web-server.md`

```text
Building a thread pool is a
big enough challenge on its own, without adding in building an async runtime!
```

**Answer**

```text
The Rust Book chooses not to use async and await in the final project chapter because building a thread pool is already a big enough challenge on its own without adding an async runtime [S1].
```

**Cited passages**

[S1] `rust-book/src/ch21-00-final-project-a-web-server.md`

```text
Hi from Rust”" src="img/trpl21-01.png" class="center" style="width: 50%;" />

<span class="caption">Figure 21-1: Our final shared project</span>

Before we get started, we should mention two details. First, the method we’ll
use won’t be the best way to build a web server with Rust. Community members
have published a number of production-ready crates available at
[crates.io](https://crates.io/) that provide more complete web server and
thread pool implementations than we’ll build. However, our intention in this
chapter is to help you learn, not to take the easy route. Because Rust is a
systems programming language, we can choose the level of abstraction we want to
work with and can go to a lower level than is possible or practical in other
languages.

Second, we will not be using async and await here. Building a thread pool is a
big enough challenge on its own, without adding in building an async runtime!
However, we will note how async and await might be applicable to some of the
same problems we will see in this chapter. Ultimately, as we noted back in
Chapter 17, many async runtimes use thread pools for managing their work.

We’ll therefore write the basic HTTP server and thread pool manually so that
you can learn the general ideas and techniques behind the crates you might use
in the future.
```

## A032

**Question**

```text
How many Unix socket connections are established per request by the client?
```

**Reference answer**

```text
Each request opens a new Unix socket connection (no connection pooling).
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/common/unix_socket.rs`

```text
Each request opens a new Unix socket connection (no connection pooling).
```

**Answer**

```text
Each request opens a new Unix socket connection [S2][S5].
```

**Cited passages**

[S2] `rmcp/crates/rmcp/src/transport/common/unix_socket.rs`

```text
async fn connect_unix(socket_path: &str) -> Result<UnixStream, std::io::Error> {
    #[cfg(target_os = "linux")]
    if let Some(abstract_name) = socket_path.strip_prefix('\0') {
        let abstract_name = abstract_name.to_string();
        let std_stream = tokio::task::spawn_blocking(move || {
            use std::os::linux::net::SocketAddrExt;
            let addr = std::os::unix::net::SocketAddr::from_abstract_name(&abstract_name)?;
            let stream = std::os::unix::net::UnixStream::connect_addr(&addr)?;
            stream.set_nonblocking(true)?;
            Ok::<_, std::io::Error>(stream)
        })
        .await
        .map_err(std::io::Error::other)??;
        return UnixStream::from_std(std_stream);
    }

    UnixStream::connect(socket_path).await
}

/// Opens a new Unix socket connection and sends the HTTP request.
/// One connection per request — the sidecar proxy handles connection pooling.
async fn send_http_request(
    socket_path: &str,
    request: Request<Full<Bytes>>,
) -> Result<http::Response<Incoming>, UnixSocketError> {
    let stream = connect_unix(socket_path).await?;
    let io = TokioIo::new(stream);
    let (mut sender, conn) = hyper::client::conn::http1::handshake(io).await?;

    tokio::spawn(async move {
        if let Err(e) = conn.await {
            tracing::warn!("unix socket HTTP/1.1 connection error: {e}");
        }
    });

    Ok(sender.send_request(request).await?)
}

/// Applies custom headers to a request builder, rejecting reserved headers.
```

[S5] `rmcp/crates/rmcp/src/transport/common/unix_socket.rs`

````text
fn from(e: UnixSocketError) -> Self {
        StreamableHttpError::Client(e)
    }
}

/// HTTP client that routes requests through a Unix domain socket.
///
/// Implements [`StreamableHttpClient`] using `hyper` over `tokio::net::UnixStream`,
/// enabling MCP hosts in Kubernetes environments to connect through Envoy sidecars
/// or other Unix socket-based proxies.
///
/// Each request opens a new Unix socket connection (no connection pooling).
/// This is appropriate when connecting through a sidecar proxy that manages
/// its own upstream connection pool.
///
/// # Example
///
/// ```rust,no_run
/// use rmcp::transport::{StreamableHttpClientTransport, UnixSocketHttpClient};
/// use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
///
/// let client = UnixSocketHttpClient::new("/var/run/envoy.sock", "http://mcp-server.internal/mcp");
/// let config = StreamableHttpClientTransportConfig::with_uri("http://mcp-server.internal/mcp");
````

## A033

**Question**

```text
What are the valid primitive representations for enums in Rust?
```

**Reference answer**

```text
The *primitive representations* are the representations with the same names as the primitive integer types. That is: `u8`, `u16`, `u32`, `u64`, `u128`, `usize`, `i8`, `i16`, `i32`, `i64`, `i128`, and `isize`.
```

**Gold evidence**

`rust-reference/src/type-layout.md`

```text
The *primitive representations* are the representations with the same names as the primitive integer types. That is: `u8`, `u16`, `u32`, `u64`, `u128`, `usize`, `i8`, `i16`, `i32`, `i64`, `i128`, and `isize`.
```

**Answer**

```text
The valid primitive representations for enums are `u8`, `u16`, `u32`, `u64`, `u128`, `usize`, `i8`, `i16`, `i32`, `i64`, `i128`, and `isize` [S1].
```

**Cited passages**

[S1] `rust-reference/src/type-layout.md`

````text
f32, u64);

#[repr(C)]
#[derive(Copy, Clone)]
struct MyCFields { x: u32, y: u8 }

// This struct could be omitted (it is a zero-sized type), and it must be in
// C/C++ headers.
#[repr(C)]
#[derive(Copy, Clone)]
struct MyDFields;
```

r[layout.repr.primitive]
### Primitive representations

r[layout.repr.primitive.intro]
The *primitive representations* are the representations with the same names as the primitive integer types. That is: `u8`, `u16`, `u32`, `u64`, `u128`, `usize`, `i8`, `i16`, `i32`, `i64`, `i128`, and `isize`.

r[layout.repr.primitive.constraint]
Primitive representations can only be applied to enumerations and have different behavior whether the enum has fields or no fields. It is an error for [zero-variant enums] to have a primitive representation. Combining two primitive representations together is an error.

r[layout.repr.primitive.enum]
#### Primitive representation of field-less enums

A [field-less enum] with a primitive representation has the same size and alignment as the primitive type of the same name.

> [!NOTE]
> Enums with a primitive representation have discriminant values of the type named by the representation. See [items.enum.discriminant.type-primitive].

r[layout.repr.primitive.adt]
#### Primitive representation of enums with fields

The representation of a primitive representation enum is a `repr(C)` union of `repr(C)` structs for each variant with a field. The first field of each struct in the union is the primitive representation version of the enum with all fields removed ("the tag") and the remaining fields are the fields of that variant.

> [!NOTE]
> This representation is unchanged if the tag is given its own member in the union, should that make manipulation more clear for you (although to follow the C++ standard the tag member should be wrapped in a `struct`).

> [!NOTE]
> This representation is quite different from `repr(C)` for enums with fields.

```rust
// This enum has the same representation as ...
#[repr(u8)]
enum MyEnum {
    A(u32),
    B(f32, u64),
    C { x: u32, y: u8 },
    D,
 }
````

## A034

**Question**

```text
Which specific enum variants are considered final or terminal by the status checking function?
```

**Reference answer**

```text
The completed, failed, and cancelled enum variants are classified as terminal statuses by the `is_terminal` method.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/task.rs`

```text
pub fn is_terminal(&self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Cancelled)
    }
```

**Answer**

```text
The status checking function returns `true` for the terminal statuses `completed`, `failed`, and `cancelled` [S3]. These correspond to the `Completed`, `Failed`, and `Cancelled` enum variants [S3].
```

**Cited passages**

[S3] `rmcp/crates/rmcp/src/model/task.rs`

```text
pub enum TaskStatus {
    /// The request is currently being processed.
    #[default]
    Working,
    /// The server needs input from the client before the task can proceed.
    InputRequired,
    /// The request completed successfully and the result is available.
    /// This includes tool calls that returned results with `isError: true`.
    Completed,
    /// The request failed due to a JSON-RPC error during execution.
    Failed,
    /// The request was cancelled before completion.
    Cancelled,
}
impl TaskStatus {
    /// Returns `true` for terminal statuses (`completed`, `failed`, `cancelled`).
pub fn is_terminal(&self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Cancelled)
    }
}

/// Operational metadata about ongoing work (spec `Task`, SEP-2663).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
```

## A035

**Question**

```text
What type represents the size field in the Resource struct?
```

**Reference answer**

```text
The size field is represented as an optional 64-bit unsigned integer.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/resource.rs`

```text
pub size: Option<u64>,
```

**Answer**

```text
The size field in the Resource struct is represented by `Option<u64>` [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model/resource.rs`

```text
pub struct Resource {
    /// The URI of this resource (e.g. `file:///path/to/file`).
    pub uri: String,
    /// The programmatic name of the resource.
    pub name: String,
    /// Optional human-readable display title.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Optional description of what this resource represents.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The MIME type of this resource, if known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
    /// The size of the raw resource content in bytes (before base64/tokenization), if known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    /// Optional set of icons the client may display for this resource.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icons: Option<Vec<Icon>>,
    /// Optional protocol-level metadata for this resource.
```

## A036

**Question**

```text
What is the consequence of providing incorrect signatures within an external block?
```

**Reference answer**

```text
Failing to do so may lead to undefined behavior.
```

**Gold evidence**

`rust-reference/src/unsafe-keyword.md`

```text
Failing to do so may lead to undefined behavior.
```

**Answer**

```text
The consequence of providing incorrect signatures within an external block is that it may lead to undefined behavior [S1].
```

**Cited passages**

[S1] `rust-reference/src/unsafe-keyword.md`

```text
../rustc/lints/listing/allowed-by-default.html#unsafe-op-in-unsafe-fn

r[unsafe.extern]
## Unsafe external blocks (`unsafe extern`)

r[unsafe.extern.intro]
The programmer who declares an [external block] must assure that the signatures of the items contained within are correct. Failing to do so may lead to undefined behavior.  That this obligation has been met is indicated by writing `unsafe extern`.

r[unsafe.extern.edition2024]
> [!EDITION-2024]
> Prior to edition 2024, `extern` blocks were allowed without being qualified as `unsafe`.

[external block]: items/external-blocks.md

r[unsafe.attribute]
## Unsafe attributes (`#[unsafe(attr)]`)

An [unsafe attribute] is one that has extra safety conditions that must be upheld when using the attribute. The compiler cannot check whether these conditions have been upheld.  To assert that they have been, these attributes must be wrapped in `unsafe(..)`, e.g. `#[unsafe(no_mangle)]`.

[unsafe attribute]: attributes.md
```

## A037

**Question**

```text
What is the specific eviction duration or TTL configured for retaining terminal tasks in the task manager?
```

**Reference**: no reference.

**Answer**

```text
Terminal tasks are retained for one further `ttl_ms` window past their terminal transition so pollers can observe the final state [S2]. Tasks with `ttl_ms: None` are retained for the lifetime of the manager [S2].
```

**Cited passages**

[S2] `rmcp/crates/rmcp/src/task_manager.rs`

```text
pub fn with_status_message(mut self, message: impl Into<String>) -> Self {
        self.status_message = Some(message.into());
        self
    }
}

/// Server-side task store and executor for the SEP-2663 Tasks extension.
///
/// Cheaply cloneable; all clones share the same state.
///
/// # Retention
///
/// Entries are swept opportunistically on every `spawn` / `get_task` /
/// `update_task` / `cancel_task` / `running_task_count` call: non-terminal
/// tasks whose `ttl_ms` has elapsed are marked `failed` (their operation is
/// aborted), and terminal tasks are evicted after being retained for one
/// further `ttl_ms` window past their terminal transition so pollers can
/// observe the final state.
///
/// Note that the retention window intentionally extends past the
/// creation-based lifetime that `ttl_ms` advertises on the wire: a task that
/// runs to its TTL deadline is marked `failed` around `created + ttl_ms` and
/// stays observable until roughly `created + 2 × ttl_ms`. This is compliant —
/// SEP-2663 lets servers delete expired tasks *at any time* after the TTL,
/// so retaining them longer as an observation grace period is a server-side
/// policy choice, not a wire-contract change. Clients may treat the task as
/// unusable after `createdAt + ttlMs` regardless.
///
/// Tasks with `ttl_ms: None` are retained for the lifetime of the manager
/// (spec: unlimited retention) — bound task creation or call
/// [`Self::shutdown`] yourself if you spawn such tasks in a long-lived
/// server. There is no background sweeper; an idle manager holds its entries
/// until the next call.
#[derive(Clone, Default)]
pub struct TaskManager {
    inner: Arc<Mutex<TaskManagerInner>>,
}
```

## A038

**Question**

```text
What behavior results if execution unwinds out of inline assembly code, and how does the compiler generally treat the instructions within such assembly code due to rules like black-box execution?
```

**Reference answer**

```text
Behavior is undefined if execution unwinds out of the assembly code (or if it calls a function that unwinds). Furthermore, the compiler must treat the assembly code as a black box and cannot assume that the instructions in the assembly code are the ones that will actually end up executed.
```

**Gold evidence**

`rust-reference/src/inline-assembly.md`

```text
Behavior is undefined if execution unwinds out of the assembly code.
```

`rust-reference/src/inline-assembly.md`

```text
This effectively means that the compiler must treat the assembly code as a black box and only take the interface specification into account, not the instructions themselves.
```

**Answer**

```text
Behavior is undefined if execution unwinds out of the assembly code [S1]. The compiler must treat the assembly code as a black box and can only take the interface specification into account rather than the instructions themselves [S1].
```

**Cited passages**

[S1] `rust-reference/src/inline-assembly.md`

```text
the same as an LLVM `undef` which can have a different value every time you read it (since such a concept does not exist in assembly code).

r[asm.rules.reg-not-output]
- Any registers not specified as outputs must have the same value upon exiting the assembly code as they had on entry, otherwise behavior is undefined.
  - This only applies to registers which can be specified as an input or output. Other registers follow target-specific rules.
  - Note that a `lateout` may be allocated to the same register as an `in`, in which case this rule does not apply. Code should not rely on this however since it depends on the results of register allocation.

r[asm.rules.unwind]
- Behavior is undefined if execution unwinds out of the assembly code.
  - This also applies if the assembly code calls a function which then unwinds.

r[asm.rules.mem-same-as-ffi]
- The set of memory locations that assembly code is allowed to read and write are the same as those allowed for an FFI function.
  - If the `readonly` option is set, then only memory reads are allowed.
  - If the `nomem` option is set then no reads or writes to memory are allowed.
  - These rules do not apply to memory which is private to the assembly code, such as stack space allocated within it.

r[asm.rules.black-box]
- The compiler cannot assume that the instructions in the assembly code are the ones that will actually end up executed.
  - This effectively means that the compiler must treat the assembly code as a black box and only take the interface specification into account, not the instructions themselves.
  - Runtime code patching is allowed, via target-specific mechanisms.
  - However there is no guarantee that each block of assembly code in the source directly corresponds to a single instance of instructions in the object file; the compiler is free to duplicate or deduplicate the assembly code in `asm!` blocks.
```

## A039

**Question**

```text
What JSON value represents an unlimited ttl_ms for a task, and which HTTP header name is defined as HEADER_SESSION_ID?
```

**Reference answer**

```text
An unlimited ttl_ms is represented by serde_json::Value::Null (or None), and HEADER_SESSION_ID is defined as "Mcp-Session-Id".
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/task.rs`

```text
assert_eq!(value["ttlMs"], serde_json::Value::Null);
```

`rmcp/crates/rmcp/src/transport/common/http_header.rs`

```text
pub const HEADER_SESSION_ID: &str = "Mcp-Session-Id";
```

**Answer**

```text
An unlimited `ttl_ms` for a task is represented by `serde_json::Value::Null` [S1]. The HTTP header name defined as `HEADER_SESSION_ID` is `"Mcp-Session-Id"` [S4].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model/task.rs`

```text
fn ttl_ms_null_means_unlimited() {
        let mut task = base_task(TaskStatus::Working);
        task.ttl_ms = None;
        let value = serde_json::to_value(&task).unwrap();
        assert_eq!(value["ttlMs"], serde_json::Value::Null);
        let roundtrip: Task = serde_json::from_value(value).unwrap();
        assert_eq!(roundtrip.ttl_ms, None);
    }

    #[test]
```

[S4] `rmcp/crates/rmcp/src/transport/common/http_header.rs`

```text
pub const HEADER_SESSION_ID: &str = "Mcp-Session-Id";
pub const HEADER_LAST_EVENT_ID: &str = "Last-Event-Id";
pub const HEADER_MCP_PROTOCOL_VERSION: &str = "MCP-Protocol-Version";
pub const EVENT_STREAM_MIME_TYPE: &str = "text/event-stream";
pub const JSON_MIME_TYPE: &str = "application/json";

// SEP-2243 standard headers, gated on protocol version >= 2026-07-28.
pub const HEADER_MCP_METHOD: &str = "Mcp-Method";
pub const HEADER_MCP_NAME: &str = "Mcp-Name";
pub const HEADER_MCP_PARAM_PREFIX: &str = "Mcp-Param-";

/// Sentinel wrapping a Base64-encoded SEP-2243 header value (`=?base64?<b64>?=`).
pub const BASE64_HEADER_PREFIX: &str = "=?base64?";
pub const BASE64_HEADER_SUFFIX: &str = "?=";

/// Reserved headers that must not be overridden by user-supplied custom headers.
/// `MCP-Protocol-Version` is in this list but is allowed through because the worker
/// injects it after initialization.
#[allow(dead_code)]
pub(crate) const RESERVED_HEADERS: &[&str] = &[
    "accept",
    HEADER_SESSION_ID,
    HEADER_MCP_PROTOCOL_VERSION, // allowed through by validate_custom_header; worker injects it post-init
    HEADER_LAST_EVENT_ID,
];

/// Checks whether a custom header name is allowed.
/// Returns `Ok(())` if allowed, `Err(name)` if rejected as reserved.
/// `MCP-Protocol-Version` is reserved but allowed through (the worker injects it post-init).
#[cfg(feature = "client-side-sse")]
pub(crate) fn validate_custom_header(name: &http::HeaderName) -> Result<(), String> {
    if RESERVED_HEADERS
        .iter()
        .any(|&r| name.as_str().eq_ignore_ascii_case(r))
    {
        if name
            .as_str()
            .eq_ignore_ascii_case(HEADER_MCP_PROTOCOL_VERSION)
        {
            return Ok(());
        }
        return Err(name.to_string());
    }
    Ok(())
}

/// Extracts the `scope=` parameter from a `WWW-Authenticate` header value.
```

## A040

**Question**

```text
How are the precise memory layout of a struct and the data structures created by the Rust compiler for async code handled?
```

**Reference answer**

```text
The precise memory layout of a struct is not specified unless a particular layout is specified using the repr attribute, while data structures for async code (such as state machines) are automatically created and managed by the Rust compiler.
```

**Gold evidence**

`rust-reference/src/items/structs.md`

```text
The precise memory layout of a struct is not specified.
```

`rust-book/src/ch17-01-futures-and-syntax.md`

```text
Fortunately, the Rust compiler creates and
manages the state machine data structures for async code automatically.
```

**Answer**

```text
The precise memory layout of a struct is not specified by default, but a particular layout can be specified using the `repr` attribute [S2][S8]. Additionally, the Rust compiler automatically creates and manages the state machine data structures for async code [S3].
```

**Cited passages**

[S2] `rust-reference/src/items/structs.md`

````text
fields, defined by leaving off the list of fields entirely. Such a struct implicitly defines a [constant] of its type with the same name. For example:

```rust
struct Cookie;
let c = [Cookie, Cookie {}, Cookie, Cookie {}];
```

is equivalent to

```rust
struct Cookie {}
const Cookie: Cookie = Cookie {};
let c = [Cookie, Cookie {}, Cookie, Cookie {}];
```

r[items.struct.layout]
The precise memory layout of a struct is not specified. One can specify a particular layout using the [`repr` attribute].

[`repr` attribute]: ../type-layout.md#representations
[constant]: constant-items.md
[struct type]: ../types/struct.md
[tuple type]: ../types/tuple.md
[type namespace]: ../names/namespaces.md
[value namespace]: ../names/namespaces.md
````

[S3] `rust-book/src/ch17-01-futures-and-syntax.md`

````text
rustdoc_include ../listings/ch17-async-await/no-listing-state-machine/src/lib.rs:enum}}
```

Writing the code to transition between each state by hand would be tedious and
error-prone, however, especially when you need to add more functionality and
more states to the code later. Fortunately, the Rust compiler creates and
manages the state machine data structures for async code automatically. The
normal borrowing and ownership rules around data structures all still apply,
and happily, the compiler also handles checking those for us and provides
useful error messages. We’ll work through a few of those later in the chapter.

Ultimately, something has to execute this state machine, and that something is
a runtime. (This is why you may come across mentions of _executors_ when
looking into runtimes: an executor is the part of a runtime responsible for
executing the async code.)
````

[S8] `rust-reference/src/types/struct.md`

```text
r[type.struct]
# Struct types

r[type.struct.intro]
A `struct` *type* is a heterogeneous product of other types, called the *fields* of the type.[^structtype]

r[type.struct.constructor]
New instances of a `struct` can be constructed with a [struct expression].

r[type.struct.layout]
The memory layout of a `struct` is undefined by default to allow for compiler optimizations like field reordering, but it can be fixed with the [`repr` attribute]. In either case, fields may be given in any order in a corresponding struct *expression*; the resulting `struct` value will always have the same memory layout.

r[type.struct.field-visibility]
The fields of a `struct` may be qualified by [visibility modifiers], to allow access to data in a struct outside a module.

r[type.struct.tuple]
A _tuple struct_ type is just like a struct type, except that the fields are anonymous.
```

## A041

**Question**

```text
What method creates a basic StreamableHttpClientWorker using default client settings and a provided web address?
```

**Reference answer**

```text
pub fn new_simple(url: impl Into<Arc<str>>) -> Self
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
pub fn new_simple(url: impl Into<Arc<str>>) -> Self {
```

**Answer**

```text
The `new_simple` method creates a basic `StreamableHttpClientWorker` using default client settings and a provided web address [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
impl<C: StreamableHttpClient + Default> StreamableHttpClientWorker<C> {
pub fn new_simple(url: impl Into<Arc<str>>) -> Self {
        Self {
            client: C::default(),
            config: StreamableHttpClientTransportConfig {
                uri: url.into(),
                ..Default::default()
            },
        }
    }
}
impl<C: StreamableHttpClient> StreamableHttpClientWorker<C> {
```

## A042

**Question**

```text
What error message is sent to the handler if a streamable HTTP response stream closes before its final response and was not cancelled?
```

**Reference answer**

```text
If a streamable HTTP response stream closes before its final response without being cancelled, an error with the message "streamable HTTP response stream closed before its final response" is sent to the handler.
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
streamable HTTP response stream closed before its final response
```

**Answer**

```text
The error message sent to the handler is "streamable HTTP response stream closed before its final response" [S2].
```

**Cited passages**

[S2] `rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
Event::StreamResult { request_id, result } => {
                    if let Some(request_id) = request_id {
                        Self::drain_queued_stream_messages(
                            &mut sse_worker_rx,
                            &mut context,
                            &mut pending_stream_response_ids,
                        )
                        .await?;
                        let cancelled = request_stream_cancellations
                            .remove(&request_id)
                            .is_some_and(|registration| registration.token().is_cancelled());
                        if pending_stream_response_ids.remove(&request_id) && !cancelled {
                            context
                                .send_to_handler(ServerJsonRpcMessage::error(
                                    ErrorData::transport_closed(
                                        "streamable HTTP response stream closed before its final response",
                                    ),
                                    Some(request_id),
                                ))
                                .await?;
                        }
                    }
                    if result.is_err() {
                        tracing::warn!(
                            "sse client event stream terminated with error: {:?}",
                            result
                        );
                    }
                }
            }
        };

        // Stop outstanding http requests before deleting their session.
        transport_task_ct.cancel();
        drop(posts);
        drop(control_posts);
        drop(pending_message);
        drop(recovery_posts);
        streams.abort_all();

        // Cleanup session before returning (ensures close() waits for session deletion)
        // Use a timeout to prevent indefinite hangs if the server is unresponsive
        if let Some(cleanup) = session_cleanup_info {
            let cleanup_session_id = cleanup.session_id.clone();
```

## A043

**Question**

```text
What happens to the cached tool list when a change notification is processed?
```

**Reference answer**

```text
The client's cached tools/list response is invalidated regardless of whether the notification goes through a subscription or the callback.
```

**Gold evidence**

`rmcp/crates/rmcp/src/handler/client.rs`

```text
The client's cached `tools/list` response is invalidated on either
        /// path.
```

**Answer**

```text
When a change notification is processed, the cached tool list is invalidated [S2]. Specifically, list change notifications discard every cached page of the tool list [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/service/client.rs`

```text
async fn list_change_notification_discards_every_cached_page() {
        let peer = disconnected_peer();
        for cursor in [None, Some("page-a".into()), Some("page-b".into())] {
            let params =
                cursor.map(|cursor| PaginatedRequestParams::default().with_cursor(Some(cursor)));
            let key = list_response_cache_key(TOOL_LIST_CACHE_PREFIX, &params);
            peer.cache_response(
                key,
                ServerResult::ListToolsResult(tools_result(Some(5_000), Some(CacheScope::Public))),
                Some(5_000),
                Some(CacheScope::Public),
            )
            .await;
        }

        peer.invalidate_tool_cache().await;

        for cursor in [None, Some("page-a".into()), Some("page-b".into())] {
            let params =
                cursor.map(|cursor| PaginatedRequestParams::default().with_cursor(Some(cursor)));
            let key = list_response_cache_key(TOOL_LIST_CACHE_PREFIX, &params);
            assert!(peer.cached_response(&key).await.is_none());
        }
    }

    #[tokio::test]
```

[S2] `rmcp/crates/rmcp/src/handler/client.rs`

```text
std::future::ready(())
        }
        fn on_logging_message(
            &self,
            params: LoggingMessageNotificationParam,
            context: NotificationContext<RoleClient>,
        ) -> impl Future<Output = ()> + MaybeSendFuture + '_ {
            std::future::ready(())
        }
        fn on_resource_updated(
            &self,
            params: ResourceUpdatedNotificationParam,
            context: NotificationContext<RoleClient>,
        ) -> impl Future<Output = ()> + MaybeSendFuture + '_ {
            std::future::ready(())
        }
        /// Called for a `notifications/resources/list_changed` notification that
        /// is not routed to a [`Subscription`](crate::service::Subscription).
        ///
        /// See [`Self::on_tool_list_changed`]: on a `2026-07-28` connection,
        /// request it with [`Peer::listen`](crate::service::Peer::listen) and
        /// [`SubscriptionFilterBuilder::resources_list_changed`](crate::model::SubscriptionFilterBuilder::resources_list_changed).
        /// Notifications routed to that subscription are not delivered here. The
        /// cached resource list is invalidated on either path.
        fn on_resource_list_changed(
            &self,
context: NotificationContext<RoleClient>,
        ) -> impl Future<Output = ()> + MaybeSendFuture + '_ {
            std::future::ready(())
        }
        /// Called for a `notifications/tools/list_changed` notification that is
        /// not routed to a [`Subscription`](crate::service::Subscription).
        ///
        /// On a `2026-07-28` connection, a server sends list-changed
        /// notifications on a listen stream that requested them. Open one with
        /// [`Peer::listen`](crate::service::Peer::listen) and a filter built with
        /// [`SubscriptionFilterBuilder::tools_list_changed`](crate::model::SubscriptionFilterBuilder::tools_list_changed),
        /// then read the notifications from the returned subscription.
        /// Notifications routed to a subscription are not delivered to this
        /// callback, so it mainly sees notifications without a matching
        /// subscription: from servers on earlier protocol versions, or from
        /// servers that send them unscoped.
        ///
        /// The client's cached `tools/list` response is invalidated on either
/// path. See `examples/clients/src/subscriptions_streamhttp.rs`.
        fn on_tool_list_changed(
            &self,
            context: NotificationContext<RoleClient>,
        ) -> impl Future<Output = ()> + MaybeSendFuture + '_ {
            std::future::ready(())
        }
        /// Called for a `notifications/prompts/list_changed` notification that is
        /// not routed to a [`Subscription`](crate::service::Subscription).
        ///
        /// See [`Self::on_tool_list_changed`]: on a `2026-07-28` connection,
        /// request it with [`Peer::listen`](crate::service::Peer::listen) and
        /// [`SubscriptionFilterBuilder::prompts_list_changed`](crate::model::SubscriptionFilterBuilder::prompts_list_changed).
        /// Notifications routed to that subscription are not delivered here. The
        /// cached prompt list is invalidated on either path.
        fn on_prompt_list_changed(
            &self,
            context: NotificationContext<RoleClient>,
        ) -> impl Future<Output = ()> + MaybeSendFuture + '_ {
            std::future::ready(())
        }
        fn on_subscriptions_acknowledged(
            &self,
            params: SubscriptionsAcknowledgedNotificationParams,
```

## A044

**Question**

```text
Which protocol version removed the elicitation_id field?
```

**Reference answer**

```text
Protocol 2026-07-28 removed the elicitation_id field: it is empty when absent.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
Protocol `2026-07-28` removed this field: it is empty when absent.
```

**Answer**

```text
Protocol version `2026-07-28` removed the `elicitation_id` field [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model.rs`

```text
/// This should be clear and provide sufficient context for the user to understand
        /// what information they need to provide.
        message: String,

        /// The URL where the user can provide the requested information.
        /// The client should direct the user to this URL to complete the elicitation.
        url: String,
        /// The unique identifier for this elicitation request.
        /// Protocol `2026-07-28` removed this field: it is empty when absent.
        elicitation_id: String,
    },
}
```

## A045

**Question**

```text
What does the size field represent in the Resource struct?
```

**Reference answer**

```text
The size field represents the size of the raw resource content in bytes (before base64/tokenization), if known.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/resource.rs`

```text
/// The size of the raw resource content in bytes (before base64/tokenization), if known.
```

**Answer**

```text
The size field represents the size of the raw resource content in bytes (before base64/tokenization), if known [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model/resource.rs`

```text
pub struct Resource {
    /// The URI of this resource (e.g. `file:///path/to/file`).
    pub uri: String,
    /// The programmatic name of the resource.
    pub name: String,
    /// Optional human-readable display title.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Optional description of what this resource represents.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The MIME type of this resource, if known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
    /// The size of the raw resource content in bytes (before base64/tokenization), if known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    /// Optional set of icons the client may display for this resource.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icons: Option<Vec<Icon>>,
    /// Optional protocol-level metadata for this resource.
```

## A046

**Question**

```text
Which events does replay_events_after return?
```

**Reference answer**

```text
Return events strictly after `last_event_id` in delivery order.  Implementations must locate the stream from the globally unique event ID and yield only later events from that stream, with their originally assigned event IDs.  A finite stream enables reconnect
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/streamable_http_server/session/store.rs`

```text
/// Return events strictly after `last_event_id` in delivery order.
    ///
    /// Implementations must locate the stream from the globally unique event
    /// ID and yield only later events from that stream, with their originally
    /// assigned event IDs.
    ///
    /// A finite stream enables reconnect-and-poll behavior. Implementations
    /// backed by a distributed log may keep the stream open to deliver new
    /// events as they are appended by any server instance.
    async fn replay_events_after(
```

**Answer**

```text
The `replay_events_after` function returns events strictly after `last_event_id` in delivery order [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/transport/streamable_http_server/session/store.rs`

```text
///
    /// The store assigns a globally unique ID and must retain its association
    /// with `stream_id` so a later replay only returns events from that stream.
    async fn store_event(
        &self,
        stream_id: &str,
        event: &ServerSseMessage,
    ) -> Result<EventId, EventStoreError>;

    /// Return events strictly after `last_event_id` in delivery order.
    ///
    /// Implementations must locate the stream from the globally unique event
    /// ID and yield only later events from that stream, with their originally
    /// assigned event IDs.
    ///
    /// A finite stream enables reconnect-and-poll behavior. Implementations
    /// backed by a distributed log may keep the stream open to deliver new
    /// events as they are appended by any server instance.
async fn replay_events_after(
        &self,
        last_event_id: &str,
    ) -> Result<EventStream, EventStoreError>;
}
```

## A047

**Question**

```text
What is the default integer type used for enum discriminants when no explicit type is specified?
```

**Reference**: no reference.

**Answer**

```text
Enums without a primitive representation have discriminants of type `isize` [S1].
```

**Cited passages**

[S1] `rust-reference/src/items/enumerations.md`

````text
``

<span id="custom-discriminant-values-for-fieldless-enumerations"></span>
r[items.enum.discriminant]
## Discriminants

r[items.enum.discriminant.intro]
Each enum instance has a _discriminant_: an integer logically associated to it that is used to determine which variant it holds.

r[items.enum.discriminant.type]
Enums without a [primitive representation] have discriminants of type `isize`. However, the compiler may use a smaller type or another means of distinguishing variants in the actual memory layout.

```rust
# use core::mem::size_of;
enum E {
    V1 = 0isize, // OK: `isize` is the discriminant type.
    V2,
}

assert!(size_of::<E>() <= size_of::<isize>());
```

```rust,compile_fail,E0308
enum E {
    V = 0u8, // ERROR: Expected `isize`, found `u8`.
}
```

r[items.enum.discriminant.type-primitive]
Enums with a [primitive representation] have discriminants of the type named by the representation. This also applies to enums that combine the `C` representation with a primitive representation (see [layout.repr.primitive-c]).

```rust
#[repr(u8)]
enum E {
    V = 0u8, // OK: `u8` is the discriminant type.
}
```

```rust,compile_fail,E0308
#[repr(u8)]
enum E {
    V = 0isize, // ERROR: Expected `u8`, found `isize`.
}
```

### Assigning discriminant values

r[items.enum.discriminant.explicit]
````

## A048

**Question**

```text
What is the default value for max_concurrent_requests in StreamableHttpClientTransportConfig?
```

**Reference**: no reference.

**Answer**

```text
The default value for `max_concurrent_requests` in `StreamableHttpClientTransportConfig` is 16 [S2][S3].
```

**Cited passages**

[S2] `rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
impl Default for StreamableHttpClientTransportConfig {
fn default() -> Self {
        Self {
            uri: "localhost".into(),
            retry_config: Arc::new(ExponentialBackoff::default()),
            channel_buffer_capacity: 16,
            max_concurrent_requests: 16,
            control_request_timeout: Duration::from_secs(5),
            session_recovery_timeout: Duration::from_secs(5),
            allow_stateless: true,
            auth_header: None,
            custom_headers: HashMap::new(),
            max_sse_event_size: DEFAULT_MAX_SSE_EVENT_SIZE,
            max_json_response_size: StreamableHttpResponseLimits::default().max_json_response_size,
            max_error_response_size: StreamableHttpResponseLimits::default()
                .max_error_response_size,
            reinit_on_expired_session: true,
        }
    }
}

#[cfg(test)]
```

[S3] `rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
pub struct StreamableHttpClientTransportConfig {
    pub uri: Arc<str>,
    pub retry_config: Arc<dyn SseRetryPolicy>,
    pub channel_buffer_capacity: usize,
    /// Maximum number of ordinary http POSTs in progress (default: 16).
    /// A POST stops counting when it completes or opens an sse response stream.
    /// Zero is treated as one. Cancellation and replies use a separate queue
    /// with one extra POST slot and use [`Self::control_request_timeout`].
    pub max_concurrent_requests: usize,
    /// Maximum time a cancellation or reply POST can run after it starts (default: five seconds).
    /// Time spent waiting in the control queue does not count toward this timeout.
    pub control_request_timeout: Duration,
    /// Maximum wait for old POSTs to finish before session recovery (default: five seconds).
    /// The new initialization handshake has a separate timeout of the same length.
    /// An unfinished old POST returns [`StreamableHttpError::SessionRecoveryTimeout`]
    /// and is not retried because the server may have processed it.
    pub session_recovery_timeout: Duration,
    /// if true, the transport will not require a session to be established
    pub allow_stateless: bool,
    /// The value to send in the authorization header
    pub auth_header: Option<String>,
/// Custom HTTP headers to include with every request
    pub custom_headers: HashMap<HeaderName, HeaderValue>,
    /// Maximum raw size of one SSE event accepted from the server.
    ///
    /// The built-in reqwest and Unix socket clients enforce this value. Custom
    /// [`StreamableHttpClient`] implementations must override the corresponding
    /// `*_with_max_sse_event_size` methods to enforce it.
    pub max_sse_event_size: usize,
    /// Maximum complete JSON response body (default: 16 MiB).
    ///
    /// Built-in clients enforce this before decoding, including initialization,
    /// discovery, control requests and session recovery. Custom clients must
    /// override [`StreamableHttpClient::post_message_with_response_limits`].
    /// Zero accepts only an empty body; increase this for larger tool results.
    pub max_json_response_size: usize,
    /// Maximum HTTP error diagnostic prefix (default: 64 KiB).
    ///
    /// Non-JSON and unchallenged 401/403 error bodies are truncated, without
    /// draining the stream, so a large diagnostic page does not prevent legacy
    /// discovery fallback. Other JSON errors instead use `max_json_response_size`
    /// before parsing; only malformed or non-error JSON is truncated for
```

## A049

**Question**

```text
What is the extension identifier of the MCP Tasks extension?
```

**Reference answer**

```text
Extension identifier for the MCP Tasks extension (SEP-2663).
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/task.rs`

```text
/// Extension identifier for the MCP Tasks extension (SEP-2663).
pub const TASKS_EXTENSION_ID: &str = "io.modelcontextprotocol/tasks";
```

**Answer**

```text
The extension identifier of the MCP Tasks extension is `io.modelcontextprotocol/tasks` [S1][S3].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model/task.rs`

```text
//! Task types for the MCP Tasks extension (SEP-2663).
//!
//! Tasks are defined by the official `io.modelcontextprotocol/tasks` extension.
//! A server may respond to a supported request (currently `tools/call`) with a
//! [`CreateTaskResult`] (`resultType: "task"`) instead of the standard result.
//! The client then polls `tasks/get`, answers in-task server-to-client requests
//! via `tasks/update`, and may signal cancellation via `tasks/cancel`.

use serde::{Deserialize, Serialize};

use super::{InputRequests, JsonObject, MetaObject, ResultType};

/// Extension identifier for the MCP Tasks extension (SEP-2663).
pub const TASKS_EXTENSION_ID: &str = "io.modelcontextprotocol/tasks";

/// Canonical task lifecycle status (SEP-2663).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
```

[S3] `rmcp/README.md`

````text
* fulfill + retry */ }
    CallToolResponse::Complete(result) => { /* done */ }
    _ => {}
}
```

**Example:** [`examples/servers/src/mrtr.rs`](examples/servers/src/mrtr.rs) (end-to-end server + client)

---

## Tasks (long-running tool invocations)

`rmcp` implements the [MCP Tasks extension](https://modelcontextprotocol.io/extensions/tasks/overview)
(SEP-2663, `io.modelcontextprotocol/tasks`). A client declares the extension in its
capabilities; the server then decides per request whether to materialize a `tools/call`
as a task, returning a `CreateTaskResult` (`resultType: "task"`). The client polls
`tasks/get`, answers in-task input requests via `tasks/update`, and may request
cooperative cancellation via `tasks/cancel`. Use `rmcp::task_manager::TaskManager`
to manage task lifecycles server-side.

```rust, ignore
// Client: declare the tasks extension capability.
let caps = ClientCapabilities::builder().enable_tasks().build();

// Server: decide per request whether to materialize a task.
async fn call_tool(&self, request: CallToolRequestParams, context: RequestContext<RoleServer>)
    -> Result<CallToolResponse, McpError>
{
    let client_supports_tasks = context
        .client_capabilities()
        .is_some_and(|caps| caps.supports_tasks());
    if client_supports_tasks {
        let task = self.tasks.spawn(TaskOptions::default(), move |_ctx| {
            Box::pin(async move { /* long-running work -> Ok(CallToolResult) */ })
        });
        return Ok(CallToolResponse::Task(CreateTaskResult::new(task)));
    }
    // ... fall back to synchronous execution
}
```

See [`servers_task_stdio`](examples/servers/src/task_stdio.rs) and the matching
[`clients_task_stdio`](examples/clients/src/task_stdio.rs) for a runnable end-to-end example.
````

## A050

**Question**

```text
What rationale does the clippy expect attribute provide for the Event enum variant in streamable_http_client.rs?
```

**Reference answer**

```text
reason = "the event is short-lived and boxing would add allocation in the event loop"
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
reason = "the event is short-lived and boxing would add allocation in the event loop
```

**Answer**

```text
The clippy expect attribute states that the event is short-lived and boxing would add allocation in the event loop [S2].
```

**Cited passages**

[S2] `rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
config.response_limits(),
                )
                .await
                .map_err(WorkerQuitReason::fatal_context(
                    "send initialized notification",
                ))?
                .expect_accepted_or_json::<C::Error>()
                .map_err(WorkerQuitReason::fatal_context(
                    "process initialized notification response",
                ))?;
            let _ = initialized_notification.responder.send(Ok(()));
        }
        #[expect(
            clippy::large_enum_variant,
            reason = "the event is short-lived and boxing would add allocation in the event loop"
        )]
        enum Event<C: StreamableHttpClient> {
            ClientMessage(WorkerSendRequest<StreamableHttpClientWorker<C>>),
            ControlMessage(WorkerSendRequest<StreamableHttpClientWorker<C>>),
            StartPost(WorkerSendRequest<StreamableHttpClientWorker<C>>),
            PostResult(PostResult<C>),
            RecoveryTimeout,
            ServerMessage(ServerJsonRpcMessage),
            StreamResult {
                request_id: Option<RequestId>,
                result: Result<(), StreamableHttpError<C::Error>>,
            },
        }
        let mut streams = tokio::task::JoinSet::new();
        let mut pending_stream_response_ids = HashSet::new();
        let mut request_stream_cancellations =
            HashMap::<RequestId, Arc<RequestCancellationRegistration>>::new();
```

## A051

**Question**

```text
How do trait objects handle method dispatch performance overhead compared to generics in Rust?
```

**Reference**: no reference.

**Answer**

```text
When using trait objects, Rust must use dynamic dispatch, which incurs a runtime lookup cost using the pointers inside the trait object [S1]. In contrast, generics use static dispatch through a monomorphization process where the compiler generates nongeneric implementations for each concrete type at compile time [S1]. This static dispatch does not incur the runtime cost associated with trait objects, though trait objects provide the flexibility of allowing multiple concrete types at runtime [S1][S2].
```

**Cited passages**

[S1] `rust-book/src/ch18-02-trait-objects.md`

````text
main.rs}}
```

</Listing>

We’ll get this error because `String` doesn’t implement the `Draw` trait:

```console
{{#include ../listings/ch18-oop/listing-18-10/output.txt}}
```

This error lets us know that either we’re passing something to `Screen` that we
didn’t mean to pass and so should pass a different type, or we should implement
`Draw` on `String` so that `Screen` is able to call `draw` on it.

<!-- Old headings. Do not remove or links may break. -->

<a id="trait-objects-perform-dynamic-dispatch"></a>

### Performing Dynamic Dispatch

Recall in [“Performance of Code Using
Generics”][performance-of-code-using-generics]<!-- ignore --> in Chapter 10 our
discussion on the monomorphization process performed on generics by the
compiler: The compiler generates nongeneric implementations of functions and
methods for each concrete type that we use in place of a generic type
parameter. The code that results from monomorphization is doing _static
dispatch_, which is when the compiler knows what method you’re calling at
compile time. This is opposed to _dynamic dispatch_, which is when the compiler
can’t tell at compile time which method you’re calling. In dynamic dispatch
cases, the compiler emits code that at runtime will know which method to call.

When we use trait objects, Rust must use dynamic dispatch. The compiler doesn’t
know all the types that might be used with the code that’s using trait objects,
so it doesn’t know which method implemented on which type to call. Instead, at
runtime, Rust uses the pointers inside the trait object to know which method to
call. This lookup incurs a runtime cost that doesn’t occur with static dispatch.
Dynamic dispatch also prevents the compiler from choosing to inline a method’s
code, which in turn prevents some optimizations, and Rust has some rules about
where you can and cannot use dynamic dispatch, called _dyn compatibility_. Those
rules are beyond the scope of this discussion, but you can read more about them
[in the reference][dyn-compatibility]<!-- ignore -->. However, we did get extra
flexibility in the code that we wrote in Listing 18-5 and were able to support
in Listing 18-9, so it’s a trade-off to consider.

[performance-of-code-using-generics]: ch10-01-syntax.html#performance-of-code-using-generics
[dynamically-sized]: ch20-03-advanced-types.html#dynamically-sized-types-and-the-sized-trait
[dyn-compatibility]: https://doc.rust-lang.org/reference/items/traits.html#dyn-compatibility
````

[S2] `rust-book/src/ch18-02-trait-objects.md`

````text
ll define a method named `run` that will call the
`draw` method on each of its `components`, as shown in Listing 18-5.

<Listing number="18-5" file-name="src/lib.rs" caption="A `run` method on `Screen` that calls the `draw` method on each component">

```rust,noplayground
{{#rustdoc_include ../listings/ch18-oop/listing-18-05/src/lib.rs:here}}
```

</Listing>

This works differently from defining a struct that uses a generic type
parameter with trait bounds. A generic type parameter can be substituted with
only one concrete type at a time, whereas trait objects allow for multiple
concrete types to fill in for the trait object at runtime. For example, we
could have defined the `Screen` struct using a generic type and a trait bound,
as in Listing 18-6.

<Listing number="18-6" file-name="src/lib.rs" caption="An alternate implementation of the `Screen` struct and its `run` method using generics and trait bounds">

```rust,noplayground
{{#rustdoc_include ../listings/ch18-oop/listing-18-06/src/lib.rs:here}}
```

</Listing>

This restricts us to a `Screen` instance that has a list of components all of
type `Button` or all of type `TextField`. If you’ll only ever have homogeneous
collections, using generics and trait bounds is preferable because the
definitions will be monomorphized at compile time to use the concrete types.

On the other hand, with the method using trait objects, one `Screen` instance
can hold a `Vec<T>` that contains a `Box<Button>` as well as a
`Box<TextField>`. Let’s look at how this works, and then we’ll talk about the
runtime performance implications.

### Implementing the Trait

Now we’ll add some types that implement the `Draw` trait. We’ll provide the
`Button` type. Again, actually implementing a GUI library is beyond the scope
of this book, so the `draw` method won’t have any useful implementation in its
body. To imagine what the implementation might look like, a `Button` struct
might have fields for `width`, `height`, and `label`, as shown in Listing 18-7.

<Listing number="18-7" file-name="src/lib.rs" caption="A `Button` struct that implements the `Draw` trait">

```rust,noplayground
{{#rustdoc_include ../listings/ch18-oop/listing-18-07/src/lib.rs:here}}
```

</Listing>
````

## A052

**Question**

```text
What title is used in the requested schema for the form elicitation serialization test?
```

**Reference answer**

```text
The requested schema title used in the form elicitation serialization test is "User Details".
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
title("User Details")
```

**Answer**

```text
The title used in the requested schema for the form elicitation serialization test is "User Details". [S1]
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model.rs`

```text
fn test_elicitation_serialization() {
        let form_elicitation = ElicitRequestParams::FormElicitationParams {
            meta: Some(RequestMetaObject(MetaObject(
                object!({ "meta_form_key_1": "meta form value 1" }),
            ))),
            message: "Please provide more details.".to_string(),
            requested_schema: ElicitationSchema::builder()
                .title("User Details")
                .string_property("name", |s| s)
                .build()
                .expect("Valid schema"),
        };
        let json_form = serde_json::to_value(&form_elicitation).expect("Serialization failed");
        let expected_form_json = json!({
            "_meta": { "meta_form_key_1": "meta form value 1" },
            "mode": "form",
            "message": "Please provide more details.",
            "requestedSchema": {
                "title":"User Details",
                "type":"object",
                "properties":{
                    "name": { "type": "string" },
                },
            }
        });
        assert_eq!(json_form, expected_form_json);

        let url_elicitation = ElicitRequestParams::UrlElicitationParams {
            meta: Some(RequestMetaObject(MetaObject(
                object!({ "meta_url_key_1": "meta url value 1" }),
            ))),
message: "Please fill out the form at the following URL.".to_string(),
            url: "https://example.com/form".to_string(),
            elicitation_id: "elicitation-123".to_string(),
        };
        let json_url = serde_json::to_value(&url_elicitation).expect("Serialization failed");
        let expected_url_json = json!({
            "_meta": { "meta_url_key_1": "meta url value 1" },
            "mode": "url",
            "message": "Please fill out the form at the following URL.",
            "url": "https://example.com/form",
            "elicitationId": "elicitation-123"
        });
        assert_eq!(json_url, expected_url_json);
    }

    #[test]
```

## A053

**Question**

```text
What title is used in the requested schema for the form elicitation serialization test?
```

**Reference answer**

```text
The requested schema title used in the form elicitation serialization test is "User Details".
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
title("User Details")
```

**Answer**

```text
The title used in the requested schema for the form elicitation serialization test is "User Details". [S1]
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model.rs`

```text
fn test_elicitation_serialization() {
        let form_elicitation = ElicitRequestParams::FormElicitationParams {
            meta: Some(RequestMetaObject(MetaObject(
                object!({ "meta_form_key_1": "meta form value 1" }),
            ))),
            message: "Please provide more details.".to_string(),
            requested_schema: ElicitationSchema::builder()
                .title("User Details")
                .string_property("name", |s| s)
                .build()
                .expect("Valid schema"),
        };
        let json_form = serde_json::to_value(&form_elicitation).expect("Serialization failed");
        let expected_form_json = json!({
            "_meta": { "meta_form_key_1": "meta form value 1" },
            "mode": "form",
            "message": "Please provide more details.",
            "requestedSchema": {
                "title":"User Details",
                "type":"object",
                "properties":{
                    "name": { "type": "string" },
                },
            }
        });
        assert_eq!(json_form, expected_form_json);

        let url_elicitation = ElicitRequestParams::UrlElicitationParams {
            meta: Some(RequestMetaObject(MetaObject(
                object!({ "meta_url_key_1": "meta url value 1" }),
            ))),
message: "Please fill out the form at the following URL.".to_string(),
            url: "https://example.com/form".to_string(),
            elicitation_id: "elicitation-123".to_string(),
        };
        let json_url = serde_json::to_value(&url_elicitation).expect("Serialization failed");
        let expected_url_json = json!({
            "_meta": { "meta_url_key_1": "meta url value 1" },
            "mode": "url",
            "message": "Please fill out the form at the following URL.",
            "url": "https://example.com/form",
            "elicitationId": "elicitation-123"
        });
        assert_eq!(json_url, expected_url_json);
    }

    #[test]
```

## A054

**Question**

```text
What common requirement regarding unsafe blocks or responsibility applies when utilizing both Rust's inline assembly and union fields?
```

**Reference answer**

```text
Both capabilities require the programmer to exercise care and assume responsibility to prevent undefined behavior or unsoundness, specifically requiring unsafe blocks for reading union fields and noting that invoking unsafe inline assembly comes with assuming the responsibility of not violating compiler or architecture rules.
```

**Gold evidence**

`rust-reference/src/inline-assembly.md`

```text
Programmers should exercise appropriate care, as invoking this `unsafe` capability comes with assuming the responsibility of not violating rules of both the compiler or the architecture.
```

`rust-reference/src/items/unions.md`

```text
Consequently, all reads of union fields have to be placed in `unsafe` blocks:
```

**Answer**

```text
Both utilizing inline assembly and reading union fields or performing pattern matching on unions require placing those operations within `unsafe` blocks [S1][S5].
```

**Cited passages**

[S1] `rust-reference/src/items/unions.md`

````text
reading from a union with [the C representation] is analogous to a [`transmute`] from the type used for writing to the type used for reading.

r[items.union.fields.read-safety]
Consequently, all reads of union fields have to be placed in `unsafe` blocks:

```rust
# union MyUnion { f1: u32, f2: f32 }
# let u = MyUnion { f1: 1 };
#
unsafe {
    let f = u.f1;
}
```

Commonly, code using unions will provide safe wrappers around unsafe union field accesses.

r[items.union.fields.write-safety]
In contrast, writes to union fields are safe, since they just overwrite arbitrary data, but cannot cause undefined behavior. (Note that union field types can never have drop glue, so a union field write will never implicitly drop anything.)

r[items.union.pattern]
## Pattern matching on unions

r[items.union.pattern.intro]
Another way to access union fields is to use pattern matching.

r[items.union.pattern.one-field]
Pattern matching on union fields uses the same syntax as struct patterns, except that the pattern must specify exactly one field.

r[items.union.pattern.safety]
Since pattern matching is like reading the union with a particular field, it has to be placed in `unsafe` blocks as well.

```rust
# union MyUnion { f1: u32, f2: f32 }
#
fn f(u: MyUnion) {
    unsafe {
        match u {
            MyUnion { f1: 10 } => { println!("ten"); }
            MyUnion { f2 } => { println!("{}", f2); }
        }
    }
}
```
````

[S5] `rust-reference/src/inline-assembly.md`

````text
::mem::transmute(y) };
assert_eq!(y, [3, 2, 0, 1]);
# }
```

r[asm.operand-type.supported-operands-label]
* `label <block>`
  - The address of the block is substituted into the asm template string. The assembly code may jump to the substituted address.
  - For targets that distinguish between direct jumps and indirect jumps (e.g. x86-64 with `cf-protection` enabled), the assembly code must not jump to the substituted address indirectly.
  - After execution of the block, the `asm!` expression returns.
  - The type of the block must be unit or `!` (never).
  - The block starts a new safety context; unsafe operations within the `label` block must be wrapped in an inner `unsafe` block, even though the entire `asm!` expression is already wrapped in `unsafe`.

```rust
# #[cfg(target_arch = "x86_64")]
unsafe {
    core::arch::asm!("jmp {}", label {
        println!("Hello from inline assembly label");
    });
}
```
````

## A055

**Question**

```text
Why is session state persisted to an external store?
```

**Reference answer**

```text
State persisted to an external store for cross-instance session recovery.  When a client reconnects to a different server instance, the new instance loads this state to transparently replay the `initialize` handshake without the client needing to re-initialize
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/streamable_http_server/session/store.rs`

```text
/// State persisted to an external store for cross-instance session recovery.
///
/// When a client reconnects to a different server instance, the new instance
/// loads this state to transparently replay the `initialize` handshake without
/// the client needing to re-initialize.
#[non_exhaustive]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SessionState {
```

**Answer**

```text
Session state is persisted to an external store for cross-instance session recovery [S1][S4]. When a client reconnects to a different server instance, the new instance loads this state to transparently replay the `initialize` handshake without requiring the client to re-initialize [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/transport/streamable_http_server/session/store.rs`

```text
fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("<EventStore>")
    }
}

/// State persisted to an external store for cross-instance session recovery.
///
/// When a client reconnects to a different server instance, the new instance
/// loads this state to transparently replay the `initialize` handshake without
/// the client needing to re-initialize.
#[non_exhaustive]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
```

[S4] `rmcp/crates/rmcp/src/transport/streamable_http_server/session/store.rs`

````text
impl SessionState {
pub fn new(initialize_params: InitializeRequestParams) -> Self {
        Self { initialize_params }
    }
}

/// Type alias for boxed session store errors.
pub type SessionStoreError = Box<dyn std::error::Error + Send + Sync + 'static>;

/// Pluggable external session store for cross-instance recovery.
///
/// Implement this trait to back sessions with Redis, a database, or any
/// key-value store. The simplest usage is to set
/// `StreamableHttpServerConfig::session_store` to an `Arc<impl SessionStore>`.
///
/// # Example (in-memory, for testing)
///
/// ```rust,ignore
/// use std::{collections::HashMap, sync::Arc};
/// use tokio::sync::RwLock;
/// use rmcp::transport::streamable_http_server::session::store::{
///     SessionState, SessionStore, SessionStoreError,
/// };
///
/// #[derive(Default)]
/// struct InMemoryStore(Arc<RwLock<HashMap<String, SessionState>>>);
///
````

## A056

**Question**

```text
What is the sole type of non-terminal that can match an empty fragment according to the formalism's definitions?
```

**Reference answer**

```text
a complex NT
```

**Gold evidence**

`rust-reference/src/macro-ambiguity.md`

```text
(Thus, the *only* NT that can match the empty fragment is a complex NT.)
```

**Answer**

```text
The *only* NT that can match the empty fragment according to the formalism's definitions is a complex NT [S1].
```

**Cited passages**

[S1] `rust-reference/src/macro-ambiguity.md`

```text
. (However, the Greek letter "ε" (epsilon) has a special role in the presentation and does not stand for a token-tree sequence.)

  * This Greek letter convention is usually just employed when the presence of a sequence is a technical detail; in particular, when we wish to *emphasize* that we are operating on a sequence of token-trees, we will use the notation "tt ..." for the sequence, not a Greek letter.

Note that a matcher is merely a token tree. A "simple NT", as mentioned above, is an meta-variable NT; thus it is a non-repetition. For example, `$foo:ty` is a simple NT but `$($foo:ty)+` is a complex NT.

Note also that in the context of this formalism, the term "token" generally *includes* simple NTs.

Finally, it is useful for the reader to keep in mind that according to the definitions of this formalism, no simple NT matches the empty fragment, and likewise no token matches the empty fragment of Rust syntax. (Thus, the *only* NT that can match the empty fragment is a complex NT.) This is not actually true, because the `vis` matcher can match an empty fragment. Thus, for the purposes of the formalism, we will treat `$v:vis` as actually being `$($v:vis)?`, with a requirement that the matcher match an empty fragment.

r[macro.ambiguity.invariant]
```

## A057

**Question**

```text
What is the purpose of elicitation in tool execution?
```

**Reference answer**

```text
Elicitation allows servers to request interactive input from users during tool execution.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/capabilities.rs`

```text
Elicitation allows servers to request interactive input from users during tool execution.
```

**Answer**

```text
Elicitation allows servers to request interactive input from users during tool execution [S1][S2][S6].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model/capabilities.rs`

```text
pub fn new() -> Self {
        Self::default()
    }
}

/// Elicitation allows servers to request interactive input from users during tool execution.
/// This capability indicates that a client can handle elicitation requests and present
/// appropriate UI to users for collecting the requested information.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
```

[S2] `rmcp/crates/rmcp/src/model/capabilities.rs`

```text
pub struct RootsCapabilities {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub list_changed: Option<bool>,
}

/// Capability for handling elicitation requests from servers.
/// Elicitation allows servers to request interactive input from users during tool execution.
/// This capability indicates that a client can handle elicitation requests and present
/// appropriate UI to users for collecting the requested information.
///
/// Capability for form mode elicitation.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
```

[S6] `rmcp/crates/rmcp/src/model.rs`

```text
pub fn with_meta(mut self, meta: MetaObject) -> Self {
        self.meta = Some(meta);
        self
    }
}

const_string!(RootsListChangedNotificationMethod = "notifications/roots/list_changed");
pub type RootsListChangedNotification = NotificationNoParam<RootsListChangedNotificationMethod>;

// =============================================================================
// ELICITATION (INTERACTIVE USER INPUT)
// =============================================================================

// Method constants for elicitation operations.
// Elicitation allows servers to request interactive input from users during tool execution.
const_string!(ElicitationCreateRequestMethod = "elicitation/create");
```

## A058

**Question**

```text
How do you indicate that you have satisfied the safety conditions for an unsafe trait implementation?
```

**Reference answer**

```text
By writing `unsafe impl`, the programmer states that they have taken care of satisfying the extra safety conditions required by the trait.
```

**Gold evidence**

`rust-reference/src/unsafe-keyword.md`

```text
By writing `unsafe impl`, the programmer states that they have taken care of satisfying the extra safety conditions required by the trait.
```

**Answer**

```text
You indicate this by prefixing the trait implementation with the `unsafe` keyword (`unsafe impl`) [S1][S2]. By writing `unsafe impl`, the programmer states that they have taken care of satisfying the extra safety conditions required by the trait [S2].
```

**Cited passages**

[S1] `rust-reference/src/items/traits.md`

````text
Box<dyn Circle>;
let nonsense = circle.radius() * circle.area();
```

r[items.traits.safety]
## Unsafe traits

r[items.traits.safety.intro]
Traits items that begin with the `unsafe` keyword indicate that *implementing* the trait may be [unsafe]. It is safe to use a correctly implemented unsafe trait. The [trait implementation] must also begin with the `unsafe` keyword.

[`Sync`] and [`Send`] are examples of unsafe traits.

r[items.traits.params]
````

[S2] `rust-reference/src/unsafe-keyword.md`

```text
-many-lists/) for a more in-depth exploration of this particular example.)

[Unsafety]: unsafety.md

r[unsafe.trait]
## Unsafe traits (`unsafe trait`)

r[unsafe.trait.intro]
An unsafe trait is a trait that comes with extra safety conditions that must be upheld by *implementations* of the trait. The unsafe trait should come with documentation explaining what those extra safety conditions are.

r[unsafe.trait.safety]
Such a trait must be prefixed with the keyword `unsafe` and can only be implemented by `unsafe impl` blocks.

r[unsafe.impl]
## Unsafe trait implementations (`unsafe impl`)

When implementing an unsafe trait, the implementation needs to be prefixed with the `unsafe` keyword. By writing `unsafe impl`, the programmer states that they have taken care of satisfying the extra safety conditions required by the trait.

Unsafe trait implementations are the logical dual to unsafe traits: where unsafe traits define a proof obligation that implementations must uphold, unsafe implementations state that all relevant proof obligations have been discharged.

[keyword]: ../std/keyword.unsafe.html
[`get_unchecked`]: slice::get_unchecked
[`unsafe_op_in_unsafe_fn`]: ../rustc/lints/listing/allowed-by-default.html#unsafe-op-in-unsafe-fn

r[unsafe.extern]
```

## A059

**Question**

```text
What is the default HTTP timeout duration defined for OAuth operations, and which client-side notification handler uses a Future returning type that involves MaybeSendFuture?
```

**Reference answer**

```text
The default HTTP timeout for OAuth operations is 30 seconds (defined by DEFAULT_HTTP_TIMEOUT as Duration::from_secs(30)), and client notification handler methods like on_cancelled return an impl Future output that includes + MaybeSendFuture.
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/auth.rs`

```text
const DEFAULT_HTTP_TIMEOUT: Duration = Duration::from_secs(30);
```

`rmcp/crates/rmcp/src/handler/client.rs`

```text
) -> impl Future<Output = ()> + MaybeSendFuture + '_ {
```

**Answer**

```text
The default HTTP timeout duration defined for OAuth operations is 30 seconds [S2]. Client-side notification handler methods use a future returning type that involves `MaybeSendFuture` [S3][S6][S7].
```

**Cited passages**

[S2] `rmcp/crates/rmcp/src/transport/auth.rs`

```text
mod metadata_resolver;

const DEFAULT_HTTP_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_OAUTH_HTTP_RESPONSE_BODY_BYTES: usize = 1024 * 1024;
const MAX_OAUTH_REDIRECTS: usize = 10;
const CLOUD_METADATA_HOSTS: &[&str] = &[
    "metadata",
    "metadata.google.internal",
    "metadata.azure.internal",
];

/// Redirect handling requested for an outbound OAuth HTTP operation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
```

[S3] `rmcp/crates/rmcp/src/handler/client.rs`

```text
context: NotificationContext<RoleClient>,
        ) -> impl Future<Output = ()> + MaybeSendFuture + '_ {
            std::future::ready(())
        }

        fn on_task_status(
            &self,
            params: TaskStatusNotificationParams,
            context: NotificationContext<RoleClient>,
        ) -> impl Future<Output = ()> + MaybeSendFuture + '_ {
            std::future::ready(())
        }
        fn on_custom_notification(
            &self,
            notification: CustomNotification,
            context: NotificationContext<RoleClient>,
        ) -> impl Future<Output = ()> + MaybeSendFuture + '_ {
            let _ = (notification, context);
            std::future::ready(())
        }

        fn get_info(&self) -> ClientConfig {
            ClientConfig::default()
        }
    };
}

#[allow(unused_variables)]
#[cfg(not(feature = "local"))]
```

[S6] `rmcp/crates/rmcp/src/handler/client.rs`

```text
) -> impl Future<Output = Result<CustomResult, McpError>> + MaybeSendFuture + '_ {
                (**self).on_custom_request(request, context)
            }

            fn on_cancelled(
                &self,
                params: CancelledNotificationParam,
                context: NotificationContext<RoleClient>,
            ) -> impl Future<Output = ()> + MaybeSendFuture + '_ {
                (**self).on_cancelled(params, context)
            }

            fn on_progress(
                &self,
                params: ProgressNotificationParam,
                context: NotificationContext<RoleClient>,
            ) -> impl Future<Output = ()> + MaybeSendFuture + '_ {
                (**self).on_progress(params, context)
            }

            fn on_logging_message(
                &self,
                params: LoggingMessageNotificationParam,
                context: NotificationContext<RoleClient>,
            ) -> impl Future<Output = ()> + MaybeSendFuture + '_ {
                (**self).on_logging_message(params, context)
            }

            fn on_resource_updated(
                &self,
                params: ResourceUpdatedNotificationParam,
                context: NotificationContext<RoleClient>,
            ) -> impl Future<Output = ()> + MaybeSendFuture + '_ {
                (**self).on_resource_updated(params, context)
            }

            fn on_resource_list_changed(
                &self,
                context: NotificationContext<RoleClient>,
            ) -> impl Future<Output = ()> + MaybeSendFuture + '_ {
```

[S7] `rmcp/crates/rmcp/src/handler/client.rs`

```text
std::future::ready(())
        }
        fn on_logging_message(
            &self,
            params: LoggingMessageNotificationParam,
            context: NotificationContext<RoleClient>,
        ) -> impl Future<Output = ()> + MaybeSendFuture + '_ {
            std::future::ready(())
        }
        fn on_resource_updated(
            &self,
            params: ResourceUpdatedNotificationParam,
            context: NotificationContext<RoleClient>,
        ) -> impl Future<Output = ()> + MaybeSendFuture + '_ {
            std::future::ready(())
        }
        /// Called for a `notifications/resources/list_changed` notification that
        /// is not routed to a [`Subscription`](crate::service::Subscription).
        ///
        /// See [`Self::on_tool_list_changed`]: on a `2026-07-28` connection,
        /// request it with [`Peer::listen`](crate::service::Peer::listen) and
        /// [`SubscriptionFilterBuilder::resources_list_changed`](crate::model::SubscriptionFilterBuilder::resources_list_changed).
        /// Notifications routed to that subscription are not delivered here. The
        /// cached resource list is invalidated on either path.
        fn on_resource_list_changed(
            &self,
```

## A060

**Question**

```text
Which data type represents the outcome of the `resources/directory/read` operation?
```

**Reference answer**

```text
The ReadResourceDirectoryResult type is an alias for ListResourcesResult.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
pub type ReadResourceDirectoryResult = ListResourcesResult;
```

**Answer**

```text
The `ReadResourceDirectoryResult` type represents the outcome of the `resources/directory/read` operation [S1][S3].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model.rs`

```text
fn meta_mut(&mut self) -> &mut Option<RequestMetaObject> {
        &mut self.meta
    }
}

/// Request to list the direct children of a directory resource.
pub type ReadResourceDirectoryRequest =
    Request<ReadResourceDirectoryRequestMethod, ReadResourceDirectoryRequestParams>;

/// Result of `resources/directory/read`.
///
/// Same shape as `resources/list`, so the untagged [`ServerResult`] carries
/// it as [`ServerResult::ListResourcesResult`].
pub type ReadResourceDirectoryResult = ListResourcesResult;

// =============================================================================
// MESSAGE TYPE UNIONS
```

[S3] `rmcp/crates/rmcp/src/handler/server/skill_catalog.rs`

```text
pub fn read_resource(&self, uri: &str) -> Option<ReadResourceResult> {
        let snapshot = self.current();
        let file = snapshot.files.get(uri)?;
        let text = file
            .mime_type
            .is_some_and(is_textual)
            .then(|| std::str::from_utf8(&file.bytes).ok())
            .flatten();
        let contents = match text {
            Some(text) => ResourceContents::text(text, uri),
            None => ResourceContents::blob(BASE64_STANDARD.encode(&file.bytes), uri),
        };
        let contents = match file.mime_type {
            Some(mime_type) => contents.with_mime_type(mime_type),
            None => contents,
        };
        Some(ReadResourceResult::new(vec![contents]))
    }

    /// The answer to `resources/directory/read`; `-32602` when `uri` is not a
    /// directory inside a skill.
pub fn read_resource_directory(
        &self,
        uri: &str,
    ) -> Result<ReadResourceDirectoryResult, McpError> {
        self.current()
            .directories
            .get(uri)
            .map(|children| ReadResourceDirectoryResult::with_all_items(children.clone()))
            .ok_or_else(|| McpError::invalid_params(format!("not a directory: {uri}"), None))
    }
```

## A061

**Question**

```text
Which type is used inside a resource link content block?
```

**Reference answer**

```text
A known resource that the server is capable of reading (spec `Resource`).  Also used as the inner type of `ContentBlock::ResourceLink` (spec `ResourceLink extends Resource`).
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/resource.rs`

```text
/// A known resource that the server is capable of reading (spec `Resource`).
///
/// Also used as the inner type of `ContentBlock::ResourceLink` (spec `ResourceLink extends Resource`).
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
pub struct Resource {
```

**Answer**

```text
A resource link content block uses `super::resource::Resource` as its inner type [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model/resource.rs`

```text
use serde::{Deserialize, Serialize};

use super::{Annotations, Icon, MetaObject};

/// A known resource that the server is capable of reading (spec `Resource`).
///
/// Also used as the inner type of `ContentBlock::ResourceLink` (spec `ResourceLink extends Resource`).
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
```

## A062

**Question**

```text
What are the protocol-level metadata fields or headers mentioned in relation to requests, specifically referencing SEP-1319 and SEP-2243?
```

**Reference answer**

```text
SEP-1319 refers to protocol-level metadata for elicitation requests (`meta: Option<RequestMetaObject>`), while SEP-2243 involves headers that may be omitted during the handshake for an initialize request.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
Protocol-level metadata for this request (SEP-1319)
```

`rmcp/crates/rmcp/src/transport/streamable_http_server/tower.rs`

```text
The handshake may omit SEP-2243 headers, but a supplied
```

**Answer**

```text
Protocol-level metadata for requests is referenced in relation to SEP-1319 [S1][S2][S6][S10][S11][S12]. Incoming SEP-2243 headers are validated against the request body [S9].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model.rs`

```text
pub enum ElicitRequestParams {
    #[serde(rename = "form", rename_all = "camelCase")]
    FormElicitationParams {
        /// Protocol-level metadata for this request (SEP-1319)
        #[serde(rename = "_meta", default, skip_serializing_if = "Option::is_none")]
        meta: Option<RequestMetaObject>,
        /// Human-readable message explaining what input is needed from the user.
        /// This should be clear and provide sufficient context for the user to understand
        /// what information they need to provide.
        message: String,

        /// Type-safe schema defining the expected structure and validation rules for the user's response.
        /// This enforces the MCP 2025-06-18 specification that elicitation schemas must be objects
        /// with primitive-typed properties.
        requested_schema: ElicitationSchema,
    },
    #[serde(rename = "url", rename_all = "camelCase")]
    UrlElicitationParams {
        /// Protocol-level metadata for this request (SEP-1319)
        #[serde(rename = "_meta", default, skip_serializing_if = "Option::is_none")]
        meta: Option<RequestMetaObject>,
        /// Human-readable message explaining what input is needed from the user.
```

[S2] `rmcp/crates/rmcp/src/model.rs`

```text
pub struct SubscribeRequestParams {
    /// Protocol-level metadata for this request (SEP-1319)
    #[serde(rename = "_meta", default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<RequestMetaObject>,
    /// The URI of the resource to subscribe to
    pub uri: String,
}
```

[S6] `rmcp/crates/rmcp/src/model.rs`

```text
pub struct InitializeRequestParams {
    /// Protocol-level metadata for this request (SEP-1319)
    #[serde(rename = "_meta", default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<RequestMetaObject>,
    /// The MCP protocol version this client supports
    pub protocol_version: ProtocolVersion,
    /// The capabilities this client supports (sampling, roots, etc.)
    pub capabilities: ClientCapabilities,
    /// Information about the client implementation
    pub client_info: Implementation,
}
```

[S9] `rmcp/crates/rmcp/src/transport/common/mcp_headers.rs`

```text
for (path, header) in param_header_annotations(schema) {
            let Some(arg) = value_at(arguments, &path) else {
                continue;
            };
            let Some(encoded) = primitive_to_string(arg).map(|s| encode_header_value(&s)) else {
                continue;
            };
            push(&format!("{HEADER_MCP_PARAM_PREFIX}{header}"), &encoded);
        }
    }
    out
}

/// Validates incoming SEP-2243 headers against the request body.
///
/// Returns `Err(reason)` when a required header is missing or its value does not
/// match the body; the caller maps this to a JSON-RPC `-32020` error (HTTP 400).
#[cfg(feature = "server-side-http")]
```

[S10] `rmcp/crates/rmcp/src/model.rs`

```text
pub struct CompleteRequestParams {
    /// Protocol-level metadata for this request (SEP-1319)
    #[serde(rename = "_meta", default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<RequestMetaObject>,
    pub r#ref: Reference,
    pub argument: ArgumentInfo,
    /// Optional context containing previously resolved argument values
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<CompletionContext>,
}
```

[S11] `rmcp/crates/rmcp/src/model.rs`

```text
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
#[deprecated(
    since = "2.0.0",
    note = "Logging is deprecated by SEP-2577 and will be removed in a future release. See https://github.com/modelcontextprotocol/modelcontextprotocol/pull/2577"
)]
pub struct SetLevelRequestParams {
    /// Protocol-level metadata for this request (SEP-1319)
    #[serde(rename = "_meta", default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<RequestMetaObject>,
    /// The desired logging level
    pub level: LoggingLevel,
}
```

[S12] `rmcp/crates/rmcp/src/model.rs`

```text
pub struct UnsubscribeRequestParams {
    /// Protocol-level metadata for this request (SEP-1319)
    #[serde(rename = "_meta", default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<RequestMetaObject>,
    /// The URI of the resource to unsubscribe from
    pub uri: String,
}
```

## A063

**Question**

```text
What specific date was SEP-2567 introduced in the Model Context Protocol specification?
```

**Reference**: no reference.

**Answer**

```text
SEP-2567 moved the lifecycle into per-request `_meta` starting from protocol version `2026-07-28` (`ProtocolVersion::V_2026_07_28`) [S2][S3].
```

**Cited passages**

[S2] `rmcp/crates/rmcp/src/model.rs`

````text
pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether this revision negotiates its lifecycle over the `initialize`
    /// handshake.
    ///
    /// `false` from [`Self::NO_INITIALIZE`] onward, where SEP-2567 moved the
    /// lifecycle into per-request `_meta`. Unknown versions are compared
    /// lexically, which orders correctly because every revision is dated
    /// `YYYY-MM-DD`.
    ///
    /// ```
    /// # use rmcp::model::ProtocolVersion;
    /// assert!(ProtocolVersion::V_2025_11_25.has_initialize());
    /// assert!(!ProtocolVersion::V_2026_07_28.has_initialize());
    /// ```
````

[S3] `rmcp/crates/rmcp/src/model.rs`

```text
impl ProtocolVersion {
    pub const V_2026_07_28: Self = Self(Cow::Borrowed("2026-07-28"));
    pub const V_2025_11_25: Self = Self(Cow::Borrowed("2025-11-25"));
    pub const V_2025_06_18: Self = Self(Cow::Borrowed("2025-06-18"));
    pub const V_2025_03_26: Self = Self(Cow::Borrowed("2025-03-26"));
    pub const V_2024_11_05: Self = Self(Cow::Borrowed("2024-11-05"));

    /// The newest protocol version known to this SDK.
    pub const LATEST: Self = Self::V_2026_07_28;

    /// First protocol version that requires SEP-2243 standard HTTP headers.
    pub const STANDARD_HEADERS: Self = Self::V_2026_07_28;

    /// First protocol version that replaced the `initialize` handshake with
    /// per-request `_meta` (SEP-2567).
    pub const NO_INITIALIZE: Self = Self::V_2026_07_28;

    /// The newest protocol version that still has an `initialize` handshake.
    ///
    /// From [`Self::NO_INITIALIZE`] onward the lifecycle moved into per-request
```

## A064

**Question**

```text
What does loading an unknown session id from a session store return?
```

**Reference answer**

```text
Load session state for the given `session_id`.  Returns `Ok(None)` when no entry exists (i.e. session is unknown to the store).
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/streamable_http_server/session/store.rs`

```text
/// Load session state for the given `session_id`.
    ///
    /// Returns `Ok(None)` when no entry exists (i.e. session is unknown to the store).
    async fn load(&self, session_id: &str) -> Result<Option<SessionState>, SessionStoreError>;
```

**Answer**

```text
Loading an unknown session ID from a session store returns `Ok(None)`.
```

**Cited passages**

No passage is cited.

## A065

**Question**

```text
Can multiple modifiers be specified for a single template placeholder in Rust inline assembly?
```

**Reference answer**

```text
Only one modifier is allowed per template placeholder.
```

**Gold evidence**

`rust-reference/src/inline-assembly.md`

```text
Only one modifier is allowed per template placeholder.
```

**Answer**

```text
Only one modifier is allowed per template placeholder [S1].
```

**Cited passages**

[S1] `rust-reference/src/inline-assembly.md`

````text
[cfg(not(target_arch = "x86_64"))] core::compile_error!("Test not supported on this arch");
```

r[asm.register-names.fp-bp-reserved]
The frame pointer and base pointer registers are reserved for internal use by LLVM. While `asm!` statements cannot explicitly specify the use of reserved registers, in some cases LLVM will allocate one of these reserved registers for `reg` operands. Assembly code making use of reserved registers should be careful since `reg` operands may use the same registers.

r[asm.template-modifiers]
## Template modifiers

r[asm.template-modifiers.intro]
The placeholders can be augmented by modifiers which are specified after the `:` in the curly braces. These modifiers do not affect register allocation, but change the way operands are formatted when inserted into the template string.

r[asm.template-modifiers.only-one]
Only one modifier is allowed per template placeholder.

```rust,compile_fail
# #[cfg(target_arch = "x86_64")] {
// We can't specify both `r` and `e` at the same time.
unsafe { core::arch::asm!("/* {:er}", in(reg) 5i32); }
// ERROR: asm template modifier must be a single character
# }
# #[cfg(not(target_arch = "x86_64"))] core::compile_error!("Test not supported on this arch");
```

r[asm.template-modifiers.supported-modifiers]
The supported modifiers are a subset of LLVM's (and GCC's) [asm template argument modifiers][llvm-argmod], but do not use the same letter codes.

| Architecture | Register class | Modifier | Example output | LLVM modifier |
| ------------ | -------------- | -------- | -------------- | ------------- |
| x86-32 | `reg` | None | `eax` | `k` |
| x86-64 | `reg` | None | `rax` | `q` |
| x86-32 | `reg_abcd` | `l` | `al` | `b` |
| x86-64 | `reg` | `l` | `al` | `b` |
| x86 | `reg_abcd` | `h` | `ah` | `h` |
| x86 | `reg` | `x` | `ax` | `w` |
| x86 | `reg` | `e` | `eax` | `k` |
| x86-64 | `reg` | `r` | `rax` | `q` |
| x86 | `reg_byte` | None | `al` / `ah` | None |
| x86 | `xmm_reg` | None | `xmm0` | `x` |
| x86 | `ymm_reg` | None | `ymm0` | `t` |
| x86 | `zmm_reg` | None | `zmm0` | `g` |
| x86 | `*mm_reg` | `x` | `xmm0` | `x` |
| x86 | `*mm_reg` | `y` | `ymm0` | `t` |
| x86 | `*mm_reg` | `z` | `zmm0` | `g` |
| x86 | `kreg` | None | `k1` | None |
| AArch64/Arm64EC | `reg` | None | `x0` | `x` |
| AArch64/Arm64EC | `reg` | `w` | `w0` | `w` |
| AArch64/Arm64EC | `reg` | `x` | `x0` | `x` |
| AArch64/Arm64EC | `vreg` | None | `v0` | None |
| AArch64/Arm64EC | `vreg` | `v` | `v0` | None |
| AArch64/Arm64EC | `vreg` | `b` | `b0` | `b` |
| AArch64/Arm64EC | `vreg` | `h` | `h0` | `h` |
| AArch64/Arm64EC | `vreg` | `s` | `s0` | `s` |
| AArch64/Arm64EC | `vreg` | `d` | `d0` | `d` |
| AArch64/Arm64EC | `vreg` | `q` | `q0` | `q` |
| ARM | `reg` | None | `r0` | None |
| ARM | `sreg` | None | `s0` | None |
| ARM | `dreg` | None | `d0` | `P` |
````

## A066

**Question**

```text
What does a `None` value (or `null` when serialized) represent for the `ttl_ms` field in the `Task` struct?
```

**Reference answer**

```text
A `None` value (serialized as `null`) for `ttl_ms` means unlimited time-to-live duration.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/task.rs`

```text
Time-to-live duration from creation in integer milliseconds; `None`
    /// (serialized as `null`) means unlimi
```

**Answer**

```text
A `None` value (serialized as `null`) for the `ttl_ms` field in the `Task` struct represents unlimited retention [S1][S3].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model/task.rs`

```text
fn ttl_ms_null_means_unlimited() {
        let mut task = base_task(TaskStatus::Working);
        task.ttl_ms = None;
        let value = serde_json::to_value(&task).unwrap();
        assert_eq!(value["ttlMs"], serde_json::Value::Null);
        let roundtrip: Task = serde_json::from_value(value).unwrap();
        assert_eq!(roundtrip.ttl_ms, None);
    }

    #[test]
```

[S3] `rmcp/crates/rmcp/src/model/task.rs`

```text
pub struct Task {
    /// Stable identifier for this task, generated by the server.
    pub task_id: String,
    /// Current task status.
    pub status: TaskStatus,
    /// Optional message describing the current task state.
    /// This MAY be exposed to the end-user or model.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status_message: Option<String>,
    /// ISO 8601 timestamp when the task was created.
    pub created_at: String,
    /// ISO 8601 timestamp when the task was last updated.
    pub last_updated_at: String,
    /// Time-to-live duration from creation in integer milliseconds; `None`
    /// (serialized as `null`) means unlimited. The server may discard the task
    /// after the TTL elapses. This value MAY change over the lifetime of a task.
    pub ttl_ms: Option<u64>,
    /// Suggested polling interval in integer milliseconds. Clients SHOULD honor
    /// this value to avoid overwhelming the server. This value MAY change over
    /// the lifetime of a task.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub poll_interval_ms: Option<u64>,
}
```

## A067

**Question**

```text
What happens to the value of a matched variable if the condition following the pattern evaluates to false?
```

**Reference answer**

```text
The value is not moved or copied into the variable until the condition is met.
```

**Gold evidence**

`rust-reference/src/expressions/match-expr.md`

```text
Only when the guard evaluates successfully is the value moved, or copied, from the scrutinee into the variable.
```

**Answer**

```text
Only when the guard evaluates successfully is the value moved, or copied, from the scrutinee into the variable [S4].
```

**Cited passages**

[S4] `rust-reference/src/expressions/match-expr.md`

````text
; false } => {}
>     _ => {}
> }
> assert_eq!(i.get(), 2);
> ```

r[expr.match.guard.bound-variables]
A pattern guard may refer to the variables bound within the pattern they follow.

r[expr.match.guard.shared-ref]
Before evaluating the guard, a shared reference is taken to the part of the scrutinee the variable matches on. While evaluating the guard, this shared reference is then used when accessing the variable.

r[expr.match.guard.value]
Only when the guard evaluates successfully is the value moved, or copied, from the scrutinee into the variable. This allows shared borrows to be used inside guards without moving out of the scrutinee in case guard fails to match.

r[expr.match.guard.no-mutation]
Moreover, by holding a shared reference while evaluating the guard, mutation inside guards is also prevented.

r[expr.match.guard.let]
Guards can use `let` patterns to conditionally match a scrutinee and to bind new variables into scope when the pattern matches successfully.
````

## A068

**Question**

```text
What is the specific eviction duration or TTL configured for retaining terminal tasks in the task manager?
```

**Reference**: no reference.

**Answer**

```text
Terminal tasks are retained for one further `ttl_ms` window past their terminal transition [S2].
```

**Cited passages**

[S2] `rmcp/crates/rmcp/src/task_manager.rs`

```text
pub fn with_status_message(mut self, message: impl Into<String>) -> Self {
        self.status_message = Some(message.into());
        self
    }
}

/// Server-side task store and executor for the SEP-2663 Tasks extension.
///
/// Cheaply cloneable; all clones share the same state.
///
/// # Retention
///
/// Entries are swept opportunistically on every `spawn` / `get_task` /
/// `update_task` / `cancel_task` / `running_task_count` call: non-terminal
/// tasks whose `ttl_ms` has elapsed are marked `failed` (their operation is
/// aborted), and terminal tasks are evicted after being retained for one
/// further `ttl_ms` window past their terminal transition so pollers can
/// observe the final state.
///
/// Note that the retention window intentionally extends past the
/// creation-based lifetime that `ttl_ms` advertises on the wire: a task that
/// runs to its TTL deadline is marked `failed` around `created + ttl_ms` and
/// stays observable until roughly `created + 2 × ttl_ms`. This is compliant —
/// SEP-2663 lets servers delete expired tasks *at any time* after the TTL,
/// so retaining them longer as an observation grace period is a server-side
/// policy choice, not a wire-contract change. Clients may treat the task as
/// unusable after `createdAt + ttlMs` regardless.
///
/// Tasks with `ttl_ms: None` are retained for the lifetime of the manager
/// (spec: unlimited retention) — bound task creation or call
/// [`Self::shutdown`] yourself if you spawn such tasks in a long-lived
/// server. There is no background sweeper; an idle manager holds its entries
/// until the next call.
#[derive(Clone, Default)]
pub struct TaskManager {
    inner: Arc<Mutex<TaskManagerInner>>,
}
```

## A069

**Question**

```text
How often should a client poll a task, and can that interval change?
```

**Reference answer**

```text
Suggested polling interval in integer milliseconds. Clients SHOULD honor this value to avoid overwhelming the server. This value MAY change over the lifetime of a task.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/task.rs`

```text
/// Suggested polling interval in integer milliseconds. Clients SHOULD honor
    /// this value to avoid overwhelming the server. This value MAY change over
    /// the lifetime of a task.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub poll_interval_ms: Option<u64>,
```

**Answer**

```text
A client should honor the suggested polling interval in integer milliseconds to avoid overwhelming the server [S3]. This value may change over the lifetime of a task [S3].
```

**Cited passages**

[S3] `rmcp/crates/rmcp/src/model/task.rs`

```text
pub struct Task {
    /// Stable identifier for this task, generated by the server.
    pub task_id: String,
    /// Current task status.
    pub status: TaskStatus,
    /// Optional message describing the current task state.
    /// This MAY be exposed to the end-user or model.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status_message: Option<String>,
    /// ISO 8601 timestamp when the task was created.
    pub created_at: String,
    /// ISO 8601 timestamp when the task was last updated.
    pub last_updated_at: String,
    /// Time-to-live duration from creation in integer milliseconds; `None`
    /// (serialized as `null`) means unlimited. The server may discard the task
    /// after the TTL elapses. This value MAY change over the lifetime of a task.
    pub ttl_ms: Option<u64>,
    /// Suggested polling interval in integer milliseconds. Clients SHOULD honor
    /// this value to avoid overwhelming the server. This value MAY change over
    /// the lifetime of a task.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub poll_interval_ms: Option<u64>,
}
```

## A070

**Question**

```text
What happens if I drop the ProgressSubscriber I got from subscribing to a progress token?
```

**Reference answer**

```text
Subscribe to progress notifications for a specific token.  If you drop the returned `ProgressSubscriber`, it will automatically unsubscribe from notifications for that token.
```

**Gold evidence**

`rmcp/crates/rmcp/src/handler/client/progress.rs`

```text
/// Subscribe to progress notifications for a specific token.
    ///
    /// If you drop the returned `ProgressSubscriber`, it will automatically unsubscribe from notifications for that token.
    pub async fn subscribe(&self, progress_token: ProgressToken) -> ProgressSubscriber {
```

**Answer**

```text
If you drop the returned `ProgressSubscriber`, it will automatically unsubscribe from notifications for that token [S1].
Specifically, dropping it closes its receiver [S2].
The entry is only removed from the dispatcher if its receiver is closed, ensuring that if the token was subscribed again since, that subscription stays registered [S2].
Dropping a subscriber unregisters it without requiring a runtime [S11].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/handler/client/progress.rs`

```text
pub async fn handle_notification(&self, notification: ProgressNotificationParam) {
        let sender = self
            .dispatcher
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&notification.progress_token)
            .cloned();
        if let Some(sender) = sender {
            let send_result = sender.send(notification).await;
            if let Err(e) = send_result {
                tracing::warn!("Failed to send progress notification: {e}");
            }
        }
    }

    /// Subscribe to progress notifications for a specific token.
    ///
    /// If you drop the returned `ProgressSubscriber`, it will automatically unsubscribe from notifications for that token.
pub async fn subscribe(&self, progress_token: ProgressToken) -> ProgressSubscriber {
        let (sender, receiver) = tokio::sync::mpsc::channel(Self::CHANNEL_SIZE);
        let replaced = self
            .dispatcher
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(progress_token.clone(), sender);
        drop(replaced);
        let receiver = ReceiverStream::new(receiver);
        ProgressSubscriber {
            progress_token,
            receiver,
            dispatcher: self.dispatcher.clone(),
        }
    }

    /// Unsubscribe from progress notifications for a specific token.
pub async fn unsubscribe(&self, token: &ProgressToken) {
        let removed = self
            .dispatcher
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(token);
        drop(removed);
    }

    /// Clear all dispatcher.
```

[S2] `rmcp/crates/rmcp/src/handler/client/progress.rs`

```text
impl Drop for ProgressSubscriber {
fn drop(&mut self) {
        self.receiver.close();
        // Only remove the entry if its receiver is closed. The token may have been
        // subscribed again since; that subscription's receiver is still open, so it
        // stays registered.
        let mut dispatcher = self
            .dispatcher
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        let removed = if dispatcher
            .get(&self.progress_token)
            .is_some_and(|sender| sender.is_closed())
        {
            dispatcher.remove(&self.progress_token)
        } else {
            None
        };
        drop(dispatcher);
        drop(removed);
    }
}

#[cfg(test)]
```

[S11] `rmcp/crates/rmcp/src/handler/client/progress.rs`

```text
fn subscribe(dispatcher: &ProgressDispatcher, token: &ProgressToken) -> ProgressSubscriber {
        dispatcher
            .subscribe(token.clone())
            .now_or_never()
            .expect("subscribe does not wait")
    }

    #[test]
fn dropping_a_subscriber_unregisters_it_without_a_runtime() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("build runtime");
        let dispatcher = ProgressDispatcher::new();
        let token = ProgressToken(NumberOrString::Number(1));
        let subscriber = runtime.block_on(dispatcher.subscribe(token.clone()));
        assert!(dispatcher.dispatcher.read().unwrap().contains_key(&token));

        // Dropped outside of any Tokio runtime context.
        drop(subscriber);
        assert!(dispatcher.dispatcher.read().unwrap().is_empty());
    }

    #[test]
```

## A071

**Question**

```text
What is the primary purpose of using unsafe blocks in Rust?
```

**Reference answer**

```text
They are used to wrap foreign libraries, make direct use of hardware or implement features not directly present in the language.
```

**Gold evidence**

`rust-reference/src/unsafe-keyword.md`

```text
Unsafe blocks are used to wrap foreign libraries, make direct use of hardware or implement features not directly present in the language.
```

**Answer**

```text
A block of code can be prefixed with the `unsafe` keyword to permit using unsafe actions, such as calling other unsafe functions or dereferencing raw pointers [S1]. By putting operations into an unsafe block, the programmer states that they have taken care of satisfying the extra safety conditions of all operations inside that block [S1].
```

**Cited passages**

[S1] `rust-reference/src/unsafe-keyword.md`

```text
only be called from inside an `unsafe` block, or inside `unsafe fn` without the [`unsafe_op_in_unsafe_fn`] lint.

r[unsafe.block]
## Unsafe blocks (`unsafe {}`)

r[unsafe.block.intro]
A block of code can be prefixed with the `unsafe` keyword to permit using the unsafe actions as defined in the [Unsafety] chapter, such as calling other unsafe functions or dereferencing raw pointers.

r[unsafe.block.fn-body]
By default, the body of an unsafe function is also considered to be an unsafe block; this can be changed by enabling the [`unsafe_op_in_unsafe_fn`] lint.

By putting operations into an unsafe block, the programmer states that they have taken care of satisfying the extra safety conditions of all operations inside that block.

Unsafe blocks are the logical dual to unsafe functions: where unsafe functions define a proof obligation that callers must uphold, unsafe blocks state that all relevant proof obligations of functions or operations called inside the block have been discharged. There are many ways to discharge proof obligations; for example, there could be run-time checks or data structure invariants that guarantee that certain properties are definitely true, or the unsafe block could be inside an `unsafe fn`, in which case the block can use the proof obligations of that function to discharge the proof obligations arising inside the block.

Unsafe blocks are used to wrap foreign libraries, make direct use of hardware or implement features not directly present in the language. For example, Rust provides the language features necessary to implement memory-safe concurrency in the language but the implementation of threads and message passing in the standard library uses unsafe blocks.

Rust's type system is a conservative approximation of the dynamic safety requirements, so in some cases there is a performance cost to using safe code. For example, a doubly-linked list is not a tree structure and can only be represented with reference-counted pointers in safe code. By using `unsafe` blocks to represent the reverse links as raw pointers, it can be implemented without reference counting. (See ["Learn Rust With Entirely Too Many Linked Lists"](https://rust-unofficial.github.io/too-many-lists/) for a more in-depth exploration of this particular example.)

[Unsafety]: unsafety.md

r[unsafe.trait]
## Unsafe traits (`unsafe trait`)

r[unsafe.trait.intro]
An unsafe trait is a trait that comes with extra safety conditions that must be upheld by *implementations* of the trait. The unsafe trait should come with documentation explaining what those extra safety conditions are.

r[unsafe.trait.safety]
Such a trait must be prefixed with the keyword `unsafe` and can only be implemented by `unsafe impl` blocks.

r[unsafe.impl]
```

## A072

**Question**

```text
What is the specific default value for `ttlMs` when it is absent from the wire according to SEP-2549?
```

**Reference**: no reference.

**Answer**

```text
Per SEP-2549, an absent `ttlMs` field is accepted as `None` during deserialization [S3].
```

**Cited passages**

[S3] `rmcp/crates/rmcp/src/model.rs`

```text
pub enum CacheScope {
    /// Any client or intermediary may cache and serve the response to any user.
    #[default]
    Public,
    /// Only the requesting user's client may cache the response.
    Private,
}

/// Normalize a `ttlMs` value during deserialization.
///
/// Per SEP-2549, `ttlMs` MUST be `>= 0`; if a server returns a negative value,
/// clients SHOULD treat it as `0` (immediately stale). This tolerates that case
/// rather than erroring, while still accepting an absent field as `None`.
fn deserialize_ttl_ms<'de, D>(deserializer: D) -> Result<Option<u64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = Option::<i64>::deserialize(deserializer)?;
    Ok(value.map(|ttl_ms| ttl_ms.max(0) as u64))
}

/// Normalize a `cacheScope` value during deserialization.
///
/// Per SEP-2549, `cacheScope` MUST be `"public"`, `"private"`, or absent; some
/// servers instead send `""`. Because `ServerResult` is `#[serde(untagged)]`,
/// letting that value hard-error here would silently fall through to
/// `CustomResult` and drop the entire (otherwise valid) result. Treat an empty
/// string the same as an absent field rather than erroring.
```

## A073

**Question**

```text
How many redirects does the default streamable HTTP client follow for one request?
```

**Reference answer**

```text
Maximum number of redirects the default client follows for one request.
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/common/reqwest/streamable_http_client.rs`

```text
/// Maximum number of redirects the default client follows for one request.
const MAX_REDIRECTS: usize = 10;
```

**Answer**

```text
The default client follows up to `MAX_REDIRECTS` (which is 10) hops for one request [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/transport/common/reqwest/streamable_http_client.rs`

```text
/// hops. A 301, 302 or 303, or a redirect to another origin, returns an
    /// error. A 308 does not change the stored URI; each followed redirect is
    /// logged at `debug` level with its old and new path. To use another redirect
    /// policy, pass your own `reqwest::Client` to [`with_client`](Self::with_client).
    ///
    /// # Feature requirement
    ///
    /// This method requires the `transport-streamable-http-client-reqwest` feature.
    pub fn from_uri(uri: impl Into<Arc<str>>) -> Self {
        StreamableHttpClientTransport::with_client(
            Self::default_http_client(),
            StreamableHttpClientTransportConfig {
                uri: uri.into(),
                auth_header: None,
                ..Default::default()
            },
        )
    }

    /// Build this transport form a config
    ///
    /// # Arguments
    ///
    /// * `config` - The config to use with this transport
    ///
    /// Uses the same default client as [`from_uri`](Self::from_uri), including
    /// its redirect handling.
pub fn from_config(config: StreamableHttpClientTransportConfig) -> Self {
        StreamableHttpClientTransport::with_client(Self::default_http_client(), config)
    }

    /// Build the default reqwest client for this transport.
    ///
    /// Disables idle connection pooling to avoid ~40 ms stalls caused by
    /// TCP Delayed ACK on Linux when the previous response body was not
    /// fully consumed before the pool attempts to reuse the connection.
    ///
    /// Redirects follow [`same_origin_redirect_policy`].
fn default_http_client() -> reqwest::Client {
        reqwest::Client::builder()
            .pool_max_idle_per_host(0)
            .redirect(same_origin_redirect_policy())
            .build()
            .expect("failed to build default reqwest client")
    }
}

/// Maximum number of redirects the default client follows for one request.
const MAX_REDIRECTS: usize = 10;

/// Redirect policy for the default client.
///
/// Only same-origin 307 and 308 redirects are followed, up to
/// [`MAX_REDIRECTS`] hops. Those keep the method and body, so the JSON-RPC
/// message reaches the new location intact. A 301, 302 or 303 would turn a
/// POST into a bodyless GET and lose the message, and a cross-origin redirect
/// would replay the session id and caller-supplied custom headers to another
/// host, so both are returned to the caller as the redirect response instead.
/// A followed 308 does not update the stored URI, so each request still
/// starts at the configured one. Each followed hop is logged at `debug` level
/// so a caller can find the URI to configure instead.
```

## A074

**Question**

```text
How are input requests keyed during task execution?
```

**Reference answer**

```text
Server-to-client requests that need to be fulfilled during task execution. Keys are arbitrary identifiers for matching requests to responses, unique over the lifetime of the task.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/task.rs`

```text
/// Server-to-client requests that need to be fulfilled during task
        /// execution. Keys are arbitrary identifiers for matching requests
        /// to responses, unique over the lifetime of the task.
        input_requests: InputRequests,
```

**Answer**

```text
Input requests are keyed by arbitrary identifiers for matching requests to responses that must be unique over the lifetime of the task [S2][S3].
```

**Cited passages**

[S2] `rmcp/crates/rmcp/src/model/task.rs`

```text
pub enum TaskPayload {
    /// `status: "working"` — no additional payload.
    Working,
    /// `status: "input_required"` — outstanding server-to-client requests.
    InputRequired {
        /// Server-to-client requests that need to be fulfilled during task
        /// execution. Keys are arbitrary identifiers for matching requests
        /// to responses, unique over the lifetime of the task.
        input_requests: InputRequests,
    },
    /// `status: "completed"` — the final result of the task. The structure
    /// matches the result type of the original request (e.g. `CallToolResult`).
    Completed {
        /// The final result of the original request.
        result: JsonObject,
    },
    /// `status: "failed"` — the JSON-RPC error that caused the task to fail.
    Failed {
        /// The JSON-RPC error object.
        error: JsonObject,
    },
    /// `status: "cancelled"` — no additional payload.
    Cancelled,
}
```

[S3] `rmcp/crates/rmcp/src/task_manager.rs`

```text
pub fn task_id(&self) -> &str {
        &self.task_id
    }

    /// Surface a server-to-client request under `key` and wait for the
    /// client's response delivered via `tasks/update`.
    ///
    /// While at least one request is outstanding the task reports
    /// `input_required` from `tasks/get`, with all outstanding requests in
    /// `inputRequests`. Keys must be unique over the lifetime of the task;
    /// reusing a key returns an error.
pub async fn request_input(
        &self,
        key: impl Into<String>,
        request: InputRequest,
    ) -> Result<serde_json::Value, TaskExit> {
        let key = key.into();
        let (tx, rx) = oneshot::channel();
        {
            let mut inner = self.inner.lock().expect("task manager lock poisoned");
            let entry = inner.tasks.get_mut(&self.task_id).ok_or_else(|| {
                TaskExit::Error(McpError::internal_error(
                    "task no longer exists".to_string(),
                    None,
                ))
            })?;
            if !entry.used_input_keys.insert(key.clone()) {
                return Err(TaskExit::Error(McpError::internal_error(
                    format!("inputRequests key {key:?} was already used for this task"),
                    None,
                )));
            }
            entry.pending_inputs.insert(key.clone(), (request, tx));
            entry.touch();
        }
        // The sender is dropped when `tasks/cancel` clears pending inputs.
        rx.await.map_err(|_| TaskExit::Cancelled)
    }

    /// Update the task's human-readable status message.
```

## A075

**Question**

```text
What method can be used on a server capabilities builder in tests, and how does the SubscriptionFilter struct represent changes to the tools list?
```

**Reference answer**

```text
In tests, a server capabilities builder can use the `.enable_tools()` method, and the `SubscriptionFilter` struct represents changes to the tools list via the `tools_list_changed` field.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/capabilities.rs`

```text
.enable_tools()
```

`rmcp/crates/rmcp/src/model.rs`

```text
pub tools_list_changed: Option<bool>,
```

**Answer**

```text
In tests, the `enable_logging()`, `enable_experimental()`, `enable_prompts()`, `enable_resources()`, `enable_tools()`, and `enable_tool_list_changed()` methods can be used on a server capabilities builder [S5]. Additionally, `enable_extensions_with()` can also be used to build `ServerCapabilities` with extensions [S12]. The `SubscriptionFilter` struct represents changes to the tools list through its `tools_list_changed` field, which is an `Option<bool>` [S4].
```

**Cited passages**

[S4] `rmcp/crates/rmcp/src/model.rs`

```text
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
pub struct SubscriptionFilter {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemars", schemars(with = "bool"))]
    pub tools_list_changed: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemars", schemars(with = "bool"))]
    pub prompts_list_changed: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemars", schemars(with = "bool"))]
    pub resources_list_changed: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemars", schemars(with = "Vec<String>"))]
    pub resource_subscriptions: Option<Vec<String>>,
}
```

[S5] `rmcp/crates/rmcp/src/model/capabilities.rs`

```text
fn test_builder() {
        let builder = <ServerCapabilitiesBuilder>::default()
            .enable_logging()
            .enable_experimental()
            .enable_prompts()
            .enable_resources()
            .enable_tools()
            .enable_tool_list_changed();
        assert_eq!(builder.logging, Some(JsonObject::default()));
        assert_eq!(builder.prompts, Some(PromptsCapability::default()));
        assert_eq!(builder.resources, Some(ResourcesCapability::default()));
        assert_eq!(
            builder.tools,
            Some(ToolsCapability {
                list_changed: Some(true),
            })
        );
        assert_eq!(
            builder.experimental,
            Some(ExperimentalCapabilities::default())
        );
        let client_builder = <ClientCapabilitiesBuilder>::default()
            .enable_experimental()
            .enable_roots()
            .enable_roots_list_changed()
            .enable_sampling();
        assert_eq!(
            client_builder.experimental,
            Some(ExperimentalCapabilities::default())
        );
        assert_eq!(
            client_builder.roots,
            Some(RootsCapabilities {
                list_changed: Some(true),
            })
        );
    }

    #[test]
```

[S12] `rmcp/crates/rmcp/src/model/capabilities.rs`

```text
fn test_server_extensions_capability() {
        // Test building ServerCapabilities with extensions
        let mut extensions = ExtensionCapabilities::new();
        extensions.insert(
            "io.modelcontextprotocol/apps".to_string(),
            serde_json::from_value(serde_json::json!({})).unwrap(),
        );

        let capabilities = ServerCapabilities::builder()
            .enable_extensions_with(extensions)
            .enable_tools()
            .build();

        // Verify serialization
        let json = serde_json::to_value(&capabilities).unwrap();
        assert!(json["extensions"]["io.modelcontextprotocol/apps"].is_object());
        assert!(json["tools"].is_object());
    }

    #[test]
```

## A076

**Question**

```text
How do you specify dependencies between crates within the workspace in the Cargo.toml file?
```

**Reference**: no reference.

**Answer**

```text
To specify dependencies between crates within the workspace, you need to add a path dependency to the dependent crate's *Cargo.toml* file (such as adding a path dependency on `add_one` to *adder/Cargo.toml*) [S3]. Cargo does not assume that crates in a workspace will depend on each other, so you must be explicit about these dependency relationships [S3].
```

**Cited passages**

[S3] `rust-book/src/ch14-03-cargo-workspaces.md`

````text
ch14-more-about-cargo/no-listing-02-workspace-with-two-crates/add/Cargo.toml}}
```

Your _add_ directory should now have these directories and files:

```text
├── Cargo.lock
├── Cargo.toml
├── add_one
│   ├── Cargo.toml
│   └── src
│       └── lib.rs
├── adder
│   ├── Cargo.toml
│   └── src
│       └── main.rs
└── target
```

In the _add_one/src/lib.rs_ file, let’s add an `add_one` function:

<span class="filename">Filename: add_one/src/lib.rs</span>

```rust,noplayground
{{#rustdoc_include ../listings/ch14-more-about-cargo/no-listing-02-workspace-with-two-crates/add/add_one/src/lib.rs}}
```

Now we can have the `adder` package with our binary depend on the `add_one`
package that has our library. First, we’ll need to add a path dependency on
`add_one` to _adder/Cargo.toml_.

<span class="filename">Filename: adder/Cargo.toml</span>

```toml
{{#include ../listings/ch14-more-about-cargo/no-listing-02-workspace-with-two-crates/add/adder/Cargo.toml:6:7}}
```

Cargo doesn’t assume that crates in a workspace will depend on each other, so
we need to be explicit about the dependency relationships.

Next, let’s use the `add_one` function (from the `add_one` crate) in the
`adder` crate. Open the _adder/src/main.rs_ file and change the `main`
function to call the `add_one` function, as in Listing 14-7.

<Listing number="14-7" file-name="adder/src/main.rs" caption="Using the `add_one` library crate from the `adder` crate">
````

## A077

**Question**

```text
What happens to a tool after disable_route is called on it, from the client's point of view?
```

**Reference answer**

```text
Disable a tool by name. Hidden from `list_all`, `get`, rejected by `call`. Re-enable with [`enable_route`](Self::enable_route).  Returns `true` if the name was newly added to the disabled set. The name is recorded even if no matching route exists yet, so route
```

**Gold evidence**

`rmcp/crates/rmcp/src/handler/server/router/tool.rs`

```text
/// Disable a tool by name. Hidden from `list_all`, `get`, rejected by
    /// `call`. Re-enable with [`enable_route`](Self::enable_route).
    ///
    /// Returns `true` if the name was newly added to the disabled set.
    /// The name is recorded even if no matching route exists yet, so routes
    /// added later will inherit the disabled state.
    pub fn disable_route(&mut self, name: impl Into<Cow<'static, str>>) -> bool {
```

**Answer**

```text
After `disable_route` is called on a tool, it is hidden from `list_all` and `get`, and it is rejected by `call` [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/handler/server/router/tool.rs`

```text
pub fn remove_route(&mut self, name: &str) {
        self.map.remove(name);
    }

    /// Returns `true` if the tool is registered **and** not currently
    /// disabled.
pub fn has_route(&self, name: &str) -> bool {
        self.map.contains_key(name) && !self.disabled.contains(name)
    }

    /// Disable a tool by name. Hidden from `list_all`, `get`, rejected by
    /// `call`. Re-enable with [`enable_route`](Self::enable_route).
    ///
    /// Returns `true` if the name was newly added to the disabled set.
    /// The name is recorded even if no matching route exists yet, so routes
    /// added later will inherit the disabled state.
pub fn disable_route(&mut self, name: impl Into<Cow<'static, str>>) -> bool {
        let name = name.into();
        let was_visible = self.map.contains_key(&name) && !self.disabled.contains(&name);
        if was_visible {
            self.notify_if_visible(&name);
        }
        self.disabled.insert(name)
    }

    /// Re-enable a previously disabled tool. Returns `true` if the name
    /// was in the disabled set.
pub fn enable_route(&mut self, name: &str) -> bool {
        let removed = self.disabled.remove(name);
        if removed {
            self.notify_if_visible(name);
        }
        removed
    }

    /// Returns `true` if the tool exists in the router **and** is currently
    /// disabled. Returns `false` if the tool does not exist or if the name
    /// was pre-disabled without a matching route.
```

## A078

**Question**

```text
What specific cryptographic algorithm does RequestStateCodec use internally to seal and verify the HMAC tag?
```

**Reference**: no reference.

**Answer**

```text
RequestStateCodec uses HMAC-SHA256 internally to seal payloads into an opaque string with an HMAC tag and verify them [S2].
```

**Cited passages**

[S2] `rmcp/crates/rmcp/src/model/request_state.rs`

```text
//! Integrity protection for SEP-2322 `requestState`.
//!
//! In the multi round-trip request (MRTR) flow, a server places an opaque
//! `requestState` string in an [`InputRequiredResult`](super::InputRequiredResult)
//! and the client echoes it back verbatim on retry. From the server's point of
//! view the echoed value is **untrusted, attacker-controlled input**: a client
//! can send back anything it likes. Per SEP-2322, a server that lets
//! `requestState` influence authorization, resource access, or business logic
//! MUST protect its integrity and reject values that fail verification.
//!
//! [`RequestStateCodec`] provides an opt-in way to do this. It seals a payload
//! into an opaque string with an HMAC-SHA256 tag and opens it again, rejecting
//! any value that was forged or tampered with.
//!
//! To follow the spec's replay-prevention guidance without hand-rolling the
//! checks, the codec supports two bindings via [`SealOptions`]:
//!
```

## A079

**Question**

```text
According to the test assertions, what should happen to custom headers when a request is redirected?
```

**Reference answer**

```text
The test asserts that custom headers must not be transmitted to redirect destinations.
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/common/reqwest/streamable_http_client.rs`

```text
custom headers should not be sent to redirect targets
```

**Answer**

```text
According to the test assertions, custom headers should not be sent to redirect targets [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/transport/common/reqwest/streamable_http_client.rs`

```text
}
        });

        let original_header = Arc::new(Mutex::new(None));
        let redirect_listener =
            tokio::net::TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0))).await?;
        let redirect_addr = redirect_listener.local_addr()?;
        let redirect_server = tokio::spawn({
            let state = RedirectState {
                location: format!("http://{redirected_addr}/capture"),
                captured_header: original_header.clone(),
            };
            async move {
                let app = Router::new()
                    .route("/mcp", post(redirect_handler))
                    .with_state(state);
                axum::serve(redirect_listener, app).await
            }
        });

        let mut custom_headers = HashMap::new();
        custom_headers.insert(
            HeaderName::from_static(API_KEY_HEADER),
            HeaderValue::from_static(API_KEY_VALUE),
        );
        let message = ClientJsonRpcMessage::request(
            ClientRequest::PingRequest(PingRequest::default()),
            RequestId::Number(1),
        );

        let client = StreamableHttpClientTransport::<reqwest::Client>::default_http_client();
        let result = client
            .post_message(
Arc::<str>::from(format!("http://{redirect_addr}/mcp")),
                message,
                None,
                None,
                custom_headers,
            )
            .await;

        assert!(
            matches!(
                result,
                Err(StreamableHttpError::UnexpectedServerResponse(_))
            ),
            "redirect response should be returned to the transport, got {result:?}"
        );
        assert_eq!(original_header.lock().await.as_deref(), Some(API_KEY_VALUE));
        assert!(
            redirected_header.lock().await.is_none(),
            "custom headers should not be sent to redirect targets"
        );

        redirect_server.abort();
        redirected_server.abort();

        Ok(())
    }

    /// What the redirect target saw for a single request.
    #[derive(Debug)]
```

## A080

**Question**

```text
How are extensions handled in a Request structure, and what kind of data can they carry?
```

**Reference answer**

```text
The `Request` structure contains an `extensions` field that carries anything possible in the context, including metadata such as `RequestMetaObject` for requests and `NotificationMetaObject` for notifications, which is similar to the Extensions in the `http` crate.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
extensions will carry anything possible in the context, including the metadata
    /// ([`RequestMetaObject`] for requests, [`NotificationMetaObject`] for notifications)
```

`rmcp/crates/rmcp/src/model.rs`

```text
this is similar with the Extensions in `http` crate
```

**Answer**

```text
In a `Request` structure, extensions are stored in the `extensions` field [S2]. They can carry anything possible in the context, including metadata such as a `RequestMetaObject` [S2]. Additionally, `Extensions` can be used by requests to store extra data derived from the underlying protocol [S9].
```

**Cited passages**

[S2] `rmcp/crates/rmcp/src/model.rs`

```text
/// - `extensions`: Additional context data (similar to HTTP headers)
#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
pub struct Request<M = String, P = JsonObject> {
    pub method: M,
    pub params: P,
    /// extensions will carry anything possible in the context, including the metadata
    /// ([`RequestMetaObject`] for requests, [`NotificationMetaObject`] for notifications)
    ///
    /// this is similar with the Extensions in `http` crate
    #[cfg_attr(feature = "schemars", schemars(skip))]
    pub extensions: Extensions,
}
```

[S9] `rmcp/crates/rmcp/src/model/extension.rs`

```text
fn finish(&self) -> u64 {
        self.0
    }
}

/// A type map of protocol extensions.
///
/// `Extensions` can be used by `Request` `Notification` and `Response` to store
/// extra data derived from the underlying protocol.
#[derive(Clone, Default)]
```

## A081

**Question**

```text
What URL is used in the test case for URL-based elicitation parameters?
```

**Reference answer**

```text
The URL used in the test case for URL elicitation parameters is https://example.com/form.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
url": "https://example.com/form",
```

**Answer**

```text
The URL used in the test case for URL-based elicitation parameters is "https://example.com/form" [S2][S5].
```

**Cited passages**

[S2] `rmcp/crates/rmcp/src/model.rs`

```text
let json_data_url = json!({
                "_meta": { "meta_url_key_1": "meta url value 1" },
            "mode": "url",
            "message": "Please fill out the form at the following URL.",
            "url": "https://example.com/form",
            "elicitationId": "elicitation-123"
        });
        let elicitation_url: ElicitRequestParams =
            serde_json::from_value(json_data_url).expect("Deserialization failed");
        if let ElicitRequestParams::UrlElicitationParams {
            meta,
            message,
            url,
            elicitation_id,
        } = elicitation_url
        {
            assert_eq!(
                meta,
                Some(RequestMetaObject(MetaObject(
                    object!({ "meta_url_key_1": "meta url value 1" })
                )))
            );
            assert_eq!(message, "Please fill out the form at the following URL.");
            assert_eq!(url, "https://example.com/form");
            assert_eq!(elicitation_id, "elicitation-123");
        } else {
            panic!("Expected UrlElicitationParams");
        }
    }

    #[test]
```

[S5] `rmcp/crates/rmcp/src/model.rs`

```text
message: "Please fill out the form at the following URL.".to_string(),
            url: "https://example.com/form".to_string(),
            elicitation_id: "elicitation-123".to_string(),
        };
        let json_url = serde_json::to_value(&url_elicitation).expect("Serialization failed");
        let expected_url_json = json!({
            "_meta": { "meta_url_key_1": "meta url value 1" },
            "mode": "url",
            "message": "Please fill out the form at the following URL.",
            "url": "https://example.com/form",
            "elicitationId": "elicitation-123"
        });
        assert_eq!(json_url, expected_url_json);
    }

    #[test]
fn test_url_elicitation_without_elicitation_id() {
        let params: ElicitRequestParams = serde_json::from_value(json!({
            "mode": "url",
            "url": "https://mcp.example.com/ui/set_api_key",
            "message": "Please provide your API key to continue."
        }))
        .expect("Deserialization failed");
        assert_eq!(serde_json::to_value(&params).unwrap()["elicitationId"], "");
    }

    #[test]
```

## A082

**Question**

```text
What does the SystemResolver struct do?
```

**Reference answer**

```text
SystemResolver resolves names with the operating system resolver.
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/auth/metadata_resolver.rs`

```text
/// Resolves names with the operating system resolver.
```

**Answer**

```text
The SystemResolver struct implements `Resolve` with a `resolve` method that takes a name, converts it to an owned host string, spawns a blocking task to get socket addresses from the host and port 0, and returns them [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/transport/auth/metadata_resolver.rs`

```text
struct SystemResolver;
impl Resolve for SystemResolver {
fn resolve(&self, name: Name) -> Resolving {
        let host = name.as_str().to_owned();
        Box::pin(async move {
            let addrs =
                tokio::task::spawn_blocking(move || (host.as_str(), 0).to_socket_addrs()).await??;
            Ok(Box::new(addrs) as Addrs)
        })
    }
}

/// Filters resolved addresses by the class of the base URL's host.
#[derive(Clone)]
```

## A083

**Question**

```text
What method creates a DetailedTask while ensuring the task status corresponds to the provided payload?
```

**Reference answer**

```text
The new method constructs a DetailedTask instance and ensures that the internal task status aligns with the given payload.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/task.rs`

```text
pub fn new(mut task: Task, payload: TaskPayload) -> Self
```

**Answer**

```text
The `DetailedTask::new` method creates a `DetailedTask` while forcing `task.status` to match the provided payload [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model/task.rs`

```text
pub fn status(&self) -> TaskStatus {
        match self {
            Self::Working => TaskStatus::Working,
            Self::InputRequired { .. } => TaskStatus::InputRequired,
            Self::Completed { .. } => TaskStatus::Completed,
            Self::Failed { .. } => TaskStatus::Failed,
            Self::Cancelled => TaskStatus::Cancelled,
        }
    }
}

/// A task with its status-specific payload inlined (spec `DetailedTask`).
///
/// Used by `tasks/get` responses ([`GetTaskResult`]) and `notifications/tasks`
/// ([`TaskStatusNotificationParams`](crate::model::TaskStatusNotificationParams)).
/// On the wire, the payload fields (`inputRequests` / `result` / `error`) are
/// flattened at the top level next to the base [`Task`] fields, and `status`
/// discriminates the variant.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct DetailedTask {
    /// Base task metadata. Its `status` always agrees with the payload.
    pub task: Task,
    /// Status-specific payload.
    pub payload: TaskPayload,
}
impl DetailedTask {
    /// Build a `DetailedTask`, forcing `task.status` to match the payload.
pub fn new(mut task: Task, payload: TaskPayload) -> Self {
        task.status = payload.status();
        Self { task, payload }
    }

    /// The current status.
pub fn status(&self) -> TaskStatus {
        self.task.status
    }
}

// Wire shape helper: base Task fields + optional payload fields, all flattened.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
```

## A084

**Question**

```text
According to the SEP-1577 specification requirements validated by the code, what specific rule applies to messages containing tool results regarding their contents?
```

**Reference answer**

```text
Messages that include tool results are strictly prohibited from including any other types of content.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
Messages with tool result content MUST NOT contain other content types
```

**Answer**

```text
According to the SEP-1577 specification requirements, messages with tool result content MUST NOT contain other content types [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model.rs`

```text
pub fn with_tool_choice(mut self, tool_choice: ToolChoice) -> Self {
        self.tool_choice = Some(tool_choice);
        self
    }

    /// Validate the sampling request parameters per SEP-1577 spec requirements.
    ///
    /// Checks:
    /// - ToolUse content is only allowed in assistant messages
    /// - ToolResult content is only allowed in user messages
    /// - Messages with tool result content MUST NOT contain other content types
    /// - Every assistant ToolUse must be balanced with a corresponding user ToolResult
pub fn validate(&self) -> Result<(), String> {
        for msg in &self.messages {
            for content in msg.content.iter() {
                // ToolUse only in assistant messages, ToolResult only in user messages
                match content {
                    SamplingMessageContentBlock::ToolUse(_) if msg.role != Role::Assistant => {
                        return Err("ToolUse content is only allowed in assistant messages".into());
                    }
                    SamplingMessageContentBlock::ToolResult(_) if msg.role != Role::User => {
                        return Err("ToolResult content is only allowed in user messages".into());
                    }
                    _ => {}
                }
            }

            // Tool result messages MUST NOT contain other content types
            let contents: Vec<_> = msg.content.iter().collect();
            let has_tool_result = contents
                .iter()
                .any(|c| matches!(c, SamplingMessageContentBlock::ToolResult(_)));
            if has_tool_result
                && contents
                    .iter()
                    .any(|c| !matches!(c, SamplingMessageContentBlock::ToolResult(_)))
            {
                return Err(
                    "SamplingMessage with tool result content MUST NOT contain other content types"
                        .into(),
                );
            }
        }
// Every assistant ToolUse must be balanced with a user ToolResult
        self.validate_tool_use_result_balance()?;

        Ok(())
    }
```

## A085

**Question**

```text
What function is used to convert a JSON object into a specific owned type?
```

**Reference answer**

```text
Deserialize a JSON object into a type
```

**Gold evidence**

`rmcp/crates/rmcp/src/handler/server/tool.rs`

```text
/// Deserialize a JSON object into a type
```

**Answer**

```text
The `parse_json_object` function is used to deserialize a JSON object into a type [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/handler/server/tool.rs`

```text
use std::{
    borrow::Cow,
    future::{Future, Ready},
    marker::PhantomData,
};

#[cfg(not(feature = "local"))]
use futures::future::BoxFuture;
use serde::de::DeserializeOwned;

use super::common::{AsRequestContext, FromContextPart};
pub use super::{
    common::{Extension, RequestId, schema_for_input, schema_for_output, schema_for_type},
    router::tool::{ToolRoute, ToolRouter},
};
use crate::{
    RoleServer,
    handler::server::wrapper::Parameters,
    model::{
        CallToolRequestParams, CallToolResponse, CallToolResult, InputRequiredResult, IntoContents,
        JsonObject,
    },
    service::{MaybeBoxFuture, MaybeSend, MaybeSendFuture, RequestContext},
};

/// Deserialize a JSON object into a type
pub fn parse_json_object<T: DeserializeOwned>(input: JsonObject) -> Result<T, crate::ErrorData> {
    serde_json::from_value(serde_json::Value::Object(input)).map_err(|e| {
        crate::ErrorData::invalid_params(
            format!("failed to deserialize parameters: {error}", error = e),
            None,
        )
    })
}
#[non_exhaustive]
```

## A086

**Question**

```text
What does the supports_tasks method on ServerCapabilities check for?
```

**Reference answer**

```text
Returns `true` if the `io.modelcontextprotocol/tasks` extension (SEP-2663) is declared in [`Self::extensions`].
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/capabilities.rs`

```text
/// Returns `true` if the `io.modelcontextprotocol/tasks` extension
    /// (SEP-2663) is declared in [`Self::extensions`].
```

**Answer**

```text
The `supports_tasks` method on `ServerCapabilities` checks if the `io.modelcontextprotocol/tasks` extension (SEP-2663) is declared in `Self::extensions`.
```

**Cited passages**

No passage is cited.

## A087

**Question**

```text
What is the duration of the delay implemented within the asynchronous operation for the slow_sum task?
```

**Reference answer**

```text
The asynchronous operation includes a two-second delay using tokio time sleep before returning the sum result.
```

**Gold evidence**

`rmcp/examples/servers/src/common/task_demo.rs`

```text
_ = tokio::time::sleep(std::time::Duration::from_secs(2)) => {
```

**Answer**

```text
The asynchronous operation for the `slow_sum` tool implements a 2-second delay [S1].
```

**Cited passages**

[S1] `rmcp/examples/servers/src/common/task_demo.rs`

```text
pub fn new() -> Self {
        Self {
            tool_router: Self::tool_router(),
            tasks: TaskManager::new(),
        }
    }

    /// Long-running tool. Run as a task when the client supports tasks.
    #[tool(description = "Sum two numbers after a 2-second delay")]
async fn slow_sum(
        &self,
        Parameters(SumArgs { a, b }): Parameters<SumArgs>,
    ) -> Result<CallToolResult, McpError> {
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        Ok(CallToolResult::success(vec![ContentBlock::text(
            (a + b).to_string(),
        )]))
    }

    /// Synchronous tool.
    #[tool(description = "Echo a message back immediately")]
```

## A088

**Question**

```text
What are the valid primitive representations for enums in Rust?
```

**Reference answer**

```text
The *primitive representations* are the representations with the same names as the primitive integer types. That is: `u8`, `u16`, `u32`, `u64`, `u128`, `usize`, `i8`, `i16`, `i32`, `i64`, `i128`, and `isize`.
```

**Gold evidence**

`rust-reference/src/type-layout.md`

```text
The *primitive representations* are the representations with the same names as the primitive integer types. That is: `u8`, `u16`, `u32`, `u64`, `u128`, `usize`, `i8`, `i16`, `i32`, `i64`, `i128`, and `isize`.
```

**Answer**

```text
The valid primitive representations for enums are `u8`, `u16`, `u32`, `u64`, `u128`, `usize`, `i8`, `i16`, `i32`, `i64`, `i128`, and `isize` [S1].
```

**Cited passages**

[S1] `rust-reference/src/type-layout.md`

````text
f32, u64);

#[repr(C)]
#[derive(Copy, Clone)]
struct MyCFields { x: u32, y: u8 }

// This struct could be omitted (it is a zero-sized type), and it must be in
// C/C++ headers.
#[repr(C)]
#[derive(Copy, Clone)]
struct MyDFields;
```

r[layout.repr.primitive]
### Primitive representations

r[layout.repr.primitive.intro]
The *primitive representations* are the representations with the same names as the primitive integer types. That is: `u8`, `u16`, `u32`, `u64`, `u128`, `usize`, `i8`, `i16`, `i32`, `i64`, `i128`, and `isize`.

r[layout.repr.primitive.constraint]
Primitive representations can only be applied to enumerations and have different behavior whether the enum has fields or no fields. It is an error for [zero-variant enums] to have a primitive representation. Combining two primitive representations together is an error.

r[layout.repr.primitive.enum]
#### Primitive representation of field-less enums

A [field-less enum] with a primitive representation has the same size and alignment as the primitive type of the same name.

> [!NOTE]
> Enums with a primitive representation have discriminant values of the type named by the representation. See [items.enum.discriminant.type-primitive].

r[layout.repr.primitive.adt]
#### Primitive representation of enums with fields

The representation of a primitive representation enum is a `repr(C)` union of `repr(C)` structs for each variant with a field. The first field of each struct in the union is the primitive representation version of the enum with all fields removed ("the tag") and the remaining fields are the fields of that variant.

> [!NOTE]
> This representation is unchanged if the tag is given its own member in the union, should that make manipulation more clear for you (although to follow the C++ standard the tag member should be wrapped in a `struct`).

> [!NOTE]
> This representation is quite different from `repr(C)` for enums with fields.

```rust
// This enum has the same representation as ...
#[repr(u8)]
enum MyEnum {
    A(u32),
    B(f32, u64),
    C { x: u32, y: u8 },
    D,
 }

// ... this union.
#[repr(C)]
union MyEnumRepr {
    A: MyVariantA,
    B: MyVariantB,
    C: MyVariantC,
    D: MyVariantD,
}

// This is the discriminant enum.
#[repr(u8)]
#[derive(Copy, Clone)]
enum MyEnumDiscriminant { A, B, C, D }

#[repr(C)]
#[derive(Clone, Copy)]
struct MyVariantA(MyEnumDiscriminant, u32);

#[repr(C)]
#[derive(Clone, Copy)]
struct MyVariantB(MyEnumDiscriminant, f32, u64);

#[repr(C)]
#[derive(Clone, Copy)]
struct MyVariantC { tag: MyEnumDiscriminant, x: u32, y: u8 }

#[repr(C)]
#[derive(Clone, Copy)]
struct MyVariantD(MyEnumDiscriminant);
```

r[layout.repr.primitive-c]
#### Combining primitive representations of enums with fields and `#[repr(C)]`

For enums with fields, it is also possible to combine `repr(C)` and a primitive representation (e.g., `repr(C, u8)`). This modifies the [`repr(C)`] by changing the representation of the discriminant enum to the chosen primitive instead. So, if you chose the `u8` representation, then the discriminant enum would have a size and alignment of 1 byte.

> [!NOTE]
> This means `repr(C, u8)` is quite different from `repr(u8)`!
> The former is a struct with two fields (tag and a union of variants), the latter is a union where each field starts with the tag.

The discriminant enum from the example [earlier][`repr(C)`] then becomes:

```rust
#[repr(C, u8)] // `u8` was added
enum MyEnum {
    A(u32),
    B(f32, u64),
    C { x: u32, y: u8 },
    D,
 }

// ...

#[repr(u8)] // So `u8` is used here instead of `C`
enum MyEnumDiscriminant { A, B, C, D }

// ...
```

For example, with a `repr(C, u8)` enum it is not possible to have 257 unique discriminants ("tags") whereas the same enum with only a `repr(C)` attribute will compile without any problems.

Using a primitive representation in addition to `repr(C)` can change the size of an enum from the `repr(C)` form:

```rust
#[repr(C)]
enum EnumC {
    Variant0(u8),
    Variant1,
}

#[repr(C, u8)]
enum Enum8 {
    Variant0(u8),
    Variant1,
}
````

## A089

**Question**

```text
Which specific Rust crate implementation of the MCP library is used in the server examples, and what feature flag enables the reqwest-based streamable HTTP client transport in the rmcp crate?
```

**Reference answer**

```text
The server examples use `rmcp` as the Rust implementation of the MCP server library, and the reqwest-based HTTP client transport is enabled using the `transport-streamable-http-client-reqwest` feature flag in Cargo.toml.
```

**Gold evidence**

`rmcp/examples/servers/README.md`

```text
mcp`: Rust implementation of the MCP server library
```

`rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
rmcp = { version = "0.5", features = ["transport-streamable-http-client-reqwest"] }
```

**Answer**

```text
The `rmcp` crate, which is the Rust implementation of the MCP server library, is used in the server examples [S1][S6]. The feature flag that enables the reqwest-based streamable HTTP client transport is `transport-streamable-http-client-reqwest` [S4].
```

**Cited passages**

[S1] `rmcp/examples/clients/README.md`

````text
--example clients_sampling_stdio

# Run the task-based invocation client (drives servers_task_stdio)
cargo run -p mcp-client-examples --example clients_task_stdio
```

## Dependencies

These examples use the following main dependencies:

- `rmcp`: Rust implementation of the MCP client library
- `tokio`: Asynchronous runtime
- `serde` and `serde_json`: For JSON serialization and deserialization
- `tracing` and `tracing-subscriber`: For logging, not must, only for logging
- `anyhow`: Error handling, not must, only for error handling
- `axum`: For the OAuth callback HTTP server (used only in the OAuth example)
- `reqwest`: HTTP client library (used for OAuth and streamable HTTP transport)
````

[S4] `rmcp/crates/rmcp/src/transport/common/reqwest/streamable_http_client.rs`

````text
impl StreamableHttpClientTransport<reqwest::Client> {
    /// Creates a new transport using reqwest with the specified URI.
    ///
    /// This is a convenience method that creates a transport using the default
    /// reqwest client. This method is only available when the
    /// `transport-streamable-http-client-reqwest` feature is enabled.
    ///
    /// # Arguments
    ///
    /// * `uri` - The server URI to connect to
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// use rmcp::transport::StreamableHttpClientTransport;
    ///
    /// // Enable the reqwest feature in Cargo.toml:
    /// // rmcp = { version = "0.5", features = ["transport-streamable-http-client-reqwest"] }
    ///
    /// let transport = StreamableHttpClientTransport::from_uri("http://localhost:8000/mcp");
    /// ```
    ///
    /// # Redirects
    ///
    /// The default client follows same-origin 307 and 308 redirects, up to 10
````

[S6] `rmcp/examples/servers/README.md`

```text
MCP Inspector

Many of these servers can be tested using the MCP Inspector tool:
See [inspector](https://github.com/modelcontextprotocol/inspector)

## Dependencies

These examples use the following main dependencies:

- `rmcp`: Rust implementation of the MCP server library
- `tokio`: Asynchronous runtime
- `serde` and `serde_json`: For JSON serialization and deserialization
- `tracing` and `tracing-subscriber`: For logging
- `anyhow`: Error handling
- `axum`: Web framework for HTTP-based transports
- `tokio-util`: Utilities for async programming
- `schemars`: JSON Schema generation (used in elicitation examples)

## Common Module

The `common/` directory contains shared code used across examples:

- `counter.rs`: Counter tool implementation with MCP server traits
- `calculator.rs`: Calculator tool examples
- `generic_service.rs`: Generic service implementations

This modular approach allows for code reuse and demonstrates how to structure larger MCP server applications.
```

## A090

**Question**

```text
What types are allowed as operands for inline assembly in Rust?
```

**Reference answer**

```text
Only the following types are allowed as operands for inline assembly: Integers (signed and unsigned), Floating-point numbers, Pointers (thin only), Function pointers, and SIMD vectors (structs defined with `#[repr(simd)]` and which implement `Copy`).
```

**Gold evidence**

`rust-reference/src/inline-assembly.md`

```text
Only the following types are allowed as operands for inline assembly:
```

**Answer**

```text
Only the following types are allowed as operands for inline assembly: integers (signed and unsigned), floating-point numbers, thin pointers, function pointers, and SIMD vectors (which are structs defined with `#[repr(simd)]` and implementing `Copy`, including architecture-specific vector types in `std::arch` like `__m128` or `int8x16_t`) [S1].
```

**Cited passages**

[S1] `rust-reference/src/inline-assembly.md`

````text
[cfg(not(target_arch = "x86_64"))] core::compile_error!("Test not supported on this arch");
```

r[asm.register-operands.allowed-types]
Only the following types are allowed as operands for inline assembly:
- Integers (signed and unsigned)
- Floating-point numbers
- Pointers (thin only)
- Function pointers
- SIMD vectors (structs defined with `#[repr(simd)]` and which implement `Copy`). This includes architecture-specific vector types defined in `std::arch` such as `__m128` (x86) or `int8x16_t` (ARM).

```rust
# #[cfg(target_arch = "x86_64")] {
extern "C" fn foo() {}

// Integers are allowed...
let y: i64 = 5;
unsafe { core::arch::asm!("/* {} */", in(reg) y); }

// and pointers...
let py = &raw const y;
unsafe { core::arch::asm!("/* {} */", in(reg) py); }
````

## A091

**Question**

```text
What does the ProtocolVersion struct represent in the MCP protocol?
```

**Reference answer**

```text
The ProtocolVersion struct represents the MCP protocol version used for communication to ensure compatibility between clients and servers.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
/// Represents the MCP protocol version used for communication.
```

**Answer**

```text
The `ProtocolVersion` struct represents the MCP protocol version used for communication [S1]. It ensures compatibility between clients and servers by specifying which version of the Model Context Protocol is being used [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model.rs`

```text
// CORE PROTOCOL TYPES
// =============================================================================

/// Represents the MCP protocol version used for communication.
///
/// This ensures compatibility between clients and servers by specifying
/// which version of the Model Context Protocol is being used.
#[derive(Debug, Clone, Eq, PartialEq, Hash, PartialOrd)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct ProtocolVersion(Cow<'static, str>);
```

## A092

**Question**

```text
In what format is the lastModified timestamp written when set from a typed timestamp?
```

**Reference answer**

```text
Sets `lastModified` from a typed timestamp, serialized as RFC 3339.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/annotated.rs`

```text
/// Sets `lastModified` from a typed timestamp, serialized as RFC 3339.
    pub fn with_timestamp(mut self, timestamp: DateTime<Utc>) -> Self {
```

**Answer**

```text
When set from a typed timestamp, the lastModified timestamp is serialized as RFC 3339 [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model/annotated.rs`

```text
pub fn with_priority(mut self, priority: f32) -> Self {
        self.priority = Some(priority);
        self
    }

    /// Sets `lastModified` from a typed timestamp, serialized as RFC 3339.
pub fn with_timestamp(mut self, timestamp: DateTime<Utc>) -> Self {
        self.last_modified = Some(timestamp.to_rfc3339());
        self
    }

    /// Sets `lastModified` to the current time, serialized as RFC 3339.
pub fn with_timestamp_now(self) -> Self {
        self.with_timestamp(Utc::now())
    }
}

#[cfg(test)]
```

## A093

**Question**

```text
What does the constructor default the result type to when creating a ReadResourceResult?
```

**Reference answer**

```text
Constructors default to ResultType::COMPLETE.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
Constructors default to `Some(ResultType::COMPLETE)`;
```

**Answer**

```text
When creating a `ReadResourceResult`, constructors default the result type to `Some(ResultType::COMPLETE)` [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model.rs`

```text
pub struct ReadResourceResult {
    /// Result type discriminator (SEP-2322). Required by the [spec schema]
    /// for servers implementing protocol version `2026-07-28`, but optional
    /// here because this type also models results from older protocol
    /// versions, which do not carry the field: `None` means absent on the
    /// wire, and per the spec "the client MUST treat the absent field as
    /// `"complete"`". Constructors default to `Some(ResultType::COMPLETE)`;
    /// the server handler clears the field when responding to peers that
    /// negotiated an older version.
    ///
    /// [spec schema]: https://github.com/modelcontextprotocol/modelcontextprotocol/blob/271ecc9accafdd9b83a3c869fa67c22953b2af80/schema/2026-07-28/schema.ts#L219-L235
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result_type: Option<ResultType>,
    /// Time, in milliseconds, that this result may be treated as fresh (SEP-2549).
    /// Required by spec version 2026-07-28, but optional here to maintain compatibility
    /// with older spec versions.
    #[serde(
```

## A094

**Question**

```text
Where does the compiler look for the code of a submodule declared in a file other than the crate root?
```

**Reference answer**

```text
In the file _src/garden/vegetables.rs_ or In the file _src/garden/vegetables/mod.rs_
```

**Gold evidence**

`rust-book/src/ch07-02-defining-modules-to-control-scope-and-privacy.md`

```text
In the file _src/garden/vegetables.rs_
```

`rust-book/src/ch07-02-defining-modules-to-control-scope-and-privacy.md`

```text
In the file _src/garden/vegetables/mod.rs_
```

**Answer**

```text
For a submodule declared in a file other than the crate root, the compiler looks for the submodule’s code within the directory named for the parent module in either inline within curly brackets directly following the declaration, or in the file [S1].
```

**Cited passages**

[S1] `rust-book/src/ch07-02-defining-modules-to-control-scope-and-privacy.md`

```text
’ll be going
through examples of each of these rules throughout this chapter, but this is a
great place to refer to as a reminder of how modules work.

- **Start from the crate root**: When compiling a crate, the compiler first
  looks in the crate root file (usually _src/lib.rs_ for a library crate and
  _src/main.rs_ for a binary crate) for code to compile.
- **Declaring modules**: In the crate root file, you can declare new modules;
  say you declare a “garden” module with `mod garden;`. The compiler will look
  for the module’s code in these places:
  - Inline, within curly brackets that replace the semicolon following `mod
    garden`
  - In the file _src/garden.rs_
  - In the file _src/garden/mod.rs_
- **Declaring submodules**: In any file other than the crate root, you can
  declare submodules. For example, you might declare `mod vegetables;` in
  _src/garden.rs_. The compiler will look for the submodule’s code within the
  directory named for the parent module in these places:
  - Inline, directly following `mod vegetables`, within curly brackets instead
    of the semicolon
```

## A095

**Question**

```text
What is the default maximum JSON response size enforced by the built-in Streamable HTTP clients, and which structure handles requests that open long-lived notification subscriptions?
```

**Reference answer**

```text
The default maximum JSON response size enforced by the built-in Streamable HTTP clients is 16 MiB (16 * 1024 * 1024 bytes), and the structure that opens a long-lived notification subscription is `SubscriptionsListenRequest` (defined as a type alias for a Request with `SubscriptionsListenRequestMethod` and `SubscriptionsListenRequestParams`).
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
The defaults are 16 MiB per SSE event, 16 MiB per JSON response, and 64 KiB
/// per HTTP diagnostic pre
```

`rmcp/crates/rmcp/src/model.rs`

```text
Request that opens a long-lived notification subscription.
```

**Answer**

```text
The default maximum complete JSON response body size is 16 MiB [S1][S2][S3]. The structure that handles requests that open a long-lived notification subscription is `SubscriptionsListenRequest` [S7].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
fn default() -> Self {
        Self {
            max_sse_event_size: DEFAULT_MAX_SSE_EVENT_SIZE,
            max_json_response_size: 16 * 1024 * 1024,
            max_error_response_size: 64 * 1024,
        }
    }
}

/// HTTP backend used by [`StreamableHttpClientTransport`].
///
/// The built-in reqwest and Unix socket clients enforce [`StreamableHttpResponseLimits`]
/// (defaulting to 16 MiB per complete JSON response, 64 KiB per HTTP diagnostic
/// prefix, and 16 MiB per SSE event). Limits count bytes before parsing (after
/// decompression, when enabled in reqwest). Oversized
/// JSON bodies are rejected rather than truncated and parsed (reqwest JSON 5xx
/// failures retain HTTP status metadata), while non-JSON error bodies retain at
/// most the diagnostic prefix so legacy discovery fallback still succeeds.
/// These are size limits, not timeouts for servers that stop sending data.
///
/// Custom implementations that parse SSE responses must override
/// [`Self::post_message_with_max_sse_event_size`] and
/// [`Self::get_stream_with_max_sse_event_size`] to enforce the transport's
/// configured event-size limit.
/// Implementations that buffer JSON or HTTP error responses must also override
/// [`Self::post_message_with_response_limits`] to enforce the body-size limits.
///
/// For legacy http, the transport keeps an open response stream alive until
/// its cancellation send finishes or is dropped. This lets a custom client
/// handle the cancellation using state owned by that stream.
pub trait StreamableHttpClient: Clone + Send + 'static {
    type Error: std::error::Error + Send + Sync + 'static;
```

[S2] `rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
pub struct StreamableHttpClientTransportConfig {
    pub uri: Arc<str>,
    pub retry_config: Arc<dyn SseRetryPolicy>,
    pub channel_buffer_capacity: usize,
    /// Maximum number of ordinary http POSTs in progress (default: 16).
    /// A POST stops counting when it completes or opens an sse response stream.
    /// Zero is treated as one. Cancellation and replies use a separate queue
    /// with one extra POST slot and use [`Self::control_request_timeout`].
    pub max_concurrent_requests: usize,
    /// Maximum time a cancellation or reply POST can run after it starts (default: five seconds).
    /// Time spent waiting in the control queue does not count toward this timeout.
    pub control_request_timeout: Duration,
    /// Maximum wait for old POSTs to finish before session recovery (default: five seconds).
    /// The new initialization handshake has a separate timeout of the same length.
    /// An unfinished old POST returns [`StreamableHttpError::SessionRecoveryTimeout`]
    /// and is not retried because the server may have processed it.
    pub session_recovery_timeout: Duration,
    /// if true, the transport will not require a session to be established
    pub allow_stateless: bool,
    /// The value to send in the authorization header
    pub auth_header: Option<String>,
/// Custom HTTP headers to include with every request
    pub custom_headers: HashMap<HeaderName, HeaderValue>,
    /// Maximum raw size of one SSE event accepted from the server.
    ///
    /// The built-in reqwest and Unix socket clients enforce this value. Custom
    /// [`StreamableHttpClient`] implementations must override the corresponding
    /// `*_with_max_sse_event_size` methods to enforce it.
    pub max_sse_event_size: usize,
    /// Maximum complete JSON response body (default: 16 MiB).
    ///
    /// Built-in clients enforce this before decoding, including initialization,
    /// discovery, control requests and session recovery. Custom clients must
    /// override [`StreamableHttpClient::post_message_with_response_limits`].
    /// Zero accepts only an empty body; increase this for larger tool results.
    pub max_json_response_size: usize,
    /// Maximum HTTP error diagnostic prefix (default: 64 KiB).
    ///
    /// Non-JSON and unchallenged 401/403 error bodies are truncated, without
    /// draining the stream, so a large diagnostic page does not prevent legacy
    /// discovery fallback. Other JSON errors instead use `max_json_response_size`
    /// before parsing; only malformed or non-error JSON is truncated for
```

[S3] `rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
/// The defaults are 16 MiB per SSE event, 16 MiB per JSON response, and 64 KiB
/// per HTTP diagnostic prefix. JSON bodies above their limit are rejected;
/// non-JSON and unchallenged 401/403 error bodies are truncated, preserving
/// legacy discovery fallback where applicable. A zero JSON limit accepts only
/// empty bodies, while a zero diagnostic limit skips the body. For compressed
/// responses, body limits count the decompressed bytes yielded by the HTTP
/// backend, not total memory usage.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct StreamableHttpResponseLimits {
    /// Maximum raw size of an individual SSE event.
    pub max_sse_event_size: usize,
    /// Maximum complete JSON response body, including JSON-RPC error responses.
    pub max_json_response_size: usize,
    /// Maximum diagnostic prefix of a non-success HTTP response body.
    ///
    /// Non-JSON bodies and unchallenged 401/403 error bodies are read only up to
    /// this limit. Other JSON error bodies are first bounded by
    /// `max_json_response_size` and parsed in full; only when they are not
    /// JSON-RPC errors is their diagnostic text truncated to this limit.
    pub max_error_response_size: usize,
}
```

[S7] `rmcp/crates/rmcp/src/model.rs`

```text
fn meta_mut(&mut self) -> &mut Option<RequestMetaObject> {
        &mut self.meta
    }
}

/// Request that opens a long-lived notification subscription.
pub type SubscriptionsListenRequest =
    Request<SubscriptionsListenRequestMethod, SubscriptionsListenRequestParams>;

const SUBSCRIPTION_ID_META_KEY: &str = "io.modelcontextprotocol/subscriptionId";

/// Metadata on the final result of a `subscriptions/listen` request.
#[derive(Debug, Serialize, Clone, PartialEq)]
#[serde(transparent)]
#[non_exhaustive]
```

## A096

**Question**

```text
What is the primary purpose of using unsafe blocks in Rust?
```

**Reference answer**

```text
They are used to wrap foreign libraries, make direct use of hardware or implement features not directly present in the language.
```

**Gold evidence**

`rust-reference/src/unsafe-keyword.md`

```text
Unsafe blocks are used to wrap foreign libraries, make direct use of hardware or implement features not directly present in the language.
```

**Answer**

```text
A block of code can be prefixed with the `unsafe` keyword to permit using unsafe actions, such as calling other unsafe functions or dereferencing raw pointers [S1]. By putting operations into an unsafe block, the programmer states that they have taken care of satisfying the extra safety conditions of all operations inside that block [S1]. Unsafe blocks are also used to wrap foreign libraries, make direct use of hardware, or implement features not directly present in the language [S1].
```

**Cited passages**

[S1] `rust-reference/src/unsafe-keyword.md`

```text
only be called from inside an `unsafe` block, or inside `unsafe fn` without the [`unsafe_op_in_unsafe_fn`] lint.

r[unsafe.block]
## Unsafe blocks (`unsafe {}`)

r[unsafe.block.intro]
A block of code can be prefixed with the `unsafe` keyword to permit using the unsafe actions as defined in the [Unsafety] chapter, such as calling other unsafe functions or dereferencing raw pointers.

r[unsafe.block.fn-body]
By default, the body of an unsafe function is also considered to be an unsafe block; this can be changed by enabling the [`unsafe_op_in_unsafe_fn`] lint.

By putting operations into an unsafe block, the programmer states that they have taken care of satisfying the extra safety conditions of all operations inside that block.

Unsafe blocks are the logical dual to unsafe functions: where unsafe functions define a proof obligation that callers must uphold, unsafe blocks state that all relevant proof obligations of functions or operations called inside the block have been discharged. There are many ways to discharge proof obligations; for example, there could be run-time checks or data structure invariants that guarantee that certain properties are definitely true, or the unsafe block could be inside an `unsafe fn`, in which case the block can use the proof obligations of that function to discharge the proof obligations arising inside the block.

Unsafe blocks are used to wrap foreign libraries, make direct use of hardware or implement features not directly present in the language. For example, Rust provides the language features necessary to implement memory-safe concurrency in the language but the implementation of threads and message passing in the standard library uses unsafe blocks.

Rust's type system is a conservative approximation of the dynamic safety requirements, so in some cases there is a performance cost to using safe code. For example, a doubly-linked list is not a tree structure and can only be represented with reference-counted pointers in safe code. By using `unsafe` blocks to represent the reverse links as raw pointers, it can be implemented without reference counting. (See ["Learn Rust With Entirely Too Many Linked Lists"](https://rust-unofficial.github.io/too-many-lists/) for a more in-depth exploration of this particular example.)

[Unsafety]: unsafety.md

r[unsafe.trait]
## Unsafe traits (`unsafe trait`)

r[unsafe.trait.intro]
An unsafe trait is a trait that comes with extra safety conditions that must be upheld by *implementations* of the trait. The unsafe trait should come with documentation explaining what those extra safety conditions are.

r[unsafe.trait.safety]
Such a trait must be prefixed with the keyword `unsafe` and can only be implemented by `unsafe impl` blocks.

r[unsafe.impl]
```

## A097

**Question**

```text
How does the server handle a discovery request and where is a legacy discover response potentially triggered during error handling in the Unix socket transport?
```

**Reference answer**

```text
The server provides discovery information through its `discover` handler method which returns a `DiscoverResult` containing supported protocol versions and server info. During error handling in the Unix socket transport, a legacy discovery response can be checked and returned via `legacy_discover_response` when parsing or handling error responses from the server.
```

**Gold evidence**

`rmcp/crates/rmcp/src/handler/server.rs`

```text
Return this server's discovery information.
```

`rmcp/crates/rmcp/src/transport/common/unix_socket.rs`

```text
if let Some(response) = legacy_discover_response(
                            &message,
                            session_was_attached,
                            status,
                            &full_body,
                        ) {
```

**Answer**

```text
The server handles a discovery request by checking a cache key, capturing a response cache generation, and sending a `DiscoverRequest` with `DiscoverRequestParams` [S4]. If successful, it caches the result and returns it, and if it fails with a stale cache response available, it returns that response [S4]. In the Unix socket transport, a legacy discover response is potentially triggered during error handling when a JSON error message is received, `is_auth_failure` is false, `is_json` is true, and the `legacy_discover_response` function successfully re-correlates the discover rejection [S5].
```

**Cited passages**

[S4] `rmcp/crates/rmcp/src/service/client.rs`

```text
pub async fn discover(&self, meta: RequestMetaObject) -> Result<DiscoverResult, ServiceError> {
        let cache_key = discover_cache_key();
        if let Some(ServerResult::DiscoverResult(result)) = self.cached_response(&cache_key).await {
            return Ok(result);
        }
        let generation = self.capture_response_cache_generation().await;
        let mut request = DiscoverRequest::new(DiscoverRequestParams {});
        request.extensions.insert(meta);
        let result = self
            .send_request(ClientRequest::DiscoverRequest(request))
            .await;
        let result = match result {
            Ok(result) => result,
            Err(error) => {
                if let Some(ServerResult::DiscoverResult(result)) =
                    self.stale_cached_response(&cache_key).await
                {
                    return Ok(result);
                }
                return Err(error);
            }
        };
        match result {
            ServerResult::DiscoverResult(result) => {
                self.cache_result(
                    Some(cache_key),
                    Some(result.ttl_ms),
                    Some(result.cache_scope),
                    generation,
                    ServerResult::DiscoverResult(result.clone()),
                )
                .await;
                Ok(result)
            }
            _ => Err(ServiceError::UnexpectedResponse),
        }
    }
```

[S5] `rmcp/crates/rmcp/src/transport/common/unix_socket.rs`

```text
// JSON body, and re-correlate discover rejections before returning
            // a complete JSON-RPC error.
            let is_auth_failure =
                matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN);
            let stream = response
                .into_body()
                .into_data_stream()
                .map_err(UnixSocketError::Hyper);
            let body = if is_json && !is_auth_failure {
                read_bounded_body(stream, content_length, limits.max_json_response_size).await
            } else {
                read_truncated_body(stream, limits.max_error_response_size).await
            };
            let body = match body {
                Ok(body) => body,
                Err(StreamableHttpError::Client(_)) => {
                    truncated_read_failure(limits.max_error_response_size)
                }
                Err(error) => return Err(error),
            };
            if !is_auth_failure && is_json {
                let full_body = String::from_utf8_lossy(&body);
                match serde_json::from_str::<ServerJsonRpcMessage>(&full_body) {
                    Ok(error_message @ JsonRpcMessage::Error(_)) => {
                        if let Some(response) = legacy_discover_response(
                            &message,
                            session_was_attached,
                            status,
                            &full_body,
                        ) {
                            return Ok(response);
                        }
                        return Ok(StreamableHttpPostResponse::Json(error_message, session_id));
                    }
                    _ => tracing::warn!(
```

## A098

**Question**

```text
What scheme must the client_id URL use according to the validation function?
```

**Reference answer**

```text
The client_id URL MUST use the https scheme.
```

**Gold evidence**

`rmcp/examples/servers/src/cimd_auth_streamhttp.rs`

```text
if url.scheme() != "https" {
```

`rmcp/examples/servers/src/cimd_auth_streamhttp.rs`

```text
return Err("invalid_client_id: client_id URL MUST use https scheme".to_string());
```

**Answer**

```text
According to the validation function, the client_id URL must use the `https` scheme [S1].
```

**Cited passages**

[S1] `rmcp/examples/servers/src/cimd_auth_streamhttp.rs`

```text
fn validate_client_id_url(raw: &str) -> Result<String, String> {
    let url = Url::parse(raw)
        .map_err(|_| "invalid_client_id: client_id must be a valid URL".to_string())?;

    // MUST have https scheme
    if url.scheme() != "https" {
        return Err("invalid_client_id: client_id URL MUST use https scheme".to_string());
    }

    // MUST contain a path component (cannot be empty or just "/")
    let path = url.path();
    if path.is_empty() || path == "/" {
        return Err("invalid_client_id: client_id URL MUST contain a path component".to_string());
    }

    // MUST NOT contain single-dot or double-dot path segments
    if path.split('/').any(|s| s == "." || s == "..") {
        return Err(
            "invalid_client_id: client_id URL MUST NOT contain single-dot or double-dot path segments"
                .to_string(),
        );
    }

    // MUST NOT contain a fragment component
    if url.fragment().is_some() {
        return Err(
"invalid_client_id: client_id URL MUST NOT contain a fragment component".to_string(),
        );
    }

    // MUST NOT contain a username or password
    if !url.username().is_empty() || url.password().is_some() {
        return Err(
            "invalid_client_id: client_id URL MUST NOT contain a username or password component"
                .to_string(),
        );
    }

    Ok(url.to_string())
}

/// Fetch and validate the client metadata document from the client_id URL.
/// Implements MUST / MUST NOT rules from CIMD section 4.1.
async fn fetch_and_validate_client_metadata(client_id_url: &str) -> Result<Value, String> {
    let client = reqwest::Client::new();
    let res = client
        .get(client_id_url)
        .header(
            reqwest::header::ACCEPT,
            "application/json, application/*+json",
        )
        .send()
        .await
        .map_err(|_| "invalid_client: failed to fetch client metadata document".to_string())?;

    if !res.status().is_success() {
        return Err("invalid_client: failed to fetch client metadata document".to_string());
    }

    let json: Value = res
        .json()
        .await
        .map_err(|_| "invalid_client: client metadata document is not valid JSON".to_string())?;

    if !json.is_object() {
        return Err("invalid_client: client metadata document must be a JSON object".to_string());
    }

    // MUST contain a client_id property equal to the URL of the document
    let client_id_value = json.get("client_id").ok_or_else(|| {
        "invalid_client: client metadata document MUST contain client_id".to_string()
    })?;
    if client_id_value != client_id_url {
        return Err(
"invalid_client: client_id property in metadata document MUST match the document URL"
                .to_string(),
        );
    }

    // token_endpoint_auth_method MUST NOT be any shared secret based method
    if let Some(method) = json.get("token_endpoint_auth_method")
        && let Some(method_str) = method.as_str()
    {
        let forbidden = [
            "client_secret_post",
            "client_secret_basic",
            "client_secret_jwt",
        ];
        if forbidden.contains(&method_str) || method_str.starts_with("client_secret_") {
            return Err("invalid_client: token_endpoint_auth_method MUST NOT be a shared secret based method".to_string());
        }
    }

    // client_secret and client_secret_expires_at MUST NOT be used
    if json.get("client_secret").is_some() {
        return Err(
            "invalid_client: client_secret MUST NOT be present in client metadata".to_string(),
        );
    }
    if json.get("client_secret_expires_at").is_some() {
        return Err(
            "invalid_client: client_secret_expires_at MUST NOT be present in client metadata"
                .to_string(),
        );
    }

    Ok(json)
}

/// Validate redirect_uri against metadata.redirect_uris (exact match).
```

## A099

**Question**

```text
What method is used to instantiate ReadResourceRequestParams containing a specified URI?
```

**Reference answer**

```text
Create a new ReadResourceRequestParams with the given URI.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
/// Create a new ReadResourceRequestParams with the given URI.
```

**Answer**

```text
ReadResourceRequestParams with a specified URI is instantiated using `ReadResourceRequestParams::new(uri)` [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model.rs`

```text
paginated_result!(ListResourceTemplatesResult {
    resource_templates: Vec<ResourceTemplate>
});

const_string!(ReadResourceRequestMethod = "resources/read");
/// Parameters for reading a specific resource
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
pub struct ReadResourceRequestParams {
    /// Protocol-level metadata for this request (SEP-1319)
    #[serde(rename = "_meta", default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<RequestMetaObject>,
    /// The URI of the resource to read
    pub uri: String,
    /// Client responses to server-initiated input requests from a previous
    /// [`InputRequiredResult`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_responses: Option<InputResponses>,
    /// Opaque request state echoed back from a previous [`InputRequiredResult`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_state: Option<String>,
}
impl ReadResourceRequestParams {
    /// Create a new ReadResourceRequestParams with the given URI.
pub fn new(uri: impl Into<String>) -> Self {
        Self {
            meta: None,
            uri: uri.into(),
            input_responses: None,
            request_state: None,
        }
    }

    /// Set the metadata for this request.
```

## A100

**Question**

```text
What are the field constraints for using the `transparent` representation on a struct or enum?
```

**Reference answer**

```text
The `transparent` representation can only be used on a [`struct`][structs] or an [`enum`][enumerations] with a single variant that has: - any number of fields with size 0 and alignment 1 (e.g. [`PhantomData<T>`]), and - at most one other field.
```

**Gold evidence**

`rust-reference/src/type-layout.md`

```text
The `transparent` representation can only be used on a [`struct`][structs] or an [`enum`][enumerations] with a single variant that has:
- any number of fields with size 0 and alignment 1 (e.g. [`PhantomData<T>`]), and
- at most one other field.
```

**Answer**

```text
The `transparent` representation can only be used on a struct or an enum with a single variant that has any number of fields with size 0 and alignment 1, and at most one other field [S1].
```

**Cited passages**

[S1] `rust-reference/src/type-layout.md`

````text
mut u16 = &raw mut e.f2;
> unsafe { mut_ptr.write_unaligned(3) }
> ```

r[layout.repr.transparent]
### The `transparent` representation

r[layout.repr.transparent.constraint-field]
The `transparent` representation can only be used on a [`struct`][structs] or an [`enum`][enumerations] with a single variant that has:
- any number of fields with size 0 and alignment 1 (e.g. [`PhantomData<T>`]), and
- at most one other field.

r[layout.repr.transparent.layout-abi]
Structs and enums with this representation have the same layout and ABI as the only non-size 0 non-alignment 1 field, if present, or unit otherwise.

This is different than the `C` representation because a struct with the `C` representation will always have the ABI of a `C` `struct` while, for example, a struct with the `transparent` representation with a primitive field will have the ABI of the primitive field.

r[layout.repr.transparent.constraint-exclusive]
Because this representation delegates type layout to another type, it cannot be used with any other representation.

[`align_of_val`]: std::mem::align_of_val
[`size_of_val`]: std::mem::size_of_val
[`align_of`]: std::mem::align_of
[`size_of`]: std::mem::size_of
[`Sized`]: std::marker::Sized
[`Copy`]: std::marker::Copy
[dynamically sized types]: dynamically-sized-types.md
[enums]: items/enumerations.md
[field-less enum]: items.enum.fieldless
[field-less enums]: items/enumerations.md#field-less-enum
[field-struct-like variant]: EnumVariantStruct
[fn-abi-compatibility]: ../core/primitive.fn.md#abi-compatibility
[enumerations]: items/enumerations.md
[zero-variant enums]: items/enumerations.md#zero-variant-enums
[undefined behavior]: behavior-considered-undefined.md
[zero sized]: glossary.zst
[zero-sized]: glossary.zst
[zero-sized type]: glossary.zst
[zero-sized types]: glossary.zst
[`PhantomData<T>`]: special-types-and-traits.md#phantomdatat
[`Rust`]: #the-rust-representation
[`C`]: #the-c-representation
[primitive representation]: #primitive-representations
[primitive representations]: #primitive-representations
[structs]: items/structs.md
[`transparent`]: #the-transparent-representation
[tuple-struct-like variant]: EnumVariantTuple
[unit-struct-like variant]: EnumVariant
[`Layout`]: std::alloc::Layout
[uninhabited]: glossary.uninhabited
````

## A101

**Question**

```text
How are input responses processed during an MRTR round within the ToolCallContext?
```

**Reference**: no reference.

**Answer**

```text
Input responses are extracted from the tool call context using the implementation of `FromContextPart` for `InputResponses`, which takes the input responses from the context [S4].
```

**Cited passages**

[S4] `rmcp/crates/rmcp/src/handler/server/tool.rs`

```text
impl<S> FromContextPart<ToolCallContext<'_, S>> for InputResponses {
fn from_context_part(context: &mut ToolCallContext<S>) -> Result<Self, crate::ErrorData> {
        Ok(Self(context.input_responses.take()))
    }
}

// Special implementation for Parameters that handles tool arguments
```

## A102

**Question**

```text
What is the duration of the delay implemented within the asynchronous operation for the slow_sum task?
```

**Reference answer**

```text
The asynchronous operation includes a two-second delay using tokio time sleep before returning the sum result.
```

**Gold evidence**

`rmcp/examples/servers/src/common/task_demo.rs`

```text
_ = tokio::time::sleep(std::time::Duration::from_secs(2)) => {
```

**Answer**

```text
The duration of the delay implemented within the `slow_sum` asynchronous operation is 2 seconds [S1].
```

**Cited passages**

[S1] `rmcp/examples/servers/src/common/task_demo.rs`

```text
pub fn new() -> Self {
        Self {
            tool_router: Self::tool_router(),
            tasks: TaskManager::new(),
        }
    }

    /// Long-running tool. Run as a task when the client supports tasks.
    #[tool(description = "Sum two numbers after a 2-second delay")]
async fn slow_sum(
        &self,
        Parameters(SumArgs { a, b }): Parameters<SumArgs>,
    ) -> Result<CallToolResult, McpError> {
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        Ok(CallToolResult::success(vec![ContentBlock::text(
            (a + b).to_string(),
        )]))
    }

    /// Synchronous tool.
    #[tool(description = "Echo a message back immediately")]
```

## A103

**Question**

```text
Which specific streamable HTTP errors cause the classify_reconnect_error method to return ReconnectErrorDisposition::Terminate?
```

**Reference answer**

```text
StreamableHttpError::ServerDoesNotSupportSse, StreamableHttpError::AuthRequired(_), and StreamableHttpError::InsufficientScope(_) result in a termination disposition.
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
StreamableHttpError::ServerDoesNotSupportSse
            | StreamableHttpError::AuthRequired(_)
            | StreamableHttpError::InsufficientScope(_) => ReconnectErrorDisposition::Terminate,
```

**Answer**

```text
The specific streamable HTTP errors are `StreamableHttpError::ServerDoesNotSupportSse`, `StreamableHttpError::AuthRequired(_)`, and `StreamableHttpError::InsufficientScope(_)` [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
fn classify_reconnect_error(&self, error: &Self::Error) -> ReconnectErrorDisposition {
        match error {
            // Repeating GET cannot enable SSE or repair the cloned credentials.
            StreamableHttpError::ServerDoesNotSupportSse
            | StreamableHttpError::AuthRequired(_)
            | StreamableHttpError::InsufficientScope(_) => ReconnectErrorDisposition::Terminate,
            _ => ReconnectErrorDisposition::Retry,
        }
    }
fn map_fatal_stream_error(&mut self, error: SseError) -> Option<Self::Error> {
        Some(StreamableHttpError::Sse(error))
    }
}

/// Info retained for cleaning up the session when the worker exits.
```

## A104

**Question**

```text
Can multiple modifiers be specified for a single template placeholder in Rust inline assembly?
```

**Reference answer**

```text
Only one modifier is allowed per template placeholder.
```

**Gold evidence**

`rust-reference/src/inline-assembly.md`

```text
Only one modifier is allowed per template placeholder.
```

**Answer**

```text
No, only one modifier is allowed per template placeholder [S1].
```

**Cited passages**

[S1] `rust-reference/src/inline-assembly.md`

````text
[cfg(not(target_arch = "x86_64"))] core::compile_error!("Test not supported on this arch");
```

r[asm.register-names.fp-bp-reserved]
The frame pointer and base pointer registers are reserved for internal use by LLVM. While `asm!` statements cannot explicitly specify the use of reserved registers, in some cases LLVM will allocate one of these reserved registers for `reg` operands. Assembly code making use of reserved registers should be careful since `reg` operands may use the same registers.

r[asm.template-modifiers]
## Template modifiers

r[asm.template-modifiers.intro]
The placeholders can be augmented by modifiers which are specified after the `:` in the curly braces. These modifiers do not affect register allocation, but change the way operands are formatted when inserted into the template string.

r[asm.template-modifiers.only-one]
Only one modifier is allowed per template placeholder.

```rust,compile_fail
# #[cfg(target_arch = "x86_64")] {
// We can't specify both `r` and `e` at the same time.
unsafe { core::arch::asm!("/* {:er}", in(reg) 5i32); }
// ERROR: asm template modifier must be a single character
# }
# #[cfg(not(target_arch = "x86_64"))] core::compile_error!("Test not supported on this arch");
```

r[asm.template-modifiers.supported-modifiers]
The supported modifiers are a subset of LLVM's (and GCC's) [asm template argument modifiers][llvm-argmod], but do not use the same letter codes.

| Architecture | Register class | Modifier | Example output | LLVM modifier |
| ------------ | -------------- | -------- | -------------- | ------------- |
| x86-32 | `reg` | None | `eax` | `k` |
| x86-64 | `reg` | None | `rax` | `q` |
| x86-32 | `reg_abcd` | `l` | `al` | `b` |
| x86-64 | `reg` | `l` | `al` | `b` |
| x86 | `reg_abcd` | `h` | `ah` | `h` |
| x86 | `reg` | `x` | `ax` | `w` |
| x86 | `reg` | `e` | `eax` | `k` |
| x86-64 | `reg` | `r` | `rax` | `q` |
| x86 | `reg_byte` | None | `al` / `ah` | None |
| x86 | `xmm_reg` | None | `xmm0` | `x` |
| x86 | `ymm_reg` | None | `ymm0` | `t` |
| x86 | `zmm_reg` | None | `zmm0` | `g` |
| x86 | `*mm_reg` | `x` | `xmm0` | `x` |
| x86 | `*mm_reg` | `y` | `ymm0` | `t` |
| x86 | `*mm_reg` | `z` | `zmm0` | `g` |
| x86 | `kreg` | None | `k1` | None |
| AArch64/Arm64EC | `reg` | None | `x0` | `x` |
| AArch64/Arm64EC | `reg` | `w` | `w0` | `w` |
````

## A105

**Question**

```text
What type requirements must a block passed to the `label` operand in Rust inline assembly satisfy?
```

**Reference answer**

```text
The type of the block must be unit or `!` (never).
```

**Gold evidence**

`rust-reference/src/inline-assembly.md`

```text
The type of the block must be unit or `!` (never).
```

**Answer**

```text
The type of the block passed to the `label` operand must be unit or `!` (never) [S1].
```

**Cited passages**

[S1] `rust-reference/src/inline-assembly.md`

````text
::mem::transmute(y) };
assert_eq!(y, [3, 2, 0, 1]);
# }
```

r[asm.operand-type.supported-operands-label]
* `label <block>`
  - The address of the block is substituted into the asm template string. The assembly code may jump to the substituted address.
  - For targets that distinguish between direct jumps and indirect jumps (e.g. x86-64 with `cf-protection` enabled), the assembly code must not jump to the substituted address indirectly.
  - After execution of the block, the `asm!` expression returns.
  - The type of the block must be unit or `!` (never).
  - The block starts a new safety context; unsafe operations within the `label` block must be wrapped in an inner `unsafe` block, even though the entire `asm!` expression is already wrapped in `unsafe`.

```rust
# #[cfg(target_arch = "x86_64")]
unsafe {
    core::arch::asm!("jmp {}", label {
        println!("Hello from inline assembly label");
    });
}
```

r[asm.operand-type.left-to-right]
Operand expressions are evaluated from left to right, just like function call arguments. After the `asm!` has executed, outputs are written to in left to right order. This is significant if two outputs point to the same place: that place will contain the value of the rightmost output.

```rust
# #[cfg(target_arch = "x86_64")] {
let mut y: i64;
// y gets its value from the second output, rather than the first
unsafe { core::arch::asm!("mov {}, 0", "mov {}, 1", out(reg) y, out(reg) y); }
assert_eq!(y, 1);
# }
```

r[asm.operand-type.naked_asm-restriction]
Because `naked_asm!` defines a whole function body and the compiler cannot emit any additional code to handle operands, it can only use `sym` and `const` operands.
````

## A106

**Question**

```text
Does accessing a field through a misaligned pointer always result in undefined behavior?
```

**Reference answer**

```text
Note that a place based on a misaligned pointer only leads to undefined behavior when it is loaded from or stored to.
```

**Gold evidence**

`rust-reference/src/behavior-considered-undefined.md`

```text
Note that a place based on a misaligned pointer only leads to undefined behavior when it is loaded from or stored to.
```

**Answer**

```text
No, a place based on a misaligned pointer only leads to undefined behavior when it is loaded from or stored to [S1]. Operations like `&raw const` or `&raw mut` on such a place are allowed [S1].
```

**Cited passages**

[S1] `rust-reference/src/behavior-considered-undefined.md`

```text
constraint. Note that some `*` projections can be omitted in surface Rust syntax due to automatic dereferencing; we are considering the fully expanded place expression here.)

For instance, if `ptr` has type `*const S` where `S` has an alignment of 8, then `ptr` must be 8-aligned or else `(*ptr).f` is "based on an misaligned pointer". This is true even if the type of the field `f` is `u8` (i.e., a type with alignment 1). In other words, the alignment requirement derives from the type of the pointer that was dereferenced, *not* the type of the field that is being accessed.

r[undefined.misaligned.load-store]
Note that a place based on a misaligned pointer only leads to undefined behavior when it is loaded from or stored to.

r[undefined.misaligned.raw]
`&raw const`/`&raw mut` on such a place is allowed.

r[undefined.misaligned.reference]
`&`/`&mut` on a place requires the alignment of the field type (or else the program would be "producing an invalid value"), which generally is a less restrictive requirement than being based on an aligned pointer.

r[undefined.misaligned.packed]
Taking a reference will lead to a compiler error in cases where the field type might be more aligned than the type that contains it, i.e., `repr(packed)`. This means that being based on an aligned pointer is always sufficient to ensure that the new reference is aligned, but it is not always necessary.

r[undefined.dangling]
## Dangling pointers
[dangling]: #dangling-pointers

r[undefined.dangling.def]
A reference/pointer is "dangling" if not all of the bytes it [points to] are part of the same live [allocation] (so in particular they all have to be part of *some* allocation).

> [!NOTE]
> This implies that the dynamic size of a Rust value (as determined by `size_of_val`) must never exceed `isize::MAX`, since it is impossible for a single allocation to be larger than `isize::MAX`.

> [!NOTE]
> This also implies that if the [size is 0][zero-sized], then the pointer is trivially never "dangling" (even if it is a null pointer).

r[undefined.validity]
```

## A107

**Question**

```text
What is the fixed value assigned to the result_type field within the CreateTaskResult structure?
```

**Reference answer**

```text
Always "task".
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/task.rs`

```text
/// Always `"task"
```

**Answer**

```text
The fixed value assigned to the `result_type` field within the `CreateTaskResult` structure is always `"task"`. [S1]
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model/task.rs`

```text
pub struct CreateTaskResult {
    /// Always `"task"`.
    pub result_type: ResultType,
    /// Seed state of the newly created task, flattened at the top level.
    #[serde(flatten)]
    pub task: Task,
    #[serde(rename = "_meta", default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<MetaObject>,
}

// Custom deserializer that requires `resultType: "task"`. Without this,
// `CreateTaskResult` would greedily match other task-shaped results (e.g.
// `tasks/get` responses, which also carry `taskId`/`status` at the top level
// but use `resultType: "complete"`) inside `#[serde(untagged)]` unions such
// as `ServerResult`.
impl<'de> Deserialize<'de> for CreateTaskResult {
```

## A108

**Question**

```text
What is the default behavior of the create_elicitation method for client handlers?
```

**Reference answer**

```text
The default implementation automatically declines all elicitation requests.
```

**Gold evidence**

`rmcp/crates/rmcp/src/handler/client.rs`

```text
The default implementation automatically declines all elicitation requests.
```

**Answer**

```text
The default behavior of the `create_elicitation` method is to automatically decline all elicitation requests [S3].
```

**Cited passages**

[S3] `rmcp/crates/rmcp/src/handler/client.rs`

````text
/// * `request` - The elicitation request with message and schema
        /// * `context` - The request context
        ///
        /// # Returns
        /// The user's response including action (accept/decline/cancel) and optional data
        ///
        /// # Default Behavior
        /// The default implementation automatically declines all elicitation requests.
        /// Real clients should override this to provide user interaction.
        ///
        /// # Example
        /// ```rust,no_run
        /// use rmcp::{
        ///     ClientHandler,
        ///     model::{
        ///         ElicitRequestParams, ElicitResult, ElicitationAction, ElicitationSchema,
        ///         ErrorData as McpError,
        ///     },
        ///     service::{RequestContext, RoleClient},
        /// };
        ///
        /// # struct MyClient;
        /// #
        /// # async fn get_user_input(
        /// #     _message: String,
        /// #     _schema: ElicitationSchema,
        /// # ) -> Result<serde_json::Value, McpError> {
        /// #     std::future::pending().await
        /// # }
        /// #
/// # async fn open_url_in_browser(_url: String) -> Result<(), McpError> {
        /// #     Ok(())
        /// # }
        /// #
        /// impl ClientHandler for MyClient {
        ///     async fn create_elicitation(
        ///         &self,
        ///         request: ElicitRequestParams,
        ///         _context: RequestContext<RoleClient>,
        ///     ) -> Result<ElicitResult, McpError> {
        ///         match request {
        ///             ElicitRequestParams::FormElicitationParams {
        ///                 message,
        ///                 requested_schema,
        ///                 ..
        ///             } => {
        ///                 let input = get_user_input(message, requested_schema).await?;
        ///                 Ok(ElicitResult::new(ElicitationAction::Accept).with_content(input))
        ///             }
        ///             ElicitRequestParams::UrlElicitationParams { url, .. } => {
        ///                 open_url_in_browser(url).await?;
        ///                 Ok(ElicitResult::new(ElicitationAction::Accept))
        ///             }
        ///             _ => Ok(ElicitResult::new(ElicitationAction::Decline)),
        ///         }
        ///     }
        /// }
        /// ```
        fn create_elicitation(
&self,
            request: ElicitRequestParams,
            context: RequestContext<RoleClient>,
        ) -> impl Future<Output = Result<ElicitResult, McpError>> + MaybeSendFuture + '_ {
            // Default implementation declines all requests - real clients should override this
            let _ = (request, context);
            std::future::ready(Ok(ElicitResult {
                action: ElicitationAction::Decline,
                content: None,
                meta: None,
            }))
        }

        fn on_custom_request(
            &self,
            request: CustomRequest,
            context: RequestContext<RoleClient>,
        ) -> impl Future<Output = Result<CustomResult, McpError>> + MaybeSendFuture + '_ {
            let CustomRequest { method, .. } = request;
            let _ = context;
            std::future::ready(Err(McpError::new(
                ErrorCode::METHOD_NOT_FOUND,
                method,
                None,
            )))
        }

        fn on_cancelled(
            &self,
            params: CancelledNotificationParam,
            context: NotificationContext<RoleClient>,
        ) -> impl Future<Output = ()> + MaybeSendFuture + '_ {
            std::future::ready(())
        }
        fn on_progress(
            &self,
            params: ProgressNotificationParam,
            context: NotificationContext<RoleClient>,
        ) -> impl Future<Output = ()> + MaybeSendFuture + '_ {
````

## A109

**Question**

```text
How are custom error types implemented using the From trait when using the ? operator?
```

**Reference**: no reference.

**Answer**

```text
You can define a custom error type and implement the `From` trait to construct an instance of that custom error type from another error type like `io::Error`. When the `?` operator is used, it calls the `from` function to automatically convert the received error types into the custom error type defined in the function's return type without needing extra code in the function [S1].
```

**Cited passages**

[S1] `rust-book/src/ch09-02-recoverable-errors-with-result.md`

```text
`Err` will be returned from the whole function as if we
had used the `return` keyword so that the error value gets propagated to the
calling code.

There is a difference between what the `match` expression from Listing 9-6 does
and what the `?` operator does: Error values that have the `?` operator called
on them go through the `from` function, defined in the `From` trait in the
standard library, which is used to convert values from one type into another.
When the `?` operator calls the `from` function, the error type received is
converted into the error type defined in the return type of the current
function. This is useful when a function returns one error type to represent
all the ways a function might fail, even if parts might fail for many different
reasons.

For example, we could change the `read_username_from_file` function in Listing
9-7 to return a custom error type named `OurError` that we define. If we also
define `impl From<io::Error> for OurError` to construct an instance of
`OurError` from an `io::Error`, then the `?` operator calls in the body of
`read_username_from_file` will call `from` and convert the error types without
needing to add any more code to the function.

In the context of Listing 9-7, the `?` at the end of the `File::open` call will
return the value inside an `Ok` to the variable `username_file`. If an error
occurs, the `?` operator will return early out of the whole function and give
any `Err` value to the calling code. The same thing applies to the `?` at the
end of the `read_to_string` call.
```

## A110

**Question**

```text
Under what circumstances is it unnecessary to restore the stack pointer and non-output registers to their initial values?
```

**Reference answer**

```text
This requirement only applies when exiting the assembly code, so code that does not fall through or jump to label blocks does not need to preserve these registers.
```

**Gold evidence**

`rust-reference/src/inline-assembly.md`

```text
The requirement of restoring the stack pointer and non-output registers to their original value only applies when exiting the assembly code.
```

`rust-reference/src/inline-assembly.md`

```text
This means that assembly code that does not fall through and does not jump to any `label` blocks, even if not marked `noreturn`, doesn't need to preserve these registers.
```

**Answer**

```text
The requirement of restoring the stack pointer and non-output registers to their original value does not apply when exiting the assembly code is omitted if the assembly code does not fall through and does not jump to any `label` blocks [S1]. This holds true even if the code is not marked `noreturn` [S1].
```

**Cited passages**

[S1] `rust-reference/src/inline-assembly.md`

```text
learn.microsoft.com/en-us/windows/arm/arm64ec-abi#authoring-arm64ec-in-assembly) are mandatory when calling functions.

r[asm.rules.only-on-exit]
- The requirement of restoring the stack pointer and non-output registers to their original value only applies when exiting the assembly code.
  - This means that assembly code that does not fall through and does not jump to any `label` blocks, even if not marked `noreturn`, doesn't need to preserve these registers.
  - When returning to the assembly code of a different `asm!` block than you entered (e.g. for context switching), these registers must contain the value they had upon entering the `asm!` block that you are *exiting*.
    - You cannot exit the assembly code of an `asm!` block that has not been entered. Neither can you exit the assembly code of an `asm!` block whose assembly code has already been exited (without first entering it again).
    - You are responsible for switching any target-specific state (e.g. thread-local storage, stack bounds).
    - You cannot jump from an address in one `asm!` block to an address in another, even within the same function or block, without treating their contexts as potentially different and requiring context switching. You cannot assume that any particular value in those contexts (e.g. current stack pointer or temporary values below the stack pointer) will remain unchanged between the two `asm!` blocks.
    - The set of memory locations that you may access is the intersection of those allowed by the `asm!` blocks you entered and exited.

r[asm.rules.not-successive]
- You cannot assume that two `asm!` blocks adjacent in source code, even without any other code between them, will end up in successive addresses in the binary without any other instructions between them.

r[asm.rules.not-exactly-once]
- You cannot assume that an `asm!` block will appear exactly once in the output binary. The compiler is allowed to instantiate multiple copies of the `asm!` block, for example when the function containing it is inlined in multiple places.
```

## A111

**Question**

```text
What is NumberOrString used for?
```

**Reference answer**

```text
A flexible identifier type that can be either a number or a string. This is commonly used for request IDs and other identifiers in JSON-RPC where the specification allows both numeric and string values.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
A flexible identifier type that can be either a number or a string.
```

**Answer**

```text
`NumberOrString` is used as a type alias for request identifiers in JSON-RPC communication [S7].
```

**Cited passages**

[S7] `rmcp/crates/rmcp/src/model.rs`

```text
fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        use serde_json::{Map, json};

        let mut number_schema = Map::new();
        number_schema.insert("type".to_string(), json!("number"));

        let mut string_schema = Map::new();
        string_schema.insert("type".to_string(), json!("string"));

        let mut schema_map = Map::new();
        schema_map.insert("oneOf".to_string(), json!([number_schema, string_schema]));

        schemars::Schema::from(schema_map)
    }
}

/// Type alias for request identifiers used in JSON-RPC communication.
pub type RequestId = NumberOrString;

/// A token used to track the progress of long-running operations.
///
/// Progress tokens allow clients and servers to associate progress notifications
/// with specific requests, enabling real-time updates on operation status.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Hash, Eq)]
#[serde(transparent)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
```

## A112

**Question**

```text
What type is used for the uri_template field in the ResourceTemplate struct?
```

**Reference answer**

```text
The uri_template field in the ResourceTemplate struct is of type String (representing an RFC 6570 URI template).
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/resource.rs`

```text
pub uri_template: String,
```

**Answer**

```text
The `uri_template` field in the `ResourceTemplate` struct is of type `String` [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model/resource.rs`

```text
pub fn with_annotations(mut self, annotations: Annotations) -> Self {
        self.annotations = Some(annotations);
        self
    }
}

/// A template description for resources available on the server (spec `ResourceTemplate`).
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
pub struct ResourceTemplate {
    /// An RFC 6570 URI template for constructing resource URIs.
    pub uri_template: String,
    /// The programmatic name of the resource template.
    pub name: String,
    /// Optional human-readable display title.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Optional description of what this template is for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The MIME type for resources matching this template, if uniform.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
    /// Optional set of icons the client may display for this template.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icons: Option<Vec<Icon>>,
    /// Optional protocol-level metadata for this resource template.
    #[serde(rename = "_meta", skip_serializing_if = "Option::is_none")]
    pub meta: Option<MetaObject>,
    /// Optional annotations describing how the client should use this template.
    #[serde(skip_serializing_if = "Option::is_none")]
pub annotations: Option<Annotations>,
}
impl ResourceTemplate {
```

## A113

**Question**

```text
What is the default HTTP timeout duration defined for OAuth operations, and which client-side notification handler uses a Future returning type that involves MaybeSendFuture?
```

**Reference answer**

```text
The default HTTP timeout for OAuth operations is 30 seconds (defined by DEFAULT_HTTP_TIMEOUT as Duration::from_secs(30)), and client notification handler methods like on_cancelled return an impl Future output that includes + MaybeSendFuture.
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/auth.rs`

```text
const DEFAULT_HTTP_TIMEOUT: Duration = Duration::from_secs(30);
```

`rmcp/crates/rmcp/src/handler/client.rs`

```text
) -> impl Future<Output = ()> + MaybeSendFuture + '_ {
```

**Answer**

```text
The default HTTP timeout duration defined for OAuth operations is 30 seconds [S2]. The client-side notification handler uses a Future returning type that involves `MaybeSendFuture` [S3][S6].
```

**Cited passages**

[S2] `rmcp/crates/rmcp/src/transport/auth.rs`

```text
mod metadata_resolver;

const DEFAULT_HTTP_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_OAUTH_HTTP_RESPONSE_BODY_BYTES: usize = 1024 * 1024;
const MAX_OAUTH_REDIRECTS: usize = 10;
const CLOUD_METADATA_HOSTS: &[&str] = &[
    "metadata",
    "metadata.google.internal",
    "metadata.azure.internal",
];

/// Redirect handling requested for an outbound OAuth HTTP operation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
```

[S3] `rmcp/crates/rmcp/src/handler/client.rs`

```text
context: NotificationContext<RoleClient>,
        ) -> impl Future<Output = ()> + MaybeSendFuture + '_ {
            std::future::ready(())
        }

        fn on_task_status(
            &self,
            params: TaskStatusNotificationParams,
            context: NotificationContext<RoleClient>,
        ) -> impl Future<Output = ()> + MaybeSendFuture + '_ {
            std::future::ready(())
        }
        fn on_custom_notification(
            &self,
            notification: CustomNotification,
            context: NotificationContext<RoleClient>,
        ) -> impl Future<Output = ()> + MaybeSendFuture + '_ {
            let _ = (notification, context);
            std::future::ready(())
        }

        fn get_info(&self) -> ClientConfig {
            ClientConfig::default()
        }
    };
}

#[allow(unused_variables)]
#[cfg(not(feature = "local"))]
```

[S6] `rmcp/crates/rmcp/src/handler/client.rs`

```text
) -> impl Future<Output = Result<CustomResult, McpError>> + MaybeSendFuture + '_ {
                (**self).on_custom_request(request, context)
            }

            fn on_cancelled(
                &self,
                params: CancelledNotificationParam,
                context: NotificationContext<RoleClient>,
            ) -> impl Future<Output = ()> + MaybeSendFuture + '_ {
                (**self).on_cancelled(params, context)
            }

            fn on_progress(
                &self,
                params: ProgressNotificationParam,
                context: NotificationContext<RoleClient>,
            ) -> impl Future<Output = ()> + MaybeSendFuture + '_ {
                (**self).on_progress(params, context)
            }

            fn on_logging_message(
                &self,
                params: LoggingMessageNotificationParam,
                context: NotificationContext<RoleClient>,
            ) -> impl Future<Output = ()> + MaybeSendFuture + '_ {
                (**self).on_logging_message(params, context)
            }

            fn on_resource_updated(
                &self,
                params: ResourceUpdatedNotificationParam,
                context: NotificationContext<RoleClient>,
            ) -> impl Future<Output = ()> + MaybeSendFuture + '_ {
                (**self).on_resource_updated(params, context)
            }

            fn on_resource_list_changed(
                &self,
                context: NotificationContext<RoleClient>,
            ) -> impl Future<Output = ()> + MaybeSendFuture + '_ {
```

## A114

**Question**

```text
What kinds of entities are contained in the Value Namespace in Rust?
```

**Reference answer**

```text
Function declarations, Constant item declarations, Static item declarations, Struct constructors, Enum variant constructors, Self constructors, Generic const parameters, Associated const declarations, Associated function declarations, Local bindings (let, if let, while let, for, match arms, function parameters, closure parameters), and Captured closure variables.
```

**Gold evidence**

`rust-reference/src/names/namespaces.md`

```text
Function declarations
```

`rust-reference/src/names/namespaces.md`

```text
Constant item declarations
```

`rust-reference/src/names/namespaces.md`

```text
Static item declarations
```

`rust-reference/src/names/namespaces.md`

```text
Struct constructors
```

`rust-reference/src/names/namespaces.md`

```text
Enum variant constructors
```

`rust-reference/src/names/namespaces.md`

```text
ruct constructors
```

`rust-reference/src/names/namespaces.md`

```text
Generic const parameters
```

`rust-reference/src/names/namespaces.md`

```text
Associated const declarations
```

`rust-reference/src/names/namespaces.md`

```text
Associated function declarations
```

**Answer**

```text
The Value Namespace contains function declarations, constant item declarations, static item declarations, struct constructors, enum variant constructors, and `Self` constructors [S1]. It also contains generic const parameters, associated const declarations, and associated function declarations [S1]. Additionally, it contains local bindings (`let`, `if let`, `while let`, `for`, `match` arms, function parameters, and closure parameters) as well as captured closure variables [S1].
```

**Cited passages**

[S1] `rust-reference/src/names/namespaces.md`

```text
r[names.namespaces]
# Namespaces

r[names.namespaces.intro]
A *namespace* is a logical grouping of declared [names]. Names are segregated into separate namespaces based on the kind of entity the name refers to. Namespaces allow the occurrence of a name in one namespace to not conflict with the same name in another namespace.

There are several different namespaces that each contain different kinds of entities. The use of a name will look for the declaration of that name in different namespaces, based on the context, as described in the [name resolution] chapter.

r[names.namespaces.kinds]
The following is a list of namespaces, with their corresponding entities:

* Type Namespace
    * [Module declarations]
    * [External crate declarations]
    * [External crate prelude] items
    * [Struct], [union], [enum], enum variant declarations
    * [Trait item declarations]
    * [Type aliases]
    * [Associated type declarations]
    * Built-in types: [boolean], [numeric], [`char`], and [`str`]
    * [Generic type parameters]
    * [`Self` type]
    * [Tool attribute modules]
* Value Namespace
    * [Function declarations]
    * [Constant item declarations]
    * [Static item declarations]
    * [Struct constructors]
    * [Enum variant constructors]
    * [`Self` constructors]
    * [Generic const parameters]
    * [Associated const declarations]
    * [Associated function declarations]
    * Local bindings --- [`let`], [`if let`], [`while let`], [`for`], [`match`] arms, [function parameters], [closure parameters]
    * Captured [closure] variables
* Macro Namespace
    * [`macro_rules` declarations]
```

## A115

**Question**

```text
What must an event store do when it persists an SSE event?
```

**Reference answer**

```text
Persist an event and return the opaque ID clients should receive.  The store assigns a globally unique ID and must retain its association with `stream_id` so a later replay only returns events from that stream.
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/streamable_http_server/session/store.rs`

```text
/// Persist an event and return the opaque ID clients should receive.
    ///
    /// The store assigns a globally unique ID and must retain its association
    /// with `stream_id` so a later replay only returns events from that stream.
    async fn store_event(
```

**Answer**

```text
When persisting an SSE event, implementations typically use a database or distributed log shared by all server instances [S1]. Event IDs must be globally unique across all streams, and events must be committed before `EventStore::store_event` returns so the returned ID is safe to send to a client [S1]. The store must assign a globally unique ID and retain its association with `stream_id` so a later replay only returns events from that stream [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/transport/streamable_http_server/session/store.rs`

```text
use std::pin::Pin;

use futures::Stream;

use crate::{
    model::InitializeRequestParams, transport::common::server_side_http::ServerSseMessage,
};

/// An opaque identifier for a persisted SSE event.
pub type EventId = String;

/// An opaque identifier for an SSE stream.
pub type StreamId = String;

/// A stream of persisted SSE events in delivery order.
pub type EventStream = Pin<Box<dyn Stream<Item = ServerSseMessage> + Send + Sync + 'static>>;

/// Type alias for boxed event store errors.
pub type EventStoreError = Box<dyn std::error::Error + Send + Sync + 'static>;

/// Persistent storage for resumable Streamable HTTP events.
///
/// Implementations typically use a database or distributed log shared by all
/// server instances. Event IDs must be globally unique across all streams, and
/// events must be committed before [`EventStore::store_event`] returns so the
/// returned ID is safe to send to a client.
#[async_trait::async_trait]
pub trait EventStore: Send + Sync + 'static {
    /// Persist an event and return the opaque ID clients should receive.
///
    /// The store assigns a globally unique ID and must retain its association
    /// with `stream_id` so a later replay only returns events from that stream.
    async fn store_event(
        &self,
        stream_id: &str,
        event: &ServerSseMessage,
    ) -> Result<EventId, EventStoreError>;

    /// Return events strictly after `last_event_id` in delivery order.
    ///
    /// Implementations must locate the stream from the globally unique event
    /// ID and yield only later events from that stream, with their originally
    /// assigned event IDs.
    ///
    /// A finite stream enables reconnect-and-poll behavior. Implementations
    /// backed by a distributed log may keep the stream open to deliver new
    /// events as they are appended by any server instance.
```

## A116

**Question**

```text
What actions can a user take in response to an elicitation request?
```

**Reference answer**

```text
When a server requests user input through elicitation, the user can accept, decline, or cancel.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
When a server requests user input through elicitation, the user can:
```

`rmcp/crates/rmcp/src/model.rs`

```text
- Accept: Provide the requested information and continue
```

`rmcp/crates/rmcp/src/model.rs`

```text
- Decline: Refuse to provide the information but continue the operation
```

`rmcp/crates/rmcp/src/model.rs`

```text
- Cancel: Stop the entire operation
```

**Answer**

```text
In response to an elicitation request, a user can Accept (provide the requested information and continue), Decline (refuse to provide the information but continue the operation), or Cancel (stop the entire operation) [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model.rs`

```text
const_string!(ElicitationResponseNotificationMethod = "notifications/elicitation/response");

/// Represents the possible actions a user can take in response to an elicitation request.
///
/// When a server requests user input through elicitation, the user can:
/// - Accept: Provide the requested information and continue
/// - Decline: Refuse to provide the information but continue the operation
/// - Cancel: Stop the entire operation
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
pub enum ElicitationAction {
    /// User accepts the request and provides the requested information
    Accept,
    /// User declines to provide the information but allows the operation to continue
    Decline,
    /// User cancels the entire operation
    Cancel,
}

/// Wire representation for tagged elicitation parameters and legacy forms without `mode`.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(tag = "mode")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
```

## A117

**Question**

```text
Which specific Rust crate implementation of the MCP library is used in the server examples, and what feature flag enables the reqwest-based streamable HTTP client transport in the rmcp crate?
```

**Reference answer**

```text
The server examples use `rmcp` as the Rust implementation of the MCP server library, and the reqwest-based HTTP client transport is enabled using the `transport-streamable-http-client-reqwest` feature flag in Cargo.toml.
```

**Gold evidence**

`rmcp/examples/servers/README.md`

```text
mcp`: Rust implementation of the MCP server library
```

`rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
rmcp = { version = "0.5", features = ["transport-streamable-http-client-reqwest"] }
```

**Answer**

```text
The server examples use `rmcp` as the Rust implementation of the MCP server library [S6]. The feature flag that enables the reqwest-based streamable HTTP client transport is `transport-streamable-http-client-reqwest` [S2][S4].
```

**Cited passages**

[S2] `rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

````text
///     StreamableHttpClientTransportConfig::with_uri("http://localhost:8000/mcp")
/// );
/// ```
///
/// # Feature Flags
///
/// - `transport-streamable-http-client`: Base feature providing the generic transport infrastructure
/// - `transport-streamable-http-client-reqwest`: Includes reqwest HTTP client support with convenience methods
pub type StreamableHttpClientTransport<C> = WorkerTransport<StreamableHttpClientWorker<C>>;

impl<C: StreamableHttpClient> StreamableHttpClientTransport<C> {
    /// Creates a new transport with a custom HTTP client implementation.
    ///
    /// This method allows you to use any HTTP client that implements the [`StreamableHttpClient`] trait.
    /// Use this when you want to use a custom HTTP client or when the reqwest feature is not enabled.
    ///
    /// # Arguments
    ///
    /// * `client` - Your HTTP client implementation
    /// * `config` - Transport configuration including the server URI
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// use rmcp::transport::streamable_http_client::{
    ///     StreamableHttpClient,
````

[S4] `rmcp/crates/rmcp/src/transport/common/reqwest/streamable_http_client.rs`

````text
impl StreamableHttpClientTransport<reqwest::Client> {
    /// Creates a new transport using reqwest with the specified URI.
    ///
    /// This is a convenience method that creates a transport using the default
    /// reqwest client. This method is only available when the
    /// `transport-streamable-http-client-reqwest` feature is enabled.
    ///
    /// # Arguments
    ///
    /// * `uri` - The server URI to connect to
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// use rmcp::transport::StreamableHttpClientTransport;
    ///
    /// // Enable the reqwest feature in Cargo.toml:
    /// // rmcp = { version = "0.5", features = ["transport-streamable-http-client-reqwest"] }
    ///
    /// let transport = StreamableHttpClientTransport::from_uri("http://localhost:8000/mcp");
    /// ```
    ///
    /// # Redirects
    ///
    /// The default client follows same-origin 307 and 308 redirects, up to 10
````

[S6] `rmcp/examples/servers/README.md`

```text
MCP Inspector

Many of these servers can be tested using the MCP Inspector tool:
See [inspector](https://github.com/modelcontextprotocol/inspector)

## Dependencies

These examples use the following main dependencies:

- `rmcp`: Rust implementation of the MCP server library
- `tokio`: Asynchronous runtime
- `serde` and `serde_json`: For JSON serialization and deserialization
- `tracing` and `tracing-subscriber`: For logging
- `anyhow`: Error handling
- `axum`: Web framework for HTTP-based transports
- `tokio-util`: Utilities for async programming
- `schemars`: JSON Schema generation (used in elicitation examples)

## Common Module

The `common/` directory contains shared code used across examples:

- `counter.rs`: Counter tool implementation with MCP server traits
- `calculator.rs`: Calculator tool examples
- `generic_service.rs`: Generic service implementations

This modular approach allows for code reuse and demonstrates how to structure larger MCP server applications.
```

## A118

**Question**

```text
What criteria must a string meet to be considered a valid sha256 digest?
```

**Reference answer**

```text
A valid sha256 digest begins with the prefix "sha256:" followed by exactly 64 lowercase hexadecimal characters (using digits 0 through 9 and letters a through f).
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/skill.rs`

```text
/// Whether `digest` is `sha256:` followed by 64 lowercase hex characters.
pub fn is_sha256_digest(digest: &str) -> bool {
    digest.strip_prefix("sha256:").is_some_and(|hex| {
        hex.len() == 64 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    })
}
```

**Answer**

```text
A digest is considered a valid sha256 digest if it consists of "sha256:" followed by 64 lowercase hex characters [S2].
```

**Cited passages**

[S2] `rmcp/crates/rmcp/src/model/skill.rs`

```text
/// Whether `digest` is `sha256:` followed by 64 lowercase hex characters.
pub fn is_sha256_digest(digest: &str) -> bool {
    digest.strip_prefix("sha256:").is_some_and(|hex| {
        hex.len() == 64 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    })
}

/// Check every skill of a listing, including that no URI appears twice.
```

## A119

**Question**

```text
What happens if the program flow continues beyond the end of the assembly instructions in a naked function?
```

**Reference answer**

```text
The behavior becomes undefined.
```

**Gold evidence**

`rust-reference/src/inline-assembly.md`

```text
Behavior is undefined if execution falls through past the end of the assembly code.
```

**Answer**

```text
Behavior is undefined if execution falls through past the end of the assembly code in a naked function [S1].
```

**Cited passages**

[S1] `rust-reference/src/inline-assembly.md`

````text
general rule, the flags covered by `preserves_flags` are those which are *not* preserved when performing a function call.

r[asm.naked-rules]
## Rules for naked inline assembly

r[asm.naked-rules.intro]
To avoid undefined behavior, these rules must be followed when using function-scope inline assembly in naked functions (`naked_asm!`):

r[asm.naked-rules.reg-not-input]
- Any registers not used for function inputs according to the calling convention and function signature will contain an undefined value on entry to the `naked_asm!` block.
  - An "undefined value" in the context of inline assembly means that the register can (non-deterministically) have any one of the possible values allowed by the architecture. Notably it is not the same as an LLVM `undef` which can have a different value every time you read it (since such a concept does not exist in assembly code).

r[asm.naked-rules.callee-saved-registers]
- All callee-saved registers must have the same value upon return as they had on entry.

r[asm.naked-rules.caller-saved-registers]
- Caller-saved registers may be used freely.

r[asm.naked-rules.noreturn]
- Behavior is undefined if execution falls through past the end of the assembly code.
  - Every path through the assembly code is expected to terminate with a return instruction or to diverge.

r[asm.naked-rules.mem-same-as-ffi]
- The set of memory locations that assembly code is allowed to read and write are the same as those allowed for an FFI function.

r[asm.naked-rules.black-box]
- The compiler cannot assume that the instructions in the `naked_asm!` block are the ones that will actually be executed.
  - This effectively means that the compiler must treat the `naked_asm!` as a black box and only take the interface specification into account, not the instructions themselves.
  - Runtime code patching is allowed, via target-specific mechanisms.

r[asm.naked-rules.unwind]
- Unwinding out of a `naked_asm!` block is allowed.
  - For correct behavior, the appropriate assembler directives that emit unwinding metadata must be used.

```rust
# #[cfg(target_arch = "x86_64")] {
#[unsafe(naked)]
extern "sysv64-unwind" fn unwinding_naked() {
    core::arch::naked_asm!(
        // "CFI" here stands for "call frame information".
        ".cfi_startproc",
        // The CFA (canonical frame address) is the value of `rsp`
        // before the `call`, i.e. before the return address, `rip`,
        // was pushed to `rsp`, so it's eight bytes higher in memory
        // than `rsp` upon function entry (after `rip` has been
        // pushed).
        //
        // This is the default, so we don't have to write it.
        //".cfi_def_cfa rsp, 8",
        //
        // The traditional thing to do is to preserve the base
        // pointer, so we'll do that.
        "push rbp",
        // Since we've now extended the stack downward by 8 bytes in
````

## A120

**Question**

```text
What does the CallToolRequestParams struct represent?
```

**Reference answer**

```text
Parameters for calling a tool provided by an MCP server.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
/// Parameters for calling a tool provided by an MCP server.
```

**Answer**

```text
The `CallToolRequestParams` struct represents parameters for a request to call a specific tool [S1][S3].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model.rs`

```text
pub struct CallToolRequestParams {
    /// Protocol-level metadata for this request (SEP-1319)
    #[serde(rename = "_meta", default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<RequestMetaObject>,
    /// The name of the tool to call
    pub name: Cow<'static, str>,
    /// Arguments to pass to the tool (must match the tool's input schema)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arguments: Option<JsonObject>,
    /// Client responses to server-initiated input requests from a previous
    /// [`InputRequiredResult`]. Present only when retrying after an incomplete result.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_responses: Option<InputResponses>,
    /// Opaque request state echoed back from a previous [`InputRequiredResult`].
    /// Clients MUST return this value exactly as received.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_state: Option<String>,
}
impl CallToolRequestParams {
    /// Creates a new `CallToolRequestParams` with the given tool name.
pub fn new(name: impl Into<Cow<'static, str>>) -> Self {
        Self {
            meta: None,
            name: name.into(),
            arguments: None,
            input_responses: None,
            request_state: None,
        }
    }

    /// Sets the arguments for this tool call.
```

[S3] `rmcp/crates/rmcp/src/model.rs`

```text
fn meta_mut(&mut self) -> &mut Option<RequestMetaObject> {
        &mut self.meta
    }
}

/// Request to call a specific tool
pub type CallToolRequest = Request<CallToolRequestMethod, CallToolRequestParams>;

/// Result of sampling/createMessage (SEP-1577).
/// The result of a sampling/createMessage request containing the generated response.
///
/// This structure contains the generated message along with metadata about
/// how the generation was performed and why it stopped.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
#[deprecated(
    since = "2.0.0",
    note = "Sampling is deprecated by SEP-2577 and will be removed in a future release. See https://github.com/modelcontextprotocol/modelcontextprotocol/pull/2577"
)]
```

## A121

**Question**

```text
What is the exact execution order of destructors when multiple variables go out of scope simultaneously in a match arm?
```

**Reference**: no reference.

**Answer**

```text
Pattern-matching guards' bindings and temporaries are dropped in reverse order, dropping each guard condition operand's bindings before its temporaries [S1]. Lastly, variables bound by the arm's pattern are dropped [S1].
```

**Cited passages**

[S1] `rust-reference/src/destructors.md`

````text
When multiple scopes are left at once, such as when returning from a function, variables are dropped from the inside outwards.

r[destructors.scope.params]
### Scopes of function parameters

All function parameters are in the scope of the entire function body, so are dropped last when evaluating the function. Each actual function parameter is dropped after any bindings introduced in that parameter's pattern.

```rust
# struct PrintOnDrop(&'static str);
# impl Drop for PrintOnDrop {
#     fn drop(&mut self) {
#         println!("drop({})", self.0);
#     }
# }
// Drops `y`, then the second parameter, then `x`, then the first parameter
fn patterns_in_parameters(
    (x, _): (PrintOnDrop, PrintOnDrop),
    (_, y): (PrintOnDrop, PrintOnDrop),
) {}

// drop order is 3 2 0 1
patterns_in_parameters(
    (PrintOnDrop("0"), PrintOnDrop("1")),
    (PrintOnDrop("2"), PrintOnDrop("3")),
);
```

r[destructors.scope.bindings]
### Scopes of local variables

r[destructors.scope.bindings.let]
Local variables declared in a `let` statement are associated to the scope of the block that contains the `let` statement.

```rust
# struct PrintOnDrop(&'static str);
# impl Drop for PrintOnDrop {
#     fn drop(&mut self) {
#         println!("drop({})", self.0);
#     }
# }
let declared_first = PrintOnDrop("Dropped last in outer scope");
{
    let declared_in_block = PrintOnDrop("Dropped in inner scope");
}
let declared_last = PrintOnDrop("Dropped first in outer scope");
```

r[destructors.scope.bindings.match-arm]
Local variables declared in a `match` expression or pattern-matching `match` guard are associated to the arm scope of the `match` arm that they are declared in.

```rust
# #![allow(irrefutable_let_patterns)]
# struct PrintOnDrop(&'static str);
# impl Drop for PrintOnDrop {
#     fn drop(&mut self) {
#         println!("drop({})", self.0);
#     }
# }
match PrintOnDrop("Dropped last in the first arm's scope") {
    // When guard evaluation succeeds, control-flow stays in the arm and
    // values may be moved from the scrutinee into the arm's bindings,
    // causing them to be dropped in the arm's scope.
    x if let y = PrintOnDrop("Dropped second in the first arm's scope")
        && let z = PrintOnDrop("Dropped first in the first arm's scope") =>
    {
        let declared_in_block = PrintOnDrop("Dropped in inner scope");
        // Pattern-matching guards' bindings and temporaries are dropped in
        // reverse order, dropping each guard condition operand's bindings
        // before its temporaries. Lastly, variables bound by the arm's
        // pattern are dropped.
    }
    _ => unreachable!(),
}

match PrintOnDrop("Dropped in the enclosing temporary scope") {
    // When guard evaluation fails, control-flow leaves the arm scope,
    // causing bindings and temporaries from earlier pattern-matching
    // guard condition operands to be dropped. This occurs before evaluating
    // the next arm's guard or body.
    _ if let y = PrintOnDrop("Dropped in the first arm's scope")
        && false => unreachable!(),
    // When a guard is executed multiple times due to self-overlapping
    // or-patterns, control-flow leaves the arm scope when the guard fails
    // and re-enters the arm scope before executing the guard again.
    _ | _ if let y = PrintOnDrop("Dropped in the second arm's scope twice")
        && false => unreachable!(),
    _ => {},
}
```

r[destructors.scope.bindings.patterns]
Variables in patterns are dropped in reverse order of declaration within the pattern.

```rust
# struct PrintOnDrop(&'static str);
# impl Drop for PrintOnDrop {
#     fn drop(&mut self) {
#         println!("drop({})", self.0);
#     }
# }
let (declared_first, declared_last) = (
    PrintOnDrop("Dropped last"),
    PrintOnDrop("Dropped first"),
);
```

r[destructors.scope.bindings.or-patterns]
For the purpose of drop order, [or-patterns] declare bindings in the order given by the first subpattern.
````

## A122

**Question**

```text
Which method constructs a new CompleteRequestParams instance using only the necessary parameters?
```

**Reference answer**

```text
Create a new CompleteRequestParams with required fields.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
/// Create a new CompleteRequestParams with required fields.
```

**Answer**

```text
The method `new` constructs a new `CompleteRequestParams` instance with required fields using the parameters `r#ref: Reference` and `argument: ArgumentInfo` [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model.rs`

```text
pub struct CompleteRequestParams {
    /// Protocol-level metadata for this request (SEP-1319)
    #[serde(rename = "_meta", default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<RequestMetaObject>,
    pub r#ref: Reference,
    pub argument: ArgumentInfo,
    /// Optional context containing previously resolved argument values
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<CompletionContext>,
}
impl CompleteRequestParams {
    /// Create a new CompleteRequestParams with required fields.
pub fn new(r#ref: Reference, argument: ArgumentInfo) -> Self {
        Self {
            meta: None,
            r#ref,
            argument,
            context: None,
        }
    }

    /// Set the completion context
pub fn with_context(mut self, context: CompletionContext) -> Self {
        self.context = Some(context);
        self
    }
}
```

## A123

**Question**

```text
How are the precise memory layout of a struct and the data structures created by the Rust compiler for async code handled?
```

**Reference answer**

```text
The precise memory layout of a struct is not specified unless a particular layout is specified using the repr attribute, while data structures for async code (such as state machines) are automatically created and managed by the Rust compiler.
```

**Gold evidence**

`rust-reference/src/items/structs.md`

```text
The precise memory layout of a struct is not specified.
```

`rust-book/src/ch17-01-futures-and-syntax.md`

```text
Fortunately, the Rust compiler creates and
manages the state machine data structures for async code automatically.
```

**Answer**

```text
The precise memory layout of a struct is not specified by default, but a particular layout can be specified using the `repr` attribute [S3][S4]. The Rust compiler automatically creates and manages the state machine data structures for async code [S1].
```

**Cited passages**

[S1] `rust-book/src/ch17-01-futures-and-syntax.md`

````text
rustdoc_include ../listings/ch17-async-await/no-listing-state-machine/src/lib.rs:enum}}
```

Writing the code to transition between each state by hand would be tedious and
error-prone, however, especially when you need to add more functionality and
more states to the code later. Fortunately, the Rust compiler creates and
manages the state machine data structures for async code automatically. The
normal borrowing and ownership rules around data structures all still apply,
and happily, the compiler also handles checking those for us and provides
useful error messages. We’ll work through a few of those later in the chapter.

Ultimately, something has to execute this state machine, and that something is
a runtime. (This is why you may come across mentions of _executors_ when
looking into runtimes: an executor is the part of a runtime responsible for
executing the async code.)
````

[S3] `rust-reference/src/types/struct.md`

```text
r[type.struct]
# Struct types

r[type.struct.intro]
A `struct` *type* is a heterogeneous product of other types, called the *fields* of the type.[^structtype]

r[type.struct.constructor]
New instances of a `struct` can be constructed with a [struct expression].

r[type.struct.layout]
The memory layout of a `struct` is undefined by default to allow for compiler optimizations like field reordering, but it can be fixed with the [`repr` attribute]. In either case, fields may be given in any order in a corresponding struct *expression*; the resulting `struct` value will always have the same memory layout.

r[type.struct.field-visibility]
The fields of a `struct` may be qualified by [visibility modifiers], to allow access to data in a struct outside a module.

r[type.struct.tuple]
A _tuple struct_ type is just like a struct type, except that the fields are anonymous.
```

[S4] `rust-reference/src/items/structs.md`

````text
fields, defined by leaving off the list of fields entirely. Such a struct implicitly defines a [constant] of its type with the same name. For example:

```rust
struct Cookie;
let c = [Cookie, Cookie {}, Cookie, Cookie {}];
```

is equivalent to

```rust
struct Cookie {}
const Cookie: Cookie = Cookie {};
let c = [Cookie, Cookie {}, Cookie, Cookie {}];
```

r[items.struct.layout]
The precise memory layout of a struct is not specified. One can specify a particular layout using the [`repr` attribute].

[`repr` attribute]: ../type-layout.md#representations
[constant]: constant-items.md
[struct type]: ../types/struct.md
[tuple type]: ../types/tuple.md
[type namespace]: ../names/namespaces.md
[value namespace]: ../names/namespaces.md
````

## A124

**Question**

```text
What is the consequence of using the same explicit register for two input or output operands in inline assembly?
```

**Reference answer**

```text
It is a compile-time error to use the same explicit register for two input operands or two output operands.
```

**Gold evidence**

`rust-reference/src/inline-assembly.md`

```text
It is a compile-time error to use the same explicit register for two input operands or two output operands.
```

**Answer**

```text
It is a compile-time error to use the same explicit register for two input operands or two output operands [S1].
```

**Cited passages**

[S1] `rust-reference/src/inline-assembly.md`

````text
, however
core::arch::global_asm!("/* {} {} */", const 0, sym foo);
```

r[asm.register-operands]
## Register operands

r[asm.register-operands.register-or-class]
Input and output operands can be specified either as an explicit register or as a register class from which the register allocator can select a register. Explicit registers are specified as string literals (e.g. `"eax"`) while register classes are specified as identifiers (e.g. `reg`).

```rust
# #[cfg(target_arch = "x86_64")] {
let mut y: i64;
// We can name both `reg`, or an explicit register like `eax` to get an
// integer register
unsafe { core::arch::asm!("mov eax, {:e}", in(reg) 5, lateout("eax") y); }
assert_eq!(y, 5);
# }
```

r[asm.register-operands.equivalence-to-base-register]
Note that explicit registers treat register aliases (e.g. `r14` vs `lr` on ARM) and smaller views of a register (e.g. `eax` vs `rax`) as equivalent to the base register.

r[asm.register-operands.error-two-operands]
It is a compile-time error to use the same explicit register for two input operands or two output operands.

```rust,compile_fail
# #[cfg(target_arch = "x86_64")] {
// We can't name eax twice
unsafe { core::arch::asm!("", in("eax") 5, in("eax") 4); }
// ERROR: register `eax` conflicts with register `eax`
# }
# #[cfg(not(target_arch = "x86_64"))] core::compile_error!("Test not supported on this arch");
```
```rust,compile_fail
# #[cfg(target_arch = "x86_64")] {
// ... even using different aliases
unsafe { core::arch::asm!("", in("ax") 5, in("rax") 4); }
// ERROR: register `rax` conflicts with register `ax`
# }
# #[cfg(not(target_arch = "x86_64"))] core::compile_error!("Test not supported on this arch");
```
````

## A125

**Question**

```text
How is the cleanup task's execution verified after discarding the child process in the test?
```

**Reference answer**

```text
After dropping the child process, the test waits slightly longer than the maximum drop wait duration and then checks using the ps command if the process has stopped running.
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/child_process.rs`

```text
// Wait a moment to allow the cleanup task to run
```

`rmcp/crates/rmcp/src/transport/child_process.rs`

```text
tokio::time::sleep(std::time::Duration::from_secs(MAX_WAIT_ON_DROP_SECS + 1)).await;
```

**Answer**

```text
After dropping the child process, the test waits a moment to allow the cleanup task to run [S2][S3][S5]. It then checks if the process is still running by executing a `Command` with `ps` and the process ID [S2][S3][S5]. Finally, it asserts that the process status is not successful, which indicates the process is no longer running [S2][S3][S5].
```

**Cited passages**

[S2] `rmcp/crates/rmcp/src/transport/child_process.rs`

```text
async fn test_tokio_child_process_drop() {
        let r = TokioChildProcess::new(Command::new("sleep").configure(|cmd| {
            cmd.arg("30");
        }));
        assert!(r.is_ok());
        let child_process = r.unwrap();
        let id = child_process.id();
        assert!(id.is_some());
        let id = id.unwrap();
        // Drop the child process
        drop(child_process);
        // Wait a moment to allow the cleanup task to run
        tokio::time::sleep(std::time::Duration::from_secs(MAX_WAIT_ON_DROP_SECS + 1)).await;
        // Check if the process is still running
        let status = Command::new("ps")
            .arg("-p")
            .arg(id.to_string())
            .status()
            .await;
        match status {
            Ok(status) => {
                assert!(
                    !status.success(),
                    "Process with PID {} is still running",
                    id
                );
            }
            Err(e) => {
                panic!("Failed to check process status: {}", e);
            }
        }
    }

    #[cfg(unix)]
```

[S3] `rmcp/crates/rmcp/src/transport/child_process.rs`

```text
!status.success(),
            "Process with PID {} survived a cancelled graceful_shutdown",
            id
        );
    }

    #[tokio::test]
async fn test_tokio_child_process_graceful_shutdown() {
        let r = TokioChildProcess::new(Command::new("sleep").configure(|cmd| {
            cmd.arg("30");
        }));
        assert!(r.is_ok());
        let mut child_process = r.unwrap();
        let id = child_process.id();
        assert!(id.is_some());
        let id = id.unwrap();
        child_process.graceful_shutdown().await.unwrap();
        // Wait a moment to allow the cleanup task to run
        tokio::time::sleep(std::time::Duration::from_secs(MAX_WAIT_ON_DROP_SECS + 1)).await;
        // Check if the process is still running
        let status = Command::new("ps")
            .arg("-p")
            .arg(id.to_string())
            .status()
            .await;
        match status {
            Ok(status) => {
                assert!(
                    !status.success(),
                    "Process with PID {} is still running",
                    id
                );
            }
            Err(e) => {
                panic!("Failed to check process status: {}", e);
            }
        }
    }
}
```

[S5] `rmcp/crates/rmcp/src/transport/child_process.rs`

```text
async fn test_tokio_child_process_cancelled_graceful_shutdown_still_cleans_up() {
        // A server that ignores both stdin EOF and SIGTERM.
        let mut child_process = TokioChildProcess::new(Command::new("sh").configure(|cmd| {
            cmd.arg("-c")
                .arg("trap '' TERM; while :; do sleep 0.1; done");
        }))
        .unwrap();
        let id = child_process.id().unwrap();

        // Cancel the shutdown during the second wait, after SIGTERM and before the kill.
        let shutdown = tokio::time::timeout(
            std::time::Duration::from_secs(MAX_WAIT_ON_DROP_SECS + 1),
            child_process.graceful_shutdown(),
        )
        .await;
        assert!(
            shutdown.is_err(),
            "shutdown should still be waiting when the timeout fires"
        );

        // Dropping the transport must still clean the child up.
        drop(child_process);
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        let status = Command::new("ps")
            .arg("-p")
            .arg(id.to_string())
            .status()
            .await
            .unwrap();
        assert!(
```

## A126

**Question**

```text
What does enable_route return?
```

**Reference answer**

```text
Re-enable a previously disabled tool. Returns `true` if the name was in the disabled set.
```

**Gold evidence**

`rmcp/crates/rmcp/src/handler/server/router/tool.rs`

```text
/// Re-enable a previously disabled tool. Returns `true` if the name
    /// was in the disabled set.
    pub fn enable_route(&mut self, name: &str) -> bool {
```

**Answer**

```text
The `enable_route` function returns `true` if the name was in the disabled set [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/handler/server/router/tool.rs`

```text
pub fn disable_route(&mut self, name: impl Into<Cow<'static, str>>) -> bool {
        let name = name.into();
        let was_visible = self.map.contains_key(&name) && !self.disabled.contains(&name);
        if was_visible {
            self.notify_if_visible(&name);
        }
        self.disabled.insert(name)
    }

    /// Re-enable a previously disabled tool. Returns `true` if the name
    /// was in the disabled set.
pub fn enable_route(&mut self, name: &str) -> bool {
        let removed = self.disabled.remove(name);
        if removed {
            self.notify_if_visible(name);
        }
        removed
    }

    /// Returns `true` if the tool exists in the router **and** is currently
    /// disabled. Returns `false` if the tool does not exist or if the name
    /// was pre-disabled without a matching route.
pub fn is_disabled(&self, name: &str) -> bool {
        self.map.contains_key(name) && self.disabled.contains(name)
    }

    /// Builder-style variant of [`disable_route`](Self::disable_route).
    ///
    /// The name is recorded even if no matching route has been added yet,
    /// so it can be called before [`with_route`](Self::with_route) in a
    /// builder chain.
```

## A127

**Question**

```text
How is the LAST set defined for a macro pattern that is a singleton complex NT repeating zero or more times?
```

**Reference answer**

```text
if ε ∈ LAST(`tt ...`) then LAST(M) = LAST(`tt ...`) ∪ sep_set
```

**Gold evidence**

`rust-reference/src/macro-ambiguity.md`

```text
if ε ∈ LAST(`tt ...`) then LAST(M) = LAST(`tt ...`) ∪ sep_set
```

**Answer**

```text
If $M$ is the singleton complex NT repeating zero or more times (`M = $( tt ... ) *` or `M = $( tt ... ) SEP *`), let `sep_set` = `{ SEP }` if `SEP` is present, and otherwise `sep_set` = `{}` [S1]. If $\varepsilon \in \text{LAST}(\text{tt ...})$, then $\text{LAST}(M) = \text{LAST}(\text{tt ...}) \cup \text{sep\_set}$ [S1]. Otherwise, the sequence `tt ...` must be non-empty, and $\text{LAST}(M) = \text{LAST}(\text{tt ...}) \cup \{\varepsilon\}$ [S1].
```

**Cited passages**

[S1] `rust-reference/src/macro-ambiguity.md`

```text
thus FIRST(M) = { `OPEN` }.)

    (Note: this critically relies on the property that no simple NT matches the empty fragment.)

r[macro.ambiguity.sets.def.first.complex]
  * Otherwise, M is a token-tree sequence starting with a complex NT: `M = $( tt ... ) OP α`, or `M = $( tt ... ) SEP OP α`, (where `α` is the (potentially empty) sequence of token trees for the rest of the matcher).

      * Let SEP\_SET(M) = { SEP } if SEP is present and ε ∈ FIRST(`tt ...`); otherwise SEP\_SET(M) = {}.

  * Let ALPHA\_SET(M) = FIRST(`α`) if OP = `*` or `?` and ALPHA\_SET(M) = {} if OP = `+`.
  * FIRST(M) = (FIRST(`tt ...`) \\ {ε}) ∪ SEP\_SET(M) ∪ ALPHA\_SET(M).

The definition for complex NTs deserves some justification. SEP\_SET(M) defines the possibility that the separator could be a valid first token for M, which happens when there is a separator defined and the repeated fragment could be empty. ALPHA\_SET(M) defines the possibility that the complex NT could be empty, meaning that M's valid first tokens are those of the following token-tree sequences `α`. This occurs when either `*` or `?` is used, in which case there could be zero repetitions. In theory, this could also occur if `+` was used with a potentially-empty repeating fragment, but this is forbidden by the third invariant.

From there, clearly FIRST(M) can include any token from SEP\_SET(M) or ALPHA\_SET(M), and if the complex NT match is nonempty, then any token starting FIRST(`tt ...`) could work too. The last piece to consider is ε. SEP\_SET(M) and FIRST(`tt ...`) \ {ε} cannot contain ε, but ALPHA\_SET(M) could. Hence, this definition allows M to accept ε if and only if ε ∈ ALPHA\_SET(M) does. This is correct because for M to accept ε in the complex NT case, both the complex NT and α must accept it. If OP = `+`, meaning that the complex NT cannot be empty, then by definition ε ∉ ALPHA\_SET(M). Otherwise, the complex NT can accept zero repetitions, and then ALPHA\_SET(M) = FOLLOW(`α`). So this definition is correct with respect to \varepsilon as well.

r[macro.ambiguity.sets.def.last]
#### LAST

r[macro.ambiguity.sets.def.last.intro]
LAST(M), defined by case analysis on M itself (a sequence of token-trees):

r[macro.ambiguity.sets.def.last.empty]
  * if M is the empty sequence, then LAST(M) = { ε }

r[macro.ambiguity.sets.def.last.token]
  * if M is a singleton token t, then LAST(M) = { t }

r[macro.ambiguity.sets.def.last.rep-star]
  * if M is the singleton complex NT repeating zero or more times, `M = $( tt ... ) *`, or `M = $( tt ... ) SEP *`

      * Let sep_set = { SEP } if SEP present; otherwise sep_set = {}.

      * if ε ∈ LAST(`tt ...`) then LAST(M) = LAST(`tt ...`) ∪ sep_set

      * otherwise, the sequence `tt ...` must be non-empty; LAST(M) = LAST(`tt ...`) ∪ {ε}.

r[macro.ambiguity.sets.def.last.rep-plus]
  * if M is the singleton complex NT repeating one or more times, `M = $( tt ... ) +`, or `M = $( tt ... ) SEP +`

      * Let sep_set = { SEP } if SEP present; otherwise sep_set = {}.

      * if ε ∈ LAST(`tt ...`) then LAST(M) = LAST(`tt ...`) ∪ sep_set

      * otherwise, the sequence `tt ...` must be non-empty; LAST(M) = LAST(`tt ...`)

r[macro.ambiguity.sets.def.last.rep-question]
  * if M is the singleton complex NT repeating zero or one time, `M = $( tt ...) ?`, then LAST(M) = LAST(`tt ...`) ∪ {ε}.

r[macro.ambiguity.sets.def.last.delim]
  * if M is a delimited token-tree sequence `OPEN tt ... CLOSE`, then LAST(M) = { `CLOSE` }.

r[macro.ambiguity.sets.def.last.sequence]
  * if M is a non-empty sequence of token-trees `tt uu ...`,

      * If ε ∈ LAST(`uu ...`), then LAST(M) = LAST(`tt`) ∪ (LAST(`uu ...`) \ { ε }).

      * Otherwise, the sequence `uu ...` must be non-empty; then LAST(M) = LAST(`uu ...`).
```

## A128

**Question**

```text
What specific optimizations are allowed or disallowed by the Rust compiler?
```

**Reference**: no reference.

**Answer**

```text
The reference does not specify what optimizations are allowed or disallowed by Rust compilers like `rustc` [S1].
```

**Cited passages**

[S1] `rust-reference/src/introduction.md`

```text
works.

This book also only serves as a reference to what is available in stable Rust.
For unstable features being worked on, see the [Unstable Book].

Rust compilers, including `rustc`, will perform optimizations.
The reference does not specify what optimizations are allowed or disallowed.
Instead, think of the compiled program as a black box.
You can only probe by running it, feeding it input and observing its output.
Everything that happens that way must conform to what the reference says.
```

## A129

**Question**

```text
How often is a new nightly version of Rust produced?
```

**Reference answer**

```text
Each night, a new nightly version of Rust is produced.
```

**Gold evidence**

`rust-book/src/appendix-07-nightly-rust.md`

```text
Each night, a new nightly version of Rust is produced.
```

**Answer**

```text
A new nightly version of Rust is produced each night [S1].
```

**Cited passages**

[S1] `rust-book/src/appendix-07-nightly-rust.md`

````text
## Appendix G - How Rust is Made and “Nightly Rust”

This appendix is about how Rust is made and how that affects you as a Rust
developer.

### Stability Without Stagnation

As a language, Rust cares a _lot_ about the stability of your code. We want
Rust to be a rock-solid foundation you can build on, and if things were
constantly changing, that would be impossible. At the same time, if we can’t
experiment with new features, we may not find out important flaws until after
their release, when we can no longer change things.

Our solution to this problem is what we call “stability without stagnation”,
and our guiding principle is this: you should never have to fear upgrading to a
new version of stable Rust. Each upgrade should be painless, but should also
bring you new features, fewer bugs, and faster compile times.

### Choo, Choo! Release Channels and Riding the Trains

Rust development operates on a _train schedule_. That is, all development is
done in the main branch of the Rust repository. Releases follow a software
release train model, which has been used by Cisco IOS and other software
projects. There are three _release channels_ for Rust:

- Nightly
- Beta
- Stable

Most Rust developers primarily use the stable channel, but those who want to
try out experimental new features may use nightly or beta.

Here’s an example of how the development and release process works: let’s
assume that the Rust team is working on the release of Rust 1.5. That release
happened in December of 2015, but it will provide us with realistic version
numbers. A new feature is added to Rust: a new commit lands on the main
branch. Each night, a new nightly version of Rust is produced. Every day is a
release day, and these releases are created by our release infrastructure
automatically. So as time passes, our releases look like this, once a night:

```text
nightly: * - - * - - *
```

Every six weeks, it’s time to prepare a new release! The `beta` branch of the
Rust repository branches off from the main branch used by nightly. Now,
there are two releases:

```text
nightly: * - - * - - *
                     |
beta:                *
```

Most Rust users do not use beta releases actively, but test against beta in
their CI system to help Rust discover possible regressions. In the meantime,
there’s still a nightly release every night:

```text
nightly: * - - * - - * - - * - - *
                     |
beta:                *
```

Let’s say a regression is found. Good thing we had some time to test the beta
release before the regression snuck into a stable release! The fix is applied
to the main branch, so that nightly is fixed, and then the fix is backported to
the `beta` branch, and a new release of beta is produced:

```text
nightly: * - - * - - * - - * - - * - - *
                     |
beta:                * - - - - - - - - *
```

Six weeks after the first beta was created, it’s time for a stable release! The
`stable` branch is produced from the `beta` branch:

```text
nightly: * - - * - - * - - * - - * - - * - * - *
                     |
beta:                * - - - - - - - - *
                                       |
stable:                                *
```

Hooray! Rust 1.5 is done! However, we’ve forgotten one thing: because the six
weeks have gone by, we also need a new beta of the _next_ version of Rust, 1.6.
So after `stable` branches off of `beta`, the next version of `beta` branches
off of `nightly` again:

```text
nightly: * - - * - - * - - * - - * - - * - * - *
                     |                         |
beta:                * - - - - - - - - *       *
                                       |
stable:                                *
```

This is called the “train model” because every six weeks, a release “leaves the
station”, but still has to take a journey through the beta channel before it
arrives as a stable release.

Rust releases every six weeks, like clockwork. If you know the date of one Rust
release, you can know the date of the next one: it’s six weeks later. A nice
aspect of having releases scheduled every six weeks is that the next train is
coming soon. If a feature happens to miss a particular release, there’s no need
to worry: another one is happening in a short time! This helps reduce pressure
to sneak possibly unpolished features in close to the release deadline.
````

## A130

**Question**

```text
Under what condition will the `object` function panic in debug mode?
```

**Reference answer**

```text
This will panic when the value is not a object in debug mode.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
This will panic when the value is not a object in debug mode.
```

**Answer**

```text
The `object` function will panic in debug mode when the value is not an object [S2].
```

**Cited passages**

[S2] `rmcp/crates/rmcp/src/model.rs`

```text
mod tool;
pub use annotated::*;
pub use capabilities::*;
pub use content::*;
pub use elicitation_schema::*;
pub use extension::*;
pub use meta::*;
pub use mrtr::*;
pub use prompt::*;
#[cfg(feature = "request-state")]
pub use request_state::*;
pub use resource::*;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
pub use skill::*;
pub use task::*;
pub use tool::*;

/// A JSON object type alias for convenient handling of JSON data.
///
/// You can use [`crate::object!`] or [`crate::model::object`] to create a json object quickly.
/// This is commonly used for storing arbitrary JSON data in MCP messages.
pub type JsonObject<F = Value> = serde_json::Map<String, F>;

/// unwrap the JsonObject under [`serde_json::Value`]
///
/// # Panic
/// This will panic when the value is not a object in debug mode.
pub fn object(value: serde_json::Value) -> JsonObject {
    debug_assert!(value.is_object());
    match value {
        serde_json::Value::Object(map) => map,
        _ => JsonObject::default(),
    }
}

/// Use this macro just like [`serde_json::json!`]
#[macro_export]
```

## A131

**Question**

```text
Under what circumstances is it unnecessary to restore the stack pointer and non-output registers to their initial values?
```

**Reference answer**

```text
This requirement only applies when exiting the assembly code, so code that does not fall through or jump to label blocks does not need to preserve these registers.
```

**Gold evidence**

`rust-reference/src/inline-assembly.md`

```text
The requirement of restoring the stack pointer and non-output registers to their original value only applies when exiting the assembly code.
```

`rust-reference/src/inline-assembly.md`

```text
This means that assembly code that does not fall through and does not jump to any `label` blocks, even if not marked `noreturn`, doesn't need to preserve these registers.
```

**Answer**

```text
The requirement of restoring the stack pointer and non-output registers to their original values only applies when exiting the assembly code [S1]. Therefore, assembly code that does not fall through and does not jump to any `label` blocks does not need to preserve these registers, even if it is not marked `noreturn` [S1].
```

**Cited passages**

[S1] `rust-reference/src/inline-assembly.md`

```text
learn.microsoft.com/en-us/windows/arm/arm64ec-abi#authoring-arm64ec-in-assembly) are mandatory when calling functions.

r[asm.rules.only-on-exit]
- The requirement of restoring the stack pointer and non-output registers to their original value only applies when exiting the assembly code.
  - This means that assembly code that does not fall through and does not jump to any `label` blocks, even if not marked `noreturn`, doesn't need to preserve these registers.
  - When returning to the assembly code of a different `asm!` block than you entered (e.g. for context switching), these registers must contain the value they had upon entering the `asm!` block that you are *exiting*.
    - You cannot exit the assembly code of an `asm!` block that has not been entered. Neither can you exit the assembly code of an `asm!` block whose assembly code has already been exited (without first entering it again).
    - You are responsible for switching any target-specific state (e.g. thread-local storage, stack bounds).
    - You cannot jump from an address in one `asm!` block to an address in another, even within the same function or block, without treating their contexts as potentially different and requiring context switching. You cannot assume that any particular value in those contexts (e.g. current stack pointer or temporary values below the stack pointer) will remain unchanged between the two `asm!` blocks.
    - The set of memory locations that you may access is the intersection of those allowed by the `asm!` blocks you entered and exited.

r[asm.rules.not-successive]
- You cannot assume that two `asm!` blocks adjacent in source code, even without any other code between them, will end up in successive addresses in the binary without any other instructions between them.

r[asm.rules.not-exactly-once]
- You cannot assume that an `asm!` block will appear exactly once in the output binary. The compiler is allowed to instantiate multiple copies of the `asm!` block, for example when the function containing it is inlined in multiple places.
```

## A132

**Question**

```text
What is the key semantic difference between using a generic type parameter and `impl Trait` in a function's return position?
```

**Reference answer**

```text
With `impl Trait`, unlike with a generic type parameter, the function chooses the return type, and the caller cannot choose the return type.
```

**Gold evidence**

`rust-reference/src/types/impl-trait.md`

```text
With `impl Trait`, unlike with a generic type parameter, the function chooses the return type, and the caller cannot choose the return type.
```

**Answer**

```text
With `impl Trait` in return position, the function chooses the return type and the caller cannot choose it, whereas with a generic type parameter, the caller is allowed to determine the return type [S1].
```

**Cited passages**

[S1] `rust-reference/src/types/impl-trait.md`

````text
>` bound may not be used in the signature of items that use argument-position `impl Trait`, as those items have anonymous type parameters in scope.

r[type.impl-trait.generic-capture.precise.constraint-in-trait]
Any `use<..>` bound that is present in an associated function in a trait definition must include all generic parameters of the trait, including the implicit `Self` generic type parameter of the trait.

## Differences between generics and `impl Trait` in return position

In argument position, `impl Trait` is very similar in semantics to a generic type parameter. However, there are significant differences between the two in return position. With `impl Trait`, unlike with a generic type parameter, the function chooses the return type, and the caller cannot choose the return type.

The function:

```rust
# trait Trait {}
fn foo<T: Trait>() -> T {
    // ...
# panic!()
}
```

allows the caller to determine the return type, `T`, and the function returns that type.

The function:

```rust
# trait Trait {}
# impl Trait for () {}
fn foo() -> impl Trait {
    // ...
}
```

doesn't allow the caller to determine the return type. Instead, the function chooses the return type, but only promises that it will implement `Trait`.

r[type.impl-trait.constraint]
## Limitations

`impl Trait` can only appear as a parameter or return type of a non-`extern` function. It cannot be the type of a `let` binding, field type, or appear inside a type alias.

[`use<..>` bound]: ../trait-bounds.md#use-bounds
[closures]: closure.md
[trait object]: trait-object.md
````

## A133

**Question**

```text
What is the default maximum error response size for StreamableHttpResponseLimits?
```

**Reference answer**

```text
The default maximum error response size for StreamableHttpResponseLimits is 64 KiB (64 * 1024 bytes).
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
max_error_response_size: 64 * 1024
```

**Answer**

```text
The default maximum error response size for StreamableHttpResponseLimits is 64 KiB [S2].
```

**Cited passages**

[S2] `rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
fn default() -> Self {
        Self {
            max_sse_event_size: DEFAULT_MAX_SSE_EVENT_SIZE,
            max_json_response_size: 16 * 1024 * 1024,
            max_error_response_size: 64 * 1024,
        }
    }
}

/// HTTP backend used by [`StreamableHttpClientTransport`].
///
/// The built-in reqwest and Unix socket clients enforce [`StreamableHttpResponseLimits`]
/// (defaulting to 16 MiB per complete JSON response, 64 KiB per HTTP diagnostic
/// prefix, and 16 MiB per SSE event). Limits count bytes before parsing (after
/// decompression, when enabled in reqwest). Oversized
/// JSON bodies are rejected rather than truncated and parsed (reqwest JSON 5xx
/// failures retain HTTP status metadata), while non-JSON error bodies retain at
/// most the diagnostic prefix so legacy discovery fallback still succeeds.
/// These are size limits, not timeouts for servers that stop sending data.
///
/// Custom implementations that parse SSE responses must override
/// [`Self::post_message_with_max_sse_event_size`] and
/// [`Self::get_stream_with_max_sse_event_size`] to enforce the transport's
/// configured event-size limit.
/// Implementations that buffer JSON or HTTP error responses must also override
/// [`Self::post_message_with_response_limits`] to enforce the body-size limits.
///
/// For legacy http, the transport keeps an open response stream alive until
/// its cancellation send finishes or is dropped. This lets a custom client
/// handle the cancellation using state owned by that stream.
pub trait StreamableHttpClient: Clone + Send + 'static {
    type Error: std::error::Error + Send + Sync + 'static;
```

## A134

**Question**

```text
What method can be used to create a new `ReadResourceRequestParams` with a specified URI?
```

**Reference answer**

```text
Create a new ReadResourceRequestParams with the given URI.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
/// Create a new ReadResourceRequestParams with the given URI.
```

**Answer**

```text
The `ReadResourceRequestParams::new` method can be used to create a new `ReadResourceRequestParams` with a given URI [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model.rs`

```text
paginated_result!(ListResourceTemplatesResult {
    resource_templates: Vec<ResourceTemplate>
});

const_string!(ReadResourceRequestMethod = "resources/read");
/// Parameters for reading a specific resource
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
pub struct ReadResourceRequestParams {
    /// Protocol-level metadata for this request (SEP-1319)
    #[serde(rename = "_meta", default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<RequestMetaObject>,
    /// The URI of the resource to read
    pub uri: String,
    /// Client responses to server-initiated input requests from a previous
    /// [`InputRequiredResult`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_responses: Option<InputResponses>,
    /// Opaque request state echoed back from a previous [`InputRequiredResult`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_state: Option<String>,
}
impl ReadResourceRequestParams {
    /// Create a new ReadResourceRequestParams with the given URI.
pub fn new(uri: impl Into<String>) -> Self {
        Self {
            meta: None,
            uri: uri.into(),
            input_responses: None,
            request_state: None,
        }
    }

    /// Set the metadata for this request.
```

## A135

**Question**

```text
What is the Rust constant name used for the subscription ID metadata key, and what test function verifies that explicit zero weights exclude the media range?
```

**Reference answer**

```text
The constant name used for the subscription ID metadata key is SUBSCRIPTION_ID_META_KEY, and the test function that verifies explicit zero weights exclude the media range is explicit_zero_weights_exclude_the_media_range.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
const SUBSCRIPTION_ID_META_KEY: &str = "io.modelcontextprotocol/subscriptionId";
```

`rmcp/crates/rmcp/src/transport/streamable_http_server/tower.rs`

```text
fn explicit_zero_weights_exclude_the_media_range() {
```

**Answer**

```text
The Rust constant name used for the subscription ID metadata key is `SUBSCRIPTION_ID_META_KEY` (and `META_KEY_SUBSCRIPTION_ID` for notification metadata) [S6][S8]. The test function that verifies explicit zero weights exclude the media range is `explicit_zero_weights_exclude_the_media_range` [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/transport/streamable_http_server/tower.rs`

```text
fn explicit_zero_weights_exclude_the_media_range() {
        assert!(!quality_is_acceptable("0"));
        assert!(!quality_is_acceptable("0."));
        assert!(!quality_is_acceptable("0.0"));
        assert!(!quality_is_acceptable("0.000"));
    }

    #[test]
fn zero_fraction_digits_may_be_omitted_or_partial() {
        assert!(quality_is_acceptable("0.5"));
        assert!(quality_is_acceptable("0.001"));
    }

    #[test]
```

[S6] `rmcp/crates/rmcp/src/model/meta.rs`

```text
impl NotificationMetaObject {
    const META_KEY_SUBSCRIPTION_ID: &str = "io.modelcontextprotocol/subscriptionId";

    /// Create an empty notification metadata map.
```

[S8] `rmcp/crates/rmcp/src/model.rs`

```text
fn meta_mut(&mut self) -> &mut Option<RequestMetaObject> {
        &mut self.meta
    }
}

/// Request that opens a long-lived notification subscription.
pub type SubscriptionsListenRequest =
    Request<SubscriptionsListenRequestMethod, SubscriptionsListenRequestParams>;

const SUBSCRIPTION_ID_META_KEY: &str = "io.modelcontextprotocol/subscriptionId";

/// Metadata on the final result of a `subscriptions/listen` request.
#[derive(Debug, Serialize, Clone, PartialEq)]
#[serde(transparent)]
#[non_exhaustive]
```

## A136

**Question**

```text
If I remove a disabled tool route and add it again later, is it still disabled?
```

**Reference answer**

```text
Remove a tool route from the router.  The disabled state is **preserved**: if the name was in the disabled set, it stays there so that a future [`add_route`](Self::add_route) or [`merge`](Self::merge) with the same name will inherit the disabled state. To also
```

**Gold evidence**

`rmcp/crates/rmcp/src/handler/server/router/tool.rs`

```text
/// Remove a tool route from the router.
    ///
    /// The disabled state is **preserved**: if the name was in the disabled
    /// set, it stays there so that a future [`add_route`](Self::add_route)
    /// or [`merge`](Self::merge) with the same name will inherit the
    /// disabled state. To also clear the disabled marker, call
    /// [`enable_route`](Self::enable_route) afterwards.
    pub fn remove_route(&mut self, name: &str) {
```

**Answer**

```text
Yes, the disabled state is preserved when a tool route is removed, so if you add it again later it stays disabled [S2].
```

**Cited passages**

[S2] `rmcp/crates/rmcp/src/handler/server/router/tool.rs`

```text
pub fn add_route(&mut self, item: ToolRoute<S>) {
        let new_name = &item.attr.name;
        validate_and_warn_tool_name(new_name);
        self.map.insert(new_name.clone(), item);
    }
pub fn merge(&mut self, other: ToolRouter<S>) {
        self.disabled.extend(other.disabled);
        for item in other.map.into_values() {
            self.add_route(item);
        }
    }

    /// Remove a tool route from the router.
    ///
    /// The disabled state is **preserved**: if the name was in the disabled
    /// set, it stays there so that a future [`add_route`](Self::add_route)
    /// or [`merge`](Self::merge) with the same name will inherit the
    /// disabled state. To also clear the disabled marker, call
    /// [`enable_route`](Self::enable_route) afterwards.
pub fn remove_route(&mut self, name: &str) {
        self.map.remove(name);
    }

    /// Returns `true` if the tool is registered **and** not currently
    /// disabled.
pub fn has_route(&self, name: &str) -> bool {
        self.map.contains_key(name) && !self.disabled.contains(name)
    }

    /// Disable a tool by name. Hidden from `list_all`, `get`, rejected by
    /// `call`. Re-enable with [`enable_route`](Self::enable_route).
    ///
    /// Returns `true` if the name was newly added to the disabled set.
    /// The name is recorded even if no matching route exists yet, so routes
    /// added later will inherit the disabled state.
```

## A137

**Question**

```text
What does the OAuth metadata address resolver filter on?
```

**Reference answer**

```text
Filters resolved addresses by the class of the base URL's host.
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/auth/metadata_resolver.rs`

```text
/// Filters resolved addresses by the class of the base URL's host.
#[derive(Clone)]
pub(super) struct MetadataAddressResolver {
```

**Answer**

```text
The OAuth metadata address resolver filters the base URL's own host so that it cannot be rebound to an internal address [S4]. It also checks resolved addresses to ensure they are allowed based on the address classes of the base URL (`base_classes`), rejecting any address that is not allowed [S2][S4]. Link-local (including cloud instance metadata), unspecified, broadcast, multicast, and reserved addresses are never allowed [S4]. However, configured proxy hosts are not filtered [S4].
```

**Cited passages**

[S2] `rmcp/crates/rmcp/src/transport/auth/metadata_resolver.rs`

```text
impl Resolve for MetadataAddressResolver {
fn resolve(&self, name: Name) -> Resolving {
        let this = self.clone();
        Box::pin(async move {
            let host = normalize_host(name.as_str());
            let resolved: Vec<SocketAddr> = this.lookup.resolve(name).await?.collect();
            if this.unfiltered_hosts.contains(&host) {
                return Ok(Box::new(resolved.into_iter()) as Addrs);
            }

            let allowed: Vec<SocketAddr> = resolved
                .into_iter()
                .filter(|addr| Self::is_allowed(AddressClass::of(addr.ip()), &this.base_classes))
                .collect();
            if allowed.is_empty() {
                warn!("rejecting every resolved address of `{host}` for OAuth requests");
                return Err(format!(
                    "no address of `{host}` is allowed for OAuth requests from this resource"
                )
                .into());
            }
            Ok(Box::new(allowed.into_iter()) as Addrs)
        })
    }
}
```

[S4] `rmcp/crates/rmcp/src/transport/auth/metadata_resolver.rs`

```text
//! DNS resolution for OAuth HTTP requests that applies the metadata address
//! policy to the addresses the client actually connects to.
//!
//! Hosts named by discovered metadata may resolve to any public address. A
//! loopback or private address is allowed only when the base URL itself names
//! one: a loopback or private IP literal, or `localhost`. The base host's DNS
//! answers never widen the policy, since the resource may control them.
//! Link-local (including cloud instance metadata), unspecified, broadcast,
//! multicast and reserved addresses are never allowed. The base URL's own host
//! is filtered too, so it can't be rebound to an internal address. Configured
//! proxy hosts are not filtered.

use std::{
    net::{IpAddr, SocketAddr, ToSocketAddrs},
    sync::Arc,
};

use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use tracing::warn;
use url::{Host, Url};

use super::AuthorizationManager;
```

## A138

**Question**

```text
Under what condition will the `object` function panic in debug mode?
```

**Reference answer**

```text
This will panic when the value is not a object in debug mode.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
This will panic when the value is not a object in debug mode.
```

**Answer**

```text
The `object` function will panic in debug mode when the provided value is not an object [S2].
```

**Cited passages**

[S2] `rmcp/crates/rmcp/src/model.rs`

```text
mod tool;
pub use annotated::*;
pub use capabilities::*;
pub use content::*;
pub use elicitation_schema::*;
pub use extension::*;
pub use meta::*;
pub use mrtr::*;
pub use prompt::*;
#[cfg(feature = "request-state")]
pub use request_state::*;
pub use resource::*;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
pub use skill::*;
pub use task::*;
pub use tool::*;

/// A JSON object type alias for convenient handling of JSON data.
///
/// You can use [`crate::object!`] or [`crate::model::object`] to create a json object quickly.
/// This is commonly used for storing arbitrary JSON data in MCP messages.
pub type JsonObject<F = Value> = serde_json::Map<String, F>;

/// unwrap the JsonObject under [`serde_json::Value`]
///
/// # Panic
/// This will panic when the value is not a object in debug mode.
pub fn object(value: serde_json::Value) -> JsonObject {
    debug_assert!(value.is_object());
    match value {
        serde_json::Value::Object(map) => map,
        _ => JsonObject::default(),
    }
}

/// Use this macro just like [`serde_json::json!`]
#[macro_export]
```

## A139

**Question**

```text
Why does the default streamable HTTP client disable idle connection pooling?
```

**Reference answer**

```text
Build the default reqwest client for this transport.  Disables idle connection pooling to avoid ~40 ms stalls caused by TCP Delayed ACK on Linux when the previous response body was not fully consumed before the pool attempts to reuse the connection.  Redirects
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/common/reqwest/streamable_http_client.rs`

```text
/// Build the default reqwest client for this transport.
    ///
    /// Disables idle connection pooling to avoid ~40 ms stalls caused by
    /// TCP Delayed ACK on Linux when the previous response body was not
    /// fully consumed before the pool attempts to reuse the connection.
    ///
    /// Redirects follow [`same_origin_redirect_policy`].
    fn default_http_client() -> reqwest::Client {
```

**Answer**

```text
The default streamable HTTP client disables idle connection pooling to avoid approximately 40 ms stalls caused by TCP Delayed ACK on Linux when the previous response body was not fully consumed before the pool attempts to reuse the connection [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/transport/common/reqwest/streamable_http_client.rs`

```text
pub fn from_config(config: StreamableHttpClientTransportConfig) -> Self {
        StreamableHttpClientTransport::with_client(Self::default_http_client(), config)
    }

    /// Build the default reqwest client for this transport.
    ///
    /// Disables idle connection pooling to avoid ~40 ms stalls caused by
    /// TCP Delayed ACK on Linux when the previous response body was not
    /// fully consumed before the pool attempts to reuse the connection.
    ///
    /// Redirects follow [`same_origin_redirect_policy`].
fn default_http_client() -> reqwest::Client {
        reqwest::Client::builder()
            .pool_max_idle_per_host(0)
            .redirect(same_origin_redirect_policy())
            .build()
            .expect("failed to build default reqwest client")
    }
}

/// Maximum number of redirects the default client follows for one request.
const MAX_REDIRECTS: usize = 10;

/// Redirect policy for the default client.
///
/// Only same-origin 307 and 308 redirects are followed, up to
/// [`MAX_REDIRECTS`] hops. Those keep the method and body, so the JSON-RPC
/// message reaches the new location intact. A 301, 302 or 303 would turn a
/// POST into a bodyless GET and lose the message, and a cross-origin redirect
/// would replay the session id and caller-supplied custom headers to another
/// host, so both are returned to the caller as the redirect response instead.
/// A followed 308 does not update the stored URI, so each request still
/// starts at the configured one. Each followed hop is logged at `debug` level
/// so a caller can find the URI to configure instead.
```

## A140

**Question**

```text
How are elements removed or cleared from the `Extensions` map in rmcp?
```

**Reference**: no reference.

**Answer**

```text
To remove specific extensions from the map, you can use the `remove` method on `Extensions` [S2]. To clear all inserted extensions from the `Extensions` map, you can use the `clear` method [S2].
```

**Cited passages**

[S2] `rmcp/crates/rmcp/src/model/extension.rs`

````text
pub fn remove<T: Send + Sync + 'static>(&mut self) -> Option<T> {
        self.map
            .as_mut()
            .and_then(|map| map.remove(&TypeId::of::<T>()))
            .and_then(|boxed| boxed.into_any().downcast().ok().map(|boxed| *boxed))
    }

    /// Clear the `Extensions` of all inserted extensions.
    ///
    /// # Example
    ///
    /// ```
    /// # use rmcp::model::Extensions;
    /// let mut ext = Extensions::new();
    /// ext.insert(5i32);
    /// ext.clear();
    ///
    /// assert!(ext.get::<i32>().is_none());
    /// ```
    #[inline]
pub fn clear(&mut self) {
        if let Some(ref mut map) = self.map {
            map.clear();
        }
    }

    /// Check whether the extension set is empty or not.
    ///
    /// # Example
    ///
    /// ```
    /// # use rmcp::model::Extensions;
    /// let mut ext = Extensions::new();
    /// assert!(ext.is_empty());
    /// ext.insert(5i32);
    /// assert!(!ext.is_empty());
    /// ```
    #[inline]
````

## A141

**Question**

```text
Where should integration test files be placed in a Rust project directory?
```

**Reference answer**

```text
We create a _tests_ directory at the top level of our project directory, next to _src_.
```

**Gold evidence**

`rust-book/src/ch11-03-test-organization.md`

```text
We create a _tests_ directory at the top level of our project directory, next
to _src_.
```

**Answer**

```text
Integration test files should be placed in a _tests_ directory located at the top level of the project directory, next to _src_ [S1].
```

**Cited passages**

[S1] `rust-book/src/ch11-03-test-organization.md`

````text
can call `internal_adder`. If you
don’t think private functions should be tested, there’s nothing in Rust that
will compel you to do so.

### Integration Tests

In Rust, integration tests are entirely external to your library. They use your
library in the same way any other code would, which means they can only call
functions that are part of your library’s public API. Their purpose is to test
whether many parts of your library work together correctly. Units of code that
work correctly on their own could have problems when integrated, so test
coverage of the integrated code is important as well. To create integration
tests, you first need a _tests_ directory.

#### The _tests_ Directory

We create a _tests_ directory at the top level of our project directory, next
to _src_. Cargo knows to look for integration test files in this directory. We
can then make as many test files as we want, and Cargo will compile each of the
files as an individual crate.

Let’s create an integration test. With the code in Listing 11-12 still in the
_src/lib.rs_ file, make a _tests_ directory, and create a new file named
_tests/integration_test.rs_. Your directory structure should look like this:

```text
adder
├── Cargo.lock
├── Cargo.toml
├── src
│   └── lib.rs
└── tests
    └── integration_test.rs
```

Enter the code in Listing 11-13 into the _tests/integration_test.rs_ file.

<Listing number="11-13" file-name="tests/integration_test.rs" caption="An integration test of a function in the `adder` crate">

```rust,ignore
{{#rustdoc_include ../listings/ch11-writing-automated-tests/listing-11-13/tests/integration_test.rs}}
```

</Listing>

Each file in the _tests_ directory is a separate crate, so we need to bring our
library into each test crate’s scope. For that reason, we add `use
adder::add_two;` at the top of the code, which we didn’t need in the unit tests.

We don’t need to annotate any code in _tests/integration_test.rs_ with
`#[cfg(test)]`. Cargo treats the _tests_ directory specially and compiles files
in this directory only when we run `cargo test`. Run `cargo test` now:

```console
{{#include ../listings/ch11-writing-automated-tests/listing-11-13/output.txt}}
```

The three sections of output include the unit tests, the integration test, and
the doc tests. Note that if any test in a section fails, the following sections
will not be run. For example, if a unit test fails, there won’t be any output
for integration and doc tests, because those tests will only be run if all unit
tests are passing.

The first section for the unit tests is the same as we’ve been seeing: one line
for each unit test (one named `internal` that we added in Listing 11-12) and
then a summary line for the unit tests.

The integration tests section starts with the line `Running
tests/integration_test.rs`. Next, there is a line for each test function in
that integration test and a summary line for the results of the integration
test just before the `Doc-tests adder` section starts.

Each integration test file has its own section, so if we add more files in the
_tests_ directory, there will be more integration test sections.
````

## A142

**Question**

```text
How is the cleanup task's execution verified after discarding the child process in the test?
```

**Reference answer**

```text
After dropping the child process, the test waits slightly longer than the maximum drop wait duration and then checks using the ps command if the process has stopped running.
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/child_process.rs`

```text
// Wait a moment to allow the cleanup task to run
```

`rmcp/crates/rmcp/src/transport/child_process.rs`

```text
tokio::time::sleep(std::time::Duration::from_secs(MAX_WAIT_ON_DROP_SECS + 1)).await;
```

**Answer**

```text
After discarding the child process, the test waits a moment to allow the cleanup task to run [S2][S3][S5]. Then, it checks if the process is still running by using a `Command` for "ps" with the process ID ("-p" and the ID) and verifying via the command's status that the process is not successful or no longer running [S2][S3][S5].
```

**Cited passages**

[S2] `rmcp/crates/rmcp/src/transport/child_process.rs`

```text
async fn test_tokio_child_process_drop() {
        let r = TokioChildProcess::new(Command::new("sleep").configure(|cmd| {
            cmd.arg("30");
        }));
        assert!(r.is_ok());
        let child_process = r.unwrap();
        let id = child_process.id();
        assert!(id.is_some());
        let id = id.unwrap();
        // Drop the child process
        drop(child_process);
        // Wait a moment to allow the cleanup task to run
        tokio::time::sleep(std::time::Duration::from_secs(MAX_WAIT_ON_DROP_SECS + 1)).await;
        // Check if the process is still running
        let status = Command::new("ps")
            .arg("-p")
            .arg(id.to_string())
            .status()
            .await;
        match status {
            Ok(status) => {
                assert!(
                    !status.success(),
                    "Process with PID {} is still running",
                    id
                );
            }
            Err(e) => {
                panic!("Failed to check process status: {}", e);
            }
        }
    }

    #[cfg(unix)]
```

[S3] `rmcp/crates/rmcp/src/transport/child_process.rs`

```text
!status.success(),
            "Process with PID {} survived a cancelled graceful_shutdown",
            id
        );
    }

    #[tokio::test]
async fn test_tokio_child_process_graceful_shutdown() {
        let r = TokioChildProcess::new(Command::new("sleep").configure(|cmd| {
            cmd.arg("30");
        }));
        assert!(r.is_ok());
        let mut child_process = r.unwrap();
        let id = child_process.id();
        assert!(id.is_some());
        let id = id.unwrap();
        child_process.graceful_shutdown().await.unwrap();
        // Wait a moment to allow the cleanup task to run
        tokio::time::sleep(std::time::Duration::from_secs(MAX_WAIT_ON_DROP_SECS + 1)).await;
        // Check if the process is still running
        let status = Command::new("ps")
            .arg("-p")
            .arg(id.to_string())
            .status()
            .await;
        match status {
            Ok(status) => {
                assert!(
                    !status.success(),
                    "Process with PID {} is still running",
                    id
                );
            }
            Err(e) => {
                panic!("Failed to check process status: {}", e);
            }
        }
    }
}
```

[S5] `rmcp/crates/rmcp/src/transport/child_process.rs`

```text
async fn test_tokio_child_process_cancelled_graceful_shutdown_still_cleans_up() {
        // A server that ignores both stdin EOF and SIGTERM.
        let mut child_process = TokioChildProcess::new(Command::new("sh").configure(|cmd| {
            cmd.arg("-c")
                .arg("trap '' TERM; while :; do sleep 0.1; done");
        }))
        .unwrap();
        let id = child_process.id().unwrap();

        // Cancel the shutdown during the second wait, after SIGTERM and before the kill.
        let shutdown = tokio::time::timeout(
            std::time::Duration::from_secs(MAX_WAIT_ON_DROP_SECS + 1),
            child_process.graceful_shutdown(),
        )
        .await;
        assert!(
            shutdown.is_err(),
            "shutdown should still be waiting when the timeout fires"
        );

        // Dropping the transport must still clean the child up.
        drop(child_process);
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        let status = Command::new("ps")
            .arg("-p")
            .arg(id.to_string())
            .status()
            .await
            .unwrap();
        assert!(
```

## A143

**Question**

```text
In what order are the fields of a struct dropped when its destructor runs?
```

**Reference answer**

```text
The fields of a struct are dropped in declaration order.
```

**Gold evidence**

`rust-reference/src/destructors.md`

```text
The fields of a [struct] are dropped in declaration order.
```

**Answer**

```text
The fields of a struct are dropped in declaration order [S1].
```

**Cited passages**

[S1] `rust-reference/src/destructors.md`

````text
r[destructors]
# Destructors

r[destructors.intro]
When an [initialized]&#32;[variable] or [temporary] goes out of [scope](#drop-scopes), its *destructor* is run or it is *dropped*. [Assignment] also runs the destructor of its left-hand operand, if it's initialized. If a variable has been partially initialized, only its initialized fields are dropped.

r[destructors.operation]
The destructor of a type `T` consists of:

1. If `T: Drop`, calling [`<T as core::ops::Drop>::drop`](core::ops::Drop::drop)
2. Recursively running the destructor of all of its fields.
    * The fields of a [struct] are dropped in declaration order.
    * The fields of the active [enum variant] are dropped in declaration order.
    * The fields of a [tuple] are dropped in order.
    * The elements of an [array] or owned [slice] are dropped from the first element to the last.
    * The variables that a [closure] captures by move are dropped in an unspecified order.
    * [Trait objects] run the destructor of the underlying type.
    * Other types don't result in any further drops.

r[destructors.drop_in_place]
If a destructor must be run manually, such as when implementing your own smart pointer, [`core::ptr::drop_in_place`] can be used.

Some examples:

```rust
struct PrintOnDrop(&'static str);

impl Drop for PrintOnDrop {
    fn drop(&mut self) {
        println!("{}", self.0);
    }
}

let mut overwritten = PrintOnDrop("drops when overwritten");
overwritten = PrintOnDrop("drops when scope ends");

let tuple = (PrintOnDrop("Tuple first"), PrintOnDrop("Tuple second"));

let moved;
// No destructor run on assignment.
moved = PrintOnDrop("Drops when moved");
// Drops now, but is then uninitialized.
moved;

// Uninitialized does not drop.
let uninitialized: PrintOnDrop;

// After a partial move, only the remaining fields are dropped.
let mut partial_move = (PrintOnDrop("first"), PrintOnDrop("forgotten"));
// Perform a partial move, leaving only `partial_move.0` initialized.
core::mem::forget(partial_move.1);
// When partial_move's scope ends, only the first field is dropped.
```

r[destructors.scope]
````

## A144

**Question**

```text
What are the two primary roles of the unsafe keyword in Rust?
```

**Reference answer**

```text
It is used to mark code that *defines* extra safety conditions that must be upheld elsewhere. This includes `unsafe fn`, `unsafe static`, and `unsafe trait`.
```

**Gold evidence**

`rust-reference/src/unsafe-keyword.md`

```text
It is used to mark code that *defines* extra safety conditions that must be upheld elsewhere.
```

**Answer**

```text
The `unsafe` keyword is used to mark code that defines extra safety conditions that must be upheld elsewhere, and to mark code that the programmer asserts satisfies safety conditions defined elsewhere [S1].
```

**Cited passages**

[S1] `rust-reference/src/unsafe-keyword.md`

```text
r[unsafe]
# The `unsafe` keyword

r[unsafe.intro]
The `unsafe` keyword is used to create or discharge the obligation to prove something safe. Specifically:

- It is used to mark code that *defines* extra safety conditions that must be upheld elsewhere.
  - This includes `unsafe fn`, `unsafe static`, and `unsafe trait`.
- It is used to mark code that the programmer *asserts* satisfies safety conditions defined elsewhere.
  - This includes `unsafe {}`, `unsafe impl`, `unsafe fn` without [`unsafe_op_in_unsafe_fn`], `unsafe extern`, and `#[unsafe(attr)]`.

The following discusses each of these cases. See the [keyword documentation][keyword] for some illustrative examples.

r[unsafe.positions]
The `unsafe` keyword can occur in several different contexts:

- unsafe functions (`unsafe fn`)
- unsafe blocks (`unsafe {}`)
- unsafe traits (`unsafe trait`)
- unsafe trait implementations (`unsafe impl`)
- unsafe external blocks (`unsafe extern`)
- unsafe external statics (`unsafe static`)
- unsafe attributes (`#[unsafe(attr)]`)

r[unsafe.fn]
## Unsafe functions (`unsafe fn`)

r[unsafe.fn.intro]
Unsafe functions are functions that are not safe in all contexts and/or for all possible inputs. We say they have *extra safety conditions*, which are requirements that must be upheld by all callers and that the compiler does not check. For example, [`get_unchecked`] has the extra safety condition that the index must be in-bounds. The unsafe function should come with documentation explaining what those extra safety conditions are.

r[unsafe.fn.safety]
Such a function must be prefixed with the keyword `unsafe` and can only be called from inside an `unsafe` block, or inside `unsafe fn` without the [`unsafe_op_in_unsafe_fn`] lint.

r[unsafe.block]
## Unsafe blocks (`unsafe {}`)

r[unsafe.block.intro]
A block of code can be prefixed with the `unsafe` keyword to permit using the unsafe actions as defined in the [Unsafety] chapter, such as calling other unsafe functions or dereferencing raw pointers.

r[unsafe.block.fn-body]
By default, the body of an unsafe function is also considered to be an unsafe block; this can be changed by enabling the [`unsafe_op_in_unsafe_fn`] lint.

By putting operations into an unsafe block, the programmer states that they have taken care of satisfying the extra safety conditions of all operations inside that block.
```

## A145

**Question**

```text
What is the primary advantage of using asynchronous blocks over spawning operating system threads?
```

**Reference answer**

```text
It eliminates the requirement to create additional OS threads.
```

**Gold evidence**

`rust-book/src/ch17-02-concurrency-with-async.md`

```text
In fact, we don’t even need to spawn a task here.
```

**Answer**

```text
Asynchronous blocks allow programs to define tasks for the runtime to execute and order without incurring the overhead of system resources used by dedicated operating system threads [S1][S4]. In the async model, concurrent operations do not require their own threads and can instead run on runtime-managed tasks [S4].
```

**Cited passages**

[S1] `rust-book/src/ch17-00-async-await.md`

```text
because we understand our programs at a
much more granular level than the operating system does, we can spot
opportunities for concurrency that the operating system can’t see.

For example, if we’re building a tool to manage file downloads, we should be
able to write our program so that starting one download won’t lock up the UI,
and users should be able to start multiple downloads at the same time. Many
operating system APIs for interacting with the network are _blocking_, though;
that is, they block the program’s progress until the data they’re processing is
completely ready.

> Note: This is how _most_ function calls work, if you think about it. However,
> the term _blocking_ is usually reserved for function calls that interact with
> files, the network, or other resources on the computer, because those are the
> cases where an individual program would benefit from the operation being
> _non_-blocking.

We could avoid blocking our main thread by spawning a dedicated thread to
download each file. However, the overhead of the system resources used by those
threads would eventually become a problem. It would be preferable if the call
didn’t block in the first place, and instead we could define a number of tasks
that we’d like our program to complete and allow the runtime to choose the best
order and manner in which to run them.

That is exactly what Rust’s _async_ (short for _asynchronous_) abstraction
gives us. In this chapter, you’ll learn all about async as we cover the
following topics:

- How to use Rust’s `async` and `await` syntax and execute asynchronous
  functions with a runtime
- How to use the async model to solve some of the same challenges we looked at
  in Chapter 16
- How multithreading and async provide complementary solutions that you can
  combine in many cases

Before we see how async works in practice, though, we need to take a short
detour to discuss the differences between parallelism and concurrency.
```

[S4] `rust-book/src/ch17-06-futures-tasks-threads.md`

```text
## Putting It All Together: Futures, Tasks, and Threads

As we saw in [Chapter 16][ch16]<!-- ignore -->, threads provide one approach to
concurrency. We’ve seen another approach in this chapter: using async with
futures and streams. If you’re wondering when to choose one method over the other,
the answer is: it depends! And in many cases, the choice isn’t threads _or_
async but rather threads _and_ async.

Many operating systems have supplied threading-based concurrency models for
decades now, and many programming languages support them as a result. However,
these models are not without their tradeoffs. On many operating systems, they
use a fair bit of memory for each thread. Threads are also only an option when
your operating system and hardware support them. Unlike mainstream desktop and
mobile computers, some embedded systems don’t have an OS at all, so they also
don’t have threads.

The async model provides a different—and ultimately complementary—set of
tradeoffs. In the async model, concurrent operations don’t require their own
threads. Instead, they can run on tasks, as when we used `trpl::spawn_task` to
kick off work from a synchronous function in the streams section. A task is
similar to a thread, but instead of being managed by the operating system, it’s
managed by library-level code: the runtime.
```

## A146

**Question**

```text
What is the default value for max_length in JsonRpcMessageCodec?
```

**Reference**: no reference.

**Answer**

```text
The default value for `max_length` in `JsonRpcMessageCodec` is `usize::MAX` [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/transport/async_rw.rs`

```text
fn default() -> Self {
        Self::new()
    }
}
impl<T> JsonRpcMessageCodec<T> {
pub fn new() -> Self {
        Self {
            _marker: PhantomData,
            next_index: 0,
            max_length: usize::MAX,
            is_discarding: false,
        }
    }
pub fn new_with_max_length(max_length: usize) -> Self {
        Self {
            max_length,
            ..Self::new()
        }
    }
pub fn max_length(&self) -> usize {
        self.max_length
    }
}
```

## A147

**Question**

```text
What does the custom deserializer for CreateTaskResult require the resultType to be?
```

**Reference answer**

```text
The custom deserializer for CreateTaskResult requires the resultType to be "task".
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/task.rs`

```text
Custom deserializer that requires `resultType: "task"`.
```

**Answer**

```text
The custom deserializer for CreateTaskResult requires the `resultType` to be "task" [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model/task.rs`

```text
impl<'de> Deserialize<'de> for CreateTaskResult {
fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Helper {
            result_type: ResultType,
            #[serde(flatten)]
            task: Task,
            #[serde(rename = "_meta", default)]
            meta: Option<MetaObject>,
        }
        let helper = Helper::deserialize(deserializer)?;
        if !helper.result_type.is_task() {
            return Err(serde::de::Error::custom(
                "CreateTaskResult requires resultType to be \"task\"",
            ));
        }
        Ok(CreateTaskResult {
            result_type: helper.result_type,
            task: helper.task,
            meta: helper.meta,
        })
    }
}
impl CreateTaskResult {
    /// Create a new `CreateTaskResult` from the seed task state.
```

## A148

**Question**

```text
What is the specific name of Listing 17-25 in the Rust book?
```

**Reference**: no reference.

**Answer**

```text
The specific name or caption of Listing 17-25 is "Sending messages with blocking code in a thread and awaiting the messages in an async block" [S3].
```

**Cited passages**

[S3] `rust-book/src/ch17-06-futures-tasks-threads.md`

````text
O-bound), such as handling
  messages from a bunch of different sources that may come in at different
  intervals or different rates, async is a better choice.

And if you need both parallelism and concurrency, you don’t have to choose
between threads and async. You can use them together freely, letting each
play the part it’s best at. For example, Listing 17-25 shows a fairly common
example of this kind of mix in real-world Rust code.

<Listing number="17-25" caption="Sending messages with blocking code in a thread and awaiting the messages in an async block" file-name="src/main.rs">

```rust
{{#rustdoc_include ../listings/ch17-async-await/listing-17-25/src/main.rs:all}}
```

</Listing>
````

## A149

**Question**

```text
Is receiving messages from a transport concurrent or sequential?
```

**Reference answer**

```text
Receive a message from the transport, this operation is sequential.
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport.rs`

```text
/// Receive a message from the transport, this operation is sequential.
    fn receive(&mut self) -> impl Future<Output = Option<RxJsonRpcMessage<R>>> + Send;
```

**Answer**

```text
Receiving messages from a transport is sequential [S1][S3].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/transport.rs`

```text
fn send(
        &mut self,
        item: TxJsonRpcMessage<R>,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send + 'static;

    /// Receive a message from the transport, this operation is sequential.
fn receive(&mut self) -> impl Future<Output = Option<RxJsonRpcMessage<R>>> + Send;

    /// Close the transport
```

[S3] `rmcp/crates/rmcp/src/transport.rs`

```text
//! # Transport
//! The transport type must implemented [`Transport`] trait, which allow it send message concurrently and receive message sequentially.
//！
//! ## Standard Transport Types
//! There are 2 pairs of standard transport types:
//!
//! | transport         | client                                                    | server                                                |
//! |:-:                |:-:                                                        |:-:                                                    |
//! | std IO            | [`child_process::TokioChildProcess`]                      | [`io::stdio`]                                         |
//! | streamable http   | [`streamable_http_client::StreamableHttpClientTransport`] | `streamable_http_server::StreamableHttpService`     |
//!
//！## Helper Transport Types
//! Thers are several helper transport types that can help you to create transport quickly.
//!
//! ### [Worker Transport](`worker::WorkerTransport`)
//! Which allows you to run a worker and process messages in another tokio task.
//!
//! ### [Async Read/Write Transport](`async_rw::AsyncRwTransport`)
//! You need to enable `transport-async-rw` feature to use this transport.
//!
```

## A150

**Question**

```text
Which capability is deprecated according to the ServerCapabilities documentation?
```

**Reference answer**

```text
The server log message notifications capability is deprecated by SEP-2577.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/capabilities.rs`

```text
/// Capability for server log message notifications (deprecated by SEP-2577).
```

**Answer**

```text
According to the ServerCapabilities documentation, logging is deprecated [S1][S2].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model/capabilities.rs`

```text
builder! {
    ServerCapabilities {
        experimental: ExperimentalCapabilities,
        extensions: ExtensionCapabilities,
        #[deprecated(
            since = "1.8.0",
            note = "Logging is deprecated by SEP-2577 and will be removed in a future release. See https://github.com/modelcontextprotocol/modelcontextprotocol/pull/2577"
        )]
        logging: JsonObject,
        completions: JsonObject,
        prompts: PromptsCapability,
        resources: ResourcesCapability,
        tools: ToolsCapability,
    }
}

#[cfg(any(feature = "server", feature = "macros"))]
impl<const E: bool, const EXT: bool, const L: bool, const C: bool, const P: bool, const R: bool>
    ServerCapabilitiesBuilder<ServerCapabilitiesBuilderState<E, EXT, L, C, P, R, true>>
{
```

[S2] `rmcp/crates/rmcp/src/model/capabilities.rs`

```text
pub struct ServerCapabilities {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub experimental: Option<ExperimentalCapabilities>,
    /// Optional MCP extensions that the server supports (SEP-1724).
    /// Keys are extension identifiers (e.g., `"io.modelcontextprotocol/apps"`),
    /// values are per-extension settings objects. An empty object indicates
    /// support with no settings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extensions: Option<ExtensionCapabilities>,
    /// Capability for server log message notifications (deprecated by SEP-2577).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub logging: Option<JsonObject>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completions: Option<JsonObject>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompts: Option<PromptsCapability>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resources: Option<ResourcesCapability>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools: Option<ToolsCapability>,
}
```

## A151

**Question**

```text
What is the definition of a complex NT in the context of macro-by-example (MBE) syntax?
```

**Reference answer**

```text
a repetition matching non-terminal, specified via repetition operators (`*`, `+`, `?`).
```

**Gold evidence**

`rust-reference/src/macro-ambiguity.md`

```text
`complex NT`: a repetition matching non-terminal, specified via repetition operators (`*`, `+`, `?`).
```

**Answer**

```text
A complex NT is a repetition matching non-terminal specified via repetition operators (`*`, `+`, `?`) [S1].
```

**Cited passages**

[S1] `rust-reference/src/macro-ambiguity.md`

````text
specified in [RFC 550], from which the bulk of this text is copied, and expanded upon in subsequent RFCs.

r[macro.ambiguity.convention]
## Definitions & conventions

r[macro.ambiguity.convention.defs]
  - `macro`: anything invocable as `foo!(...)` in source code.
  - `MBE`: macro-by-example, a macro defined by `macro_rules`.
  - `matcher`: the left-hand-side of a rule in a `macro_rules` invocation, or a subportion thereof.
  - `macro parser`: the bit of code in the Rust parser that will parse the input using a grammar derived from all of the matchers.
  - `fragment`: The class of Rust syntax that a given matcher will accept (or "match").
  - `repetition` : a fragment that follows a regular repeating pattern
  - `NT`: non-terminal, the various "meta-variables" or repetition matchers that can appear in a matcher, specified in MBE syntax with a leading `$` character.
  - `simple NT`: a "meta-variable" non-terminal (further discussion below).
  - `complex NT`: a repetition matching non-terminal, specified via repetition operators (`*`, `+`, `?`).
  - `token`: an atomic element of a matcher; i.e. identifiers, operators, open/close delimiters, *and* simple NT's.
  - `token tree`: a tree structure formed from tokens (the leaves), complex NT's, and finite sequences of token trees.
  - `delimiter token`: a token that is meant to divide the end of one fragment and the start of the next fragment.
  - `separator token`: an optional delimiter token in an complex NT that separates each pair of elements in the matched repetition.
  - `separated complex NT`: a complex NT that has its own separator token.
  - `delimited sequence`: a sequence of token trees with appropriate open- and close-delimiters at the start and end of the sequence.
  - `empty fragment`: The class of invisible Rust syntax that separates tokens, i.e. whitespace, or (in some lexical contexts), the empty token sequence.
  - `fragment specifier`: The identifier in a simple NT that specifies which fragment the NT accepts.
  - `language`: a context-free language.

Example:

```rust,compile_fail
macro_rules! i_am_an_mbe {
    (start $foo:expr $($i:ident),* end) => ($foo)
}
```

r[macro.ambiguity.convention.matcher]
`(start $foo:expr $($i:ident),* end)` is a matcher. The whole matcher is a delimited sequence (with open- and close-delimiters `(` and `)`), and `$foo` and `$i` are simple NT's with `expr` and `ident` as their respective fragment specifiers.

r[macro.ambiguity.convention.complex-nt]
`$(i:ident),*` is *also* an NT; it is a complex NT that matches a comma-separated repetition of identifiers. The `,` is the separator token for the complex NT; it occurs in between each pair of elements (if any) of the matched fragment.

Another example of a complex NT is `$(hi $e:expr ;)+`, which matches any fragment of the form `hi <expr>; hi <expr>; ...` where `hi <expr>;` occurs at least once. Note that this complex NT does not have a dedicated separator token.

(Note that Rust's parser ensures that delimited sequences always occur with proper nesting of token tree structure and correct matching of open- and close-delimiters.)
````

## A152

**Question**

```text
What happens if the program flow continues beyond the end of the assembly instructions in a naked function?
```

**Reference answer**

```text
The behavior becomes undefined.
```

**Gold evidence**

`rust-reference/src/inline-assembly.md`

```text
Behavior is undefined if execution falls through past the end of the assembly code.
```

**Answer**

```text
Behavior is undefined if execution falls through past the end of the assembly code [S1].
```

**Cited passages**

[S1] `rust-reference/src/inline-assembly.md`

```text
output binary. The compiler is allowed to instantiate multiple copies of the `asm!` block, for example when the function containing it is inlined in multiple places.

r[asm.rules.x86-prefix-restriction]
- On x86, inline assembly must not end with an instruction prefix (such as `LOCK`) that would apply to instructions generated by the compiler.
  - The compiler is currently unable to detect this due to the way inline assembly is compiled, but may catch and reject this in the future.

r[asm.rules.preserves_flags]
> [!NOTE]
> As a general rule, the flags covered by `preserves_flags` are those which are *not* preserved when performing a function call.

r[asm.naked-rules]
## Rules for naked inline assembly

r[asm.naked-rules.intro]
To avoid undefined behavior, these rules must be followed when using function-scope inline assembly in naked functions (`naked_asm!`):

r[asm.naked-rules.reg-not-input]
- Any registers not used for function inputs according to the calling convention and function signature will contain an undefined value on entry to the `naked_asm!` block.
  - An "undefined value" in the context of inline assembly means that the register can (non-deterministically) have any one of the possible values allowed by the architecture. Notably it is not the same as an LLVM `undef` which can have a different value every time you read it (since such a concept does not exist in assembly code).

r[asm.naked-rules.callee-saved-registers]
- All callee-saved registers must have the same value upon return as they had on entry.

r[asm.naked-rules.caller-saved-registers]
- Caller-saved registers may be used freely.

r[asm.naked-rules.noreturn]
- Behavior is undefined if execution falls through past the end of the assembly code.
  - Every path through the assembly code is expected to terminate with a return instruction or to diverge.

r[asm.naked-rules.mem-same-as-ffi]
- The set of memory locations that assembly code is allowed to read and write are the same as those allowed for an FFI function.

r[asm.naked-rules.black-box]
- The compiler cannot assume that the instructions in the `naked_asm!` block are the ones that will actually be executed.
  - This effectively means that the compiler must treat the `naked_asm!` as a black box and only take the interface specification into account, not the instructions themselves.
  - Runtime code patching is allowed, via target-specific mechanisms.

r[asm.naked-rules.unwind]
- Unwinding out of a `naked_asm!` block is allowed.
  - For correct behavior, the appropriate assembler directives that emit unwinding metadata must be used.
```

## A153

**Question**

```text
When is the stderr handle returned from a spawned child process Some?
```

**Reference answer**

```text
Extract the stdio handles from a spawned child. Returns `(child, stdout, stdin, stderr)` where `stderr` is `Some` only if the process was spawned with `Stdio::piped()`.
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/child_process.rs`

```text
/// Extract the stdio handles from a spawned child.
/// Returns `(child, stdout, stdin, stderr)` where `stderr` is `Some` only
/// if the process was spawned with `Stdio::piped()`.
#[inline]
fn child_process(mut child: Box<dyn ChildWrapper>) -> std::io::Result<ChildProcessParts> {
```

**Answer**

```text
The `stderr` handle is `Some` only if the process was spawned with `Stdio::piped()`.
```

**Cited passages**

No passage is cited.

## A154

**Question**

```text
How is the alignment of a `#[repr(C)]` struct determined?
```

**Reference answer**

```text
The alignment of the struct is the alignment of the most-aligned field in it, or one if there are no fields.
```

**Gold evidence**

`rust-reference/src/type-layout.md`

```text
The alignment of the struct is the alignment of the most-aligned field in it, or one if there are no fields.
```

**Answer**

```text
The alignment of a `#[repr(C)]` struct is the alignment of the most-aligned field in it, or one if there are no fields [S1].
```

**Cited passages**

[S1] `rust-reference/src/type-layout.md`

````text
enums. The exception is [zero-variant enums] for which the `C` representation is an error.

r[layout.repr.c.struct]
#### `#[repr(C)]` Structs

r[layout.repr.c.struct.align]
The alignment of the struct is the alignment of the most-aligned field in it, or one if there are no fields.

r[layout.repr.c.struct.size-field-offset]
The size and offset of fields is determined by the following algorithm.

Start with a current offset of 0 bytes.

For each field in declaration order in the struct, first determine the size and alignment of the field. If the current offset is not a multiple of the field's alignment, then add padding bytes to the current offset until it is a multiple of the field's alignment. The offset for the field is what the current offset is now. Then increase the current offset by the size of the field.

Finally, the size of the struct is the current offset rounded up to the nearest multiple of the struct's alignment.

Here is the algorithm:

```rust
# /// A field of a struct.
# #[derive(Debug)]
struct Field {
    alignment: usize,
    size: usize,
}
# /// Layout of user-defined structs.
# #[derive(Debug)]
struct MockLayout {
#     /// Fields stored in declaration order.
    fields: Vec<Field>,
#     /// Offset of each field from the start of the struct.
    field_offsets: Vec<usize>,
#     /// Overall alignment.
    alignment: usize,
#     /// Overall size.
    size: usize,
}

impl MockLayout {
    /// Returns the amount of padding needed after `offset` to ensure that the
    /// following address will be aligned to `alignment`.
    fn padding_needed_for(offset: usize, alignment: usize) -> usize {
        let misalignment = offset % alignment;
        if misalignment > 0 {
            // Round up to next multiple of `alignment`.
            alignment - misalignment
        } else {
            // Already a multiple of `alignment`.
            0
        }
    }

    /// Fields must be in declaration order. By this point, they have already
    /// had their alignments and sizes calculated.
    pub fn from_fields(fields: Vec<Field>) -> Self {
        // "The alignment of the struct is the alignment of the most-aligned
        // field in it, or one if there are no fields."
        let alignment = fields
            .iter()
            .map(|field| field.alignment)
            .max()
            .unwrap_or(1);

        // "Start with a current offset of 0 bytes."
        let mut current_offset = 0;

        let mut field_offsets = vec![];
        for field in &fields {
            // "If the current offset is not a multiple of the field's
            // alignment, then add padding bytes to the current offset until it
            // is a multiple of the field's alignment."
            current_offset += Self::padding_needed_for(
                current_offset,
                field.alignment
            );

            // "The offset for the field is what the current offset is now."
            field_offsets.push(current_offset);
````

## A155

**Question**

```text
How do I point the Unix socket HTTP client at a Linux abstract socket?
```

**Reference answer**

```text
Creates a new Unix socket HTTP client.  # Arguments  * `socket_path` - Path to the Unix domain socket. Use `@name` syntax for Linux abstract sockets (e.g., `@egress.sock` becomes `\0egress.sock`). * `uri` - The MCP server URI. The authority (host:port) is extr
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/common/unix_socket.rs`

```text
/// Creates a new Unix socket HTTP client.
    ///
    /// # Arguments
    ///
    /// * `socket_path` - Path to the Unix domain socket. Use `@name` syntax for Linux
    ///   abstract sockets (e.g., `@egress.sock` becomes `\0egress.sock`).
    /// * `uri` - The MCP server URI. The authority (host:port) is extracted for the
    ///   HTTP `Host` header, since hyper does not auto-set it for Unix socket connections.
    ///
    /// # Panics
    ///
    /// Panics if `socket_path` is empty or is `@` with no name (empty abstract socket).
    pub fn new(socket_path: &str, uri: &str) -> Self {
```

**Answer**

```text
To point the Unix socket HTTP client at a Linux abstract socket, you can use the `@name` syntax (for example, `@egress.sock`) for the `socket_path` argument [S1][S3].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/transport/common/unix_socket.rs`

````text
impl From<UnixSocketError> for StreamableHttpError<UnixSocketError> {
fn from(e: UnixSocketError) -> Self {
        StreamableHttpError::Client(e)
    }
}

/// HTTP client that routes requests through a Unix domain socket.
///
/// Implements [`StreamableHttpClient`] using `hyper` over `tokio::net::UnixStream`,
/// enabling MCP hosts in Kubernetes environments to connect through Envoy sidecars
/// or other Unix socket-based proxies.
///
/// Each request opens a new Unix socket connection (no connection pooling).
/// This is appropriate when connecting through a sidecar proxy that manages
/// its own upstream connection pool.
///
/// # Example
///
/// ```rust,no_run
/// use rmcp::transport::{StreamableHttpClientTransport, UnixSocketHttpClient};
/// use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
///
/// let client = UnixSocketHttpClient::new("/var/run/envoy.sock", "http://mcp-server.internal/mcp");
/// let config = StreamableHttpClientTransportConfig::with_uri("http://mcp-server.internal/mcp");
/// let transport = StreamableHttpClientTransport::with_client(client, config);
/// ```
#[derive(Clone, Debug)]
pub struct UnixSocketHttpClient {
    socket_path: Arc<str>,
    host_header: HeaderValue,
}
impl UnixSocketHttpClient {
    /// Creates a new Unix socket HTTP client.
    ///
    /// # Arguments
    ///
    /// * `socket_path` - Path to the Unix domain socket. Use `@name` syntax for Linux
    ///   abstract sockets (e.g., `@egress.sock` becomes `\0egress.sock`).
    /// * `uri` - The MCP server URI. The authority (host:port) is extracted for the
    ///   HTTP `Host` header, since hyper does not auto-set it for Unix socket connections.
    ///
    /// # Panics
    ///
    /// Panics if `socket_path` is empty or is `@` with no name (empty abstract socket).
pub fn new(socket_path: &str, uri: &str) -> Self {
        assert!(
            !socket_path.is_empty() && socket_path != "@",
            "socket_path must not be empty or a bare '@' (empty abstract socket name)"
        );

        let host_header = uri
            .parse::<http::Uri>()
            .ok()
            .and_then(|u| u.authority().cloned())
            .and_then(|a| HeaderValue::from_str(a.as_str()).ok())
            .unwrap_or_else(|| HeaderValue::from_static("localhost"));

        Self {
            socket_path: resolve_socket_path(socket_path).into(),
            host_header,
        }
    }
}

/// Converts the `@`-prefixed abstract socket notation to the null-byte prefix
/// expected by the Linux kernel. Filesystem socket paths are returned unchanged.
````

[S3] `rmcp/crates/rmcp/src/transport/common/unix_socket.rs`

```text
impl StreamableHttpClientTransport<UnixSocketHttpClient> {
    /// Creates a new transport connecting through a Unix domain socket.
    ///
    /// # Arguments
    ///
    /// * `socket_path` - Path to the Unix domain socket. Use `@name` for Linux abstract sockets.
    /// * `uri` - The MCP server URI (used for HTTP Host header and request path).
pub fn from_unix_socket(socket_path: &str, uri: impl Into<Arc<str>>) -> Self {
        let uri: Arc<str> = uri.into();
        let client = UnixSocketHttpClient::new(socket_path, &uri);
        let config = StreamableHttpClientTransportConfig {
            uri,
            ..Default::default()
        };
        StreamableHttpClientTransport::with_client(client, config)
    }

    /// Creates a new transport connecting through a Unix domain socket with custom config.
    ///
    /// # Arguments
    ///
    /// * `socket_path` - Path to the Unix domain socket. Use `@name` for Linux abstract sockets.
    /// * `config` - Transport configuration (URI, retry policy, custom headers, etc.).
pub fn from_unix_socket_with_config(
        socket_path: &str,
        config: StreamableHttpClientTransportConfig,
    ) -> Self {
        let client = UnixSocketHttpClient::new(socket_path, &config.uri);
        StreamableHttpClientTransport::with_client(client, config)
    }
}

#[cfg(test)]
```

## A156

**Question**

```text
How many Unix socket connections are established per request by the client?
```

**Reference answer**

```text
Each request opens a new Unix socket connection (no connection pooling).
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/common/unix_socket.rs`

```text
Each request opens a new Unix socket connection (no connection pooling).
```

**Answer**

```text
Each request opens a new Unix socket connection [S2][S5].
```

**Cited passages**

[S2] `rmcp/crates/rmcp/src/transport/common/unix_socket.rs`

```text
async fn connect_unix(socket_path: &str) -> Result<UnixStream, std::io::Error> {
    #[cfg(target_os = "linux")]
    if let Some(abstract_name) = socket_path.strip_prefix('\0') {
        let abstract_name = abstract_name.to_string();
        let std_stream = tokio::task::spawn_blocking(move || {
            use std::os::linux::net::SocketAddrExt;
            let addr = std::os::unix::net::SocketAddr::from_abstract_name(&abstract_name)?;
            let stream = std::os::unix::net::UnixStream::connect_addr(&addr)?;
            stream.set_nonblocking(true)?;
            Ok::<_, std::io::Error>(stream)
        })
        .await
        .map_err(std::io::Error::other)??;
        return UnixStream::from_std(std_stream);
    }

    UnixStream::connect(socket_path).await
}

/// Opens a new Unix socket connection and sends the HTTP request.
/// One connection per request — the sidecar proxy handles connection pooling.
async fn send_http_request(
    socket_path: &str,
    request: Request<Full<Bytes>>,
) -> Result<http::Response<Incoming>, UnixSocketError> {
    let stream = connect_unix(socket_path).await?;
    let io = TokioIo::new(stream);
    let (mut sender, conn) = hyper::client::conn::http1::handshake(io).await?;

    tokio::spawn(async move {
        if let Err(e) = conn.await {
            tracing::warn!("unix socket HTTP/1.1 connection error: {e}");
        }
    });

    Ok(sender.send_request(request).await?)
}

/// Applies custom headers to a request builder, rejecting reserved headers.
```

[S5] `rmcp/crates/rmcp/src/transport/common/unix_socket.rs`

````text
fn from(e: UnixSocketError) -> Self {
        StreamableHttpError::Client(e)
    }
}

/// HTTP client that routes requests through a Unix domain socket.
///
/// Implements [`StreamableHttpClient`] using `hyper` over `tokio::net::UnixStream`,
/// enabling MCP hosts in Kubernetes environments to connect through Envoy sidecars
/// or other Unix socket-based proxies.
///
/// Each request opens a new Unix socket connection (no connection pooling).
/// This is appropriate when connecting through a sidecar proxy that manages
/// its own upstream connection pool.
///
/// # Example
///
/// ```rust,no_run
/// use rmcp::transport::{StreamableHttpClientTransport, UnixSocketHttpClient};
/// use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
///
/// let client = UnixSocketHttpClient::new("/var/run/envoy.sock", "http://mcp-server.internal/mcp");
/// let config = StreamableHttpClientTransportConfig::with_uri("http://mcp-server.internal/mcp");
````

## A157

**Question**

```text
What happens when custom headers include a reserved header on the reqwest streamable HTTP client?
```

**Reference answer**

```text
Applies custom headers to a request builder, rejecting reserved headers.
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/common/reqwest/streamable_http_client.rs`

```text
/// Applies custom headers to a request builder, rejecting reserved headers.
fn apply_custom_headers(
```

**Answer**

```text
When custom headers include a reserved header, `apply_custom_headers` rejects it and maps the error to `StreamableHttpError::ReservedHeaderConflict` [S1][S3].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/transport/common/reqwest/streamable_http_client.rs`

```text
async fn decode_error_body(
    body: Vec<u8>,
    content_type: Option<HeaderValue>,
    max_error_response_size: usize,
) -> String {
    if body.is_empty() {
        return String::new();
    }
    // Decode only the bounded, in-memory body, using reqwest's
    // feature-dependent charset and BOM handling. No network
    // stream or Content-Encoding is carried into this response.
    let mut buffered = http::Response::new(body);
    if let Some(content_type) = content_type {
        buffered
            .headers_mut()
            .insert(reqwest::header::CONTENT_TYPE, content_type);
    }
    reqwest::Response::from(buffered)
        .text()
        .await
        .unwrap_or_else(|_| truncated_read_failure(max_error_response_size))
}

/// Applies custom headers to a request builder, rejecting reserved headers.
fn apply_custom_headers(
    mut builder: reqwest::RequestBuilder,
    custom_headers: HashMap<HeaderName, HeaderValue>,
) -> Result<reqwest::RequestBuilder, StreamableHttpError<reqwest::Error>> {
    for (name, value) in custom_headers {
        validate_custom_header(&name).map_err(StreamableHttpError::ReservedHeaderConflict)?;
        builder = builder.header(name, value);
    }
    Ok(builder)
}

/// Attempts to parse `body` as a JSON-RPC error message.
/// Returns `None` if the body is not parseable or is not a `JsonRpcMessage::Error`.
```

[S3] `rmcp/crates/rmcp/src/transport/common/http_header.rs`

```text
pub(crate) const RESERVED_HEADERS: &[&str] = &[
    "accept",
    HEADER_SESSION_ID,
    HEADER_MCP_PROTOCOL_VERSION, // allowed through by validate_custom_header; worker injects it post-init
    HEADER_LAST_EVENT_ID,
];

/// Checks whether a custom header name is allowed.
/// Returns `Ok(())` if allowed, `Err(name)` if rejected as reserved.
/// `MCP-Protocol-Version` is reserved but allowed through (the worker injects it post-init).
#[cfg(feature = "client-side-sse")]
pub(crate) fn validate_custom_header(name: &http::HeaderName) -> Result<(), String> {
    if RESERVED_HEADERS
        .iter()
        .any(|&r| name.as_str().eq_ignore_ascii_case(r))
    {
        if name
            .as_str()
            .eq_ignore_ascii_case(HEADER_MCP_PROTOCOL_VERSION)
        {
            return Ok(());
        }
        return Err(name.to_string());
    }
    Ok(())
}

/// Extracts the `scope=` parameter from a `WWW-Authenticate` header value.
```

## A158

**Question**

```text
What is the underlying mechanism used by complete_prompt_argument to fetch context-aware completions?
```

**Reference**: no reference.

**Answer**

```text
To fetch context-aware completions, `complete_prompt_argument` builds a `CompleteRequestParams` structure containing metadata, a prompt reference created via `Reference::for_prompt(prompt_name)`, argument information with the argument's name and current value, and the provided context [S1]. It then awaits the `self.complete(request)` method and returns the completion result [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/service/client.rs`

```text
pub async fn list_all_resource_templates(
        &self,
    ) -> Result<Vec<crate::model::ResourceTemplate>, ServiceError> {
        let mut resource_templates = Vec::new();
        let mut cursor = None;
        loop {
            let result = self
                .list_resource_templates(Some(PaginatedRequestParams { meta: None, cursor }))
                .await?;
            resource_templates.extend(result.resource_templates);
            cursor = result.next_cursor;
            if cursor.is_none() {
                break;
            }
        }
        Ok(resource_templates)
    }

    /// Convenient method to get completion suggestions for a prompt argument
    ///
    /// # Arguments
    /// * `prompt_name` - Name of the prompt being completed
    /// * `argument_name` - Name of the argument being completed
    /// * `current_value` - Current partial value of the argument
    /// * `context` - Optional context with previously resolved arguments
    ///
    /// # Returns
    /// CompletionInfo with suggestions for the specified prompt argument
pub async fn complete_prompt_argument(
        &self,
        prompt_name: impl Into<String>,
        argument_name: impl Into<String>,
        current_value: impl Into<String>,
        context: Option<CompletionContext>,
    ) -> Result<CompletionInfo, ServiceError> {
        let request = CompleteRequestParams {
            meta: None,
            r#ref: Reference::for_prompt(prompt_name),
            argument: ArgumentInfo {
                name: argument_name.into(),
                value: current_value.into(),
            },
            context,
        };

        let result = self.complete(request).await?;
        Ok(result.completion)
    }

    /// Convenient method to get completion suggestions for a resource URI argument
    ///
    /// # Arguments
    /// * `uri_template` - URI template pattern being completed
    /// * `argument_name` - Name of the URI parameter being completed
    /// * `current_value` - Current partial value of the parameter
    /// * `context` - Optional context with previously resolved arguments
    ///
    /// # Returns
    /// CompletionInfo with suggestions for the specified resource URI argument
pub async fn complete_resource_argument(
        &self,
        uri_template: impl Into<String>,
        argument_name: impl Into<String>,
        current_value: impl Into<String>,
        context: Option<CompletionContext>,
    ) -> Result<CompletionInfo, ServiceError> {
        let request = CompleteRequestParams {
            meta: None,
            r#ref: Reference::for_resource(uri_template),
            argument: ArgumentInfo {
                name: argument_name.into(),
                value: current_value.into(),
            },
            context,
        };

        let result = self.complete(request).await?;
        Ok(result.completion)
    }

    /// Simple completion for a prompt argument without context
    ///
    /// This is a convenience wrapper around `complete_prompt_argument` for
    /// simple completion scenarios that don't require context awareness.
pub async fn complete_prompt_simple(
        &self,
        prompt_name: impl Into<String>,
        argument_name: impl Into<String>,
        current_value: impl Into<String>,
    ) -> Result<Vec<String>, ServiceError> {
        let completion = self
            .complete_prompt_argument(prompt_name, argument_name, current_value, None)
            .await?;
        Ok(completion.values)
    }

    /// Simple completion for a resource URI argument without context
    ///
    /// This is a convenience wrapper around `complete_resource_argument` for
    /// simple completion scenarios that don't require context awareness.
```

## A159

**Question**

```text
Which type describes resource templates available on the server?
```

**Reference answer**

```text
A template description for resources available on the server (spec `ResourceTemplate`).
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/resource.rs`

```text
/// A template description for resources available on the server (spec `ResourceTemplate`).
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
pub struct ResourceTemplate {
```

**Answer**

```text
The type that describes resource templates available on the server is `ResourceTemplate` [S6].
```

**Cited passages**

[S6] `rmcp/crates/rmcp/src/model/resource.rs`

```text
pub fn with_annotations(mut self, annotations: Annotations) -> Self {
        self.annotations = Some(annotations);
        self
    }
}

/// A template description for resources available on the server (spec `ResourceTemplate`).
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
pub struct ResourceTemplate {
    /// An RFC 6570 URI template for constructing resource URIs.
    pub uri_template: String,
    /// The programmatic name of the resource template.
    pub name: String,
    /// Optional human-readable display title.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Optional description of what this template is for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The MIME type for resources matching this template, if uniform.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
    /// Optional set of icons the client may display for this template.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icons: Option<Vec<Icon>>,
    /// Optional protocol-level metadata for this resource template.
    #[serde(rename = "_meta", skip_serializing_if = "Option::is_none")]
    pub meta: Option<MetaObject>,
    /// Optional annotations describing how the client should use this template.
    #[serde(skip_serializing_if = "Option::is_none")]
pub annotations: Option<Annotations>,
}
```

## A160

**Question**

```text
Under what conditions does a closure implement an auto trait?
```

**Reference answer**

```text
Closures implement the trait if the types of all of their captures do.
```

**Gold evidence**

`rust-reference/src/special-types-and-traits.md`

```text
Closures implement the trait if the types of all of their captures do.
```

**Answer**

```text
Closures implement an auto trait if the types of all of their captures do [S1].
```

**Cited passages**

[S1] `rust-reference/src/special-types-and-traits.md`

```text
`Termination`] trait indicates the acceptable return types for the [main function] and [test functions].

r[lang-types.auto-traits]
## Auto traits

r[lang-types.auto-traits.intro]
The [`Send`], [`Sync`], [`Unpin`], [`UnwindSafe`], and [`RefUnwindSafe`] traits are _auto traits_. Auto traits have special properties.

r[lang-types.auto-traits.auto-impl]
If no explicit implementation or negative implementation is written out for an auto trait for a given type, then the compiler implements it automatically according to the following rules:

r[lang-types.auto-traits.builtin-composite]
* `&T`, `&mut T`, `*const T`, `*mut T`, `[T; n]`, and `[T]` implement the trait if `T` does.

r[lang-types.auto-traits.fn-item-pointer]
* Function item types and function pointers automatically implement the trait.

r[lang-types.auto-traits.aggregate]
* Structs, enums, unions, and tuples implement the trait if all of their fields do.

r[lang-types.auto-traits.closure]
* Closures implement the trait if the types of all of their captures do. A closure that captures a `T` by shared reference and a `U` by value implements any auto traits that both `&T` and `U` do.

r[lang-types.auto-traits.generic-impl]
For generic types (counting the built-in types above as generic over `T`), if a generic implementation is available, then the compiler does not automatically implement it for types that could use the implementation except that they do not meet the requisite trait bounds. For instance, the standard library implements `Send` for all `&T` where `T` is `Sync`; this means that the compiler will not implement `Send` for `&T` if `T` is `Send` but not `Sync`.

r[lang-types.auto-traits.negative]
Auto traits can also have negative implementations, shown as `impl !AutoTrait for T` in the standard library documentation, that override the automatic implementations. For example `*mut T` has a negative implementation of `Send`, and so `*mut T` is not `Send`, even if `T` is. There is currently no stable way to specify additional negative implementations; they exist only in the standard library.

r[lang-types.auto-traits.trait-object-marker]
Auto traits may be added as an additional bound to any [trait object], even though normally only one trait is allowed. For instance, `Box<dyn Debug + Send + UnwindSafe>` is a valid type.

r[lang-types.sized]
```

## A161

**Question**

```text
What is the specific integer value assigned to the error code representing an unsupported protocol version?
```

**Reference answer**

```text
The unsupported protocol version error code has a value of -32022.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
pub const UNSUPPORTED_PROTOCOL_VERSION: Self = Self(-32022);
```

**Answer**

```text
The specific integer value assigned to the error code representing an unsupported protocol version is -32022 [S6].
```

**Cited passages**

[S6] `rmcp/crates/rmcp/src/model.rs`

```text
impl ErrorCode {
    /// The request used a protocol version the server does not support.
    pub const UNSUPPORTED_PROTOCOL_VERSION: Self = Self(-32022);
    /// Processing the request requires a client capability that was not declared.
    pub const MISSING_REQUIRED_CLIENT_CAPABILITY: Self = Self(-32021);
    pub const HEADER_MISMATCH: Self = Self(-32020);
    pub const RESOURCE_NOT_FOUND: Self = Self(-32002);
    pub const INVALID_REQUEST: Self = Self(-32600);
    pub const METHOD_NOT_FOUND: Self = Self(-32601);
    pub const INVALID_PARAMS: Self = Self(-32602);
    pub const INTERNAL_ERROR: Self = Self(-32603);
    pub const PARSE_ERROR: Self = Self(-32700);
}

/// Error information for JSON-RPC error responses.
///
/// This structure follows the JSON-RPC 2.0 specification for error reporting,
/// providing a standardized way to communicate errors between clients and servers.
#[derive(Default, Debug, Serialize, Deserialize, Clone, PartialEq)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[expect(clippy::exhaustive_structs, reason = "intentionally exhaustive")]
```

## A162

**Question**

```text
How are extensions handled in a Request structure, and what kind of data can they carry?
```

**Reference answer**

```text
The `Request` structure contains an `extensions` field that carries anything possible in the context, including metadata such as `RequestMetaObject` for requests and `NotificationMetaObject` for notifications, which is similar to the Extensions in the `http` crate.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
extensions will carry anything possible in the context, including the metadata
    /// ([`RequestMetaObject`] for requests, [`NotificationMetaObject`] for notifications)
```

`rmcp/crates/rmcp/src/model.rs`

```text
this is similar with the Extensions in `http` crate
```

**Answer**

```text
Extensions can carry anything possible in the context, including metadata such as a `RequestMetaObject` for requests or a `NotificationMetaObject` for notifications, functioning similarly to the Extensions in the `http` crate [S2].
```

**Cited passages**

[S2] `rmcp/crates/rmcp/src/model.rs`

```text
/// - `extensions`: Additional context data (similar to HTTP headers)
#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
pub struct Request<M = String, P = JsonObject> {
    pub method: M,
    pub params: P,
    /// extensions will carry anything possible in the context, including the metadata
    /// ([`RequestMetaObject`] for requests, [`NotificationMetaObject`] for notifications)
    ///
    /// this is similar with the Extensions in `http` crate
    #[cfg_attr(feature = "schemars", schemars(skip))]
    pub extensions: Extensions,
}
```

## A163

**Question**

```text
What are the two primary roles of the unsafe keyword in Rust?
```

**Reference answer**

```text
It is used to mark code that *defines* extra safety conditions that must be upheld elsewhere. This includes `unsafe fn`, `unsafe static`, and `unsafe trait`.
```

**Gold evidence**

`rust-reference/src/unsafe-keyword.md`

```text
It is used to mark code that *defines* extra safety conditions that must be upheld elsewhere.
```

**Answer**

```text
The `unsafe` keyword is used to create or discharge the obligation to prove something safe [S2]. Specifically, it marks code that defines extra safety conditions that must be upheld elsewhere, and it marks code that the programmer asserts satisfies safety conditions defined elsewhere [S2].
```

**Cited passages**

[S2] `rust-reference/src/unsafe-keyword.md`

```text
r[unsafe]
# The `unsafe` keyword

r[unsafe.intro]
The `unsafe` keyword is used to create or discharge the obligation to prove something safe. Specifically:

- It is used to mark code that *defines* extra safety conditions that must be upheld elsewhere.
  - This includes `unsafe fn`, `unsafe static`, and `unsafe trait`.
- It is used to mark code that the programmer *asserts* satisfies safety conditions defined elsewhere.
  - This includes `unsafe {}`, `unsafe impl`, `unsafe fn` without [`unsafe_op_in_unsafe_fn`], `unsafe extern`, and `#[unsafe(attr)]`.

The following discusses each of these cases. See the [keyword documentation][keyword] for some illustrative examples.

r[unsafe.positions]
The `unsafe` keyword can occur in several different contexts:

- unsafe functions (`unsafe fn`)
- unsafe blocks (`unsafe {}`)
- unsafe traits (`unsafe trait`)
- unsafe trait implementations (`unsafe impl`)
- unsafe external blocks (`unsafe extern`)
- unsafe external statics (`unsafe static`)
- unsafe attributes (`#[unsafe(attr)]`)

r[unsafe.fn]
## Unsafe functions (`unsafe fn`)

r[unsafe.fn.intro]
Unsafe functions are functions that are not safe in all contexts and/or for all possible inputs. We say they have *extra safety conditions*, which are requirements that must be upheld by all callers and that the compiler does not check. For example, [`get_unchecked`] has the extra safety condition that the index must be in-bounds. The unsafe function should come with documentation explaining what those extra safety conditions are.

r[unsafe.fn.safety]
Such a function must be prefixed with the keyword `unsafe` and can only be called from inside an `unsafe` block, or inside `unsafe fn` without the [`unsafe_op_in_unsafe_fn`] lint.

r[unsafe.block]
## Unsafe blocks (`unsafe {}`)

r[unsafe.block.intro]
A block of code can be prefixed with the `unsafe` keyword to permit using the unsafe actions as defined in the [Unsafety] chapter, such as calling other unsafe functions or dereferencing raw pointers.

r[unsafe.block.fn-body]
By default, the body of an unsafe function is also considered to be an unsafe block; this can be changed by enabling the [`unsafe_op_in_unsafe_fn`] lint.

By putting operations into an unsafe block, the programmer states that they have taken care of satisfying the extra safety conditions of all operations inside that block.
```

## A164

**Question**

```text
How are destructors for array elements run in Rust, and what is one major use case for raw pointers when building code that the borrow checker doesn't understand?
```

**Reference answer**

```text
The elements of an array are dropped from the first element to the last, and one major use case for raw pointers is when building up safe abstractions that the borrow checker doesn't understand.
```

**Gold evidence**

`rust-reference/src/destructors.md`

```text
The elements of an [array] or owned [slice] are dropped from the first element to the last.
```

`rust-book/src/ch20-01-unsafe-rust.md`

```text
Another case is when building up safe abstractions that the borrow checker
doesn’t understand.
```

**Answer**

```text
The elements of an array are dropped from the first element to the last [S2]. One major use case for raw pointers when building up code the borrow checker doesn't understand is building up safe abstractions [S1].
```

**Cited passages**

[S1] `rust-book/src/ch20-01-unsafe-rust.md`

````text
. Usually, there is no good reason to write code like this,
especially in cases where you can use a raw borrow operator instead, but it is
possible.

<Listing number="20-2" caption="Creating a raw pointer to an arbitrary memory address">

```rust
{{#rustdoc_include ../listings/ch20-advanced-features/listing-20-02/src/main.rs:here}}
```

</Listing>

Recall that we can create raw pointers in safe code, but we can’t dereference
raw pointers and read the data being pointed to. In Listing 20-3, we use the
dereference operator `*` on a raw pointer that requires an `unsafe` block.

<Listing number="20-3" caption="Dereferencing raw pointers within an `unsafe` block">

```rust
{{#rustdoc_include ../listings/ch20-advanced-features/listing-20-03/src/main.rs:here}}
```

</Listing>

Creating a pointer does no harm; it’s only when we try to access the value that
it points at that we might end up dealing with an invalid value.

Note also that in Listings 20-1 and 20-3, we created `*const i32` and `*mut
i32` raw pointers that both pointed to the same memory location, where `num` is
stored. If we instead tried to create an immutable and a mutable reference to
`num`, the code would not have compiled because Rust’s ownership rules don’t
allow a mutable reference at the same time as any immutable references. With
raw pointers, we can create a mutable pointer and an immutable pointer to the
same location and change data through the mutable pointer, potentially creating
a data race. Be careful!

With all of these dangers, why would you ever use raw pointers? One major use
case is when interfacing with C code, as you’ll see in the next section.
Another case is when building up safe abstractions that the borrow checker
doesn’t understand. We’ll introduce unsafe functions and then look at an
example of a safe abstraction that uses unsafe code.
````

[S2] `rust-reference/src/destructors.md`

````text
r[destructors]
# Destructors

r[destructors.intro]
When an [initialized]&#32;[variable] or [temporary] goes out of [scope](#drop-scopes), its *destructor* is run or it is *dropped*. [Assignment] also runs the destructor of its left-hand operand, if it's initialized. If a variable has been partially initialized, only its initialized fields are dropped.

r[destructors.operation]
The destructor of a type `T` consists of:

1. If `T: Drop`, calling [`<T as core::ops::Drop>::drop`](core::ops::Drop::drop)
2. Recursively running the destructor of all of its fields.
    * The fields of a [struct] are dropped in declaration order.
    * The fields of the active [enum variant] are dropped in declaration order.
    * The fields of a [tuple] are dropped in order.
    * The elements of an [array] or owned [slice] are dropped from the first element to the last.
    * The variables that a [closure] captures by move are dropped in an unspecified order.
    * [Trait objects] run the destructor of the underlying type.
    * Other types don't result in any further drops.

r[destructors.drop_in_place]
If a destructor must be run manually, such as when implementing your own smart pointer, [`core::ptr::drop_in_place`] can be used.

Some examples:

```rust
struct PrintOnDrop(&'static str);
````

## A165

**Question**

```text
What is the specific name of Listing 17-25 in the Rust book?
```

**Reference**: no reference.

**Answer**

```text
The specific caption for Listing 17-25 is "Sending messages with blocking code in a thread and awaiting the messages in an async block" [S4].
```

**Cited passages**

[S4] `rust-book/src/ch17-06-futures-tasks-threads.md`

````text
O-bound), such as handling
  messages from a bunch of different sources that may come in at different
  intervals or different rates, async is a better choice.

And if you need both parallelism and concurrency, you don’t have to choose
between threads and async. You can use them together freely, letting each
play the part it’s best at. For example, Listing 17-25 shows a fairly common
example of this kind of mix in real-world Rust code.

<Listing number="17-25" caption="Sending messages with blocking code in a thread and awaiting the messages in an async block" file-name="src/main.rs">

```rust
{{#rustdoc_include ../listings/ch17-async-await/listing-17-25/src/main.rs:all}}
```

</Listing>
````

## A166

**Question**

```text
What are the protocol-level metadata fields or headers mentioned in relation to requests, specifically referencing SEP-1319 and SEP-2243?
```

**Reference answer**

```text
SEP-1319 refers to protocol-level metadata for elicitation requests (`meta: Option<RequestMetaObject>`), while SEP-2243 involves headers that may be omitted during the handshake for an initialize request.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
Protocol-level metadata for this request (SEP-1319)
```

`rmcp/crates/rmcp/src/transport/streamable_http_server/tower.rs`

```text
The handshake may omit SEP-2243 headers, but a supplied
```

**Answer**

```text
Protocol-level metadata for requests is referenced in relation to SEP-1319 [S1][S2][S6][S10][S11][S12]. Incoming SEP-2243 headers are validated against the request body [S9].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model.rs`

```text
pub enum ElicitRequestParams {
    #[serde(rename = "form", rename_all = "camelCase")]
    FormElicitationParams {
        /// Protocol-level metadata for this request (SEP-1319)
        #[serde(rename = "_meta", default, skip_serializing_if = "Option::is_none")]
        meta: Option<RequestMetaObject>,
        /// Human-readable message explaining what input is needed from the user.
        /// This should be clear and provide sufficient context for the user to understand
        /// what information they need to provide.
        message: String,

        /// Type-safe schema defining the expected structure and validation rules for the user's response.
        /// This enforces the MCP 2025-06-18 specification that elicitation schemas must be objects
        /// with primitive-typed properties.
        requested_schema: ElicitationSchema,
    },
    #[serde(rename = "url", rename_all = "camelCase")]
    UrlElicitationParams {
        /// Protocol-level metadata for this request (SEP-1319)
        #[serde(rename = "_meta", default, skip_serializing_if = "Option::is_none")]
        meta: Option<RequestMetaObject>,
        /// Human-readable message explaining what input is needed from the user.
```

[S2] `rmcp/crates/rmcp/src/model.rs`

```text
pub struct SubscribeRequestParams {
    /// Protocol-level metadata for this request (SEP-1319)
    #[serde(rename = "_meta", default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<RequestMetaObject>,
    /// The URI of the resource to subscribe to
    pub uri: String,
}
```

[S6] `rmcp/crates/rmcp/src/model.rs`

```text
pub struct InitializeRequestParams {
    /// Protocol-level metadata for this request (SEP-1319)
    #[serde(rename = "_meta", default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<RequestMetaObject>,
    /// The MCP protocol version this client supports
    pub protocol_version: ProtocolVersion,
    /// The capabilities this client supports (sampling, roots, etc.)
    pub capabilities: ClientCapabilities,
    /// Information about the client implementation
    pub client_info: Implementation,
}
```

[S9] `rmcp/crates/rmcp/src/transport/common/mcp_headers.rs`

```text
for (path, header) in param_header_annotations(schema) {
            let Some(arg) = value_at(arguments, &path) else {
                continue;
            };
            let Some(encoded) = primitive_to_string(arg).map(|s| encode_header_value(&s)) else {
                continue;
            };
            push(&format!("{HEADER_MCP_PARAM_PREFIX}{header}"), &encoded);
        }
    }
    out
}

/// Validates incoming SEP-2243 headers against the request body.
///
/// Returns `Err(reason)` when a required header is missing or its value does not
/// match the body; the caller maps this to a JSON-RPC `-32020` error (HTTP 400).
#[cfg(feature = "server-side-http")]
```

[S10] `rmcp/crates/rmcp/src/model.rs`

```text
pub struct CompleteRequestParams {
    /// Protocol-level metadata for this request (SEP-1319)
    #[serde(rename = "_meta", default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<RequestMetaObject>,
    pub r#ref: Reference,
    pub argument: ArgumentInfo,
    /// Optional context containing previously resolved argument values
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<CompletionContext>,
}
```

[S11] `rmcp/crates/rmcp/src/model.rs`

```text
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
#[deprecated(
    since = "2.0.0",
    note = "Logging is deprecated by SEP-2577 and will be removed in a future release. See https://github.com/modelcontextprotocol/modelcontextprotocol/pull/2577"
)]
pub struct SetLevelRequestParams {
    /// Protocol-level metadata for this request (SEP-1319)
    #[serde(rename = "_meta", default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<RequestMetaObject>,
    /// The desired logging level
    pub level: LoggingLevel,
}
```

[S12] `rmcp/crates/rmcp/src/model.rs`

```text
pub struct UnsubscribeRequestParams {
    /// Protocol-level metadata for this request (SEP-1319)
    #[serde(rename = "_meta", default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<RequestMetaObject>,
    /// The URI of the resource to unsubscribe from
    pub uri: String,
}
```

## A167

**Question**

```text
How is the `try_refresh_or_reauth` method implemented in the auth manager?
```

**Reference**: no reference.

**Answer**

```text
The `try_refresh_or_reauth` method attempts to call `self.refresh_token().await` [S1]. If it receives an `Ok` result containing new credentials, it logs that the access token was refreshed and returns the secret string of the new access token [S1]. If it receives an error that is either `AuthError::AuthorizationRequired` or `AuthError::TokenRefreshRejected`, it logs a warning and returns `Err(AuthError::AuthorizationRequired)` [S1]. Any other error is propagated as-is [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/transport/auth.rs`

```text
/// refresh token or the server rejected it, return `AuthorizationRequired`
    /// so the caller can re-prompt the user. Infrastructure errors (e.g. store
    /// I/O failures, misconfigured client) are propagated as-is.
    pub(crate) async fn try_refresh_or_reauth(&self) -> Result<String, AuthError> {
        match self.refresh_token().await {
            Ok(new_creds) => {
                tracing::info!("Refreshed access token.");
                Ok(new_creds.access_token().secret().to_string())
            }
            Err(e @ (AuthError::AuthorizationRequired | AuthError::TokenRefreshRejected(_))) => {
                tracing::warn!(error = %e, "Token refresh not possible, re-authorization required.");
                Err(AuthError::AuthorizationRequired)
            }
            Err(e) => Err(e),
        }
    }

    /// refresh access token
```

## A168

**Question**

```text
Why does assert_completes run the scenario on a separate thread?
```

**Reference answer**

```text
Runs `scenario` on its own thread: a deadlock blocks synchronously, so only another thread can notice it.
```

**Gold evidence**

`rmcp/crates/rmcp/src/handler/client/progress.rs`

```text
/// Runs `scenario` on its own thread: a deadlock blocks synchronously, so only
    /// another thread can notice it.
    fn assert_completes(scenario: impl FnOnce() + Send + 'static) {
```

**Answer**

```text
`assert_completes` runs the scenario on its own thread because a deadlock blocks synchronously, meaning only another thread can notice it [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/handler/client/progress.rs`

```text
fn wake_by_ref(self: &Arc<Self>) {
            let subscriber = self.0.lock().unwrap().take();
            drop(subscriber);
        }
    }

    /// Runs `scenario` on its own thread: a deadlock blocks synchronously, so only
    /// another thread can notice it.
fn assert_completes(scenario: impl FnOnce() + Send + 'static) {
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let handle = std::thread::spawn(move || {
            scenario();
            let _ = done_tx.send(());
        });
        match done_rx.recv_timeout(Duration::from_secs(5)) {
            Ok(()) => {}
            Err(RecvTimeoutError::Timeout) => {
                panic!("deadlocked: a subscriber dropped under the lock could not take it")
            }
            Err(RecvTimeoutError::Disconnected) => {
                std::panic::resume_unwind(handle.join().unwrap_err())
            }
        }
    }
```

## A169

**Question**

```text
What steps does graceful_shutdown follow to stop a child MCP server?
```

**Reference answer**

```text
Gracefully shutdown the child process  This follows the stdio shutdown sequence from the MCP specification: close the transport to the child process (the server) and wait for it to exit; if it doesn't exit within the timeout, send `SIGTERM` (Unix only) and wai
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/child_process.rs`

```text
/// Gracefully shutdown the child process
    ///
    /// This follows the stdio shutdown sequence from the MCP specification:
    /// close the transport to the child process (the server) and wait for it to
    /// exit; if it doesn't exit within the timeout, send `SIGTERM` (Unix only) and
    /// wait again; if it still doesn't exit, kill it.
    pub async fn graceful_shutdown(&mut self) -> std::io::Result<()> {
```

**Answer**

```text
To gracefully shutdown a child process, `graceful_shutdown` closes the transport to the child process and waits for it to exit [S1]. 
If it does not exit within the timeout, it sends `SIGTERM` (Unix only) and waits again [S1]. 
If the child process still does not exit after this, it kills the child [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/transport/child_process.rs`

```text
pub fn id(&self) -> Option<u32> {
        self.child.inner.as_ref()?.id()
    }

    /// Gracefully shutdown the child process
    ///
    /// This follows the stdio shutdown sequence from the MCP specification:
    /// close the transport to the child process (the server) and wait for it to
    /// exit; if it doesn't exit within the timeout, send `SIGTERM` (Unix only) and
    /// wait again; if it still doesn't exit, kill it.
pub async fn graceful_shutdown(&mut self) -> std::io::Result<()> {
        // The child stays in its cleanup guard until it has exited or been killed, so if this
        // future is cancelled partway through, dropping the transport still kills the child.
        let Some(child) = self.child.inner.as_mut() else {
            return Ok(());
        };
        self.transport.close().await?;

        if wait_for_exit(child).await?.is_some() {
            self.child.inner = None;
            return Ok(());
        }

        #[cfg(unix)]
        match child.signal(libc::SIGTERM) {
            Ok(()) => {
                if wait_for_exit(child).await?.is_some() {
                    self.child.inner = None;
                    return Ok(());
                }
            }
            Err(e) => tracing::warn!("Error sending SIGTERM to child: {e}"),
        }

        if let Err(e) = Box::into_pin(child.kill()).await {
            tracing::warn!("Error killing child: {e}");
            return Err(e);
        }
self.child.inner = None;
        Ok(())
    }

    /// Take ownership of the inner child process
```

## A170

**Question**

```text
What is the consequence of using the same explicit register for two input or output operands in inline assembly?
```

**Reference answer**

```text
It is a compile-time error to use the same explicit register for two input operands or two output operands.
```

**Gold evidence**

`rust-reference/src/inline-assembly.md`

```text
It is a compile-time error to use the same explicit register for two input operands or two output operands.
```

**Answer**

```text
Using the same explicit register for two input operands or two output operands is a compile-time error [S1].
```

**Cited passages**

[S1] `rust-reference/src/inline-assembly.md`

````text
, however
core::arch::global_asm!("/* {} {} */", const 0, sym foo);
```

r[asm.register-operands]
## Register operands

r[asm.register-operands.register-or-class]
Input and output operands can be specified either as an explicit register or as a register class from which the register allocator can select a register. Explicit registers are specified as string literals (e.g. `"eax"`) while register classes are specified as identifiers (e.g. `reg`).

```rust
# #[cfg(target_arch = "x86_64")] {
let mut y: i64;
// We can name both `reg`, or an explicit register like `eax` to get an
// integer register
unsafe { core::arch::asm!("mov eax, {:e}", in(reg) 5, lateout("eax") y); }
assert_eq!(y, 5);
# }
```

r[asm.register-operands.equivalence-to-base-register]
Note that explicit registers treat register aliases (e.g. `r14` vs `lr` on ARM) and smaller views of a register (e.g. `eax` vs `rax`) as equivalent to the base register.

r[asm.register-operands.error-two-operands]
It is a compile-time error to use the same explicit register for two input operands or two output operands.

```rust,compile_fail
# #[cfg(target_arch = "x86_64")] {
// We can't name eax twice
unsafe { core::arch::asm!("", in("eax") 5, in("eax") 4); }
// ERROR: register `eax` conflicts with register `eax`
# }
# #[cfg(not(target_arch = "x86_64"))] core::compile_error!("Test not supported on this arch");
```
```rust,compile_fail
# #[cfg(target_arch = "x86_64")] {
// ... even using different aliases
unsafe { core::arch::asm!("", in("ax") 5, in("rax") 4); }
// ERROR: register `rax` conflicts with register `ax`
# }
# #[cfg(not(target_arch = "x86_64"))] core::compile_error!("Test not supported on this arch");
```
````

## A171

**Question**

```text
What common data structure is used in both the streamable HTTP client and the task manager for tracking key-value associations like custom headers or input requests?
```

**Reference answer**

```text
Both components use a `HashMap` (specifically `HashMap<String, ...>`) — the streamable HTTP client uses it for things like `tool_header_cache` and custom headers, while the task manager uses it for tracking tasks and `pending_inputs` keyed by strings.
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
let mut tool_header_cache: HashMap<String, Arc<JsonObject>> = HashMap::new();
```

`rmcp/crates/rmcp/src/task_manager.rs`

```text
use std::{
    collections::HashMap,
```

**Answer**

```text
A `HashMap` is used for tracking key-value associations such as custom headers and input requests [S1][S2][S3].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/task_manager.rs`

```text
struct TaskEntry {
    task: Task,
    /// Terminal payload, if the task has finished.
    terminal: Option<TaskPayload>,
    /// When the task reached its terminal state; drives retention eviction.
    terminal_at: Option<Instant>,
    /// Outstanding input requests keyed by their unique identifier.
    pending_inputs: HashMap<String, (InputRequest, oneshot::Sender<serde_json::Value>)>,
    /// Every key ever used, to enforce uniqueness across the task lifetime.
    used_input_keys: std::collections::HashSet<String>,
    cancel_requested: bool,
    /// Signals the running operation that cancellation was requested
    /// (`true` once `tasks/cancel` arrives). Cooperative: the operation
    /// decides whether and how to stop.
    cancel_signal: tokio::sync::watch::Sender<bool>,
    created: Instant,
    join_handle: Option<tokio::task::JoinHandle<()>>,
}
```

[S2] `rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
/// Custom HTTP headers to include with every request
    pub custom_headers: HashMap<HeaderName, HeaderValue>,
    /// Maximum raw size of one SSE event accepted from the server.
    ///
    /// The built-in reqwest and Unix socket clients enforce this value. Custom
    /// [`StreamableHttpClient`] implementations must override the corresponding
    /// `*_with_max_sse_event_size` methods to enforce it.
    pub max_sse_event_size: usize,
    /// Maximum complete JSON response body (default: 16 MiB).
    ///
    /// Built-in clients enforce this before decoding, including initialization,
    /// discovery, control requests and session recovery. Custom clients must
    /// override [`StreamableHttpClient::post_message_with_response_limits`].
    /// Zero accepts only an empty body; increase this for larger tool results.
    pub max_json_response_size: usize,
    /// Maximum HTTP error diagnostic prefix (default: 64 KiB).
    ///
    /// Non-JSON and unchallenged 401/403 error bodies are truncated, without
    /// draining the stream, so a large diagnostic page does not prevent legacy
    /// discovery fallback. Other JSON errors instead use `max_json_response_size`
    /// before parsing; only malformed or non-error JSON is truncated for
```

[S3] `rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
struct StreamableHttpClientReconnect<C> {
    pub client: C,
    pub session_id: Option<Arc<str>>,
    pub uri: Arc<str>,
    pub auth_header: Option<String>,
    pub custom_headers: HashMap<HeaderName, HeaderValue>,
    pub max_sse_event_size: usize,
}
```

## A172

**Question**

```text
What is the specific GitHub URL or identifier for RFC 132 referenced in the documentation?
```

**Reference**: no reference.

**Answer**

```text
RFC 132 is located at https://github.com/rust-lang/rfcs/blob/master/text/0132-ufcs.md [S5].
```

**Cited passages**

[S5] `rust-reference/src/expressions/call-expr.md`

````text
`print`
    <Bar as Pretty>::print(&b);
}
```

Refer to [RFC 132] for further details and motivations.

[RFC 132]: https://github.com/rust-lang/rfcs/blob/master/text/0132-ufcs.md
[`default()`]: std::default::Default::default
[`size_of()`]: std::mem::size_of
[automatically dereferenced]: field-expr.md#automatic-dereferencing
[fully-qualified syntax]: ../paths.md#qualified-paths
[non-function types]: ../types/function-item.md
````

## A173

**Question**

```text
What is the purpose of elicitation in tool execution?
```

**Reference answer**

```text
Elicitation allows servers to request interactive input from users during tool execution.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/capabilities.rs`

```text
Elicitation allows servers to request interactive input from users during tool execution.
```

**Answer**

```text
Elicitation allows servers to request interactive input from users during tool execution [S1][S2][S6].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model/capabilities.rs`

```text
pub fn new() -> Self {
        Self::default()
    }
}

/// Elicitation allows servers to request interactive input from users during tool execution.
/// This capability indicates that a client can handle elicitation requests and present
/// appropriate UI to users for collecting the requested information.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
```

[S2] `rmcp/crates/rmcp/src/model/capabilities.rs`

```text
pub struct RootsCapabilities {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub list_changed: Option<bool>,
}

/// Capability for handling elicitation requests from servers.
/// Elicitation allows servers to request interactive input from users during tool execution.
/// This capability indicates that a client can handle elicitation requests and present
/// appropriate UI to users for collecting the requested information.
///
/// Capability for form mode elicitation.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
```

[S6] `rmcp/crates/rmcp/src/model.rs`

```text
pub fn with_meta(mut self, meta: MetaObject) -> Self {
        self.meta = Some(meta);
        self
    }
}

const_string!(RootsListChangedNotificationMethod = "notifications/roots/list_changed");
pub type RootsListChangedNotification = NotificationNoParam<RootsListChangedNotificationMethod>;

// =============================================================================
// ELICITATION (INTERACTIVE USER INPUT)
// =============================================================================

// Method constants for elicitation operations.
// Elicitation allows servers to request interactive input from users during tool execution.
const_string!(ElicitationCreateRequestMethod = "elicitation/create");
```

## A174

**Question**

```text
What is the default protocol version for the ProtocolVersion struct?
```

**Reference answer**

```text
The default protocol version is the latest version.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
fn default() -> Self {
        Self::LATEST
    }
```

**Answer**

```text
The default protocol version for the `ProtocolVersion` struct is `Self::LATEST` [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model.rs`

```text
// CORE PROTOCOL TYPES
// =============================================================================

/// Represents the MCP protocol version used for communication.
///
/// This ensures compatibility between clients and servers by specifying
/// which version of the Model Context Protocol is being used.
#[derive(Debug, Clone, Eq, PartialEq, Hash, PartialOrd)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct ProtocolVersion(Cow<'static, str>);
impl Default for ProtocolVersion {
fn default() -> Self {
        Self::LATEST
    }
}
```

## A175

**Question**

```text
What method creates a DetailedTask while ensuring the task status corresponds to the provided payload?
```

**Reference answer**

```text
The new method constructs a DetailedTask instance and ensures that the internal task status aligns with the given payload.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/task.rs`

```text
pub fn new(mut task: Task, payload: TaskPayload) -> Self
```

**Answer**

```text
The `DetailedTask::new` method creates a `DetailedTask` while forcing `task.status` to match the payload [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model/task.rs`

```text
pub fn status(&self) -> TaskStatus {
        match self {
            Self::Working => TaskStatus::Working,
            Self::InputRequired { .. } => TaskStatus::InputRequired,
            Self::Completed { .. } => TaskStatus::Completed,
            Self::Failed { .. } => TaskStatus::Failed,
            Self::Cancelled => TaskStatus::Cancelled,
        }
    }
}

/// A task with its status-specific payload inlined (spec `DetailedTask`).
///
/// Used by `tasks/get` responses ([`GetTaskResult`]) and `notifications/tasks`
/// ([`TaskStatusNotificationParams`](crate::model::TaskStatusNotificationParams)).
/// On the wire, the payload fields (`inputRequests` / `result` / `error`) are
/// flattened at the top level next to the base [`Task`] fields, and `status`
/// discriminates the variant.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct DetailedTask {
    /// Base task metadata. Its `status` always agrees with the payload.
    pub task: Task,
    /// Status-specific payload.
    pub payload: TaskPayload,
}
impl DetailedTask {
    /// Build a `DetailedTask`, forcing `task.status` to match the payload.
pub fn new(mut task: Task, payload: TaskPayload) -> Self {
        task.status = payload.status();
        Self { task, payload }
    }

    /// The current status.
pub fn status(&self) -> TaskStatus {
        self.task.status
    }
}

// Wire shape helper: base Task fields + optional payload fields, all flattened.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
```

## A176

**Question**

```text
What method on ServerCapabilities checks if the io.modelcontextprotocol/tasks extension is declared?
```

**Reference answer**

```text
The supports_tasks method returns true if the io.modelcontextprotocol/tasks extension is declared in Self::extensions.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/capabilities.rs`

```text
Returns `true` if the `io.modelcontextprotocol/tasks` extension
    /// (SEP-2663) is declared in [`Self::extensions`].
```

**Answer**

```text
The method on `ServerCapabilities` that checks if the extension is declared is `supports_tasks` [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model/capabilities.rs`

````text
pub fn supports_tasks(&self) -> bool {
        self.extensions
            .as_ref()
            .is_some_and(|e| e.contains_key(super::TASKS_EXTENSION_ID))
    }
}

///
/// ## Builder
/// ```rust
/// # use rmcp::model::ServerCapabilities;
/// let cap = ServerCapabilities::builder()
///     .enable_experimental()
///     .enable_prompts()
///     .enable_resources()
///     .enable_tools()
///     .enable_tool_list_changed()
///     .build();
/// ```
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
pub struct ServerCapabilities {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub experimental: Option<ExperimentalCapabilities>,
    /// Optional MCP extensions that the server supports (SEP-1724).
    /// Keys are extension identifiers (e.g., `"io.modelcontextprotocol/apps"`),
    /// values are per-extension settings objects. An empty object indicates
    /// support with no settings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extensions: Option<ExtensionCapabilities>,
    /// Capability for server log message notifications (deprecated by SEP-2577).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub logging: Option<JsonObject>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completions: Option<JsonObject>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompts: Option<PromptsCapability>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resources: Option<ResourcesCapability>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools: Option<ToolsCapability>,
}
impl ServerCapabilities {
    /// Returns `true` if the `io.modelcontextprotocol/tasks` extension
    /// (SEP-2663) is declared in [`Self::extensions`].
pub fn supports_tasks(&self) -> bool {
        self.extensions
            .as_ref()
            .is_some_and(|e| e.contains_key(super::TASKS_EXTENSION_ID))
    }

    /// The settings of the skills extension (SEP-2640), if declared.
    ///
    /// Settings that do not parse count as declared with the defaults.
````

## A177

**Question**

```text
In the progress tests, what is DropOnWake used for?
```

**Reference answer**

```text
A task that owns a subscriber and drops it as soon as it is woken, as a scheduler may synchronously do with a cancelled task.
```

**Gold evidence**

`rmcp/crates/rmcp/src/handler/client/progress.rs`

```text
/// A task that owns a subscriber and drops it as soon as it is woken, as a
    /// scheduler may synchronously do with a cancelled task.
    struct DropOnWake(Mutex<Option<ProgressSubscriber>>);
```

**Answer**

```text
In the progress tests, `DropOnWake` is used to poll a subscriber with a task's waker so that closing its channel wakes the task [S2][S4].
```

**Cited passages**

[S2] `rmcp/crates/rmcp/src/handler/client/progress.rs`

```text
struct DropOnWake(Mutex<Option<ProgressSubscriber>>);
impl DropOnWake {
fn new(subscriber: ProgressSubscriber) -> Arc<Self> {
            Arc::new(Self(Mutex::new(Some(subscriber))))
        }

        /// Polls `subscriber` with this task's waker, so closing its channel wakes us.
```

[S4] `rmcp/crates/rmcp/src/handler/client/progress.rs`

```text
fn watch(self: &Arc<Self>, subscriber: &mut ProgressSubscriber) {
            let waker = Waker::from(self.clone());
            let poll = subscriber.poll_next_unpin(&mut Context::from_waker(&waker));
            assert!(poll.is_pending());
        }
```

## A178

**Question**

```text
What does the RequestState extractor extract?
```

**Reference answer**

```text
Extracts the opaque state returned by the server during the previous MRTR round.
```

**Gold evidence**

`rmcp/crates/rmcp/src/handler/server/tool.rs`

```text
/// Extracts the opaque state returned by the server during the previous MRTR round.
```

**Answer**

```text
The `RequestState` extractor extracts client responses to input requests from the previous MRTR round [S3].
```

**Cited passages**

[S3] `rmcp/crates/rmcp/src/handler/server/tool.rs`

```text
fn from_context_part(context: &mut ToolCallContext<S>) -> Result<Self, crate::ErrorData> {
        Ok(Self(context.request_state.take()))
    }
}

/// Extracts client responses to input requests from the previous MRTR round.
#[expect(clippy::exhaustive_structs, reason = "intentionally exhaustive")]
```

## A179

**Question**

```text
According to the test assertions, what should happen to custom headers when a request is redirected?
```

**Reference answer**

```text
The test asserts that custom headers must not be transmitted to redirect destinations.
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/common/reqwest/streamable_http_client.rs`

```text
custom headers should not be sent to redirect targets
```

**Answer**

```text
According to the test assertions, custom headers should not be sent to redirect targets [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/transport/common/reqwest/streamable_http_client.rs`

```text
}
        });

        let original_header = Arc::new(Mutex::new(None));
        let redirect_listener =
            tokio::net::TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0))).await?;
        let redirect_addr = redirect_listener.local_addr()?;
        let redirect_server = tokio::spawn({
            let state = RedirectState {
                location: format!("http://{redirected_addr}/capture"),
                captured_header: original_header.clone(),
            };
            async move {
                let app = Router::new()
                    .route("/mcp", post(redirect_handler))
                    .with_state(state);
                axum::serve(redirect_listener, app).await
            }
        });

        let mut custom_headers = HashMap::new();
        custom_headers.insert(
            HeaderName::from_static(API_KEY_HEADER),
            HeaderValue::from_static(API_KEY_VALUE),
        );
        let message = ClientJsonRpcMessage::request(
            ClientRequest::PingRequest(PingRequest::default()),
            RequestId::Number(1),
        );

        let client = StreamableHttpClientTransport::<reqwest::Client>::default_http_client();
        let result = client
            .post_message(
Arc::<str>::from(format!("http://{redirect_addr}/mcp")),
                message,
                None,
                None,
                custom_headers,
            )
            .await;

        assert!(
            matches!(
                result,
                Err(StreamableHttpError::UnexpectedServerResponse(_))
            ),
            "redirect response should be returned to the transport, got {result:?}"
        );
        assert_eq!(original_header.lock().await.as_deref(), Some(API_KEY_VALUE));
        assert!(
            redirected_header.lock().await.is_none(),
            "custom headers should not be sent to redirect targets"
        );

        redirect_server.abort();
        redirected_server.abort();

        Ok(())
    }

    /// What the redirect target saw for a single request.
    #[derive(Debug)]
```

## A180

**Question**

```text
In what order are the fields of a struct dropped when its destructor runs?
```

**Reference answer**

```text
The fields of a struct are dropped in declaration order.
```

**Gold evidence**

`rust-reference/src/destructors.md`

```text
The fields of a [struct] are dropped in declaration order.
```

**Answer**

```text
The fields of a struct are dropped in declaration order [S1].
```

**Cited passages**

[S1] `rust-reference/src/destructors.md`

````text
r[destructors]
# Destructors

r[destructors.intro]
When an [initialized]&#32;[variable] or [temporary] goes out of [scope](#drop-scopes), its *destructor* is run or it is *dropped*. [Assignment] also runs the destructor of its left-hand operand, if it's initialized. If a variable has been partially initialized, only its initialized fields are dropped.

r[destructors.operation]
The destructor of a type `T` consists of:

1. If `T: Drop`, calling [`<T as core::ops::Drop>::drop`](core::ops::Drop::drop)
2. Recursively running the destructor of all of its fields.
    * The fields of a [struct] are dropped in declaration order.
    * The fields of the active [enum variant] are dropped in declaration order.
    * The fields of a [tuple] are dropped in order.
    * The elements of an [array] or owned [slice] are dropped from the first element to the last.
    * The variables that a [closure] captures by move are dropped in an unspecified order.
    * [Trait objects] run the destructor of the underlying type.
    * Other types don't result in any further drops.

r[destructors.drop_in_place]
If a destructor must be run manually, such as when implementing your own smart pointer, [`core::ptr::drop_in_place`] can be used.

Some examples:

```rust
struct PrintOnDrop(&'static str);

impl Drop for PrintOnDrop {
    fn drop(&mut self) {
        println!("{}", self.0);
    }
}

let mut overwritten = PrintOnDrop("drops when overwritten");
overwritten = PrintOnDrop("drops when scope ends");

let tuple = (PrintOnDrop("Tuple first"), PrintOnDrop("Tuple second"));

let moved;
// No destructor run on assignment.
moved = PrintOnDrop("Drops when moved");
// Drops now, but is then uninitialized.
moved;

// Uninitialized does not drop.
let uninitialized: PrintOnDrop;

// After a partial move, only the remaining fields are dropped.
let mut partial_move = (PrintOnDrop("first"), PrintOnDrop("forgotten"));
// Perform a partial move, leaving only `partial_move.0` initialized.
core::mem::forget(partial_move.1);
// When partial_move's scope ends, only the first field is dropped.
```

r[destructors.scope]
````

## A181

**Question**

```text
What requirement must be met before EventStore::store_event returns?
```

**Reference answer**

```text
Events must be committed before EventStore::store_event returns so the returned ID is safe to send to a client.
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/streamable_http_server/session/store.rs`

```text
events must be committed before [`EventStore::store_event`] returns so the
/// returned ID is safe to send to a cli
```

**Answer**

```text
Events must be committed before `EventStore::store_event` returns so the returned ID is safe to send to a client [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/transport/streamable_http_server/session/store.rs`

```text
use std::pin::Pin;

use futures::Stream;

use crate::{
    model::InitializeRequestParams, transport::common::server_side_http::ServerSseMessage,
};

/// An opaque identifier for a persisted SSE event.
pub type EventId = String;

/// An opaque identifier for an SSE stream.
pub type StreamId = String;

/// A stream of persisted SSE events in delivery order.
pub type EventStream = Pin<Box<dyn Stream<Item = ServerSseMessage> + Send + Sync + 'static>>;

/// Type alias for boxed event store errors.
pub type EventStoreError = Box<dyn std::error::Error + Send + Sync + 'static>;

/// Persistent storage for resumable Streamable HTTP events.
///
/// Implementations typically use a database or distributed log shared by all
/// server instances. Event IDs must be globally unique across all streams, and
/// events must be committed before [`EventStore::store_event`] returns so the
/// returned ID is safe to send to a client.
#[async_trait::async_trait]
pub trait EventStore: Send + Sync + 'static {
    /// Persist an event and return the opaque ID clients should receive.
///
    /// The store assigns a globally unique ID and must retain its association
    /// with `stream_id` so a later replay only returns events from that stream.
    async fn store_event(
        &self,
        stream_id: &str,
        event: &ServerSseMessage,
    ) -> Result<EventId, EventStoreError>;

    /// Return events strictly after `last_event_id` in delivery order.
    ///
    /// Implementations must locate the stream from the globally unique event
    /// ID and yield only later events from that stream, with their originally
    /// assigned event IDs.
    ///
    /// A finite stream enables reconnect-and-poll behavior. Implementations
    /// backed by a distributed log may keep the stream open to deliver new
    /// events as they are appended by any server instance.
async fn replay_events_after(
        &self,
        last_event_id: &str,
    ) -> Result<EventStream, EventStoreError>;
}
impl std::fmt::Debug for dyn EventStore {
fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("<EventStore>")
    }
}

/// State persisted to an external store for cross-instance session recovery.
///
/// When a client reconnects to a different server instance, the new instance
/// loads this state to transparently replay the `initialize` handshake without
/// the client needing to re-initialize.
#[non_exhaustive]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
```

## A182

**Question**

```text
How is the tool call result represented in `CallToolResult`, and how does the `SqlQueryServer` example handle SQL operations like SELECT when constructing prompts?
```

**Reference answer**

```text
The `CallToolResult` struct represents the result of a tool call operation containing fields like content, structured content, and result type. Meanwhile, the `SqlQueryServer` example builds SQL queries dynamically based on arguments, handling operations such as SELECT by formatting columns, tables, and optional where clauses.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
The result of a tool call operation.
```

`rmcp/examples/servers/src/completion_stdio.rs`

```text
let query = match args.operation.to_uppercase().as_str() {
```

**Answer**

```text
`CallToolResult` represents a successful tool result by setting `result_type` to `Some(ResultType::COMPLETE)`, storing unstructured content in `content`, setting `structured_content` to `None`, setting `is_error` to `Some(false)`, and `meta` to `None` [S2]. 
When constructing prompts in the `SqlQueryServer` example, if the operation argument is empty, it provides a choice of operations including SELECT to read data [S1]. 
If the table argument is empty, it formats a message asking for the database table name for that operation [S1]. 
Additionally, for SELECT/UPDATE operations, the server specifies columns, and the prompt description reflects the operation and table state [SqlQueryServer][S3][S4].
```

**Cited passages**

[S1] `rmcp/examples/servers/src/completion_stdio.rs`

```text
impl SqlQueryServer {
    #[prompt(name = "sql_query", description = "Smart SQL query builder")]
async fn sql_query(
        &self,
        Parameters(args): Parameters<SqlQueryArgs>,
    ) -> Result<GetPromptResult, McpError> {
        let messages = if args.operation.is_empty() {
            vec![
                PromptMessage::new_text(
                    Role::User,
                    "I need help building a SQL query. Where should I start?",
                ),
                PromptMessage::new_text(
                    Role::Assistant,
                    "I'll help you build a SQL query step by step. First, what type of operation do you want to perform? \
                     Choose from: SELECT (to read data), INSERT (to add data), UPDATE (to modify data), or DELETE (to remove data).",
                ),
            ]
        } else if args.table.is_empty() {
            vec![
                PromptMessage::new_text(
                    Role::User,
                    format!("I want to {} data. What's next?", args.operation),
                ),
                PromptMessage::new_text(
                    Role::Assistant,
                    format!(
                        "Great! For a {} operation, I need to know which table you want to work with. \
                            What's the name of your database table?",
                        args.operation
                    ),
                ),
            ]
        } else {
```

[S2] `rmcp/crates/rmcp/src/model.rs`

````text
impl CallToolResult {
    /// Create a successful tool result with unstructured content
pub fn success(content: Vec<ContentBlock>) -> Self {
        CallToolResult {
            result_type: Some(ResultType::COMPLETE),
            content,
            structured_content: None,
            is_error: Some(false),
            meta: None,
        }
    }

    /// Create a tool-level error result with caller-visible content.
    ///
    /// # When to use this vs `Err(ErrorData)`
    ///
    /// MCP distinguishes two failure modes for a `call_tool` invocation, and
    /// the right one to use depends on **whose problem it is**:
    ///
    /// - **Tool-level error** — `Ok(CallToolResult::error(...))`.
    ///   The request was valid and routed to your tool, but executing the
    ///   tool failed in a way the caller should see (a query returned no
    ///   rows, an external API returned 500, the user's input is plausible
    ///   but produced no result, etc.). The caller's MCP client renders the
    ///   `content` you provide; your message reaches the user. **This is the
///   right choice for almost every "the tool ran and didn't work" case.**
    ///
    /// - **Protocol error** — `Err(ErrorData)` with a JSON-RPC code.
    ///   The server cannot route the request at all, or an infrastructure
    ///   error makes the server itself unusable
    ///   ([`ErrorCode::INTERNAL_ERROR`], `-32603`). MCP clients typically
    ///   render protocol errors opaquely (e.g. "Tool result missing due to
    ///   internal error") — the caller does **not** see your message.
    ///
    /// # Example
    ///
    /// ```rust,ignore
    /// use rmcp::model::{CallToolResult, Content, ErrorData};
    ///
    /// async fn lookup(query: &str) -> Result<CallToolResult, ErrorData> {
    ///     // Caller passed a malformed query — the server can't run anything.
    ///     // This is a protocol error, the caller's client will render it
    ///     // as -32602 invalid_params:
    ///     if query.is_empty() {
````

[S3] `rmcp/examples/servers/src/completion_stdio.rs`

```text
pub struct SqlQueryArgs {
    #[schemars(description = "SQL operation type (SELECT, INSERT, UPDATE, DELETE)")]
    pub operation: String,
    #[schemars(description = "Database table name")]
    pub table: String,
    #[schemars(description = "Columns to select/update (only for SELECT/UPDATE)")]
    pub columns: Option<String>,
    #[schemars(description = "WHERE clause condition (optional for all operations)")]
    pub where_clause: Option<String>,
    #[schemars(description = "Values to insert (only for INSERT)")]
    pub values: Option<String>,
}

/// SQL query builder server with progressive completion
#[derive(Clone)]
pub struct SqlQueryServer {
    prompt_router: PromptRouter<SqlQueryServer>,
}
impl SqlQueryServer {
```

[S4] `rmcp/examples/servers/src/completion_stdio.rs`

```text
Ok(GetPromptResult::new(messages).with_description(format!(
            "SQL Query: {} on {}",
            if args.operation.is_empty() {
                "Unknown"
            } else {
                &args.operation
            },
            if args.table.is_empty() {
                "table"
            } else {
                &args.table
            }
        )))
    }
}

#[prompt_handler(router = self.prompt_router)]
impl ServerHandler for SqlQueryServer {
fn get_info(&self) -> ServerConfig {
        ServerConfig::new(
            ServerCapabilities::builder()
                .enable_completions()
                .enable_prompts()
                .build(),
        )
        .with_instructions(
            "Smart SQL query builder with progressive completion that adapts based on your choices:\n\n\
             Step 1: Choose operation type ('sel' → SELECT, 'ins' → INSERT, 'upd' → UPDATE, 'del' → DELETE)\n\
             Step 2: Specify table name ('users', 'orders', 'products')\n\
             Step 3: Add relevant fields based on operation type:\n\
             • SELECT/UPDATE: columns ('name', 'email', 'id')\n\
             • INSERT: values to insert\n\
             • All: optional WHERE clause\n\n\
             The completion adapts - only relevant fields appear based on your SQL operation!",
        )
    }
```

## A183

**Question**

```text
How do you indicate that you have satisfied the safety conditions for an unsafe trait implementation?
```

**Reference answer**

```text
By writing `unsafe impl`, the programmer states that they have taken care of satisfying the extra safety conditions required by the trait.
```

**Gold evidence**

`rust-reference/src/unsafe-keyword.md`

```text
By writing `unsafe impl`, the programmer states that they have taken care of satisfying the extra safety conditions required by the trait.
```

**Answer**

```text
To indicate that you have satisfied the safety conditions for an unsafe trait, you must prefix the trait implementation with the `unsafe` keyword [S1][S2][S7].
```

**Cited passages**

[S1] `rust-reference/src/unsafe-keyword.md`

```text
-many-lists/) for a more in-depth exploration of this particular example.)

[Unsafety]: unsafety.md

r[unsafe.trait]
## Unsafe traits (`unsafe trait`)

r[unsafe.trait.intro]
An unsafe trait is a trait that comes with extra safety conditions that must be upheld by *implementations* of the trait. The unsafe trait should come with documentation explaining what those extra safety conditions are.

r[unsafe.trait.safety]
Such a trait must be prefixed with the keyword `unsafe` and can only be implemented by `unsafe impl` blocks.

r[unsafe.impl]
## Unsafe trait implementations (`unsafe impl`)

When implementing an unsafe trait, the implementation needs to be prefixed with the `unsafe` keyword. By writing `unsafe impl`, the programmer states that they have taken care of satisfying the extra safety conditions required by the trait.

Unsafe trait implementations are the logical dual to unsafe traits: where unsafe traits define a proof obligation that implementations must uphold, unsafe implementations state that all relevant proof obligations have been discharged.

[keyword]: ../std/keyword.unsafe.html
[`get_unchecked`]: slice::get_unchecked
[`unsafe_op_in_unsafe_fn`]: ../rustc/lints/listing/allowed-by-default.html#unsafe-op-in-unsafe-fn

r[unsafe.extern]
## Unsafe external blocks (`unsafe extern`)

r[unsafe.extern.intro]
The programmer who declares an [external block] must assure that the signatures of the items contained within are correct. Failing to do so may lead to undefined behavior.  That this obligation has been met is indicated by writing `unsafe extern`.

r[unsafe.extern.edition2024]
> [!EDITION-2024]
> Prior to edition 2024, `extern` blocks were allowed without being qualified as `unsafe`.

[external block]: items/external-blocks.md

r[unsafe.attribute]
## Unsafe attributes (`#[unsafe(attr)]`)

An [unsafe attribute] is one that has extra safety conditions that must be upheld when using the attribute. The compiler cannot check whether these conditions have been upheld.  To assert that they have been, these attributes must be wrapped in `unsafe(..)`, e.g. `#[unsafe(no_mangle)]`.

[unsafe attribute]: attributes.md
```

[S2] `rust-reference/src/items/traits.md`

````text
Box<dyn Circle>;
let nonsense = circle.radius() * circle.area();
```

r[items.traits.safety]
## Unsafe traits

r[items.traits.safety.intro]
Traits items that begin with the `unsafe` keyword indicate that *implementing* the trait may be [unsafe]. It is safe to use a correctly implemented unsafe trait. The [trait implementation] must also begin with the `unsafe` keyword.

[`Sync`] and [`Send`] are examples of unsafe traits.

r[items.traits.params]
````

[S7] `rust-reference/src/items/implementations.md`

````text
type followed by `as` followed by a path to the trait followed by `>` as a path component followed by the associated item's path component.

r[items.impl.trait.safety]
[Unsafe traits] require the trait implementation to begin with the `unsafe` keyword.

```rust
# #[derive(Copy, Clone)]
# struct Point {x: f64, y: f64};
# type Surface = i32;
# struct BoundingBox {x: f64, y: f64, width: f64, height: f64};
# trait Shape { fn draw(&self, s: Surface); fn bounding_box(&self) -> BoundingBox; }
# fn do_draw_circle(s: Surface, c: Circle) { }
struct Circle {
    radius: f64,
    center: Point,
}

impl Copy for Circle {}

impl Clone for Circle {
    fn clone(&self) -> Circle { *self }
}
````

## A184

**Question**

```text
What does the symbol epsilon signify within the FIRST and LAST sets?
```

**Reference answer**

```text
It indicates that the matcher can match the empty fragment.
```

**Gold evidence**

`rust-reference/src/macro-ambiguity.md`

```text
FIRST(M) and LAST(M) may also contain a distinguished non-token element ε ("epsilon"), which indicates that M can match the empty fragment.
```

**Answer**

```text
The symbol epsilon ($\varepsilon$) indicates that the matcher $M$ can match the empty fragment [S3].
```

**Cited passages**

[S3] `rust-reference/src/macro-ambiguity.md`

```text
do not respect the behaviour may become invalid in a future edition of Rust. See the [tracking issue].**

r[macro.ambiguity.sets]
### FIRST and FOLLOW, informally

r[macro.ambiguity.sets.intro]
A given matcher M maps to three sets: FIRST(M), LAST(M) and FOLLOW(M).

Each of the three sets is made up of tokens. FIRST(M) and LAST(M) may also contain a distinguished non-token element ε ("epsilon"), which indicates that M can match the empty fragment. (But FOLLOW(M) is always just a set of tokens.)

Informally:

r[macro.ambiguity.sets.first]
  * FIRST(M): collects the tokens potentially used first when matching a fragment to M.

r[macro.ambiguity.sets.last]
  * LAST(M): collects the tokens potentially used last when matching a fragment to M.

r[macro.ambiguity.sets.follow]
  * FOLLOW(M): the set of tokens allowed to follow immediately after some fragment matched by M.
```

## A185

**Question**

```text
What rationale does the clippy expect attribute provide for the Event enum variant in streamable_http_client.rs?
```

**Reference answer**

```text
reason = "the event is short-lived and boxing would add allocation in the event loop"
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
reason = "the event is short-lived and boxing would add allocation in the event loop
```

**Answer**

```text
The clippy expect attribute states that the event is short-lived and boxing would add allocation in the event loop [S2].
```

**Cited passages**

[S2] `rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
config.response_limits(),
                )
                .await
                .map_err(WorkerQuitReason::fatal_context(
                    "send initialized notification",
                ))?
                .expect_accepted_or_json::<C::Error>()
                .map_err(WorkerQuitReason::fatal_context(
                    "process initialized notification response",
                ))?;
            let _ = initialized_notification.responder.send(Ok(()));
        }
        #[expect(
            clippy::large_enum_variant,
            reason = "the event is short-lived and boxing would add allocation in the event loop"
        )]
        enum Event<C: StreamableHttpClient> {
            ClientMessage(WorkerSendRequest<StreamableHttpClientWorker<C>>),
            ControlMessage(WorkerSendRequest<StreamableHttpClientWorker<C>>),
            StartPost(WorkerSendRequest<StreamableHttpClientWorker<C>>),
            PostResult(PostResult<C>),
            RecoveryTimeout,
            ServerMessage(ServerJsonRpcMessage),
            StreamResult {
                request_id: Option<RequestId>,
                result: Result<(), StreamableHttpError<C::Error>>,
            },
        }
        let mut streams = tokio::task::JoinSet::new();
        let mut pending_stream_response_ids = HashSet::new();
        let mut request_stream_cancellations =
            HashMap::<RequestId, Arc<RequestCancellationRegistration>>::new();
```

## A186

**Question**

```text
What type is used for the uri_template field in the ResourceTemplate struct?
```

**Reference answer**

```text
The uri_template field in the ResourceTemplate struct is of type String (representing an RFC 6570 URI template).
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/resource.rs`

```text
pub uri_template: String,
```

**Answer**

```text
The type used for the `uri_template` field in the `ResourceTemplate` struct is `String` [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model/resource.rs`

```text
pub fn with_annotations(mut self, annotations: Annotations) -> Self {
        self.annotations = Some(annotations);
        self
    }
}

/// A template description for resources available on the server (spec `ResourceTemplate`).
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
pub struct ResourceTemplate {
    /// An RFC 6570 URI template for constructing resource URIs.
    pub uri_template: String,
    /// The programmatic name of the resource template.
    pub name: String,
    /// Optional human-readable display title.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Optional description of what this template is for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The MIME type for resources matching this template, if uniform.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
    /// Optional set of icons the client may display for this template.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icons: Option<Vec<Icon>>,
    /// Optional protocol-level metadata for this resource template.
    #[serde(rename = "_meta", skip_serializing_if = "Option::is_none")]
    pub meta: Option<MetaObject>,
    /// Optional annotations describing how the client should use this template.
    #[serde(skip_serializing_if = "Option::is_none")]
pub annotations: Option<Annotations>,
}
impl ResourceTemplate {
```

## A187

**Question**

```text
Why is the ModelPreferences struct considered obsolete, and what deprecates it?
```

**Reference answer**

```text
The ModelPreferences struct is deprecated by SEP-2577 and is scheduled for removal in an upcoming version.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
Sampling is deprecated by SEP-2577 and will be removed in a future release. See https://github.com/modelcontextprotocol/modelcontextprotocol/pull/2577
```

**Answer**

```text
The `ModelPreferences` struct is considered obsolete because sampling is deprecated and will be removed in a future release [S1]. It is deprecated by SEP-2577 [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model.rs`

```text
/// This allows servers to express their preferences for which model to use
/// and how to balance different priorities when the client has multiple
/// model options available.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
#[deprecated(
    since = "2.0.0",
    note = "Sampling is deprecated by SEP-2577 and will be removed in a future release. See https://github.com/modelcontextprotocol/modelcontextprotocol/pull/2577"
)]
pub struct ModelPreferences {
    /// Specific model names or families to prefer (e.g., "claude", "gpt")
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hints: Option<Vec<ModelHint>>,
    /// Priority for cost optimization (0.0 to 1.0, higher = prefer cheaper models)
    #[serde(
        default,
        deserialize_with = "serde_impl::json_float::option_f32",
        skip_serializing_if = "Option::is_none"
    )]
    pub cost_priority: Option<f32>,
    /// Priority for speed/latency (0.0 to 1.0, higher = prefer faster models)
    #[serde(
        default,
        deserialize_with = "serde_impl::json_float::option_f32",
        skip_serializing_if = "Option::is_none"
    )]
    pub speed_priority: Option<f32>,
    /// Priority for intelligence/capability (0.0 to 1.0, higher = prefer more capable models)
    #[serde(
        default,
        deserialize_with = "serde_impl::json_float::option_f32",
        skip_serializing_if = "Option::is_none"
    )]
    pub intelligence_priority: Option<f32>,
}
impl ModelPreferences {
    /// Create a new default ModelPreferences.
pub fn new() -> Self {
        Self {
            hints: None,
            cost_priority: None,
            speed_priority: None,
            intelligence_priority: None,
        }
    }

    /// Set hints for model selection.
```

## A188

**Question**

```text
What is the default maximum size for an individual SSE event in the Streamable HTTP clients?
```

**Reference answer**

```text
The default maximum size for an individual SSE event is 16 MiB (represented by DEFAULT_MAX_SSE_EVENT_SIZE, with json response at 16 MiB and error response at 64 KiB, while the text mentions 'The defaults are 16 MiB per SSE event').
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
The defaults are 16 MiB per SSE event, 16 MiB per JSON response, and 64 KiB
/// per HTTP diagnostic pre
```

**Answer**

```text
The default maximum size for an individual SSE event is 16 MiB [S3][S9].
```

**Cited passages**

[S3] `rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
fn default() -> Self {
        Self {
            max_sse_event_size: DEFAULT_MAX_SSE_EVENT_SIZE,
            max_json_response_size: 16 * 1024 * 1024,
            max_error_response_size: 64 * 1024,
        }
    }
}

/// HTTP backend used by [`StreamableHttpClientTransport`].
///
/// The built-in reqwest and Unix socket clients enforce [`StreamableHttpResponseLimits`]
/// (defaulting to 16 MiB per complete JSON response, 64 KiB per HTTP diagnostic
/// prefix, and 16 MiB per SSE event). Limits count bytes before parsing (after
/// decompression, when enabled in reqwest). Oversized
/// JSON bodies are rejected rather than truncated and parsed (reqwest JSON 5xx
/// failures retain HTTP status metadata), while non-JSON error bodies retain at
/// most the diagnostic prefix so legacy discovery fallback still succeeds.
/// These are size limits, not timeouts for servers that stop sending data.
///
/// Custom implementations that parse SSE responses must override
/// [`Self::post_message_with_max_sse_event_size`] and
/// [`Self::get_stream_with_max_sse_event_size`] to enforce the transport's
/// configured event-size limit.
/// Implementations that buffer JSON or HTTP error responses must also override
```

[S9] `rmcp/crates/rmcp/src/transport/common/client_side_sse.rs`

```text
use std::{
    pin::Pin,
    sync::Arc,
    task::{Poll, ready},
    time::Duration,
};

use bytes::Bytes;
use futures::{Stream, StreamExt, stream::BoxStream};
use sse_stream::{Error as SseError, Sse, SseStream};
use thiserror::Error;

use crate::model::ServerJsonRpcMessage;

pub type BoxedSseResponse = BoxStream<'static, Result<Sse, SseError>>;

/// Maximum raw size of one SSE event accepted from a remote server.
pub(crate) const DEFAULT_MAX_SSE_EVENT_SIZE: usize = 16 * 1024 * 1024;

#[derive(Debug, Error)]
enum BoundedSseStreamError {
    #[error(transparent)]
    Source(Box<dyn std::error::Error + Send + Sync>),
    #[error("SSE event exceeded the maximum size of {max_size} bytes")]
    EventTooLarge { max_size: usize },
}

#[derive(Debug)]
```

## A189

**Question**

```text
What type represents the size field in the Resource struct?
```

**Reference answer**

```text
The size field is represented as an optional 64-bit unsigned integer.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/resource.rs`

```text
pub size: Option<u64>,
```

**Answer**

```text
The size field in the Resource struct is represented by `Option<u64>` [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model/resource.rs`

```text
pub struct Resource {
    /// The URI of this resource (e.g. `file:///path/to/file`).
    pub uri: String,
    /// The programmatic name of the resource.
    pub name: String,
    /// Optional human-readable display title.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Optional description of what this resource represents.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The MIME type of this resource, if known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
    /// The size of the raw resource content in bytes (before base64/tokenization), if known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    /// Optional set of icons the client may display for this resource.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icons: Option<Vec<Icon>>,
    /// Optional protocol-level metadata for this resource.
```

## A190

**Question**

```text
Which task statuses are considered terminal according to the TaskStatus implementation?
```

**Reference answer**

```text
The terminal statuses are completed, failed, and cancelled.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/task.rs`

```text
Returns `true` for terminal statuses (`completed`, `failed`, `cancelled`).
```

**Answer**

```text
According to the TaskStatus implementation, the terminal statuses are completed, failed, and cancelled [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model/task.rs`

```text
pub enum TaskStatus {
    /// The request is currently being processed.
    #[default]
    Working,
    /// The server needs input from the client before the task can proceed.
    InputRequired,
    /// The request completed successfully and the result is available.
    /// This includes tool calls that returned results with `isError: true`.
    Completed,
    /// The request failed due to a JSON-RPC error during execution.
    Failed,
    /// The request was cancelled before completion.
    Cancelled,
}
impl TaskStatus {
    /// Returns `true` for terminal statuses (`completed`, `failed`, `cancelled`).
pub fn is_terminal(&self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Cancelled)
    }
}

/// Operational metadata about ongoing work (spec `Task`, SEP-2663).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
```

## A191

**Question**

```text
What is the constant string value associated with CallToolRequestMethod?
```

**Reference answer**

```text
const_string!(CallToolRequestMethod = "tools/call");
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
const_string!(CallToolRequestMethod = "tools/call");
```

**Answer**

```text
The constant string value associated with CallToolRequestMethod is "tools/call" [S3].
```

**Cited passages**

[S3] `rmcp/crates/rmcp/src/model.rs`

```text
pub fn into_typed<T>(self) -> Result<T, serde_json::Error>
    where
        T: DeserializeOwned,
    {
        let raw_text = match (self.structured_content, &self.content.first()) {
            (Some(value), _) => return serde_json::from_value(value),
            (None, Some(contents)) => {
                if let Some(text) = contents.as_text() {
                    let text = &text.text;
                    Some(text)
                } else {
                    None
                }
            }
            (None, None) => None,
        };
        if let Some(text) = raw_text {
            return serde_json::from_str(text);
        }
        serde_json::from_value(serde_json::Value::Null)
    }
}

const_string!(ListToolsRequestMethod = "tools/list");
/// Request to list all available tools from a server
pub type ListToolsRequest = RequestOptionalParam<ListToolsRequestMethod, PaginatedRequestParams>;

paginated_result!(
    ListToolsResult {
        tools: Vec<Tool>
    }
);

const_string!(CallToolRequestMethod = "tools/call");
/// Parameters for calling a tool provided by an MCP server.
///
/// Contains the tool name and optional arguments needed to execute
/// the tool operation.
```

## A192

**Question**

```text
When does parsing a response body as a JSON-RPC error give None?
```

**Reference answer**

```text
Attempts to parse `body` as a JSON-RPC error message. Returns `None` if the body is not parseable or is not a `JsonRpcMessage::Error`.
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/common/reqwest/streamable_http_client.rs`

```text
/// Attempts to parse `body` as a JSON-RPC error message.
/// Returns `None` if the body is not parseable or is not a `JsonRpcMessage::Error`.
fn parse_json_rpc_error(body: &str) -> Option<ServerJsonRpcMessage> {
```

**Answer**

```text
Parsing a response body as a JSON-RPC error gives `None` when the body is a non-error body [S5].
```

**Cited passages**

[S5] `rmcp/crates/rmcp/src/transport/common/reqwest/streamable_http_client.rs`

```text
fn parse_json_rpc_error_rejects_non_error_bodies(#[case] body: &str) {
        assert!(parse_json_rpc_error(body).is_none());
    }

    #[tokio::test]
```

## A193

**Question**

```text
According to the codebase, which SEP deprecates Roots, and which SEP governs request association for HTTP sessions?
```

**Reference answer**

```text
Roots is deprecated by SEP-2577, and SEP-2260 covers request association for HTTP sessions.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
Roots is deprecated by SEP-2577 and will be removed in a future release. See https://github.com/modelcontextprotocol/modelcontextprotocol/pull/2577
```

`rmcp/crates/rmcp/src/transport/streamable_http_server/session.rs`

```text
Server-initiated requests issued while handling a client request carry an
```

**Answer**

```text
According to the codebase, Roots is deprecated by SEP-2577 [S1]. Request association for HTTP sessions is governed by SEP-2260 [S3][S8].
```

**Cited passages**

[S1] `rmcp/README.md`

```text
, [`examples/servers/src/elicitation_enum_inference.rs`](examples/servers/src/elicitation_enum_inference.rs) (enum forms)

---

## Roots

> **Deprecated (SEP-2577):** Roots is deprecated and will be removed in a future release. It remains fully functional for now. See [SEP-2577](https://github.com/modelcontextprotocol/modelcontextprotocol/pull/2577).

Roots tell servers which directories or projects the client is working in. A root is a URI (typically `file://`) pointing to a workspace or repository. Servers can query roots to know where to look for files and how to scope their work.

**MCP Spec:** [Roots](https://modelcontextprotocol.io/specification/2026-07-28/client/roots)
```

[S3] `rmcp/crates/rmcp/src/service.rs`

```text
fn enforce_peer_request_association(
        _peer_request: &Self::PeerReq,
        _peer_info: Option<&Self::PeerInfo>,
        _association: PeerRequestAssociation,
    ) -> Result<(), McpError> {
        Ok(())
    }
}

/// How an inbound peer request relates to this side's in-flight outbound
/// requests (SEP-2260).
///
/// SEP-2260 defines no wire field for association, so only stream-separating
/// transports (streamable HTTP) can observe it; other transports yield
/// [`Self::Unknown`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(clippy::exhaustive_enums, reason = "intentionally exhaustive")]
```

[S8] `rmcp/crates/rmcp/src/transport/streamable_http_server/session.rs`

```text
pub enum RestoreOutcome<T> {
    /// The session was just re-created from external state; the caller must
    /// spawn an MCP handler against the returned transport and replay the
    /// `initialize` handshake.
    Restored(T),
    /// The session was already present in memory (e.g. a concurrent request
    /// already restored it). The caller should proceed as if `has_session`
    /// had returned `true` — no further action is required.
    AlreadyPresent,
    /// This session manager does not support external-store restore.
    /// The caller should fall through to the normal 404 response.
    NotSupported,
}

/// Controls how MCP sessions are created, validated, and closed.
///
/// The `StreamableHttpService` calls into this
/// trait for every HTTP request that carries (or should carry) a session ID.
///
/// See the [module-level docs](self) for background on sessions.
///
/// # SEP-2260 request association
///
/// Server-initiated requests issued while handling a client request carry an
/// [`OriginatingRequestId`](crate::service::OriginatingRequestId) marker in
```

## A194

**Question**

```text
What happens to the cached tool list when a change notification is processed?
```

**Reference answer**

```text
The client's cached tools/list response is invalidated regardless of whether the notification goes through a subscription or the callback.
```

**Gold evidence**

`rmcp/crates/rmcp/src/handler/client.rs`

```text
The client's cached `tools/list` response is invalidated on either
        /// path.
```

**Answer**

```text
When a change notification is processed, the client's cached tool list response is invalidated [S2]. Specifically, list change notifications discard every cached page of the tool list [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/service/client.rs`

```text
async fn list_change_notification_discards_every_cached_page() {
        let peer = disconnected_peer();
        for cursor in [None, Some("page-a".into()), Some("page-b".into())] {
            let params =
                cursor.map(|cursor| PaginatedRequestParams::default().with_cursor(Some(cursor)));
            let key = list_response_cache_key(TOOL_LIST_CACHE_PREFIX, &params);
            peer.cache_response(
                key,
                ServerResult::ListToolsResult(tools_result(Some(5_000), Some(CacheScope::Public))),
                Some(5_000),
                Some(CacheScope::Public),
            )
            .await;
        }

        peer.invalidate_tool_cache().await;

        for cursor in [None, Some("page-a".into()), Some("page-b".into())] {
            let params =
                cursor.map(|cursor| PaginatedRequestParams::default().with_cursor(Some(cursor)));
            let key = list_response_cache_key(TOOL_LIST_CACHE_PREFIX, &params);
            assert!(peer.cached_response(&key).await.is_none());
        }
    }

    #[tokio::test]
```

[S2] `rmcp/crates/rmcp/src/handler/client.rs`

```text
std::future::ready(())
        }
        fn on_logging_message(
            &self,
            params: LoggingMessageNotificationParam,
            context: NotificationContext<RoleClient>,
        ) -> impl Future<Output = ()> + MaybeSendFuture + '_ {
            std::future::ready(())
        }
        fn on_resource_updated(
            &self,
            params: ResourceUpdatedNotificationParam,
            context: NotificationContext<RoleClient>,
        ) -> impl Future<Output = ()> + MaybeSendFuture + '_ {
            std::future::ready(())
        }
        /// Called for a `notifications/resources/list_changed` notification that
        /// is not routed to a [`Subscription`](crate::service::Subscription).
        ///
        /// See [`Self::on_tool_list_changed`]: on a `2026-07-28` connection,
        /// request it with [`Peer::listen`](crate::service::Peer::listen) and
        /// [`SubscriptionFilterBuilder::resources_list_changed`](crate::model::SubscriptionFilterBuilder::resources_list_changed).
        /// Notifications routed to that subscription are not delivered here. The
        /// cached resource list is invalidated on either path.
        fn on_resource_list_changed(
            &self,
context: NotificationContext<RoleClient>,
        ) -> impl Future<Output = ()> + MaybeSendFuture + '_ {
            std::future::ready(())
        }
        /// Called for a `notifications/tools/list_changed` notification that is
        /// not routed to a [`Subscription`](crate::service::Subscription).
        ///
        /// On a `2026-07-28` connection, a server sends list-changed
        /// notifications on a listen stream that requested them. Open one with
        /// [`Peer::listen`](crate::service::Peer::listen) and a filter built with
        /// [`SubscriptionFilterBuilder::tools_list_changed`](crate::model::SubscriptionFilterBuilder::tools_list_changed),
        /// then read the notifications from the returned subscription.
        /// Notifications routed to a subscription are not delivered to this
        /// callback, so it mainly sees notifications without a matching
        /// subscription: from servers on earlier protocol versions, or from
        /// servers that send them unscoped.
        ///
        /// The client's cached `tools/list` response is invalidated on either
/// path. See `examples/clients/src/subscriptions_streamhttp.rs`.
        fn on_tool_list_changed(
            &self,
            context: NotificationContext<RoleClient>,
        ) -> impl Future<Output = ()> + MaybeSendFuture + '_ {
            std::future::ready(())
        }
        /// Called for a `notifications/prompts/list_changed` notification that is
        /// not routed to a [`Subscription`](crate::service::Subscription).
        ///
        /// See [`Self::on_tool_list_changed`]: on a `2026-07-28` connection,
        /// request it with [`Peer::listen`](crate::service::Peer::listen) and
        /// [`SubscriptionFilterBuilder::prompts_list_changed`](crate::model::SubscriptionFilterBuilder::prompts_list_changed).
        /// Notifications routed to that subscription are not delivered here. The
        /// cached prompt list is invalidated on either path.
        fn on_prompt_list_changed(
            &self,
            context: NotificationContext<RoleClient>,
        ) -> impl Future<Output = ()> + MaybeSendFuture + '_ {
            std::future::ready(())
        }
        fn on_subscriptions_acknowledged(
            &self,
            params: SubscriptionsAcknowledgedNotificationParams,
```

## A195

**Question**

```text
What behavior results if execution unwinds out of inline assembly code, and how does the compiler generally treat the instructions within such assembly code due to rules like black-box execution?
```

**Reference answer**

```text
Behavior is undefined if execution unwinds out of the assembly code (or if it calls a function that unwinds). Furthermore, the compiler must treat the assembly code as a black box and cannot assume that the instructions in the assembly code are the ones that will actually end up executed.
```

**Gold evidence**

`rust-reference/src/inline-assembly.md`

```text
Behavior is undefined if execution unwinds out of the assembly code.
```

`rust-reference/src/inline-assembly.md`

```text
This effectively means that the compiler must treat the assembly code as a black box and only take the interface specification into account, not the instructions themselves.
```

**Answer**

```text
Behavior is undefined if execution unwinds out of the assembly code [S1]. 
Due to rules like black-box execution, the compiler cannot assume that the instructions in the assembly code are the ones that will actually end up executed [S1]. 
Instead, the compiler must treat the assembly code as a black box and only take the interface specification into account, rather than the instructions themselves [S1].
```

**Cited passages**

[S1] `rust-reference/src/inline-assembly.md`

````text
= "x86_64"))] core::compile_error!("Test not supported on this arch");
```

r[asm.rules]
## Rules for inline assembly

r[asm.rules.intro]
To avoid undefined behavior, these rules must be followed when using function-scope inline assembly (`asm!`):

r[asm.rules.reg-not-input]
- Any registers not specified as inputs will contain an undefined value on entry to the assembly code.
  - An "undefined value" in the context of inline assembly means that the register can (non-deterministically) have any one of the possible values allowed by the architecture. Notably it is not the same as an LLVM `undef` which can have a different value every time you read it (since such a concept does not exist in assembly code).

r[asm.rules.reg-not-output]
- Any registers not specified as outputs must have the same value upon exiting the assembly code as they had on entry, otherwise behavior is undefined.
  - This only applies to registers which can be specified as an input or output. Other registers follow target-specific rules.
  - Note that a `lateout` may be allocated to the same register as an `in`, in which case this rule does not apply. Code should not rely on this however since it depends on the results of register allocation.

r[asm.rules.unwind]
- Behavior is undefined if execution unwinds out of the assembly code.
  - This also applies if the assembly code calls a function which then unwinds.

r[asm.rules.mem-same-as-ffi]
- The set of memory locations that assembly code is allowed to read and write are the same as those allowed for an FFI function.
  - If the `readonly` option is set, then only memory reads are allowed.
  - If the `nomem` option is set then no reads or writes to memory are allowed.
  - These rules do not apply to memory which is private to the assembly code, such as stack space allocated within it.

r[asm.rules.black-box]
- The compiler cannot assume that the instructions in the assembly code are the ones that will actually end up executed.
  - This effectively means that the compiler must treat the assembly code as a black box and only take the interface specification into account, not the instructions themselves.
  - Runtime code patching is allowed, via target-specific mechanisms.
  - However there is no guarantee that each block of assembly code in the source directly corresponds to a single instance of instructions in the object file; the compiler is free to duplicate or deduplicate the assembly code in `asm!` blocks.

r[asm.rules.stack-below-sp]
- Unless the `nostack` option is set, assembly code is allowed to use stack space below the stack pointer.
  - On entry to the assembly code the stack pointer is guaranteed to be suitably aligned (according to the target ABI) for a function call.
  - You are responsible for making sure you don't overflow the stack (e.g. use stack probing to ensure you hit a guard page).
  - You should adjust the stack pointer when allocating stack memory as required by the target ABI.
  - The stack pointer must be restored to its original value before leaving the assembly code.

r[asm.rules.stack-above-sp]
- Unless the `nostack` option is set, assembly code is allowed to modify the caller's stack frame when the target ABI requires storing certain values in the caller's frame (e.g., when saving the `lr` on PowerPC64).
````

## A196

**Question**

```text
Which data type represents the outcome of the `resources/directory/read` operation?
```

**Reference answer**

```text
The ReadResourceDirectoryResult type is an alias for ListResourcesResult.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
pub type ReadResourceDirectoryResult = ListResourcesResult;
```

**Answer**

```text
The outcome of the `resources/directory/read` operation is represented by the `ReadResourceDirectoryResult` data type, which is the same shape as `resources/list` and is carried as `ServerResult::ListResourcesResult` [S1][S2].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model.rs`

```text
fn meta_mut(&mut self) -> &mut Option<RequestMetaObject> {
        &mut self.meta
    }
}

/// Request to list the direct children of a directory resource.
pub type ReadResourceDirectoryRequest =
    Request<ReadResourceDirectoryRequestMethod, ReadResourceDirectoryRequestParams>;

/// Result of `resources/directory/read`.
///
/// Same shape as `resources/list`, so the untagged [`ServerResult`] carries
/// it as [`ServerResult::ListResourcesResult`].
pub type ReadResourceDirectoryResult = ListResourcesResult;

// =============================================================================
// MESSAGE TYPE UNIONS
```

[S2] `rmcp/crates/rmcp/src/service/client.rs`

```text
pub async fn read_resource_directory(
        &self,
        params: ReadResourceDirectoryRequestParams,
    ) -> Result<ReadResourceDirectoryResult, ServiceError> {
        let declared = self
            .peer_info()
            .is_some_and(|info| info.capabilities.supports_directory_read());
        if !declared {
            return Err(ServiceError::McpError(McpError::method_not_found::<
                ReadResourceDirectoryRequestMethod,
            >()));
        }
        let result = self
            .send_request_cancel_on_drop(ClientRequest::ReadResourceDirectoryRequest(
                ReadResourceDirectoryRequest::new(params),
            ))
            .await?;
        match result {
            ServerResult::ListResourcesResult(result) => Ok(result),
            _ => Err(ServiceError::UnexpectedResponse),
        }
    }

    /// Send one `prompts/get` request and return either a final result or an MRTR
    /// `InputRequiredResult` without driving any follow-up rounds.
```

## A197

**Question**

```text
How are the tools actually invoked on the clients stored in the HashMap after the initialization in main?
```

**Reference**: no reference.

**Answer**

```text
To call tools on the clients stored in a map, the example uses `client.call_tool()` along with `CallToolRequestParams` [S2]. Specifically, it calls the tool named `'git_status'` with arguments set to `{"repo_path": "."}` [S2].
```

**Cited passages**

[S2] `rmcp/examples/clients/src/collection.rs`

```text
/// This example show how to store multiple clients in a map and call tools on them.
/// into_dyn() is used to convert the service to a dynamic service.
/// For example, you can use this to call tools on a service that is running in a different process.
/// or a service that is running in a different machine.
use std::collections::HashMap;

use anyhow::Result;
use rmcp::{
    model::CallToolRequestParams,
    service::ServiceExt,
    transport::{ConfigureCommandExt, TokioChildProcess},
};
use tokio::process::Command;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[tokio::main]
async fn main() -> Result<()> {
    // Initialize logging
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| format!("info,{}=debug", env!("CARGO_CRATE_NAME")).into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let mut clients_map = HashMap::new();
    for idx in 0..10 {
        let client = ()
            .into_dyn()
            .serve(TokioChildProcess::new(Command::new("uvx").configure(
                |cmd| {
                    cmd.arg("mcp-client-git");
                },
            ))?)
            .await?;
        clients_map.insert(idx, client);
    }

    for (_, client) in clients_map.iter() {
        // Initialize
        let _server_info = client.peer_info();

        // List tools
        let _tools = client.list_tools(Default::default()).await?;

        // Call tool 'git_status' with arguments = {"repo_path": "."}
        let _tool_result = client
            .call_tool(
                CallToolRequestParams::new("git_status").with_arguments(
```

## A198

**Question**

```text
Which URI is used when reading a file under a skill's root, the advertised one or the comparison key?
```

**Reference answer**

```text
Comparison key for a file under this skill's root. Reads use the advertised URI.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/skill.rs`

```text
/// Comparison key for a file under this skill's root. Reads use the advertised URI.
fn manifest_resource_key(skill_uri: &str, resource_uri: &str) -> Option<String> {
```

**Answer**

```text
Reads use the advertised URI [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model/skill.rs`

```text
fn is_valid_skill_name(name: &str) -> bool {
    let mut needs_alphanumeric = true;
    for (index, ch) in name.nfkc().enumerate() {
        if index >= 64 {
            return false;
        }
        match get_general_category(ch) {
            GeneralCategory::LowercaseLetter
            | GeneralCategory::ModifierLetter
            | GeneralCategory::OtherLetter
            | GeneralCategory::DecimalNumber
            | GeneralCategory::LetterNumber
            | GeneralCategory::OtherNumber => needs_alphanumeric = false,
            _ if ch == '-' && !needs_alphanumeric => needs_alphanumeric = true,
            _ => return false,
        }
    }
    !needs_alphanumeric
}

/// Comparison key for a file under this skill's root. Reads use the advertised URI.
fn manifest_resource_key(skill_uri: &str, resource_uri: &str) -> Option<String> {
    // Keep the trailing slash to distinguish a child from a sibling whose
    // directory name merely starts with the skill's name, under any scheme.
    let root = skill_uri.strip_suffix(SKILL_MD)?;
    let relative = resource_uri.strip_prefix(root)?;
    let (path, suffix) = relative.split_at(relative.find(['?', '#']).unwrap_or(relative.len()));
    let path = normalize_percent_encoding(path);
    let mut segments = path.split('/');
    // An empty or dot-segment leaf resolves to a directory.
    let file = segments.next_back()?;
    if matches!(file, "" | "." | "..") {
        return None;
    }
    let mut resolved = Vec::new();
    for segment in segments {
        match segment {
            "." => {}
            ".." => {
                resolved.pop()?;
            }
            _ => resolved.push(segment),
        }
    }
    resolved.push(file);
    let mut key = resolved.join("/");
```

## A199

**Question**

```text
According to the codebase, which SEP deprecates Roots, and which SEP governs request association for HTTP sessions?
```

**Reference answer**

```text
Roots is deprecated by SEP-2577, and SEP-2260 covers request association for HTTP sessions.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
Roots is deprecated by SEP-2577 and will be removed in a future release. See https://github.com/modelcontextprotocol/modelcontextprotocol/pull/2577
```

`rmcp/crates/rmcp/src/transport/streamable_http_server/session.rs`

```text
Server-initiated requests issued while handling a client request carry an
```

**Answer**

```text
Roots is deprecated by SEP-2577 [S1]. SEP-2260 governs request association for HTTP sessions [S3][S8].
```

**Cited passages**

[S1] `rmcp/README.md`

```text
, [`examples/servers/src/elicitation_enum_inference.rs`](examples/servers/src/elicitation_enum_inference.rs) (enum forms)

---

## Roots

> **Deprecated (SEP-2577):** Roots is deprecated and will be removed in a future release. It remains fully functional for now. See [SEP-2577](https://github.com/modelcontextprotocol/modelcontextprotocol/pull/2577).

Roots tell servers which directories or projects the client is working in. A root is a URI (typically `file://`) pointing to a workspace or repository. Servers can query roots to know where to look for files and how to scope their work.

**MCP Spec:** [Roots](https://modelcontextprotocol.io/specification/2026-07-28/client/roots)
```

[S3] `rmcp/crates/rmcp/src/service.rs`

```text
fn enforce_peer_request_association(
        _peer_request: &Self::PeerReq,
        _peer_info: Option<&Self::PeerInfo>,
        _association: PeerRequestAssociation,
    ) -> Result<(), McpError> {
        Ok(())
    }
}

/// How an inbound peer request relates to this side's in-flight outbound
/// requests (SEP-2260).
///
/// SEP-2260 defines no wire field for association, so only stream-separating
/// transports (streamable HTTP) can observe it; other transports yield
/// [`Self::Unknown`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(clippy::exhaustive_enums, reason = "intentionally exhaustive")]
```

[S8] `rmcp/crates/rmcp/src/transport/streamable_http_server/session.rs`

```text
pub enum RestoreOutcome<T> {
    /// The session was just re-created from external state; the caller must
    /// spawn an MCP handler against the returned transport and replay the
    /// `initialize` handshake.
    Restored(T),
    /// The session was already present in memory (e.g. a concurrent request
    /// already restored it). The caller should proceed as if `has_session`
    /// had returned `true` — no further action is required.
    AlreadyPresent,
    /// This session manager does not support external-store restore.
    /// The caller should fall through to the normal 404 response.
    NotSupported,
}

/// Controls how MCP sessions are created, validated, and closed.
///
/// The `StreamableHttpService` calls into this
/// trait for every HTTP request that carries (or should carry) a session ID.
///
/// See the [module-level docs](self) for background on sessions.
///
/// # SEP-2260 request association
///
/// Server-initiated requests issued while handling a client request carry an
/// [`OriginatingRequestId`](crate::service::OriginatingRequestId) marker in
```

## A200

**Question**

```text
What happens when a replaced subscriber is dropped on wake?
```

**Reference answer**

```text
The replaced subscriber's drop must not unregister the replacement.
```

**Gold evidence**

`rmcp/crates/rmcp/src/handler/client/progress.rs`

```text
// The replaced subscriber's drop must not unregister the replacement.
```

**Answer**

```text
When a replaced subscriber is dropped on wake, the replaced subscriber's drop must not unregister the replacement [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/handler/client/progress.rs`

```text
fn dropping_a_subscriber_unregisters_it_without_a_runtime() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("build runtime");
        let dispatcher = ProgressDispatcher::new();
        let token = ProgressToken(NumberOrString::Number(1));
        let subscriber = runtime.block_on(dispatcher.subscribe(token.clone()));
        assert!(dispatcher.dispatcher.read().unwrap().contains_key(&token));

        // Dropped outside of any Tokio runtime context.
        drop(subscriber);
        assert!(dispatcher.dispatcher.read().unwrap().is_empty());
    }

    #[test]
fn clear_tolerates_a_subscriber_dropped_on_wake() {
        assert_completes(|| {
            let dispatcher = ProgressDispatcher::new();
            let token = ProgressToken(NumberOrString::Number(1));
            let task = DropOnWake::new(subscribe(&dispatcher, &token));
            task.watch_own();

            dispatcher.clear().now_or_never().unwrap();
            assert!(task.dropped());
            assert!(dispatcher.dispatcher.read().unwrap().is_empty());
        });
    }

    #[test]
fn unsubscribe_tolerates_a_subscriber_dropped_on_wake() {
        assert_completes(|| {
            let dispatcher = ProgressDispatcher::new();
            let token = ProgressToken(NumberOrString::Number(1));
            let task = DropOnWake::new(subscribe(&dispatcher, &token));
            task.watch_own();

            dispatcher.unsubscribe(&token).now_or_never().unwrap();
            assert!(task.dropped());
            assert!(dispatcher.dispatcher.read().unwrap().is_empty());
        });
    }

    #[test]
fn resubscribe_tolerates_the_replaced_subscriber_dropped_on_wake() {
        assert_completes(|| {
            let dispatcher = ProgressDispatcher::new();
            let token = ProgressToken(NumberOrString::Number(1));
            let task = DropOnWake::new(subscribe(&dispatcher, &token));
            task.watch_own();

            let _replacement = subscribe(&dispatcher, &token);
            assert!(task.dropped());
            // The replaced subscriber's drop must not unregister the replacement.
            let registry = dispatcher.dispatcher.read().unwrap();
            assert!(
                registry
                    .get(&token)
                    .is_some_and(|sender| !sender.is_closed())
            );
        });
    }

    #[test]
fn subscriber_drop_tolerates_another_subscriber_dropped_on_wake() {
        assert_completes(|| {
            let dispatcher = ProgressDispatcher::new();
            let first = ProgressToken(NumberOrString::Number(1));
            let second = ProgressToken(NumberOrString::Number(2));
            let mut subscriber = subscribe(&dispatcher, &first);
            let task = DropOnWake::new(subscribe(&dispatcher, &second));
            task.watch(&mut subscriber);

            drop(subscriber);
            assert!(task.dropped());
            assert!(dispatcher.dispatcher.read().unwrap().is_empty());
        });
    }

    /// A caller's writer that drops a subscriber it owns once the subscribed token is
    /// written, which a `Debug` that formats the registry in place does under the lock.
```

## A201

**Question**

```text
Which check is performed first in the verify method to avoid unnecessary hashing?
```

**Reference answer**

```text
Compare the size first, so a wrong length is reported without hashing.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/skill.rs`

```text
Compare the size first, so a wrong length is reported without hashing.
```

**Answer**

```text
The size is compared first so that a wrong length can be reported without hashing [S3].
```

**Cited passages**

[S3] `rmcp/crates/rmcp/src/model/skill.rs`

```text
pub fn from_bytes(uri: impl Into<String>, bytes: &[u8]) -> Self {
        Self::new(uri, sha256_digest(bytes), bytes.len() as u64)
    }

    /// Check that `bytes` has the size and digest this entry promises.
    ///
    /// Compare the size first, so a wrong length is reported without hashing.
    /// Whether the frontmatter in the bytes matches `skills/get` is the host's
    /// check, not this one.
pub fn verify(&self, bytes: &[u8]) -> Result<(), SkillIntegrityError> {
        let size = bytes.len() as u64;
        if size != self.size {
            return Err(SkillIntegrityError::Size {
                uri: self.uri.clone(),
                expected: self.size,
                actual: size,
            });
        }
        let digest = sha256_digest(bytes);
        if digest != self.digest {
            return Err(SkillIntegrityError::Digest {
                uri: self.uri.clone(),
                expected: self.digest.clone(),
                actual: digest,
            });
        }
        Ok(())
    }
}

/// The `sha256:` digest of `bytes` in the form the spec requires.
pub fn sha256_digest(bytes: &[u8]) -> String {
    use std::fmt::Write;

    use sha2::{Digest, Sha256};

    let hash = Sha256::digest(bytes);
    let mut digest = String::with_capacity(7 + 64);
    digest.push_str("sha256:");
    for byte in hash {
        write!(digest, "{byte:02x}").expect("writing to a String cannot fail");
    }
    digest
}

/// File bytes that do not match the manifest entry.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
```

## A202

**Question**

```text
What does the CallToolRequestParams struct represent?
```

**Reference answer**

```text
Parameters for calling a tool provided by an MCP server.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
/// Parameters for calling a tool provided by an MCP server.
```

**Answer**

```text
The `CallToolRequestParams` struct represents parameters for a request to call a specific tool [S1][S3].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model.rs`

```text
pub struct CallToolRequestParams {
    /// Protocol-level metadata for this request (SEP-1319)
    #[serde(rename = "_meta", default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<RequestMetaObject>,
    /// The name of the tool to call
    pub name: Cow<'static, str>,
    /// Arguments to pass to the tool (must match the tool's input schema)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arguments: Option<JsonObject>,
    /// Client responses to server-initiated input requests from a previous
    /// [`InputRequiredResult`]. Present only when retrying after an incomplete result.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_responses: Option<InputResponses>,
    /// Opaque request state echoed back from a previous [`InputRequiredResult`].
    /// Clients MUST return this value exactly as received.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_state: Option<String>,
}
impl CallToolRequestParams {
    /// Creates a new `CallToolRequestParams` with the given tool name.
pub fn new(name: impl Into<Cow<'static, str>>) -> Self {
        Self {
            meta: None,
            name: name.into(),
            arguments: None,
            input_responses: None,
            request_state: None,
        }
    }

    /// Sets the arguments for this tool call.
```

[S3] `rmcp/crates/rmcp/src/model.rs`

```text
fn meta_mut(&mut self) -> &mut Option<RequestMetaObject> {
        &mut self.meta
    }
}

/// Request to call a specific tool
pub type CallToolRequest = Request<CallToolRequestMethod, CallToolRequestParams>;

/// Result of sampling/createMessage (SEP-1577).
/// The result of a sampling/createMessage request containing the generated response.
///
/// This structure contains the generated message along with metadata about
/// how the generation was performed and why it stopped.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
#[deprecated(
    since = "2.0.0",
    note = "Sampling is deprecated by SEP-2577 and will be removed in a future release. See https://github.com/modelcontextprotocol/modelcontextprotocol/pull/2577"
)]
```

## A203

**Question**

```text
Which check is performed first in the verify method to avoid unnecessary hashing?
```

**Reference answer**

```text
Compare the size first, so a wrong length is reported without hashing.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/skill.rs`

```text
Compare the size first, so a wrong length is reported without hashing.
```

**Answer**

```text
In the verify method, the size is compared first so that a wrong length is reported without hashing [S3].
```

**Cited passages**

[S3] `rmcp/crates/rmcp/src/model/skill.rs`

```text
pub fn from_bytes(uri: impl Into<String>, bytes: &[u8]) -> Self {
        Self::new(uri, sha256_digest(bytes), bytes.len() as u64)
    }

    /// Check that `bytes` has the size and digest this entry promises.
    ///
    /// Compare the size first, so a wrong length is reported without hashing.
    /// Whether the frontmatter in the bytes matches `skills/get` is the host's
    /// check, not this one.
pub fn verify(&self, bytes: &[u8]) -> Result<(), SkillIntegrityError> {
        let size = bytes.len() as u64;
        if size != self.size {
            return Err(SkillIntegrityError::Size {
                uri: self.uri.clone(),
                expected: self.size,
                actual: size,
            });
        }
        let digest = sha256_digest(bytes);
        if digest != self.digest {
            return Err(SkillIntegrityError::Digest {
                uri: self.uri.clone(),
                expected: self.digest.clone(),
                actual: digest,
            });
        }
        Ok(())
    }
}

/// The `sha256:` digest of `bytes` in the form the spec requires.
pub fn sha256_digest(bytes: &[u8]) -> String {
    use std::fmt::Write;

    use sha2::{Digest, Sha256};

    let hash = Sha256::digest(bytes);
    let mut digest = String::with_capacity(7 + 64);
    digest.push_str("sha256:");
    for byte in hash {
        write!(digest, "{byte:02x}").expect("writing to a String cannot fail");
    }
    digest
}

/// File bytes that do not match the manifest entry.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
```

## A204

**Question**

```text
What are the field constraints for using the `transparent` representation on a struct or enum?
```

**Reference answer**

```text
The `transparent` representation can only be used on a [`struct`][structs] or an [`enum`][enumerations] with a single variant that has: - any number of fields with size 0 and alignment 1 (e.g. [`PhantomData<T>`]), and - at most one other field.
```

**Gold evidence**

`rust-reference/src/type-layout.md`

```text
The `transparent` representation can only be used on a [`struct`][structs] or an [`enum`][enumerations] with a single variant that has:
- any number of fields with size 0 and alignment 1 (e.g. [`PhantomData<T>`]), and
- at most one other field.
```

**Answer**

```text
The `transparent` representation can only be used on a struct or an enum with a single variant that has any number of fields with size 0 and alignment 1 (such as `PhantomData<T>`), and at most one other field [S1].
```

**Cited passages**

[S1] `rust-reference/src/type-layout.md`

````text
mut u16 = &raw mut e.f2;
> unsafe { mut_ptr.write_unaligned(3) }
> ```

r[layout.repr.transparent]
### The `transparent` representation

r[layout.repr.transparent.constraint-field]
The `transparent` representation can only be used on a [`struct`][structs] or an [`enum`][enumerations] with a single variant that has:
- any number of fields with size 0 and alignment 1 (e.g. [`PhantomData<T>`]), and
- at most one other field.

r[layout.repr.transparent.layout-abi]
Structs and enums with this representation have the same layout and ABI as the only non-size 0 non-alignment 1 field, if present, or unit otherwise.

This is different than the `C` representation because a struct with the `C` representation will always have the ABI of a `C` `struct` while, for example, a struct with the `transparent` representation with a primitive field will have the ABI of the primitive field.

r[layout.repr.transparent.constraint-exclusive]
Because this representation delegates type layout to another type, it cannot be used with any other representation.

[`align_of_val`]: std::mem::align_of_val
[`size_of_val`]: std::mem::size_of_val
[`align_of`]: std::mem::align_of
[`size_of`]: std::mem::size_of
[`Sized`]: std::marker::Sized
[`Copy`]: std::marker::Copy
[dynamically sized types]: dynamically-sized-types.md
[enums]: items/enumerations.md
[field-less enum]: items.enum.fieldless
[field-less enums]: items/enumerations.md#field-less-enum
[field-struct-like variant]: EnumVariantStruct
[fn-abi-compatibility]: ../core/primitive.fn.md#abi-compatibility
[enumerations]: items/enumerations.md
[zero-variant enums]: items/enumerations.md#zero-variant-enums
[undefined behavior]: behavior-considered-undefined.md
[zero sized]: glossary.zst
[zero-sized]: glossary.zst
````

## A205

**Question**

```text
What error is returned if a response has a status of NOT_FOUND and a session was attached?
```

**Reference answer**

```text
If the response status is NOT_FOUND and a session was attached, the function returns a StreamableHttpError::SessionExpired error.
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/common/reqwest/streamable_http_client.rs`

```text
if status == reqwest::StatusCode::NOT_FOUND && session_was_attached {
            return Err(StreamableHttpError::SessionExpired);
        }
```

**Answer**

```text
If a response has a status of NOT_FOUND and a session was attached, `StreamableHttpError::SessionExpired` is returned [S1][S6].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/transport/common/unix_socket.rs`

```text
return Err(StreamableHttpError::InsufficientScope(
                InsufficientScopeError {
                    www_authenticate_header: header_str.to_string(),
                    required_scope: scope,
                },
            ));
        }

        if matches!(status, StatusCode::ACCEPTED | StatusCode::NO_CONTENT) {
            return Ok(StreamableHttpPostResponse::Accepted);
        }

        if status == StatusCode::NOT_FOUND && session_was_attached {
            return Err(StreamableHttpError::SessionExpired);
        }

        let content_length = response
            .headers()
            .get(http::header::CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse::<u64>().ok());
        let content_type = response.headers().get(http::header::CONTENT_TYPE).cloned();
        let session_id = response
            .headers()
            .get(HEADER_SESSION_ID)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string());

        if !status.is_success() {
            let is_json = content_type
                .as_ref()
                .is_some_and(|ct| ct.as_bytes().starts_with(JSON_MIME_TYPE.as_bytes()));
            // Match reqwest: preserve 401/403 status without buffering a full
```

[S6] `rmcp/crates/rmcp/src/transport/common/reqwest/streamable_http_client.rs`

```text
return Err(StreamableHttpError::AuthRequired(AuthRequiredError {
                www_authenticate_header: header,
            }));
        }
        if response.status() == reqwest::StatusCode::FORBIDDEN
            && let Some(header) = response.headers().get(WWW_AUTHENTICATE)
        {
            let header_str = header.to_str().map_err(|_| {
                StreamableHttpError::UnexpectedServerResponse(Cow::from(
                    "invalid www-authenticate header value",
                ))
            })?;
            let scope = extract_scope_from_header(header_str);
            return Err(StreamableHttpError::InsufficientScope(
                InsufficientScopeError {
                    www_authenticate_header: header_str.to_string(),
                    required_scope: scope,
                },
            ));
        }
        let status = response.status();
        if matches!(
            status,
            reqwest::StatusCode::ACCEPTED | reqwest::StatusCode::NO_CONTENT
        ) {
            return Ok(StreamableHttpPostResponse::Accepted);
        }
        if status == reqwest::StatusCode::NOT_FOUND && session_was_attached {
            return Err(StreamableHttpError::SessionExpired);
        }
        let content_type = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .map(|ct| String::from_utf8_lossy(ct.as_bytes()).to_string());
        let is_json_response = content_type
            .as_deref()
```

## A206

**Question**

```text
What method is used to instantiate ReadResourceRequestParams containing a specified URI?
```

**Reference answer**

```text
Create a new ReadResourceRequestParams with the given URI.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
/// Create a new ReadResourceRequestParams with the given URI.
```

**Answer**

```text
The `ReadResourceRequestParams::new` method is used to instantiate `ReadResourceRequestParams` with a given URI [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model.rs`

```text
paginated_result!(ListResourceTemplatesResult {
    resource_templates: Vec<ResourceTemplate>
});

const_string!(ReadResourceRequestMethod = "resources/read");
/// Parameters for reading a specific resource
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
pub struct ReadResourceRequestParams {
    /// Protocol-level metadata for this request (SEP-1319)
    #[serde(rename = "_meta", default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<RequestMetaObject>,
    /// The URI of the resource to read
    pub uri: String,
    /// Client responses to server-initiated input requests from a previous
    /// [`InputRequiredResult`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_responses: Option<InputResponses>,
    /// Opaque request state echoed back from a previous [`InputRequiredResult`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_state: Option<String>,
}
impl ReadResourceRequestParams {
    /// Create a new ReadResourceRequestParams with the given URI.
pub fn new(uri: impl Into<String>) -> Self {
        Self {
            meta: None,
            uri: uri.into(),
            input_responses: None,
            request_state: None,
        }
    }

    /// Set the metadata for this request.
```

## A207

**Question**

```text
What tokens are included in the FOLLOW set for a pattern nonterminal?
```

**Reference answer**

```text
FOLLOW(pat) = {`=>`, `,`, `=`, `|`, `if`, `in`}
```

**Gold evidence**

`rust-reference/src/macro-ambiguity.md`

```text
FOLLOW(pat) = {`=>`, `,`, `=`, `|`, `if`, `in`}`
```

**Answer**

```text
For the `pat` nonterminal, it may only be followed by one of: `=>`, `,`, `=`, `if`, or `in` [S3]. Before the 2021 edition, `pat` may also be followed by `|` [S4].
```

**Cited passages**

[S3] `rust-reference/src/macros-by-example.md`

````text
#[macro_export]
macro_rules! call_foo {
    () => { $crate::foo() };
}

fn foo() {}
```

> [!NOTE]
> Prior to Rust 1.30, `$crate` and [`local_inner_macros`][macro.decl.scope.macro_export.local_inner_macros] were unsupported. They were added alongside [path-based imports of macros][macro.decl.scope.macro_export], to ensure that helper macros did not need to be manually imported by users of a macro-exporting crate. Crates written for earlier versions of Rust that use helper macros need to be modified to use `$crate` or `local_inner_macros` to work well with path-based imports.

r[macro.decl.follow-set]
## Follow-set ambiguity restrictions

r[macro.decl.follow-set.intro]
The parser used by the macro system is reasonably powerful, but it is limited in order to prevent ambiguity in current or future versions of the language.

r[macro.decl.follow-set.token-restriction]
In particular, in addition to the rule about ambiguous expansions, a nonterminal matched by a metavariable must be followed by a token which has been decided can be safely used after that kind of match.

As an example, a macro matcher like `$i:expr [ , ]` could in theory be accepted in Rust today, since `[,]` cannot be part of a legal expression and therefore the parse would always be unambiguous. However, because `[` can start trailing expressions, `[` is not a character which can safely be ruled out as coming after an expression. If `[,]` were accepted in a later version of Rust, this matcher would become ambiguous or would misparse, breaking working code. Matchers like `$i:expr,` or `$i:expr;` would be legal, however, because `,` and `;` are legal expression separators. The specific rules are:

r[macro.decl.follow-set.token-expr-stmt]
  * `expr` and `stmt` may only be followed by one of: `=>`, `,`, or `;`.

r[macro.decl.follow-set.token-pat_param]
  * `pat_param` may only be followed by one of: `=>`, `,`, `=`, `|`, `if`, or `in`.

r[macro.decl.follow-set.token-pat]
  * `pat` may only be followed by one of: `=>`, `,`, `=`, `if`, or `in`.

r[macro.decl.follow-set.token-path-ty]
  * `path` and `ty` may only be followed by one of: `=>`, `,`, `=`, `|`, `;`, `:`, `>`, `>>`, `[`, `{`, `as`, `where`, or a macro variable of `block` fragment specifier.
````

[S4] `rust-reference/src/macros-by-example.md`

```text
`>>`, `[`, `{`, `as`, `where`, or a macro variable of `block` fragment specifier.

r[macro.decl.follow-set.token-vis]
  * `vis` may only be followed by one of: `,`, an identifier other than a non-raw `priv`, any token that can begin a type, or a metavariable with a `ident`, `ty`, or `path` fragment specifier.

r[macro.decl.follow-set.token-other]
  * All other fragment specifiers have no restrictions.

r[macro.decl.follow-set.edition2021]
> [!EDITION-2021]
> Before the 2021 edition, `pat` may also be followed by `|`.

r[macro.decl.follow-set.repetition]
When repetitions are involved, then the rules apply to every possible number of expansions, taking separators into account. This means:
```

## A208

**Question**

```text
How does the metadata resolver treat a URL whose host is an IP literal?
```

**Reference answer**

```text
Applies the policy to an IP-literal host, which reqwest connects to without resolving. The base URL's own literal is always allowed.
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/auth/metadata_resolver.rs`

```text
/// Applies the policy to an IP-literal host, which reqwest connects to
    /// without resolving. The base URL's own literal is always allowed.
    pub(super) fn allows_url(&self, url: &Url) -> bool {
```

**Answer**

```text
The metadata resolver applies the policy to an IP-literal host, which reqwest connects to without resolving [S6]. The base URL's own literal is always allowed [S6]. Otherwise, the IP literal is allowed if it matches `self.base_ip` or if its address class is allowed [S6].
```

**Cited passages**

[S6] `rmcp/crates/rmcp/src/transport/auth/metadata_resolver.rs`

```text
pub(super) fn allowing_private_addresses(mut self) -> Self {
        if !self.base_classes.contains(&AddressClass::Private) {
            self.base_classes = self
                .base_classes
                .iter()
                .copied()
                .chain([AddressClass::Private])
                .collect();
        }
        self
    }

    /// Applies the policy to an IP-literal host, which reqwest connects to
    /// without resolving. The base URL's own literal is always allowed.
pub(super) fn allows_url(&self, url: &Url) -> bool {
        match literal_ip(url) {
            Some(ip) => {
                self.base_ip == Some(ip)
                    || Self::is_allowed(AddressClass::of(ip), &self.base_classes)
            }
            None => true,
        }
    }

    #[cfg(test)]
```

## A209

**Question**

```text
What MIME types are required for clients supporting icon rendering as defined in the model, and which Rust service module file implements the transport receive logic where peer messages are processed?
```

**Reference answer**

```text
Clients that support rendering icons MUST support at least image/png and image/jpeg (and image/jpg), while the transport receive handling and peer message processing are implemented in `rmcp/crates/rmcp/src/service.rs` using `transport.receive()`.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
Clients that support rendering icons MUST support at least the following MIME types:
```

`rmcp/crates/rmcp/src/service.rs`

```text
m = transport.receive() => {
```

**Answer**

```text
Clients that support rendering icons must support at least `image/png` and `image/jpeg` (along with `image/jpg`) MIME types [S1]. The transport receive logic where peer messages are processed is implemented in the `rmcp/crates/rmcp/src/service.rs` file [S6].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model.rs`

```text
pub enum IconTheme {
    /// Indicates the icon is designed to be used with a light background
    Light,
    /// Indicates the icon is designed to be used with a dark background
    Dark,
}

/// A URL pointing to an icon resource or a base64-encoded data URI.
///
/// Clients that support rendering icons MUST support at least the following MIME types:
/// - image/png - PNG images (safe, universal compatibility)
/// - image/jpeg (and image/jpg) - JPEG images (safe, universal compatibility)
///
/// Clients that support rendering icons SHOULD also support:
/// - image/svg+xml - SVG images (scalable but requires security precautions)
/// - image/webp - WebP images (modern, efficient format)
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
pub struct Icon {
    /// A standard URI pointing to an icon resource
    pub src: String,
    /// Optional override if the server's MIME type is missing or generic
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
    /// Size specification, each string should be in WxH format (e.g., `\"48x48\"`, `\"96x96\"`) or `\"any\"` for scalable formats like SVG
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sizes: Option<Vec<String>>,
    /// Optional specifier for the theme this icon is designed for
    /// If not provided, the client should assume the icon can be used with any theme.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theme: Option<IconTheme>,
}
```

[S6] `rmcp/crates/rmcp/src/service.rs`

```text
fn spawn_service_task<F>(future: F) -> tokio::task::JoinHandle<F::Output>
where
    F: Future + 'static,
    F::Output: 'static,
{
    tokio::task::spawn_local(future)
}

/// Run the service loop over `transport`.
///
/// `initial_messages` are messages the caller already read from `transport`
/// (e.g. the first request of an `initialize`-less session). They are
/// dispatched by the loop, in order, before anything else is read from the
/// transport, so that their handlers run with the loop draining `peer_rx`.
#[instrument(skip_all)]
fn serve_inner<R, S, T>(
    service: S,
    transport: T,
    peer: Peer<R>,
    mut peer_rx: tokio::sync::mpsc::Receiver<PeerSinkMessage<R>>,
    initial_messages: VecDeque<RxJsonRpcMessage<R>>,
    ct: CancellationToken,
) -> RunningService<R, S>
where
    R: ServiceRole,
    R::PeerNot: ProgressNotificationToken,
    S: Service<R>,
    T: Transport<R> + 'static,
{
    const SINK_PROXY_BUFFER_SIZE: usize = 64;
    let (sink_proxy_tx, mut sink_proxy_rx) =
        tokio::sync::mpsc::channel::<TxJsonRpcMessage<R>>(SINK_PROXY_BUFFER_SIZE);
    let peer_info = peer.peer_info();
    if R::IS_CLIENT {
        tracing::info!(?peer_info, "Service initialized as client");
    } else {
        tracing::info!(?peer_info, "Service initialized as server");
    }

    let mut local_responder_pool =
        HashMap::<RequestId, PendingResponse<Result<R::PeerResp, ServiceError>>>::new();
    let mut local_ct_pool = HashMap::<RequestId, CancellationToken>::new();
    let shared_service = Arc::new(service);
    // for return
```

## A210

**Question**

```text
Why is the SamplingMessage struct marked as deprecated?
```

**Reference answer**

```text
Sampling is deprecated by SEP-2577 and will be removed in a future release. See https://github.com/modelcontextprotocol/modelcontextprotocol/pull/2577
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
Sampling is deprecated by SEP-2577 and will be removed in a future release. See https://github.com/modelcontextprotocol/modelcontextprotocol/pull/2577
```

**Answer**

```text
The `SamplingMessage` struct is marked as deprecated because sampling is deprecated by SEP-2577 and will be removed in a future release [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model.rs`

```text
fn from(items: Vec<T>) -> Self {
        SamplingContent::Multiple(items)
    }
}

/// A message in a sampling conversation, containing a role and content.
///
/// This represents a single message in a conversation flow, used primarily
/// in LLM sampling requests where the conversation history is important
/// for generating appropriate responses.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
#[deprecated(
    since = "2.0.0",
    note = "Sampling is deprecated by SEP-2577 and will be removed in a future release. See https://github.com/modelcontextprotocol/modelcontextprotocol/pull/2577"
)]
pub struct SamplingMessage {
    /// The role of the message sender (User or Assistant)
    pub role: Role,
    /// The actual content of the message (text, image, audio, tool use, or tool result)
    pub content: SamplingContent<SamplingMessageContentBlock>,
    #[serde(rename = "_meta", skip_serializing_if = "Option::is_none")]
    pub meta: Option<MetaObject>,
}

/// Content types for sampling messages (SEP-1577).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
#[deprecated(
    since = "2.0.0",
    note = "Sampling is deprecated by SEP-2577 and will be removed in a future release. See https://github.com/modelcontextprotocol/modelcontextprotocol/pull/2577"
)]
```

## A211

**Question**

```text
What is the icons field on a resource for?
```

**Reference answer**

```text
Optional set of icons the client may display for this resource.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/resource.rs`

```text
/// Optional set of icons the client may display for this resource.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icons: Option<Vec<Icon>>,
```

**Answer**

```text
The icons field on a resource is an optional set of icons that the client may display for that resource [S3].
```

**Cited passages**

[S3] `rmcp/crates/rmcp/src/model/resource.rs`

```text
pub struct Resource {
    /// The URI of this resource (e.g. `file:///path/to/file`).
    pub uri: String,
    /// The programmatic name of the resource.
    pub name: String,
    /// Optional human-readable display title.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Optional description of what this resource represents.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The MIME type of this resource, if known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
    /// The size of the raw resource content in bytes (before base64/tokenization), if known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    /// Optional set of icons the client may display for this resource.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icons: Option<Vec<Icon>>,
    /// Optional protocol-level metadata for this resource.
```

## A212

**Question**

```text
How is the 1–64 character limit on a skill name counted?
```

**Reference answer**

```text
Check the rules the spec puts on a skill entry that can be checked without reading any file.  The 1–64 character limit counts Unicode scalar values after NFKC normalization. This same form is used to compare the frontmatter name with the decoded URI segment. U
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/skill.rs`

```text
/// Check the rules the spec puts on a skill entry that can be checked
    /// without reading any file.
    ///
    /// The 1–64 character limit counts Unicode scalar values after NFKC
    /// normalization. This same form is used to compare the frontmatter name
    /// with the decoded URI segment. Use the advertised URI for reads and
    /// pair it with the originating server for cache and approval keys.
    pub fn validate(&self) -> Result<(), SkillValidationError> {
```

**Answer**

```text
The 1–64 character limit counts Unicode scalar values after NFKC normalization [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model/skill.rs`

```text
pub fn name(&self) -> &str {
        &self.frontmatter.name
    }

    /// Check the rules the spec puts on a skill entry that can be checked
    /// without reading any file.
    ///
    /// The 1–64 character limit counts Unicode scalar values after NFKC
    /// normalization. This same form is used to compare the frontmatter name
    /// with the decoded URI segment. Use the advertised URI for reads and
    /// pair it with the originating server for cache and approval keys.
```

## A213

**Question**

```text
What scheme must the client_id URL use according to the validation function?
```

**Reference answer**

```text
The client_id URL MUST use the https scheme.
```

**Gold evidence**

`rmcp/examples/servers/src/cimd_auth_streamhttp.rs`

```text
if url.scheme() != "https" {
```

`rmcp/examples/servers/src/cimd_auth_streamhttp.rs`

```text
return Err("invalid_client_id: client_id URL MUST use https scheme".to_string());
```

**Answer**

```text
The client_id URL must use the https scheme [S1].
```

**Cited passages**

[S1] `rmcp/examples/servers/src/cimd_auth_streamhttp.rs`

```text
fn validate_client_id_url(raw: &str) -> Result<String, String> {
    let url = Url::parse(raw)
        .map_err(|_| "invalid_client_id: client_id must be a valid URL".to_string())?;

    // MUST have https scheme
    if url.scheme() != "https" {
        return Err("invalid_client_id: client_id URL MUST use https scheme".to_string());
    }

    // MUST contain a path component (cannot be empty or just "/")
    let path = url.path();
    if path.is_empty() || path == "/" {
        return Err("invalid_client_id: client_id URL MUST contain a path component".to_string());
    }

    // MUST NOT contain single-dot or double-dot path segments
    if path.split('/').any(|s| s == "." || s == "..") {
        return Err(
            "invalid_client_id: client_id URL MUST NOT contain single-dot or double-dot path segments"
                .to_string(),
        );
    }

    // MUST NOT contain a fragment component
    if url.fragment().is_some() {
        return Err(
"invalid_client_id: client_id URL MUST NOT contain a fragment component".to_string(),
        );
    }

    // MUST NOT contain a username or password
    if !url.username().is_empty() || url.password().is_some() {
        return Err(
            "invalid_client_id: client_id URL MUST NOT contain a username or password component"
                .to_string(),
        );
    }

    Ok(url.to_string())
}

/// Fetch and validate the client metadata document from the client_id URL.
/// Implements MUST / MUST NOT rules from CIMD section 4.1.
async fn fetch_and_validate_client_metadata(client_id_url: &str) -> Result<Value, String> {
    let client = reqwest::Client::new();
    let res = client
        .get(client_id_url)
        .header(
            reqwest::header::ACCEPT,
            "application/json, application/*+json",
        )
        .send()
        .await
        .map_err(|_| "invalid_client: failed to fetch client metadata document".to_string())?;

    if !res.status().is_success() {
        return Err("invalid_client: failed to fetch client metadata document".to_string());
    }

    let json: Value = res
        .json()
        .await
        .map_err(|_| "invalid_client: client metadata document is not valid JSON".to_string())?;

    if !json.is_object() {
        return Err("invalid_client: client metadata document must be a JSON object".to_string());
    }

    // MUST contain a client_id property equal to the URL of the document
    let client_id_value = json.get("client_id").ok_or_else(|| {
        "invalid_client: client metadata document MUST contain client_id".to_string()
    })?;
    if client_id_value != client_id_url {
        return Err(
"invalid_client: client_id property in metadata document MUST match the document URL"
                .to_string(),
        );
    }

    // token_endpoint_auth_method MUST NOT be any shared secret based method
    if let Some(method) = json.get("token_endpoint_auth_method")
        && let Some(method_str) = method.as_str()
    {
        let forbidden = [
            "client_secret_post",
            "client_secret_basic",
            "client_secret_jwt",
        ];
        if forbidden.contains(&method_str) || method_str.starts_with("client_secret_") {
            return Err("invalid_client: token_endpoint_auth_method MUST NOT be a shared secret based method".to_string());
        }
    }

    // client_secret and client_secret_expires_at MUST NOT be used
    if json.get("client_secret").is_some() {
        return Err(
            "invalid_client: client_secret MUST NOT be present in client metadata".to_string(),
        );
    }
    if json.get("client_secret_expires_at").is_some() {
        return Err(
            "invalid_client: client_secret_expires_at MUST NOT be present in client metadata"
                .to_string(),
        );
    }

    Ok(json)
}

/// Validate redirect_uri against metadata.redirect_uris (exact match).
```

## A214

**Question**

```text
What kind of incorrect use of inline assembly can lead to undefined behavior related to processor flags on x86 architectures?
```

**Reference answer**

```text
On x86 architectures, incorrect use of inline assembly can lead to undefined behavior if the direction flag (DF in EFLAGS) is set upon exiting the assembly code.
```

**Gold evidence**

`rust-reference/src/behavior-considered-undefined.md`

```text
r[undefined.asm]
* Incorrect use of inline assembly.
```

`rust-reference/src/inline-assembly.md`

```text
Behavior is undefined if the direction flag is set on exiting the assembly code.
```

**Answer**

```text
On x86 architectures, behavior is undefined if the direction flag (DF in `EFLAGS`) is set on exiting the assembly code [S3].
```

**Cited passages**

[S3] `rust-reference/src/inline-assembly.md`

```text
).
  - AArch64 and Arm64EC
    - Condition flags (`NZCV` register).
    - Floating-point status (`FPSR` register).
  - RISC-V
    - Floating-point exception flags in `fcsr` (`fflags`).
    - Vector extension state (`vtype`, `vl`, `vxsat`, and `vxrm`).
  - LoongArch
    - Floating-point condition flags in `$fcc[0-7]`.
  - PowerPC/PowerPC64
    - Floating-point status and sticky bits in the `fpscr` (any field other than DRN, VE, OE, UE, ZE, XE, NI, or RN).
    - Vector status and sticky bits in the `vscr` (any field other than NJ).
  - PowerPC SPE
    - The sticky and status bits of the `spefscr` (any field other than FINXE, FINVE, FDBZE, FUNFE, FOVFE, or FRMC).
  - s390x
    - The condition code register `cc`.

r[asm.rules.x86-df]
- On x86, the direction flag (DF in `EFLAGS`) is clear on entry to the assembly code and must be clear on exit.
  - Behavior is undefined if the direction flag is set on exiting the assembly code.

r[asm.rules.x86-x87]
- On x86, the x87 floating-point register stack must remain unchanged unless all of the `st([0-7])` registers have been marked as clobbered with `out("st(0)") _, out("st(1)") _, ...`.
  - If all x87 registers are clobbered then the x87 register stack is guaranteed to be empty upon entering the assembly code. Assembly code must ensure that the x87 register stack is also empty when exiting the assembly code.
```

## A215

**Question**

```text
What is the key semantic difference between using a generic type parameter and `impl Trait` in a function's return position?
```

**Reference answer**

```text
With `impl Trait`, unlike with a generic type parameter, the function chooses the return type, and the caller cannot choose the return type.
```

**Gold evidence**

`rust-reference/src/types/impl-trait.md`

```text
With `impl Trait`, unlike with a generic type parameter, the function chooses the return type, and the caller cannot choose the return type.
```

**Answer**

```text
With `impl Trait` in return position, the function chooses the return type and the caller cannot choose it, whereas with a generic type parameter, the caller can determine the return type [S1].
```

**Cited passages**

[S1] `rust-reference/src/types/impl-trait.md`

````text
>` bound may not be used in the signature of items that use argument-position `impl Trait`, as those items have anonymous type parameters in scope.

r[type.impl-trait.generic-capture.precise.constraint-in-trait]
Any `use<..>` bound that is present in an associated function in a trait definition must include all generic parameters of the trait, including the implicit `Self` generic type parameter of the trait.

## Differences between generics and `impl Trait` in return position

In argument position, `impl Trait` is very similar in semantics to a generic type parameter. However, there are significant differences between the two in return position. With `impl Trait`, unlike with a generic type parameter, the function chooses the return type, and the caller cannot choose the return type.

The function:

```rust
# trait Trait {}
fn foo<T: Trait>() -> T {
    // ...
# panic!()
}
```

allows the caller to determine the return type, `T`, and the function returns that type.

The function:

```rust
# trait Trait {}
# impl Trait for () {}
fn foo() -> impl Trait {
    // ...
}
```

doesn't allow the caller to determine the return type. Instead, the function chooses the return type, but only promises that it will implement `Trait`.

r[type.impl-trait.constraint]
## Limitations

`impl Trait` can only appear as a parameter or return type of a non-`extern` function. It cannot be the type of a `let` binding, field type, or appear inside a type alias.

[`use<..>` bound]: ../trait-bounds.md#use-bounds
[closures]: closure.md
[trait object]: trait-object.md
````

## A216

**Question**

```text
How often is a new nightly version of Rust produced?
```

**Reference answer**

```text
Each night, a new nightly version of Rust is produced.
```

**Gold evidence**

`rust-book/src/appendix-07-nightly-rust.md`

```text
Each night, a new nightly version of Rust is produced.
```

**Answer**

```text
A new nightly version of Rust is produced each night [S1].
```

**Cited passages**

[S1] `rust-book/src/appendix-07-nightly-rust.md`

````text
## Appendix G - How Rust is Made and “Nightly Rust”

This appendix is about how Rust is made and how that affects you as a Rust
developer.

### Stability Without Stagnation

As a language, Rust cares a _lot_ about the stability of your code. We want
Rust to be a rock-solid foundation you can build on, and if things were
constantly changing, that would be impossible. At the same time, if we can’t
experiment with new features, we may not find out important flaws until after
their release, when we can no longer change things.

Our solution to this problem is what we call “stability without stagnation”,
and our guiding principle is this: you should never have to fear upgrading to a
new version of stable Rust. Each upgrade should be painless, but should also
bring you new features, fewer bugs, and faster compile times.

### Choo, Choo! Release Channels and Riding the Trains

Rust development operates on a _train schedule_. That is, all development is
done in the main branch of the Rust repository. Releases follow a software
release train model, which has been used by Cisco IOS and other software
projects. There are three _release channels_ for Rust:

- Nightly
- Beta
- Stable

Most Rust developers primarily use the stable channel, but those who want to
try out experimental new features may use nightly or beta.

Here’s an example of how the development and release process works: let’s
assume that the Rust team is working on the release of Rust 1.5. That release
happened in December of 2015, but it will provide us with realistic version
numbers. A new feature is added to Rust: a new commit lands on the main
branch. Each night, a new nightly version of Rust is produced. Every day is a
release day, and these releases are created by our release infrastructure
automatically. So as time passes, our releases look like this, once a night:

```text
nightly: * - - * - - *
```

Every six weeks, it’s time to prepare a new release! The `beta` branch of the
Rust repository branches off from the main branch used by nightly. Now,
there are two releases:

```text
nightly: * - - * - - *
                     |
beta:                *
```

Most Rust users do not use beta releases actively, but test against beta in
their CI system to help Rust discover possible regressions. In the meantime,
there’s still a nightly release every night:

```text
nightly: * - - * - - * - - * - - *
                     |
beta:                *
```

Let’s say a regression is found. Good thing we had some time to test the beta
release before the regression snuck into a stable release! The fix is applied
to the main branch, so that nightly is fixed, and then the fix is backported to
the `beta` branch, and a new release of beta is produced:

```text
nightly: * - - * - - * - - * - - * - - *
                     |
beta:                * - - - - - - - - *
```

Six weeks after the first beta was created, it’s time for a stable release! The
`stable` branch is produced from the `beta` branch:

```text
nightly: * - - * - - * - - * - - * - - * - * - *
                     |
beta:                * - - - - - - - - *
                                       |
stable:                                *
```

Hooray! Rust 1.5 is done! However, we’ve forgotten one thing: because the six
weeks have gone by, we also need a new beta of the _next_ version of Rust, 1.6.
So after `stable` branches off of `beta`, the next version of `beta` branches
off of `nightly` again:

```text
nightly: * - - * - - * - - * - - * - - * - * - *
                     |                         |
beta:                * - - - - - - - - *       *
                                       |
stable:                                *
```

This is called the “train model” because every six weeks, a release “leaves the
station”, but still has to take a journey through the beta channel before it
arrives as a stable release.

Rust releases every six weeks, like clockwork. If you know the date of one Rust
release, you can know the date of the next one: it’s six weeks later. A nice
aspect of having releases scheduled every six weeks is that the next train is
coming soon. If a feature happens to miss a particular release, there’s no need
to worry: another one is happening in a short time! This helps reduce pressure
to sneak possibly unpolished features in close to the release deadline.

Thanks to this process, you can always check out the next build of Rust and
verify for yourself that it’s easy to upgrade to: if a beta release doesn’t
work as expected, you can report it to the team and get it fixed before the
next stable release happens! Breakage in a beta release is relatively rare, but
`rustc` is still a piece of software, and bugs do exist.

### Maintenance time

The Rust project supports the most recent stable version. When a new stable
version is released, the old version reaches its end of life (EOL). This means
each version is supported for six weeks.
````

## A217

**Question**

```text
Can I disable a tool in a builder chain before the tool route itself is added?
```

**Reference answer**

```text
Builder-style variant of [`disable_route`](Self::disable_route).  The name is recorded even if no matching route has been added yet, so it can be called before [`with_route`](Self::with_route) in a builder chain.
```

**Gold evidence**

`rmcp/crates/rmcp/src/handler/server/router/tool.rs`

```text
/// Builder-style variant of [`disable_route`](Self::disable_route).
    ///
    /// The name is recorded even if no matching route has been added yet,
    /// so it can be called before [`with_route`](Self::with_route) in a
    /// builder chain.
    pub fn with_disabled(mut self, name: impl Into<Cow<'static, str>>) -> Self {
```

**Answer**

```text
Yes, you can disable a tool before a matching route has been added because the name is recorded even if no matching route exists yet [S1][S2]. This allows it to be called before `with_route` in a builder chain [S2].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/handler/server/router/tool.rs`

```text
pub fn remove_route(&mut self, name: &str) {
        self.map.remove(name);
    }

    /// Returns `true` if the tool is registered **and** not currently
    /// disabled.
pub fn has_route(&self, name: &str) -> bool {
        self.map.contains_key(name) && !self.disabled.contains(name)
    }

    /// Disable a tool by name. Hidden from `list_all`, `get`, rejected by
    /// `call`. Re-enable with [`enable_route`](Self::enable_route).
    ///
    /// Returns `true` if the name was newly added to the disabled set.
    /// The name is recorded even if no matching route exists yet, so routes
    /// added later will inherit the disabled state.
pub fn disable_route(&mut self, name: impl Into<Cow<'static, str>>) -> bool {
        let name = name.into();
        let was_visible = self.map.contains_key(&name) && !self.disabled.contains(&name);
        if was_visible {
            self.notify_if_visible(&name);
        }
        self.disabled.insert(name)
    }

    /// Re-enable a previously disabled tool. Returns `true` if the name
    /// was in the disabled set.
pub fn enable_route(&mut self, name: &str) -> bool {
        let removed = self.disabled.remove(name);
        if removed {
            self.notify_if_visible(name);
        }
        removed
    }

    /// Returns `true` if the tool exists in the router **and** is currently
    /// disabled. Returns `false` if the tool does not exist or if the name
    /// was pre-disabled without a matching route.
```

[S2] `rmcp/crates/rmcp/src/handler/server/router/tool.rs`

```text
pub fn is_disabled(&self, name: &str) -> bool {
        self.map.contains_key(name) && self.disabled.contains(name)
    }

    /// Builder-style variant of [`disable_route`](Self::disable_route).
    ///
    /// The name is recorded even if no matching route has been added yet,
    /// so it can be called before [`with_route`](Self::with_route) in a
    /// builder chain.
```

## A218

**Question**

```text
How do constructors for CompleteResult default the result_type field?
```

**Reference answer**

```text
Constructors default to Some(ResultType::COMPLETE); the server handler clears the field when responding to peers that negotiated an older version.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
Constructors default to `Some(ResultType::COMPLETE)`;
    /// the server handler clears the field when responding to peers that
    /// negotiated an older version.
```

**Answer**

```text
Constructors for CompleteResult default the result_type field to `Some(ResultType::COMPLETE)`.
```

**Cited passages**

No passage is cited.

## A219

**Question**

```text
What specific error message is printed when the user types letters instead of a number in the guessing game validation?
```

**Reference**: no reference.

**Answer**

```text
When entering non-number input like letters, the program panics with the error message: `Please type a number!: ParseIntError { kind: InvalidDigit }`.
```

**Cited passages**

No passage is cited.

## A220

**Question**

```text
What does the client's progress dispatcher do when a progress notification arrives?
```

**Reference answer**

```text
Handle a progress notification by sending it to the appropriate subscriber
```

**Gold evidence**

`rmcp/crates/rmcp/src/handler/client/progress.rs`

```text
/// Handle a progress notification by sending it to the appropriate subscriber
    pub async fn handle_notification(&self, notification: ProgressNotificationParam) {
```

**Answer**

```text
When a progress notification arrives, the progress dispatcher sends it to the appropriate subscriber [S2].
```

**Cited passages**

[S2] `rmcp/crates/rmcp/src/handler/client/progress.rs`

```text
pub fn new() -> Self {
        Self::default()
    }

    /// Handle a progress notification by sending it to the appropriate subscriber
pub async fn handle_notification(&self, notification: ProgressNotificationParam) {
        let sender = self
            .dispatcher
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&notification.progress_token)
            .cloned();
        if let Some(sender) = sender {
            let send_result = sender.send(notification).await;
            if let Err(e) = send_result {
                tracing::warn!("Failed to send progress notification: {e}");
            }
        }
    }

    /// Subscribe to progress notifications for a specific token.
    ///
    /// If you drop the returned `ProgressSubscriber`, it will automatically unsubscribe from notifications for that token.
pub async fn subscribe(&self, progress_token: ProgressToken) -> ProgressSubscriber {
        let (sender, receiver) = tokio::sync::mpsc::channel(Self::CHANNEL_SIZE);
        let replaced = self
            .dispatcher
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(progress_token.clone(), sender);
        drop(replaced);
        let receiver = ReceiverStream::new(receiver);
        ProgressSubscriber {
            progress_token,
            receiver,
            dispatcher: self.dispatcher.clone(),
        }
    }

    /// Unsubscribe from progress notifications for a specific token.
```

## A221

**Question**

```text
Which Model Context Protocol version introduced the standard HTTP headers and replaced the initialize handshake, and what issue or SEP governs tool name formats referenced in the warnings?
```

**Reference answer**

```text
Protocol version V_2026_07_28 (the latest version, LATEST, STANDARD_HEADERS, and NO_INITIALIZE) introduced SEP-2243 standard HTTP headers and replaced the initialize handshake with per-request _meta (SEP-2567). Tool name formatting and validation warnings reference the SEP for specifying format for tool names at https://github.com/modelcontextprotocol/modelcontextprotocol/issues/986.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
First protocol version that requires SEP-2243 standard HTTP headers.
```

`rmcp/crates/rmcp/src/handler/server/tool_name_validation.rs`

```text
See SEP: Specify Format for Tool Names (https://github.com/modelcontextprotocol/modelcontextprotocol/issues/986) for more details.
```

**Answer**

```text
Protocol version 2026-07-28 introduced the SEP-2243 standard HTTP headers and replaced the `initialize` handshake with per-request `_meta` (SEP-2567) [S1]. Tool name formats referenced in the warnings are governed by the SEP: Specify Format for Tool Names, which is detailed in issue 986 [S4].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model.rs`

````text
impl ProtocolVersion {
    pub const V_2026_07_28: Self = Self(Cow::Borrowed("2026-07-28"));
    pub const V_2025_11_25: Self = Self(Cow::Borrowed("2025-11-25"));
    pub const V_2025_06_18: Self = Self(Cow::Borrowed("2025-06-18"));
    pub const V_2025_03_26: Self = Self(Cow::Borrowed("2025-03-26"));
    pub const V_2024_11_05: Self = Self(Cow::Borrowed("2024-11-05"));

    /// The newest protocol version known to this SDK.
    pub const LATEST: Self = Self::V_2026_07_28;

    /// First protocol version that requires SEP-2243 standard HTTP headers.
    pub const STANDARD_HEADERS: Self = Self::V_2026_07_28;

    /// First protocol version that replaced the `initialize` handshake with
    /// per-request `_meta` (SEP-2567).
    pub const NO_INITIALIZE: Self = Self::V_2026_07_28;

    /// The newest protocol version that still has an `initialize` handshake.
    ///
    /// From [`Self::NO_INITIALIZE`] onward the lifecycle moved into per-request
/// `_meta`, so there is no handshake left to answer. A server replying to
    /// `initialize` can therefore never name [`Self::LATEST`] once `LATEST`
    /// reaches that revision — it has to name this one instead.
    ///
    /// Use this, not `LATEST`, whenever the subject is the handshake itself:
    /// the version a server can echo from `initialize`, or the version a test
    /// needs in order to exercise session-based behavior.
    ///
    /// ```
    /// # use rmcp::model::ProtocolVersion;
    /// assert!(ProtocolVersion::LATEST_WITH_INITIALIZE.has_initialize());
    /// assert!(!ProtocolVersion::LATEST.has_initialize());
    /// ```
    pub const LATEST_WITH_INITIALIZE: Self = Self::V_2025_11_25;

    /// All protocol versions known to this SDK, oldest first.
    pub const KNOWN_VERSIONS: &[Self] = &[
        Self::V_2024_11_05,
        Self::V_2025_03_26,
        Self::V_2025_06_18,
        Self::V_2025_11_25,
        Self::V_2026_07_28,
    ];

    /// Returns the string representation of this protocol version.
````

[S4] `rmcp/crates/rmcp/src/handler/server/tool_name_validation.rs`

```text
fn issue_tool_name_warning(name: &str, warnings: &[String]) {
    tracing::warn!("Tool name validation warning for \"{}\":", name);
    for warning in warnings {
        tracing::warn!("  - {}", warning);
    }
    tracing::warn!("Tool registration will proceed, but this may cause compatibility issues.");
    tracing::warn!("Consider updating the tool name to conform to the MCP tool naming standard.");
    tracing::warn!(
        "See SEP: Specify Format for Tool Names (https://github.com/modelcontextprotocol/modelcontextprotocol/issues/986) for more details."
    );
}

/// Validates a tool name and issues warnings for non-conforming names.
pub fn validate_and_warn_tool_name(name: &str) -> bool {
    let result = validate_tool_name(name);

    if !result.warnings.is_empty() {
        issue_tool_name_warning(name, &result.warnings);
    }

    result.is_valid
}
#[cfg(test)]
```

## A222

**Question**

```text
What tools and prompts are provided by the Counter server according to its instructions?
```

**Reference answer**

```text
This server provides counter tools and prompts. Tools: increment, decrement, get_value, say_hello, echo, sum. Prompts: example_prompt (takes a message), counter_analysis (analyzes counter state with a goal).
```

**Gold evidence**

`rmcp/examples/servers/src/common/counter.rs`

```text
This server provides counter tools and prompts. Tools: increment, decrement, get_value, say_hello, echo, sum. Prompts: example_prompt (takes a message), counter_analysis (analyzes counter state with a goal).
```

**Answer**

```text
According to its instructions, the counter server provides tools named increment, decrement, get_value, say_hello, echo, and sum [S1]. It also provides prompts named example_prompt (which takes a message) and counter_analysis (which analyzes counter state with a goal) [S1].
```

**Cited passages**

[S1] `rmcp/examples/servers/src/common/counter.rs`

```text
#[prompt_handler(meta = MetaObject(rmcp::object!({"router_meta_key": "router_meta_value"})))]
impl ServerHandler for Counter {
fn get_info(&self) -> ServerConfig {
        ServerConfig::new(
            ServerCapabilities::builder()
                .enable_prompts()
                .enable_resources()
                .enable_tools()
                .build(),
        )
        .with_server_info(Implementation::from_build_env())
        .with_protocol_version(ProtocolVersion::V_2024_11_05)
        .with_instructions("This server provides counter tools and prompts. Tools: increment, decrement, get_value, say_hello, echo, sum. Prompts: example_prompt (takes a message), counter_analysis (analyzes counter state with a goal).".to_string())
    }
```

## A223

**Question**

```text
Does accessing a field through a misaligned pointer always result in undefined behavior?
```

**Reference answer**

```text
Note that a place based on a misaligned pointer only leads to undefined behavior when it is loaded from or stored to.
```

**Gold evidence**

`rust-reference/src/behavior-considered-undefined.md`

```text
Note that a place based on a misaligned pointer only leads to undefined behavior when it is loaded from or stored to.
```

**Answer**

```text
No, a place based on a misaligned pointer only leads to undefined behavior when it is loaded from or stored to [S1].
```

**Cited passages**

[S1] `rust-reference/src/behavior-considered-undefined.md`

```text
. And vice versa, undefined behavior in Rust can cause adverse affects on code executed by any FFI calls to other languages.

r[undefined.pointed-to]
## Pointed-to bytes

The span of bytes a pointer or reference "points to" is determined by the pointer value and the size of the pointee type (using `size_of_val`).

r[undefined.misaligned]
## Places based on misaligned pointers
[based on a misaligned pointer]: #places-based-on-misaligned-pointers

r[undefined.misaligned.ptr]
A place is said to be "based on a misaligned pointer" if the last `*` projection during place computation was performed on a pointer that was not aligned for its type. (If there is no `*` projection in the place expression, then this is accessing the field of a local or `static` and rustc will guarantee proper alignment. If there are multiple `*` projections, then each of them incurs a load of the pointer-to-be-dereferenced itself from memory, and each of these loads is subject to the alignment constraint. Note that some `*` projections can be omitted in surface Rust syntax due to automatic dereferencing; we are considering the fully expanded place expression here.)

For instance, if `ptr` has type `*const S` where `S` has an alignment of 8, then `ptr` must be 8-aligned or else `(*ptr).f` is "based on an misaligned pointer". This is true even if the type of the field `f` is `u8` (i.e., a type with alignment 1). In other words, the alignment requirement derives from the type of the pointer that was dereferenced, *not* the type of the field that is being accessed.

r[undefined.misaligned.load-store]
Note that a place based on a misaligned pointer only leads to undefined behavior when it is loaded from or stored to.

r[undefined.misaligned.raw]
`&raw const`/`&raw mut` on such a place is allowed.

r[undefined.misaligned.reference]
`&`/`&mut` on a place requires the alignment of the field type (or else the program would be "producing an invalid value"), which generally is a less restrictive requirement than being based on an aligned pointer.

r[undefined.misaligned.packed]
Taking a reference will lead to a compiler error in cases where the field type might be more aligned than the type that contains it, i.e., `repr(packed)`. This means that being based on an aligned pointer is always sufficient to ensure that the new reference is aligned, but it is not always necessary.

r[undefined.dangling]
## Dangling pointers
[dangling]: #dangling-pointers

r[undefined.dangling.def]
A reference/pointer is "dangling" if not all of the bytes it [points to] are part of the same live [allocation] (so in particular they all have to be part of *some* allocation).

> [!NOTE]
> This implies that the dynamic size of a Rust value (as determined by `size_of_val`) must never exceed `isize::MAX`, since it is impossible for a single allocation to be larger than `isize::MAX`.

> [!NOTE]
> This also implies that if the [size is 0][zero-sized], then the pointer is trivially never "dangling" (even if it is a null pointer).

r[undefined.validity]
## Invalid values
[invalid-values]: #invalid-values

r[undefined.validity.def]
The Rust compiler assumes that all values produced during program execution are "valid", and producing an invalid value is hence immediate UB.

Whether a value is valid depends on the type:

r[undefined.validity.bool]
* A [`bool`] value must be `false` (`0`) or `true` (`1`).

r[undefined.validity.fn-pointer]
* A `fn` pointer value must be non-null.

r[undefined.validity.char]
* A `char` value must not be a surrogate (i.e., must not be in the range `0xD800..=0xDFFF`) and must be equal to or less than `char::MAX`.

r[undefined.validity.never]
* A `!` value must never exist.
```

## A224

**Question**

```text
How can a CustomResult be deserialized into a strongly-typed structure?
```

**Reference answer**

```text
The result can be deserialized into a strongly-typed structure using the `result_as` method.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
pub fn result_as<T: DeserializeOwned>(&self) -> Result<T, serde_json::Error>
```

**Answer**

```text
A `CustomResult` can be deserialized into a strongly-typed structure by calling its `result_as` method with a type that implements `DeserializeOwned` [S3].
```

**Cited passages**

[S3] `rmcp/crates/rmcp/src/model.rs`

```text
impl CustomResult {
pub fn new(result: Value) -> Self {
        Self(result)
    }

    /// Deserialize the result into a strongly-typed structure.
pub fn result_as<T: DeserializeOwned>(&self) -> Result<T, serde_json::Error> {
        serde_json::from_value(self.0.clone())
    }
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
```

## A225

**Question**

```text
What should a client do if the result_type field is absent on the wire?
```

**Reference answer**

```text
Per the spec 'the client MUST treat the absent field as "complete"'.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
per the spec "the client MUST treat the absent field as
    /// `"co
```

**Answer**

```text
According to the spec, the client must treat the absent field as `"complete"`. [S1][S2][S4][S5][S6]
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model.rs`

```text
pub struct CompleteResult {
    /// Result type discriminator (SEP-2322). Required by the [spec schema]
    /// for servers implementing protocol version `2026-07-28`, but optional
    /// here because this type also models results from older protocol
    /// versions, which do not carry the field: `None` means absent on the
    /// wire, and per the spec "the client MUST treat the absent field as
    /// `"complete"`". Constructors default to `Some(ResultType::COMPLETE)`;
    /// the server handler clears the field when responding to peers that
    /// negotiated an older version.
    ///
    /// [spec schema]: https://github.com/modelcontextprotocol/modelcontextprotocol/blob/271ecc9accafdd9b83a3c869fa67c22953b2af80/schema/2026-07-28/schema.ts#L219-L235
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result_type: Option<ResultType>,
    pub completion: CompletionInfo,
    #[serde(rename = "_meta", skip_serializing_if = "Option::is_none")]
    pub meta: Option<MetaObject>,
}
```

[S2] `rmcp/crates/rmcp/src/model.rs`

```text
pub struct GetPromptResult {
    /// Result type discriminator (SEP-2322). Required by the [spec schema]
    /// for servers implementing protocol version `2026-07-28`, but optional
    /// here because this type also models results from older protocol
    /// versions, which do not carry the field: `None` means absent on the
    /// wire, and per the spec "the client MUST treat the absent field as
    /// `"complete"`". Constructors default to `Some(ResultType::COMPLETE)`;
    /// the server handler clears the field when responding to peers that
    /// negotiated an older version.
    ///
    /// [spec schema]: https://github.com/modelcontextprotocol/modelcontextprotocol/blob/271ecc9accafdd9b83a3c869fa67c22953b2af80/schema/2026-07-28/schema.ts#L219-L235
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result_type: Option<ResultType>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub messages: Vec<PromptMessage>,
    #[serde(rename = "_meta", skip_serializing_if = "Option::is_none")]
```

[S4] `rmcp/crates/rmcp/src/model.rs`

```text
pub struct CallToolResult {
    /// Result type discriminator (SEP-2322). Required by the [spec schema]
    /// for servers implementing protocol version `2026-07-28`, but optional
    /// here because this type also models results from older protocol
    /// versions, which do not carry the field: `None` means absent on the
    /// wire, and per the spec "the client MUST treat the absent field as
    /// `"complete"`". Constructors default to `Some(ResultType::COMPLETE)`;
    /// the server handler clears the field when responding to peers that
    /// negotiated an older version.
    ///
    /// [spec schema]: https://github.com/modelcontextprotocol/modelcontextprotocol/blob/271ecc9accafdd9b83a3c869fa67c22953b2af80/schema/2026-07-28/schema.ts#L219-L235
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result_type: Option<ResultType>,
    /// The content returned by the tool (text, images, etc.)
    #[serde(default)]
    pub content: Vec<ContentBlock>,
    /// An optional JSON value that represents the structured result of the tool call.
```

[S5] `rmcp/crates/rmcp/src/model.rs`

```text
pub struct ReadResourceResult {
    /// Result type discriminator (SEP-2322). Required by the [spec schema]
    /// for servers implementing protocol version `2026-07-28`, but optional
    /// here because this type also models results from older protocol
    /// versions, which do not carry the field: `None` means absent on the
    /// wire, and per the spec "the client MUST treat the absent field as
    /// `"complete"`". Constructors default to `Some(ResultType::COMPLETE)`;
    /// the server handler clears the field when responding to peers that
    /// negotiated an older version.
    ///
    /// [spec schema]: https://github.com/modelcontextprotocol/modelcontextprotocol/blob/271ecc9accafdd9b83a3c869fa67c22953b2af80/schema/2026-07-28/schema.ts#L219-L235
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result_type: Option<ResultType>,
    /// Time, in milliseconds, that this result may be treated as fresh (SEP-2549).
    /// Required by spec version 2026-07-28, but optional here to maintain compatibility
    /// with older spec versions.
    #[serde(
```

[S6] `rmcp/crates/rmcp/src/model.rs`

```text
macro_rules! paginated_result {
    ($t:ident {
        $i_item: ident: $t_item: ty
    }) => {
        #[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
        #[serde(rename_all = "camelCase")]
        #[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
        #[expect(clippy::exhaustive_structs, reason = "intentionally exhaustive")]
        pub struct $t {
            /// Result type discriminator (SEP-2322). Required by the [spec schema]
            /// for servers implementing protocol version `2026-07-28`, but optional
            /// here because this type also models results from older protocol
            /// versions, which do not carry the field: `None` means absent on the
            /// wire, and per the spec "the client MUST treat the absent field as
            /// `"complete"`". Constructors default to `Some(ResultType::COMPLETE)`;
            /// the server handler clears the field when responding to peers that
            /// negotiated an older version.
            ///
```

## A226

**Question**

```text
What method can be used on a CustomRequest to deserialize its params into a strongly-typed structure?
```

**Reference answer**

```text
The params_as method can be used to deserialize params into a strongly-typed structure.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
/// Deserialize `params` into a strongly-typed structure.
```

`rmcp/crates/rmcp/src/model.rs`

```text
pub fn params_as<T: DeserializeOwned>(&self) -> Result<Option<T>, serde_json::Error>
```

**Answer**

```text
The `params_as` method can be used on a `CustomRequest` to deserialize its `params` into a strongly-typed structure [S1][S3].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model.rs`

```text
pub fn new(method: impl Into<String>, params: Option<Value>) -> Self {
        Self {
            method: method.into(),
            params,
            extensions: Extensions::default(),
        }
    }

    /// Deserialize `params` into a strongly-typed structure.
pub fn params_as<T: DeserializeOwned>(&self) -> Result<Option<T>, serde_json::Error> {
        self.params
            .as_ref()
            .map(|params| serde_json::from_value(params.clone()))
            .transpose()
    }
}

/// A catch-all request either side can use to send custom messages to its peer.
///
/// This preserves the raw `method` name and `params` payload so handlers can
/// deserialize them into domain-specific types.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[expect(clippy::exhaustive_structs, reason = "intentionally exhaustive")]
pub struct CustomRequest {
    pub method: String,
    pub params: Option<Value>,
    /// extensions will carry anything possible in the context, including the metadata
    /// ([`RequestMetaObject`] for requests, [`NotificationMetaObject`] for notifications)
    ///
    /// this is similar with the Extensions in `http` crate
    #[cfg_attr(feature = "schemars", schemars(skip))]
    pub extensions: Extensions,
}
```

[S3] `rmcp/crates/rmcp/src/model.rs`

```text
pub fn new(method: impl Into<String>, params: Option<Value>) -> Self {
        Self {
            method: method.into(),
            params,
            extensions: Extensions::default(),
        }
    }

    /// Deserialize `params` into a strongly-typed structure.
pub fn params_as<T: DeserializeOwned>(&self) -> Result<Option<T>, serde_json::Error> {
        self.params
            .as_ref()
            .map(|params| serde_json::from_value(params.clone()))
            .transpose()
    }
}

const_string!(InitializeResultMethod = "initialize");
/// # Initialization
/// This request is sent from the client to the server when it first connects, asking it to begin initialization.
pub type InitializeRequest = Request<InitializeResultMethod, InitializeRequestParams>;

const_string!(InitializedNotificationMethod = "notifications/initialized");
/// This notification is sent from the client to the server after initialization has finished.
pub type InitializedNotification = NotificationNoParam<InitializedNotificationMethod>;

/// Parameters sent by a client when initializing a connection to an MCP server.
///
/// This contains the client's protocol version, capabilities, and implementation
/// information, allowing the server to understand what the client supports.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
```

## A227

**Question**

```text
What method can be used on a server capabilities builder in tests, and how does the SubscriptionFilter struct represent changes to the tools list?
```

**Reference answer**

```text
In tests, a server capabilities builder can use the `.enable_tools()` method, and the `SubscriptionFilter` struct represents changes to the tools list via the `tools_list_changed` field.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/capabilities.rs`

```text
.enable_tools()
```

`rmcp/crates/rmcp/src/model.rs`

```text
pub tools_list_changed: Option<bool>,
```

**Answer**

```text
In tests, methods such as `enable_logging`, `enable_experimental`, `enable_prompts`, `enable_resources`, `enable_tools`, and `enable_tool_list_changed` can be used on a server capabilities builder [S5]. The `SubscriptionFilter` struct represents changes to the tools list as an `Option<bool>` named `tools_list_changed` [S4].
```

**Cited passages**

[S4] `rmcp/crates/rmcp/src/model.rs`

```text
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
pub struct SubscriptionFilter {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemars", schemars(with = "bool"))]
    pub tools_list_changed: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemars", schemars(with = "bool"))]
    pub prompts_list_changed: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemars", schemars(with = "bool"))]
    pub resources_list_changed: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemars", schemars(with = "Vec<String>"))]
    pub resource_subscriptions: Option<Vec<String>>,
}
```

[S5] `rmcp/crates/rmcp/src/model/capabilities.rs`

```text
fn test_builder() {
        let builder = <ServerCapabilitiesBuilder>::default()
            .enable_logging()
            .enable_experimental()
            .enable_prompts()
            .enable_resources()
            .enable_tools()
            .enable_tool_list_changed();
        assert_eq!(builder.logging, Some(JsonObject::default()));
        assert_eq!(builder.prompts, Some(PromptsCapability::default()));
        assert_eq!(builder.resources, Some(ResourcesCapability::default()));
        assert_eq!(
            builder.tools,
            Some(ToolsCapability {
                list_changed: Some(true),
            })
        );
        assert_eq!(
            builder.experimental,
            Some(ExperimentalCapabilities::default())
        );
        let client_builder = <ClientCapabilitiesBuilder>::default()
            .enable_experimental()
            .enable_roots()
            .enable_roots_list_changed()
            .enable_sampling();
        assert_eq!(
            client_builder.experimental,
            Some(ExperimentalCapabilities::default())
        );
        assert_eq!(
            client_builder.roots,
            Some(RootsCapabilities {
                list_changed: Some(true),
            })
        );
    }

    #[test]
```

## A228

**Question**

```text
How can you override the default behavior of `cargo new` to force the initialization of a Git repository even if you are already inside an existing Git repository?
```

**Reference answer**

```text
you can override this behavior by using `cargo new --vcs=git`
```

**Gold evidence**

`rust-book/src/ch01-03-hello-cargo.md`

```text
you can override this behavior by using `cargo new --vcs=git`.
```

**Answer**

```text
You can override the behavior of `cargo new` when running it within an existing Git repository by using the flag `cargo new --vcs=git` [S1].
```

**Cited passages**

[S1] `rust-book/src/ch01-03-hello-cargo.md`

````text
! If you see an error, such as `command
not found`, look at the documentation for your method of installation to
determine how to install Cargo separately.

### Creating a Project with Cargo

Let’s create a new project using Cargo and look at how it differs from our
original “Hello, world!” project. Navigate back to your _projects_ directory
(or wherever you decided to store your code). Then, on any operating system,
run the following:

```console
$ cargo new hello_cargo
$ cd hello_cargo
```

The first command creates a new directory and project called _hello_cargo_.
We’ve named our project _hello_cargo_, and Cargo creates its files in a
directory of the same name.

Go into the _hello_cargo_ directory and list the files. You’ll see that Cargo
has generated two files and one directory for us: a _Cargo.toml_ file and a
_src_ directory with a _main.rs_ file inside.

It has also initialized a new Git repository along with a _.gitignore_ file.
Git files won’t be generated if you run `cargo new` within an existing Git
repository; you can override this behavior by using `cargo new --vcs=git`.

> Note: Git is a common version control system. You can change `cargo new` to
> use a different version control system or no version control system by using
> the `--vcs` flag. Run `cargo new --help` to see the available options.

Open _Cargo.toml_ in your text editor of choice. It should look similar to the
code in Listing 1-2.

<Listing number="1-2" file-name="Cargo.toml" caption="Contents of *Cargo.toml* generated by `cargo new`">

```toml
[package]
name = "hello_cargo"
version = "0.1.0"
edition = "2024"

[dependencies]
```

</Listing>

This file is in the [_TOML_][toml]<!-- ignore --> (_Tom’s Obvious, Minimal
Language_) format, which is Cargo’s configuration format.
````

## A229

**Question**

```text
Why must the future returned by a transport's send method be Send and 'static?
```

**Reference answer**

```text
Send a message to the transport  Notice that the future returned by this function should be `Send` and `'static`. It's because the sending message could be executed concurrently.
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport.rs`

```text
/// Send a message to the transport
    ///
    /// Notice that the future returned by this function should be `Send` and `'static`.
    /// It's because the sending message could be executed concurrently.
    ///
    fn send(
```

**Answer**

```text
The future returned by the send function must be `Send` and `'static` because the sending message could be executed concurrently [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/transport.rs`

```text
fn name() -> Cow<'static, str> {
        std::any::type_name::<Self>().into()
    }
    /// Send a message to the transport
    ///
    /// Notice that the future returned by this function should be `Send` and `'static`.
    /// It's because the sending message could be executed concurrently.
    ///
fn send(
        &mut self,
        item: TxJsonRpcMessage<R>,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send + 'static;

    /// Receive a message from the transport, this operation is sequential.
fn receive(&mut self) -> impl Future<Output = Option<RxJsonRpcMessage<R>>> + Send;

    /// Close the transport
```

## A230

**Question**

```text
What does the counter_analysis prompt do?
```

**Reference answer**

```text
Analyze the current counter value and suggest next steps
```

**Gold evidence**

`rmcp/examples/servers/src/common/counter.rs`

```text
/// Analyze the current counter value and suggest next steps
    #[prompt(name = "counter_analysis")]
    async fn counter_analysis(
```

**Answer**

```text
The `counter_analysis` prompt analyzes the current counter value and suggests next steps [S1][S4]. It creates a prompt result containing messages that display the current counter value, goal value, difference, and strategy preference, along with a description for reaching the goal from the current value [S1].
```

**Cited passages**

[S1] `rmcp/examples/servers/src/common/counter.rs`

```text
impl Counter {
    /// This is an example prompt that takes one required argument, message
    #[prompt(
        name = "example_prompt",
        meta = MetaObject(rmcp::object!({"meta_key": "meta_value"}))
    )]
async fn example_prompt(
        &self,
        Parameters(args): Parameters<ExamplePromptArgs>,
        _ctx: RequestContext<RoleServer>,
    ) -> Result<Vec<PromptMessage>, McpError> {
        let prompt = format!(
            "This is an example prompt with your message here: '{}'",
            args.message
        );
        Ok(vec![PromptMessage::new_text(Role::User, prompt)])
    }

    /// Analyze the current counter value and suggest next steps
    #[prompt(name = "counter_analysis")]
async fn counter_analysis(
        &self,
        Parameters(args): Parameters<CounterAnalysisArgs>,
        _ctx: RequestContext<RoleServer>,
    ) -> Result<GetPromptResult, McpError> {
        let strategy = args.strategy.unwrap_or_else(|| "careful".to_string());
        let current_value = *self.counter.lock().await;
        let difference = args.goal - current_value;

        let messages = vec![
            PromptMessage::new_text(
                Role::Assistant,
                "I'll analyze the counter situation and suggest the best approach.",
            ),
            PromptMessage::new_text(
                Role::User,
                format!(
                    "Current counter value: {}\nGoal value: {}\nDifference: {}\nStrategy preference: {}\n\nPlease analyze the situation and suggest the best approach to reach the goal.",
                    current_value, args.goal, difference, strategy
                ),
            ),
        ];

        Ok(GetPromptResult::new(messages).with_description(format!(
            "Counter analysis for reaching {} from {}",
            args.goal, current_value
        )))
    }
}

#[tool_handler(meta = MetaObject(rmcp::object!({"tool_meta_key": "tool_meta_value"})))]
#[prompt_handler(meta = MetaObject(rmcp::object!({"router_meta_key": "router_meta_value"})))]
impl ServerHandler for Counter {
```

[S4] `rmcp/examples/servers/src/common/counter.rs`

```text
fn get_info(&self) -> ServerConfig {
        ServerConfig::new(
            ServerCapabilities::builder()
                .enable_prompts()
                .enable_resources()
                .enable_tools()
                .build(),
        )
        .with_server_info(Implementation::from_build_env())
        .with_protocol_version(ProtocolVersion::V_2024_11_05)
        .with_instructions("This server provides counter tools and prompts. Tools: increment, decrement, get_value, say_hello, echo, sum. Prompts: example_prompt (takes a message), counter_analysis (analyzes counter state with a goal).".to_string())
    }
```

## A231

**Question**

```text
Why does the counter example accept prompt arguments as either strings or integers?
```

**Reference answer**

```text
MCP spec types prompt arguments as `Record<string, string>`, so spec-compliant clients stringify all values. Accept both wire forms.
```

**Gold evidence**

`rmcp/examples/servers/src/common/counter.rs`

```text
/// MCP spec types prompt arguments as `Record<string, string>`, so
/// spec-compliant clients stringify all values. Accept both wire forms.
fn deserialize_i32_from_string_or_int<'de, D>(deserializer: D) -> Result<i32, D::Error>
```

**Answer**

```text
The counter example accepts prompt arguments as either strings or integers because the MCP spec types prompt arguments as `Record<string, string>`, causing spec-compliant clients to stringify all values [S2][S4].
```

**Cited passages**

[S2] `rmcp/examples/servers/src/common/counter.rs`

```text
pub struct ExamplePromptArgs {
    /// A message to put in the prompt
    pub message: String,
}

/// MCP spec types prompt arguments as `Record<string, string>`, so
/// spec-compliant clients stringify all values. Accept both wire forms.
```

[S4] `rmcp/examples/servers/src/common/counter.rs`

```text
pub struct CounterAnalysisArgs {
    /// The target value you're trying to reach
    #[serde(deserialize_with = "deserialize_i32_from_string_or_int")]
    pub goal: i32,
    /// Preferred strategy: 'fast' or 'careful'
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strategy: Option<String>,
}

#[derive(Clone)]
pub struct Counter {
    counter: Arc<Mutex<i32>>,
    tool_router: ToolRouter<Counter>,
    prompt_router: PromptRouter<Counter>,
}

#[tool_router]
impl Counter {
    #[allow(dead_code)]
```

## A232

**Question**

```text
What are the data types used for the result in a completed task payload and the text within a text content block?
```

**Reference answer**

```text
The completed task payload uses a JsonObject for its result, while the text content block uses a String for its text.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/task.rs`

```text
result: JsonObject,
```

`rmcp/crates/rmcp/src/model/content.rs`

```text
pub text: String,
```

**Answer**

```text
The data type used for the result in a completed task payload is `serde_json::Value` (or a JSON value/object representation) [S1][S4]. The data type used for the text within a text content block is `String` [S2].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model/task.rs`

```text
fn detailed_task_completed_roundtrip() {
        let detailed = DetailedTask::new(
            base_task(TaskStatus::Working),
            TaskPayload::Completed {
                result: serde_json::from_value(json!({
                    "content": [{"type": "text", "text": "ok"}],
                    "isError": false
                }))
                .unwrap(),
            },
        );
        // Status is forced to match the payload.
        assert_eq!(detailed.status(), TaskStatus::Completed);
        let value = serde_json::to_value(&detailed).unwrap();
        assert_eq!(value["status"], "completed");
        assert_eq!(value["result"]["isError"], false);
        let roundtrip: DetailedTask = serde_json::from_value(value).unwrap();
        assert_eq!(roundtrip, detailed);
    }

    #[test]
```

[S2] `rmcp/crates/rmcp/src/model/content.rs`

```text
//! Content types that flow between agents, tools, prompts, and LLMs.
//!
//! The core union is [`ContentBlock`] (text | image | audio | resource_link | resource),
//! matching the MCP 2025-11-25 `ContentBlock` definition. Each variant carries optional
//! [`Annotations`] and `_meta` inline.
//!
//! [`SamplingMessageContentBlock`] extends the union with `tool_use` and `tool_result`
//! variants for sampling messages (SEP-1577).

// ToolUseContent/ToolResultContent are SEP-2577-deprecated; internal references are expected.
#![expect(deprecated)]
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Annotations, MetaObject, resource::ResourceContents};

// ---------------------------------------------------------------------------
// Flat content structs
// ---------------------------------------------------------------------------

/// Text content block (spec `TextContent`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
pub struct TextContent {
    /// The text content of the message.
    pub text: String,
    /// Optional protocol-level metadata for this content block.
    #[serde(rename = "_meta", skip_serializing_if = "Option::is_none")]
    pub meta: Option<MetaObject>,
    /// Optional annotations describing how the client should use this content.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub annotations: Option<Annotations>,
}
```

[S4] `rmcp/crates/rmcp/src/task_manager.rs`

```text
fn ok_result(text: &str) -> CallToolResult {
        CallToolResult::success(vec![ContentBlock::text(text.to_string())])
    }

    #[tokio::test]
async fn task_completes_and_result_is_inlined() {
        let manager = TaskManager::new();
        let task = manager.spawn(TaskOptions::default(), |_ctx| {
            Box::pin(async { Ok(ok_result("42")) })
        });
        assert_eq!(task.status, TaskStatus::Working);

        // Durable immediately.
        manager.get_task(&task.task_id).unwrap();

        // Wait for completion.
        for _ in 0..100 {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            let detailed = manager.get_task(&task.task_id).unwrap();
            if detailed.status() == TaskStatus::Completed {
                match detailed.payload {
                    TaskPayload::Completed { result } => {
                        assert!(result.contains_key("content"));
                        return;
                    }
                    other => panic!("unexpected payload: {other:?}"),
                }
            }
        }
        panic!("task did not complete");
    }

    #[tokio::test]
```

## A233

**Question**

```text
What type alias is used for ServerConfig?
```

**Reference answer**

```text
ServerConfig is a type alias for InitializeResult.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
pub type ServerConfig = InitializeResult;
```

**Answer**

```text
ServerConfig is a type alias for `InitializeResult` [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model.rs`

````text
pub fn with_protocol_version(mut self, protocol_version: ProtocolVersion) -> Self {
        self.protocol_version = protocol_version;
        self
    }
}

/// A server's own configuration: the protocol version, capabilities,
/// implementation identity, and instructions it advertises to clients.
///
/// This is what `ServerHandler::get_info` returns. It is an alias for
/// [`InitializeResult`] because the same value is sent as the `initialize`
/// response on the wire.
///
/// # Examples
///
/// ```
/// use rmcp::model::{ServerCapabilities, ServerConfig};
///
/// let config = ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
///     .with_instructions("Call `add` to sum two numbers.");
/// assert!(config.capabilities.tools.is_some());
/// ```
pub type ServerConfig = InitializeResult;

/// A client's own configuration: the protocol version, capabilities, and
/// implementation identity it advertises to servers.
///
/// This is what `ClientHandler::get_info` returns. It is an alias for
/// [`InitializeRequestParams`] because the same value is sent as the
/// `initialize` request on the wire.
///
/// # Examples
///
/// ```
/// use rmcp::model::{ClientCapabilities, ClientConfig, Implementation};
///
/// let config = ClientConfig::new(
///     ClientCapabilities::builder().enable_elicitation().build(),
///     Implementation::new("my-client", "1.0.0"),
/// );
/// assert!(config.capabilities.elicitation.is_some());
/// ```
pub type ClientConfig = InitializeRequestParams;

/// Deprecated alias for [`ServerConfig`].
///
/// The name collides with the protocol's `serverInfo` field, which is only the
/// [`Implementation`] identity, so `server_info.server_info` was easy to
/// misread (#1082).
#[deprecated(note = "use `ServerConfig` instead")]
pub type ServerInfo = InitializeResult;
/// Deprecated alias for [`ClientConfig`].
///
/// The name collides with the protocol's `clientInfo` field, which is only the
/// [`Implementation`] identity, so `client_info.client_info` was easy to
/// misread (#1082).
#[deprecated(note = "use `ClientConfig` instead")]
pub type ClientInfo = InitializeRequestParams;

/// Information negotiated about a server peer.
///
/// Unlike [`InitializeResult`], the server implementation identity is optional
/// because discovery responses are not required to provide it.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
````

## A234

**Question**

```text
How is the alignment of a `#[repr(C)]` struct determined?
```

**Reference answer**

```text
The alignment of the struct is the alignment of the most-aligned field in it, or one if there are no fields.
```

**Gold evidence**

`rust-reference/src/type-layout.md`

```text
The alignment of the struct is the alignment of the most-aligned field in it, or one if there are no fields.
```

**Answer**

```text
The alignment of a `#[repr(C)]` struct is determined by taking the alignment of its most-aligned field, or one if the struct has no fields [S2].
```

**Cited passages**

[S2] `rust-reference/src/type-layout.md`

````text
enums. The exception is [zero-variant enums] for which the `C` representation is an error.

r[layout.repr.c.struct]
#### `#[repr(C)]` Structs

r[layout.repr.c.struct.align]
The alignment of the struct is the alignment of the most-aligned field in it, or one if there are no fields.

r[layout.repr.c.struct.size-field-offset]
The size and offset of fields is determined by the following algorithm.

Start with a current offset of 0 bytes.

For each field in declaration order in the struct, first determine the size and alignment of the field. If the current offset is not a multiple of the field's alignment, then add padding bytes to the current offset until it is a multiple of the field's alignment. The offset for the field is what the current offset is now. Then increase the current offset by the size of the field.

Finally, the size of the struct is the current offset rounded up to the nearest multiple of the struct's alignment.

Here is the algorithm:

```rust
# /// A field of a struct.
# #[derive(Debug)]
struct Field {
    alignment: usize,
    size: usize,
}
# /// Layout of user-defined structs.
# #[derive(Debug)]
struct MockLayout {
#     /// Fields stored in declaration order.
    fields: Vec<Field>,
#     /// Offset of each field from the start of the struct.
    field_offsets: Vec<usize>,
#     /// Overall alignment.
    alignment: usize,
#     /// Overall size.
    size: usize,
}

impl MockLayout {
    /// Returns the amount of padding needed after `offset` to ensure that the
    /// following address will be aligned to `alignment`.
    fn padding_needed_for(offset: usize, alignment: usize) -> usize {
        let misalignment = offset % alignment;
        if misalignment > 0 {
            // Round up to next multiple of `alignment`.
            alignment - misalignment
        } else {
            // Already a multiple of `alignment`.
            0
        }
    }

    /// Fields must be in declaration order. By this point, they have already
    /// had their alignments and sizes calculated.
    pub fn from_fields(fields: Vec<Field>) -> Self {
        // "The alignment of the struct is the alignment of the most-aligned
        // field in it, or one if there are no fields."
        let alignment = fields
            .iter()
            .map(|field| field.alignment)
            .max()
            .unwrap_or(1);

        // "Start with a current offset of 0 bytes."
        let mut current_offset = 0;

        let mut field_offsets = vec![];
        for field in &fields {
            // "If the current offset is not a multiple of the field's
            // alignment, then add padding bytes to the current offset until it
            // is a multiple of the field's alignment."
            current_offset += Self::padding_needed_for(
                current_offset,
                field.alignment
            );

            // "The offset for the field is what the current offset is now."
            field_offsets.push(current_offset);

            // "Then increase the current offset by the size of the field."
            current_offset += field.size;
        }

        // "Finally, the size of the struct is the current offset rounded up to
        // the nearest multiple of the struct's alignment."
        let size = current_offset + Self::padding_needed_for(
            current_offset,
            alignment
        );
````

## A235

**Question**

```text
Which task statuses are considered terminal according to the TaskStatus implementation?
```

**Reference answer**

```text
The terminal statuses are completed, failed, and cancelled.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/task.rs`

```text
Returns `true` for terminal statuses (`completed`, `failed`, `cancelled`).
```

**Answer**

```text
According to the TaskStatus implementation, the terminal statuses are completed, failed, and cancelled [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model/task.rs`

```text
pub enum TaskStatus {
    /// The request is currently being processed.
    #[default]
    Working,
    /// The server needs input from the client before the task can proceed.
    InputRequired,
    /// The request completed successfully and the result is available.
    /// This includes tool calls that returned results with `isError: true`.
    Completed,
    /// The request failed due to a JSON-RPC error during execution.
    Failed,
    /// The request was cancelled before completion.
    Cancelled,
}
impl TaskStatus {
    /// Returns `true` for terminal statuses (`completed`, `failed`, `cancelled`).
pub fn is_terminal(&self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Cancelled)
    }
}

/// Operational metadata about ongoing work (spec `Task`, SEP-2663).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
```

## A236

**Question**

```text
How can I build a DynamicTransportError in a test without a real transport?
```

**Reference answer**

```text
Create a `DynamicTransportError` from raw parts.  Unlike [`new`](Self::new), this does not require a concrete [`Transport`] type, making it usable in test fixtures and other contexts where a real transport implementation is not available.
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport.rs`

```text
/// Create a `DynamicTransportError` from raw parts.
    ///
    /// Unlike [`new`](Self::new), this does not require a concrete [`Transport`] type,
    /// making it usable in test fixtures and other contexts where a real transport
    /// implementation is not available.
    pub fn from_parts(
```

**Answer**

```text
You can create a `DynamicTransportError` from raw parts using `from_parts` [S1]. This method does not require a concrete `Transport` type, making it usable in test fixtures and other contexts where a real transport implementation is not available [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/transport.rs`

```text
pub struct DynamicTransportError {
    pub transport_name: Cow<'static, str>,
    pub transport_type_id: std::any::TypeId,
    #[source]
    pub error: Box<dyn std::error::Error + Send + Sync>,
}
impl DynamicTransportError {
pub fn new<T: Transport<R> + 'static, R: ServiceRole>(e: T::Error) -> Self {
        Self {
            transport_name: T::name(),
            transport_type_id: std::any::TypeId::of::<T>(),
            error: Box::new(e),
        }
    }

    /// Create a `DynamicTransportError` from raw parts.
    ///
    /// Unlike [`new`](Self::new), this does not require a concrete [`Transport`] type,
    /// making it usable in test fixtures and other contexts where a real transport
    /// implementation is not available.
pub fn from_parts(
        transport_name: impl Into<Cow<'static, str>>,
        transport_type_id: std::any::TypeId,
        error: Box<dyn std::error::Error + Send + Sync>,
    ) -> Self {
        Self {
            transport_name: transport_name.into(),
            transport_type_id,
            error,
        }
    }

    #[cfg(feature = "client")]
pub(crate) fn is_authorization_required(&self) -> bool {
        let mut error = Some(self.error.as_ref() as &(dyn std::error::Error + 'static));
        while let Some(current) = error {
            #[cfg(feature = "auth")]
            if matches!(
                current.downcast_ref::<auth::AuthError>(),
                Some(auth::AuthError::AuthorizationRequired)
            ) {
                return true;
            }

            #[cfg(feature = "transport-streamable-http-client")]
            if current.is::<streamable_http_client::AuthRequiredError>() {
                return true;
            }

            error = current.source();
        }
        false
    }
```

## A237

**Question**

```text
How can the `move` keyword be used with async blocks in Rust, and what modifier default is used for verbatim linking?
```

**Reference answer**

```text
The `move` keyword works with async blocks just as it does with closures, and the default modifier for verbatim linking is `-verbatim`.
```

**Gold evidence**

`rust-book/src/ch17-02-concurrency-with-async.md`

```text
The same basic dynamics
apply to async blocks, so the `move` keyword works with async blocks just as it
does with closures.
```

`rust-reference/src/items/external-blocks.md`

```text
The default for this modifier is `-verbatim`.
```

**Answer**

```text
The `move` keyword works with async blocks just as it does with closures [S2]. Using `async move { .. }` blocks will move all referenced variables into the resulting future [S1]. Additionally, the default for the `verbatim` linking modifier is `-verbatim` [S3].
```

**Cited passages**

[S1] `rust-reference/src/expressions/block-expr.md`

````text
::future::Future`] trait.

r[expr.block.async.layout-unspecified]
The actual data format for this type is unspecified.

> [!NOTE]
> The future type that rustc generates is roughly equivalent to an enum with one variant per `await` point, where each variant stores the data needed to resume from its corresponding point.

r[expr.block.async.edition2018]
> [!EDITION-2018]
> Async blocks are only available beginning with Rust 2018.

r[expr.block.async.capture]
### Capture modes

Async blocks capture variables from their environment using the same [capture modes] as closures. Like closures, when written `async { .. }` the capture mode for each variable will be inferred from the content of the block. `async move { .. }` blocks however will move all referenced variables into the resulting future.

r[expr.block.async.context]
### Async context

Because async blocks construct a future, they define an **async context** which can in turn contain [`await` expressions]. Async contexts are established by async blocks as well as the bodies of async functions, whose semantics are defined in terms of async blocks.

r[expr.block.async.function]
### Control-flow operators

r[expr.block.async.function.intro]
Async blocks act like a function boundary, much like closures.

r[expr.block.async.function.return-try]
Therefore, the `?` operator and `return` expressions both affect the output of the future, not the enclosing function or other context. That is, `return <expr>` from within an async block will return the result of `<expr>` as the output of the future. Similarly, if `<expr>?` propagates an error, that error is propagated as the result of the future.

r[expr.block.async.function.control-flow]
Finally, the `break` and `continue` keywords cannot be used to branch out from an async block. Therefore the following is illegal:

```rust,compile_fail
loop {
    async move {
        break; // error[E0267]: `break` inside of an `async` block
    }
}
```

r[expr.block.const]
````

[S2] `rust-book/src/ch17-02-concurrency-with-async.md`

````text
.
- The block can’t end because it is blocked on `trpl::join` completing, which
  takes us back to the top of this list.

Right now, the async block where we send the messages only _borrows_ `tx`
because sending a message doesn’t require ownership, but if we could _move_
`tx` into that async block, it would be dropped once that block ends. In the
[“Capturing References or Moving Ownership”][capture-or-move]<!-- ignore -->
section in Chapter 13, you learned how to use the `move` keyword with closures,
and, as discussed in the [“Using `move` Closures with
Threads”][move-threads]<!-- ignore --> section in Chapter 16, we often need to
move data into closures when working with threads. The same basic dynamics
apply to async blocks, so the `move` keyword works with async blocks just as it
does with closures.

In Listing 17-12, we change the block used to send messages from `async` to
`async move`.

<Listing number="17-12" caption="A revision of the code from Listing 17-11 that correctly shuts down when complete" file-name="src/main.rs">

```rust
{{#rustdoc_include ../listings/ch17-async-await/listing-17-12/src/main.rs:with-move}}
```

</Listing>

When we run _this_ version of the code, it shuts down gracefully after the last
message is sent and received. Next, let’s see what would need to change to send
data from more than one future.
````

[S3] `rust-reference/src/items/external-blocks.md`

```text
means that the native static library is simply not included into the archive and some higher level build system will need to add it later during linking of the final binary.

r[items.extern.attributes.link.modifiers-bundle.no-effect]
This modifier has no effect when building other targets like executables or dynamic libraries.

r[items.extern.attributes.link.modifiers-bundle.default]
The default for this modifier is `+bundle`.

More implementation details about this modifier can be found in [`bundle` documentation for rustc].

r[items.extern.attributes.link.modifiers-whole-archive]
#### Linking modifiers: `whole-archive`

r[items.extern.attributes.link.modifiers-whole-archive.allowed-kinds]
This modifier is only compatible with the `static` linking kind. Using any other kind will result in a compiler error.

r[items.extern.attributes.link.modifiers-whole-archive.behavior]
`+whole-archive` means that the static library is linked as a whole archive without throwing any object files away.

r[items.extern.attributes.link.modifiers-whole-archive.default]
The default for this modifier is `-whole-archive`.

More implementation details about this modifier can be found in [`whole-archive` documentation for rustc].

r[items.extern.attributes.link.modifiers-verbatim]
#### Linking modifiers: `verbatim`

r[items.extern.attributes.link.modifiers-verbatim.allowed-kinds]
This modifier is compatible with all linking kinds.

r[items.extern.attributes.link.modifiers-verbatim.behavior]
`+verbatim` means that rustc itself won't add any target-specified library prefixes or suffixes (like `lib` or `.a`) to the library name, and will try its best to ask for the same thing from the linker.

r[items.extern.attributes.link.modifiers-verbatim.behavior-negative]
`-verbatim` means that rustc will either add a target-specific prefix and suffix to the library name before passing it to linker, or won't prevent linker from implicitly adding it.

r[items.extern.attributes.link.modifiers-verbatim.default]
The default for this modifier is `-verbatim`.

More implementation details about this modifier can be found in [`verbatim` documentation for rustc].

r[items.extern.attributes.link.kind-raw-dylib]
#### `dylib` versus `raw-dylib`

r[items.extern.attributes.link.kind-raw-dylib.intro]
On Windows, linking against a dynamic library requires that an import library is provided to the linker: this is a special static library that declares all of the symbols exported by the dynamic library in such a way that the linker knows that they have to be dynamically loaded at runtime.

r[items.extern.attributes.link.kind-raw-dylib.import]
Specifying `kind = "dylib"` instructs the Rust compiler to link an import library based on the `name` key. The linker will then use its normal library resolution logic to find that import library. Alternatively, specifying `kind = "raw-dylib"` instructs the compiler to generate an import library during compilation and provide that to the linker instead.

r[items.extern.attributes.link.kind-raw-dylib.platform-specific]
`raw-dylib` is only supported on Windows. Using it when targeting other platforms will result in a compiler error.
```

## A238

**Question**

```text
What is the exact implementation detail of `validate_required_protocol_header`?
```

**Reference**: no reference.

**Answer**

```text
When `stateless_protocol_metadata_required` is enabled in stateless mode, every non-initialize Streamable HTTP JSON-RPC request POST must carry the `MCP-Protocol-Version` HTTP header [S1]. A missing header is rejected with HTTP 400 / JSON-RPC `-32020` before handler dispatch [S1]. The `server/discover` request is included so the seam aligns with the per-POST header contract, while notifications, response messages, and error messages are exempt [S1]. Additionally, `initialize` keeps its own header-matching rule [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/transport/streamable_http_server/tower.rs`

```text
fn validate_header_matches_init_body(
    headers: &http::HeaderMap,
    body_version: &str,
    request_id: Option<RequestId>,
) -> HttpResult<()> {
    let Some(header_value) = headers.get(HEADER_MCP_PROTOCOL_VERSION) else {
        return Ok(());
    };
    let header_str = header_value.to_str().map_err(|_| {
        invalid_request_jsonrpc_response(
            request_id.clone(),
            "Invalid Request: MCP-Protocol-Version header is not valid UTF-8",
        )
    })?;
    if header_str != body_version {
        tracing::warn!(
            header = header_str,
            body = body_version,
            "rejecting initialize: MCP-Protocol-Version header does not match params.protocolVersion"
        );
        return Err(invalid_request_jsonrpc_response(
            request_id,
            format!(
                "Invalid Request: MCP-Protocol-Version header ({header_str}) does not match initialize params.protocolVersion ({body_version})"
            ),
        )
        .into());
    }
    Ok(())
}
fn validate_request_protocol_version_meta(
    headers: &HeaderMap,
    message: &ClientJsonRpcMessage,
) -> HttpResult<()> {
    let ClientJsonRpcMessage::Request(request) = message else {
        return Ok(());
    };
    if matches!(&request.request, ClientRequest::InitializeRequest(_)) {
        return Ok(());
    }
    let is_discover = matches!(&request.request, ClientRequest::DiscoverRequest(_));
    let meta = request.request.get_meta();
    let header_version = headers
        .get(HEADER_MCP_PROTOCOL_VERSION)
        .and_then(|value| value.to_str().ok());
    let Some(meta_version) = meta.protocol_version() else {
        let requires_request_metadata = is_discover
            || header_version
                .is_some_and(|version| version >= ProtocolVersion::V_2026_07_28.as_str());
        if requires_request_metadata {
            let missing = meta.missing_required_keys(&ProtocolVersion::V_2026_07_28);
            return Err(invalid_params_jsonrpc_response(
                Some(request.id.clone()),
                format!(
                    "Invalid params: request _meta is missing or has malformed required fields: {}",
                    missing.join(", ")
                ),
            )
            .into());
        }
        return Ok(());
    };
    let Some(header_version) = header_version else {
return Err(header_mismatch_jsonrpc_response(
            Some(request.id.clone()),
            "request _meta protocolVersion requires MCP-Protocol-Version header",
        )
        .into());
    };
    if header_version != meta_version.as_str() {
        return Err(header_mismatch_jsonrpc_response(
            Some(request.id.clone()),
            format!(
                "MCP-Protocol-Version header ({header_version}) does not match request _meta protocolVersion ({meta_version})"
            ),
        )
        .into());
    }
    Ok(())
}

/// When `stateless_protocol_metadata_required` is enabled in stateless mode,
/// every non-initialize Streamable HTTP JSON-RPC request POST must carry the
/// `MCP-Protocol-Version` HTTP header. A missing header is rejected with
/// HTTP 400 / JSON-RPC `-32020` before handler dispatch. `server/discover`
/// is included so the seam aligns with the per-POST header contract; its
/// body-metadata rule is preserved unchanged.
fn validate_required_protocol_header(
    config: &StreamableHttpServerConfig,
    headers: &HeaderMap,
    message: &ClientJsonRpcMessage,
) -> HttpResult<()> {
    if !config.stateless_protocol_metadata_required {
        return Ok(());
    }
    let ClientJsonRpcMessage::Request(request) = message else {
        // Notifications, response messages, and error messages are exempt.
        return Ok(());
    };
    if matches!(&request.request, ClientRequest::InitializeRequest(_)) {
        // Initialize keeps its own header-matching rule.
        return Ok(());
    }
    if headers.contains_key(HEADER_MCP_PROTOCOL_VERSION) {
        return Ok(());
    }
    Err(header_mismatch_jsonrpc_response(
        Some(request.id.clone()),
        "Missing MCP-Protocol-Version header for request requiring per-request protocol metadata",
    )
    .into())
}

/// When `stateless_protocol_metadata_required` is enabled in stateless mode,
/// every non-initialize, non-discover Streamable HTTP JSON-RPC request must
/// carry `io.modelcontextprotocol/protocolVersion` in `_meta`. A missing entry
/// is rejected with HTTP 400 / JSON-RPC `-32602` (invalid_params). `initialize`,
/// `server/discover` (whose body-metadata rule is already enforced by
/// `validate_request_protocol_version_meta`), notifications, and other message
/// kinds are exempt.
fn validate_required_protocol_meta(
    config: &StreamableHttpServerConfig,
    message: &ClientJsonRpcMessage,
) -> HttpResult<()> {
    if !config.stateless_protocol_metadata_required {
        return Ok(());
    }
    let ClientJsonRpcMessage::Request(request) = message else {
        return Ok(());
    };
    if matches!(
        &request.request,
        ClientRequest::InitializeRequest(_) | ClientRequest::DiscoverRequest(_)
    ) {
        return Ok(());
    }
    if request.request.get_meta().protocol_version().is_some() {
        return Ok(());
    }
    Err(invalid_params_jsonrpc_response(
        Some(request.id.clone()),
        "Invalid params: request requires protocolVersion in request _meta",
    )
    .into())
}

/// `request_meta_malformed` marks a request missing required `_meta` fields;
/// only then is `-32602` a malformed-request 400 rather than an in-band error.
```

## A239

**Question**

```text
What is the underlying mechanism used by complete_prompt_argument to fetch context-aware completions?
```

**Reference**: no reference.

**Answer**

```text
To fetch context-aware completions, `complete_prompt_argument` builds a `CompleteRequestParams` structure containing metadata, a reference for the prompt, argument information, and context, and then calls `self.complete(request).await?`. [S1]
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/service/client.rs`

```text
pub async fn list_all_resource_templates(
        &self,
    ) -> Result<Vec<crate::model::ResourceTemplate>, ServiceError> {
        let mut resource_templates = Vec::new();
        let mut cursor = None;
        loop {
            let result = self
                .list_resource_templates(Some(PaginatedRequestParams { meta: None, cursor }))
                .await?;
            resource_templates.extend(result.resource_templates);
            cursor = result.next_cursor;
            if cursor.is_none() {
                break;
            }
        }
        Ok(resource_templates)
    }

    /// Convenient method to get completion suggestions for a prompt argument
    ///
    /// # Arguments
    /// * `prompt_name` - Name of the prompt being completed
    /// * `argument_name` - Name of the argument being completed
    /// * `current_value` - Current partial value of the argument
    /// * `context` - Optional context with previously resolved arguments
    ///
    /// # Returns
    /// CompletionInfo with suggestions for the specified prompt argument
pub async fn complete_prompt_argument(
        &self,
        prompt_name: impl Into<String>,
        argument_name: impl Into<String>,
        current_value: impl Into<String>,
        context: Option<CompletionContext>,
    ) -> Result<CompletionInfo, ServiceError> {
        let request = CompleteRequestParams {
            meta: None,
            r#ref: Reference::for_prompt(prompt_name),
            argument: ArgumentInfo {
                name: argument_name.into(),
                value: current_value.into(),
            },
            context,
        };

        let result = self.complete(request).await?;
        Ok(result.completion)
    }

    /// Convenient method to get completion suggestions for a resource URI argument
    ///
    /// # Arguments
    /// * `uri_template` - URI template pattern being completed
    /// * `argument_name` - Name of the URI parameter being completed
    /// * `current_value` - Current partial value of the parameter
    /// * `context` - Optional context with previously resolved arguments
    ///
    /// # Returns
    /// CompletionInfo with suggestions for the specified resource URI argument
pub async fn complete_resource_argument(
        &self,
        uri_template: impl Into<String>,
        argument_name: impl Into<String>,
        current_value: impl Into<String>,
        context: Option<CompletionContext>,
    ) -> Result<CompletionInfo, ServiceError> {
        let request = CompleteRequestParams {
            meta: None,
            r#ref: Reference::for_resource(uri_template),
            argument: ArgumentInfo {
                name: argument_name.into(),
                value: current_value.into(),
            },
            context,
        };

        let result = self.complete(request).await?;
        Ok(result.completion)
    }

    /// Simple completion for a prompt argument without context
    ///
    /// This is a convenience wrapper around `complete_prompt_argument` for
    /// simple completion scenarios that don't require context awareness.
pub async fn complete_prompt_simple(
        &self,
        prompt_name: impl Into<String>,
        argument_name: impl Into<String>,
        current_value: impl Into<String>,
    ) -> Result<Vec<String>, ServiceError> {
        let completion = self
            .complete_prompt_argument(prompt_name, argument_name, current_value, None)
            .await?;
        Ok(completion.values)
    }

    /// Simple completion for a resource URI argument without context
    ///
    /// This is a convenience wrapper around `complete_resource_argument` for
    /// simple completion scenarios that don't require context awareness.
```

## A240

**Question**

```text
What actions can a user take in response to an elicitation request?
```

**Reference answer**

```text
When a server requests user input through elicitation, the user can accept, decline, or cancel.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
When a server requests user input through elicitation, the user can:
```

`rmcp/crates/rmcp/src/model.rs`

```text
- Accept: Provide the requested information and continue
```

`rmcp/crates/rmcp/src/model.rs`

```text
- Decline: Refuse to provide the information but continue the operation
```

`rmcp/crates/rmcp/src/model.rs`

```text
- Cancel: Stop the entire operation
```

**Answer**

```text
In response to an elicitation request, a user can accept by providing the requested information and continuing, decline by refusing to provide information while allowing the operation to continue, or cancel to stop the entire operation [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model.rs`

```text
const_string!(ElicitationResponseNotificationMethod = "notifications/elicitation/response");

/// Represents the possible actions a user can take in response to an elicitation request.
///
/// When a server requests user input through elicitation, the user can:
/// - Accept: Provide the requested information and continue
/// - Decline: Refuse to provide the information but continue the operation
/// - Cancel: Stop the entire operation
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
pub enum ElicitationAction {
    /// User accepts the request and provides the requested information
    Accept,
    /// User declines to provide the information but allows the operation to continue
    Decline,
    /// User cancels the entire operation
    Cancel,
}

/// Wire representation for tagged elicitation parameters and legacy forms without `mode`.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(tag = "mode")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
```

## A241

**Question**

```text
What method on ServerCapabilities checks if the io.modelcontextprotocol/tasks extension is declared?
```

**Reference answer**

```text
The supports_tasks method returns true if the io.modelcontextprotocol/tasks extension is declared in Self::extensions.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/capabilities.rs`

```text
Returns `true` if the `io.modelcontextprotocol/tasks` extension
    /// (SEP-2663) is declared in [`Self::extensions`].
```

**Answer**

```text
The method on `ServerCapabilities` that checks if the tasks extension is declared is `supports_tasks()`.
```

**Cited passages**

No passage is cited.

## A242

**Question**

```text
What function is used to deserialize a JSON object into a type, and what function is used to create an OAuth HTTP client with the SDK's default reqwest configuration?
```

**Reference answer**

```text
The function `parse_json_object` is used to deserialize a JSON object into a type, and `default_oauth_http_client` is used to create an OAuth HTTP client with the SDK's default reqwest configuration.
```

**Gold evidence**

`rmcp/crates/rmcp/src/handler/server/tool.rs`

```text
pub fn parse_json_object<T: DeserializeOwned>(input: JsonObject) -> Result<T, crate::ErrorData> {
```

`rmcp/crates/rmcp/src/transport/auth.rs`

```text
pub fn default_oauth_http_client() -> Result<impl OAuthHttpClient, AuthError> {
```

**Answer**

```text
The function used to deserialize a JSON object into a type is `parse_json_object` [S7]. An OAuth HTTP client with the SDK's default reqwest configuration can be created by implementing [`OAuthHttpClient`] or by using custom network policy [S2].
```

**Cited passages**

[S2] `rmcp/crates/rmcp/src/transport/auth.rs`

```text
fn execute(&self, request: OAuthHttpRequest) -> OAuthHttpClientFuture<'_>;
}

/// Create an OAuth HTTP client with the SDK's default reqwest configuration.
///
/// Honors each request's redirect policy, with a 30-second timeout and bounded
/// response bodies. Enable a TLS feature such as `reqwest` for HTTPS requests.
/// Implement [`OAuthHttpClient`] instead when custom network policy is required.
///
/// This client does not filter resolved addresses. [`AuthorizationManager::new`]
/// builds a client that does.
```

[S7] `rmcp/crates/rmcp/src/handler/server/tool.rs`

```text
use std::{
    borrow::Cow,
    future::{Future, Ready},
    marker::PhantomData,
};

#[cfg(not(feature = "local"))]
use futures::future::BoxFuture;
use serde::de::DeserializeOwned;

use super::common::{AsRequestContext, FromContextPart};
pub use super::{
    common::{Extension, RequestId, schema_for_input, schema_for_output, schema_for_type},
    router::tool::{ToolRoute, ToolRouter},
};
use crate::{
    RoleServer,
    handler::server::wrapper::Parameters,
    model::{
        CallToolRequestParams, CallToolResponse, CallToolResult, InputRequiredResult, IntoContents,
        JsonObject,
    },
    service::{MaybeBoxFuture, MaybeSend, MaybeSendFuture, RequestContext},
};

/// Deserialize a JSON object into a type
pub fn parse_json_object<T: DeserializeOwned>(input: JsonObject) -> Result<T, crate::ErrorData> {
    serde_json::from_value(serde_json::Value::Object(input)).map_err(|e| {
        crate::ErrorData::invalid_params(
            format!("failed to deserialize parameters: {error}", error = e),
            None,
        )
    })
}
#[non_exhaustive]
```

## A243

**Question**

```text
How are elements removed or cleared from the `Extensions` map in rmcp?
```

**Reference**: no reference.

**Answer**

```text
To remove an item, the `remove` function can be used with a type parameter `T` that implements `Send + Sync + 'static` [S2]. To clear the `Extensions` of all inserted extensions, the `clear` function can be called [S2].
```

**Cited passages**

[S2] `rmcp/crates/rmcp/src/model/extension.rs`

````text
pub fn remove<T: Send + Sync + 'static>(&mut self) -> Option<T> {
        self.map
            .as_mut()
            .and_then(|map| map.remove(&TypeId::of::<T>()))
            .and_then(|boxed| boxed.into_any().downcast().ok().map(|boxed| *boxed))
    }

    /// Clear the `Extensions` of all inserted extensions.
    ///
    /// # Example
    ///
    /// ```
    /// # use rmcp::model::Extensions;
    /// let mut ext = Extensions::new();
    /// ext.insert(5i32);
    /// ext.clear();
    ///
    /// assert!(ext.get::<i32>().is_none());
    /// ```
    #[inline]
pub fn clear(&mut self) {
        if let Some(ref mut map) = self.map {
            map.clear();
        }
    }

    /// Check whether the extension set is empty or not.
    ///
    /// # Example
    ///
    /// ```
    /// # use rmcp::model::Extensions;
    /// let mut ext = Extensions::new();
    /// assert!(ext.is_empty());
    /// ext.insert(5i32);
    /// assert!(!ext.is_empty());
    /// ```
    #[inline]
````

## A244

**Question**

```text
What is the opaque identifier type for an SSE stream, and what type does read_regular_file return upon successfully reading a regular file within budget?
```

**Reference answer**

```text
The opaque identifier type for an SSE stream is `StreamId` (defined as `String`), and `read_regular_file` returns a `Vec<u8>` upon successfully reading a regular file.
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/streamable_http_server/session/store.rs`

```text
pub type StreamId = String;
```

`rmcp/crates/rmcp/src/handler/server/skill_catalog.rs`

```text
fn read_regular_file(root: &Dir, path: &str, budget: u64) -> io::Result<Vec<u8>> {
```

**Answer**

```text
The opaque identifier type for an SSE stream is `StreamId`, which is defined as a `String` [S1]. 
Upon successfully reading a regular file within budget, `read_regular_file` returns an `io::Result<Vec<u8>>` [S2].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/transport/streamable_http_server/session/store.rs`

```text
use std::pin::Pin;

use futures::Stream;

use crate::{
    model::InitializeRequestParams, transport::common::server_side_http::ServerSseMessage,
};

/// An opaque identifier for a persisted SSE event.
pub type EventId = String;

/// An opaque identifier for an SSE stream.
pub type StreamId = String;

/// A stream of persisted SSE events in delivery order.
pub type EventStream = Pin<Box<dyn Stream<Item = ServerSseMessage> + Send + Sync + 'static>>;

/// Type alias for boxed event store errors.
pub type EventStoreError = Box<dyn std::error::Error + Send + Sync + 'static>;

/// Persistent storage for resumable Streamable HTTP events.
///
/// Implementations typically use a database or distributed log shared by all
/// server instances. Event IDs must be globally unique across all streams, and
/// events must be committed before [`EventStore::store_event`] returns so the
/// returned ID is safe to send to a client.
#[async_trait::async_trait]
pub trait EventStore: Send + Sync + 'static {
    /// Persist an event and return the opaque ID clients should receive.
```

[S2] `rmcp/crates/rmcp/src/handler/server/skill_catalog.rs`

```text
fn read_regular_file(root: &Dir, path: &str, budget: u64) -> io::Result<Vec<u8>> {
    if !path
        .split('/')
        .all(|part| Path::new(part).file_name() == Some(part.as_ref()))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected normal relative path components",
        ));
    }
    // No-follow applies to the last component of an open. Open each directory
    // separately so an ancestor replaced since the walk cannot redirect the read.
    let mut dir = root;
    let mut child;
    for component in parent(path).split_terminator('/') {
        child = dir.open_dir_nofollow(component)?;
        dir = &child;
    }
    let mut options = OpenOptions::new();
    // Open nonblocking so we can reject a substituted FIFO before reading it.
    options.read(true).follow(FollowSymlinks::No).nonblock(true);
    let name = file_name(path);
    let file = dir.open_with(name, &options).map_err(|error| {
// Some systems reject a special file at open time. Inspect only the
        // entry type to classify that error; all reads use the opened handle.
        let check_type = match error.raw_os_error() {
            #[cfg(unix)]
            Some(libc::ENXIO | libc::ENODEV) => true,
            #[cfg(windows)]
            Some(code)
                if code as u32 == windows_sys::Win32::Foundation::ERROR_DIRECTORY_NOT_SUPPORTED =>
            {
                true
            }
            _ => matches!(
                error.kind(),
                io::ErrorKind::PermissionDenied | io::ErrorKind::Unsupported
            ),
        };
        if check_type && dir.symlink_metadata(name).is_ok_and(|m| !m.is_file()) {
            io::Error::new(io::ErrorKind::NotFound, "walked regular file was replaced")
        } else {
            error
        }
    })?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "walked regular file was replaced",
        ));
    }
    let mut bytes = Vec::new();
    file.take(budget).read_to_end(&mut bytes)?;
Ok(bytes)
}
```

## A245

**Question**

```text
What distinguishes the borrow-checking behavior of RefCell<T> at runtime compared to compile-time checks, and how does pattern matching allow extracting values bound to enum variants?
```

**Reference answer**

```text
RefCell<T> allows immutable or mutable borrows checked at runtime rather than at compile time, and match arms can bind to the parts of values that match a pattern to extract values out of enum variants.
```

**Gold evidence**

`rust-book/src/ch15-05-interior-mutability.md`

```text
Cell<T>` allows
  immutable or mutable borrows checked at runtime.
```

`rust-book/src/ch06-02-match.md`

```text
Another useful feature of match arms is that they can bind to the parts of the
values that match the pattern.
```

**Answer**

```text
With `RefCell<T>`, borrowing rules are enforced at runtime rather than compile time, meaning that if you break the rules, your program will panic and exit instead of producing a compiler error [S1]. Pattern matching allows you to bind to parts of values that match a pattern, which is how you can extract values out of enum variants [S6].
```

**Cited passages**

[S1] `rust-book/src/ch15-05-interior-mutability.md`

```text
`RefCell<T>` type that follows the
interior mutability pattern.

<!-- Old headings. Do not remove or links may break. -->

<a id="enforcing-borrowing-rules-at-runtime-with-refcellt"></a>

### Enforcing Borrowing Rules at Runtime

Unlike `Rc<T>`, the `RefCell<T>` type represents single ownership over the data
it holds. So, what makes `RefCell<T>` different from a type like `Box<T>`?
Recall the borrowing rules you learned in Chapter 4:

- At any given time, you can have _either_ one mutable reference or any number
  of immutable references (but not both).
- References must always be valid.

With references and `Box<T>`, the borrowing rules’ invariants are enforced at
compile time. With `RefCell<T>`, these invariants are enforced _at runtime_.
With references, if you break these rules, you’ll get a compiler error. With
`RefCell<T>`, if you break these rules, your program will panic and exit.

The advantages of checking the borrowing rules at compile time are that errors
will be caught sooner in the development process, and there is no impact on
runtime performance because all the analysis is completed beforehand. For those
reasons, checking the borrowing rules at compile time is the best choice in the
majority of cases, which is why this is Rust’s default.

The advantage of checking the borrowing rules at runtime instead is that
certain memory-safe scenarios are then allowed, where they would’ve been
disallowed by the compile-time checks. Static analysis, like the Rust compiler,
is inherently conservative. Some properties of code are impossible to detect by
analyzing the code: The most famous example is the Halting Problem, which is
beyond the scope of this book but is an interesting topic to research.
```

[S6] `rust-book/src/ch06-02-match.md`

````text
and-pattern-matching/no-listing-08-match-arm-multiple-lines/src/main.rs:here}}
```

### Patterns That Bind to Values

Another useful feature of match arms is that they can bind to the parts of the
values that match the pattern. This is how we can extract values out of enum
variants.

As an example, let’s change one of our enum variants to hold data inside it.
From 1999 through 2008, the United States minted quarters with different
designs for each of the 50 states on one side. No other coins got state
designs, so only quarters have this extra value. We can add this information to
our `enum` by changing the `Quarter` variant to include a `UsState` value
stored inside it, which we’ve done in Listing 6-4.

<Listing number="6-4" caption="A `Coin` enum in which the `Quarter` variant also holds a `UsState` value">

```rust
{{#rustdoc_include ../listings/ch06-enums-and-pattern-matching/listing-06-04/src/main.rs:here}}
```

</Listing>
````

## A246

**Question**

```text
Which constant represents the most recent protocol revision that still includes the initialization handshake?
```

**Reference answer**

```text
The newest protocol version that still has an `initialize` handshake.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
The newest protocol version that still has an `initialize` handshake.
```

**Answer**

```text
The constant `LATEST_WITH_INITIALIZE` represents the newest protocol version that still has an `initialize` handshake [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model.rs`

````text
impl ProtocolVersion {
    pub const V_2026_07_28: Self = Self(Cow::Borrowed("2026-07-28"));
    pub const V_2025_11_25: Self = Self(Cow::Borrowed("2025-11-25"));
    pub const V_2025_06_18: Self = Self(Cow::Borrowed("2025-06-18"));
    pub const V_2025_03_26: Self = Self(Cow::Borrowed("2025-03-26"));
    pub const V_2024_11_05: Self = Self(Cow::Borrowed("2024-11-05"));

    /// The newest protocol version known to this SDK.
    pub const LATEST: Self = Self::V_2026_07_28;

    /// First protocol version that requires SEP-2243 standard HTTP headers.
    pub const STANDARD_HEADERS: Self = Self::V_2026_07_28;

    /// First protocol version that replaced the `initialize` handshake with
    /// per-request `_meta` (SEP-2567).
    pub const NO_INITIALIZE: Self = Self::V_2026_07_28;

    /// The newest protocol version that still has an `initialize` handshake.
    ///
    /// From [`Self::NO_INITIALIZE`] onward the lifecycle moved into per-request
/// `_meta`, so there is no handshake left to answer. A server replying to
    /// `initialize` can therefore never name [`Self::LATEST`] once `LATEST`
    /// reaches that revision — it has to name this one instead.
    ///
    /// Use this, not `LATEST`, whenever the subject is the handshake itself:
    /// the version a server can echo from `initialize`, or the version a test
    /// needs in order to exercise session-based behavior.
    ///
    /// ```
    /// # use rmcp::model::ProtocolVersion;
    /// assert!(ProtocolVersion::LATEST_WITH_INITIALIZE.has_initialize());
    /// assert!(!ProtocolVersion::LATEST.has_initialize());
    /// ```
    pub const LATEST_WITH_INITIALIZE: Self = Self::V_2025_11_25;

    /// All protocol versions known to this SDK, oldest first.
    pub const KNOWN_VERSIONS: &[Self] = &[
        Self::V_2024_11_05,
        Self::V_2025_03_26,
        Self::V_2025_06_18,
        Self::V_2025_11_25,
        Self::V_2026_07_28,
    ];

    /// Returns the string representation of this protocol version.
pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether this revision negotiates its lifecycle over the `initialize`
    /// handshake.
    ///
    /// `false` from [`Self::NO_INITIALIZE`] onward, where SEP-2567 moved the
    /// lifecycle into per-request `_meta`. Unknown versions are compared
    /// lexically, which orders correctly because every revision is dated
    /// `YYYY-MM-DD`.
    ///
    /// ```
    /// # use rmcp::model::ProtocolVersion;
    /// assert!(ProtocolVersion::V_2025_11_25.has_initialize());
    /// assert!(!ProtocolVersion::V_2026_07_28.has_initialize());
    /// ```
pub fn has_initialize(&self) -> bool {
        self.as_str() < Self::NO_INITIALIZE.as_str()
    }

    /// The known versions up to and including `max`, oldest first.
    ///
    /// Servers that implement every revision up to some ceiling can return
    /// this from `supported_protocol_versions` instead of filtering
    /// [`Self::KNOWN_VERSIONS`] by hand. `max` itself need not be a known
    /// version; the result is empty when it predates all of them.
    ///
    /// The result borrows from [`Self::KNOWN_VERSIONS`], so call it directly
    /// in the method body — it needs no `static` and no `LazyLock`:
    ///
    /// ```rust,ignore
    /// const MAX_SUPPORTED: ProtocolVersion = ProtocolVersion::V_2025_11_25;
    ///
    /// fn supported_protocol_versions(&self) -> Cow<'static, [ProtocolVersion]> {
    ///     Cow::Borrowed(ProtocolVersion::known_up_to(&MAX_SUPPORTED))
    /// }
    /// ```
    ///
    /// ```
    /// # use rmcp::model::ProtocolVersion;
````

## A247

**Question**

```text
What is the fixed value assigned to the result_type field within the CreateTaskResult structure?
```

**Reference answer**

```text
Always "task".
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/task.rs`

```text
/// Always `"task"
```

**Answer**

```text
The fixed value assigned to the `result_type` field within the `CreateTaskResult` structure is always `"task"`. [S1]
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model/task.rs`

```text
pub struct CreateTaskResult {
    /// Always `"task"`.
    pub result_type: ResultType,
    /// Seed state of the newly created task, flattened at the top level.
    #[serde(flatten)]
    pub task: Task,
    #[serde(rename = "_meta", default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<MetaObject>,
}

// Custom deserializer that requires `resultType: "task"`. Without this,
// `CreateTaskResult` would greedily match other task-shaped results (e.g.
// `tasks/get` responses, which also carry `taskId`/`status` at the top level
// but use `resultType: "complete"`) inside `#[serde(untagged)]` unions such
// as `ServerResult`.
impl<'de> Deserialize<'de> for CreateTaskResult {
```

## A248

**Question**

```text
What are annotations on content and resources meant for?
```

**Reference answer**

```text
Optional annotations for the client. The client can use annotations to inform how objects are used or displayed.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/annotated.rs`

```text
/// Optional annotations for the client. The client can use annotations to inform how objects are
/// used or displayed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
pub struct Annotations {
```

**Answer**

```text
Annotations carry optional hints about audience, priority, and freshness [S1]. The client can use annotations to inform how objects are used or displayed [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model/annotated.rs`

```text
//! Annotations for content blocks and resources.
//!
//! The `Annotations` struct carries optional hints about audience, priority, and freshness.
//! Individual content/resource types embed `annotations: Option<Annotations>` directly.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::Role;

/// Optional annotations for the client. The client can use annotations to inform how objects are
/// used or displayed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
pub struct Annotations {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audience: Option<Vec<Role>>,
    #[serde(
        default,
        deserialize_with = "super::serde_impl::json_float::option_f32",
        skip_serializing_if = "Option::is_none"
    )]
    pub priority: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none", rename = "lastModified")]
    pub last_modified: Option<String>,
}
```

## A249

**Question**

```text
What is the primary purpose of integration tests in Rust?
```

**Reference answer**

```text
To verify that various components of a library function correctly when combined.
```

**Gold evidence**

`rust-book/src/ch11-03-test-organization.md`

```text
Their purpose is to test
whether many parts of your library work together correctly.
```

**Answer**

```text
The purpose of integration tests is to test whether many parts of a library work together correctly [S1][S2]. They check that multiple modules work together properly by using the library's public API in the same way external code would [S2][S5].
```

**Cited passages**

[S1] `rust-book/src/ch11-03-test-organization.md`

````text
can call `internal_adder`. If you
don’t think private functions should be tested, there’s nothing in Rust that
will compel you to do so.

### Integration Tests

In Rust, integration tests are entirely external to your library. They use your
library in the same way any other code would, which means they can only call
functions that are part of your library’s public API. Their purpose is to test
whether many parts of your library work together correctly. Units of code that
work correctly on their own could have problems when integrated, so test
coverage of the integrated code is important as well. To create integration
tests, you first need a _tests_ directory.

#### The _tests_ Directory

We create a _tests_ directory at the top level of our project directory, next
to _src_. Cargo knows to look for integration test files in this directory. We
can then make as many test files as we want, and Cargo will compile each of the
files as an individual crate.

Let’s create an integration test. With the code in Listing 11-12 still in the
_src/lib.rs_ file, make a _tests_ directory, and create a new file named
_tests/integration_test.rs_. Your directory structure should look like this:

```text
adder
├── Cargo.lock
├── Cargo.toml
├── src
│   └── lib.rs
└── tests
    └── integration_test.rs
```

Enter the code in Listing 11-13 into the _tests/integration_test.rs_ file.

<Listing number="11-13" file-name="tests/integration_test.rs" caption="An integration test of a function in the `adder` crate">

```rust,ignore
{{#rustdoc_include ../listings/ch11-writing-automated-tests/listing-11-13/tests/integration_test.rs}}
```

</Listing>

Each file in the _tests_ directory is a separate crate, so we need to bring our
library into each test crate’s scope. For that reason, we add `use
adder::add_two;` at the top of the code, which we didn’t need in the unit tests.

We don’t need to annotate any code in _tests/integration_test.rs_ with
`#[cfg(test)]`. Cargo treats the _tests_ directory specially and compiles files
in this directory only when we run `cargo test`. Run `cargo test` now:

```console
{{#include ../listings/ch11-writing-automated-tests/listing-11-13/output.txt}}
```
````

[S2] `rust-book/src/ch11-03-test-organization.md`

````text
src
│   └── lib.rs
└── tests
    ├── common
    │   └── mod.rs
    └── integration_test.rs
```

This is the older naming convention that Rust also understands that we mentioned
in [“Alternate File Paths”][alt-paths]<!-- ignore --> in Chapter 7. Naming the
file this way tells Rust not to treat the `common` module as an integration test
file. When we move the `setup` function code into _tests/common/mod.rs_ and
delete the _tests/common.rs_ file, the section in the test output will no longer
appear. Files in subdirectories of the _tests_ directory don’t get compiled as
separate crates or have sections in the test output.

After we’ve created _tests/common/mod.rs_, we can use it from any of the
integration test files as a module. Here’s an example of calling the `setup`
function from the `it_adds_two` test in _tests/integration_test.rs_:

<span class="filename">Filename: tests/integration_test.rs</span>

```rust,ignore
{{#rustdoc_include ../listings/ch11-writing-automated-tests/no-listing-13-fix-shared-test-code-problem/tests/integration_test.rs}}
```

Note that the `mod common;` declaration is the same as the module declaration
we demonstrated in Listing 7-21. Then, in the test function, we can call the
`common::setup()` function.

#### Integration Tests for Binary Crates

If our project is a binary crate that only contains a _src/main.rs_ file and
doesn’t have a _src/lib.rs_ file, we can’t create integration tests in the
_tests_ directory and bring functions defined in the _src/main.rs_ file into
scope with a `use` statement. Only library crates expose functions that other
crates can use; binary crates are meant to be run on their own.

This is one of the reasons Rust projects that provide a binary have a
straightforward _src/main.rs_ file that calls logic that lives in the
_src/lib.rs_ file. Using that structure, integration tests _can_ test the
library crate with `use` to make the important functionality available. If the
important functionality works, the small amount of code in the _src/main.rs_
file will work as well, and that small amount of code doesn’t need to be tested.

## Summary

Rust’s testing features provide a way to specify how code should function to
ensure that it continues to work as you expect, even as you make changes. Unit
tests exercise different parts of a library separately and can test private
implementation details. Integration tests check that many parts of the library
work together correctly, and they use the library’s public API to test the code
in the same way external code will use it. Even though Rust’s type system and
ownership rules help prevent some kinds of bugs, tests are still important to
reduce logic bugs having to do with how your code is expected to behave.

Let’s combine the knowledge you learned in this chapter and in previous
chapters to work on a project!
````

[S5] `rust-book/src/ch11-03-test-organization.md`

```text
## Test Organization

As mentioned at the start of the chapter, testing is a complex discipline, and
different people use different terminology and organization. The Rust community
thinks about tests in terms of two main categories: unit tests and integration
tests. _Unit tests_ are small and more focused, testing one module in isolation
at a time, and can test private interfaces. _Integration tests_ are entirely
external to your library and use your code in the same way any other external
code would, using only the public interface and potentially exercising multiple
modules per test.

Writing both kinds of tests is important to ensure that the pieces of your
library are doing what you expect them to, separately and together.

### Unit Tests

The purpose of unit tests is to test each unit of code in isolation from the
rest of the code to quickly pinpoint where code is and isn’t working as
expected. You’ll put unit tests in the _src_ directory in each file with the
code that they’re testing. The convention is to create a module named `tests`
in each file to contain the test functions and to annotate the module with
`cfg(test)`.
```

## A250

**Question**

```text
What is the struct name representing the client role, and which struct represents the parameters for calling a tool provided by an MCP server?
```

**Reference answer**

```text
The struct representing the client role is RoleClient, and the struct containing parameters for calling a tool is CallToolRequestParams.
```

**Gold evidence**

`rmcp/crates/rmcp/src/service/client.rs`

```text
pub struct RoleClient;
```

`rmcp/crates/rmcp/src/model.rs`

```text
pub struct CallToolRequestParams {
```

**Answer**

```text
The struct name representing the client role is `RoleClient` [S6]. The parameters for calling a tool provided by an MCP server are represented by the `CallToolRequestMethod` type, which is defined as a `RequestOptionalParam<CallToolRequestMethod, PaginatedRequestParams>` [S7] (or contains the tool name and optional arguments as described for `CallToolRequestMethod` [S7]).
```

**Cited passages**

[S6] `rmcp/crates/rmcp/src/service/client.rs`

```text
pub struct RoleClient;

/// Select the first client-preferred protocol version supported by the server.
///
/// Returns `None` when no version is shared.
```

[S7] `rmcp/crates/rmcp/src/model.rs`

```text
pub fn into_typed<T>(self) -> Result<T, serde_json::Error>
    where
        T: DeserializeOwned,
    {
        let raw_text = match (self.structured_content, &self.content.first()) {
            (Some(value), _) => return serde_json::from_value(value),
            (None, Some(contents)) => {
                if let Some(text) = contents.as_text() {
                    let text = &text.text;
                    Some(text)
                } else {
                    None
                }
            }
            (None, None) => None,
        };
        if let Some(text) = raw_text {
            return serde_json::from_str(text);
        }
        serde_json::from_value(serde_json::Value::Null)
    }
}

const_string!(ListToolsRequestMethod = "tools/list");
/// Request to list all available tools from a server
pub type ListToolsRequest = RequestOptionalParam<ListToolsRequestMethod, PaginatedRequestParams>;

paginated_result!(
    ListToolsResult {
        tools: Vec<Tool>
    }
);

const_string!(CallToolRequestMethod = "tools/call");
/// Parameters for calling a tool provided by an MCP server.
///
/// Contains the tool name and optional arguments needed to execute
/// the tool operation.
```

## A251

**Question**

```text
What is the default limit for ordinary HTTP POST requests operating simultaneously?
```

**Reference answer**

```text
The maximum number of concurrent ordinary HTTP POSTs defaults to 16.
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
Maximum number of ordinary http POSTs in progress (default: 16).
```

**Answer**

```text
The default limit for ordinary HTTP POST requests in progress is 16 [S2][S3].
```

**Cited passages**

[S2] `rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
pub struct StreamableHttpClientTransportConfig {
    pub uri: Arc<str>,
    pub retry_config: Arc<dyn SseRetryPolicy>,
    pub channel_buffer_capacity: usize,
    /// Maximum number of ordinary http POSTs in progress (default: 16).
    /// A POST stops counting when it completes or opens an sse response stream.
    /// Zero is treated as one. Cancellation and replies use a separate queue
    /// with one extra POST slot and use [`Self::control_request_timeout`].
    pub max_concurrent_requests: usize,
    /// Maximum time a cancellation or reply POST can run after it starts (default: five seconds).
    /// Time spent waiting in the control queue does not count toward this timeout.
    pub control_request_timeout: Duration,
    /// Maximum wait for old POSTs to finish before session recovery (default: five seconds).
    /// The new initialization handshake has a separate timeout of the same length.
    /// An unfinished old POST returns [`StreamableHttpError::SessionRecoveryTimeout`]
    /// and is not retried because the server may have processed it.
    pub session_recovery_timeout: Duration,
    /// if true, the transport will not require a session to be established
    pub allow_stateless: bool,
    /// The value to send in the authorization header
    pub auth_header: Option<String>,
```

[S3] `rmcp/README.md`

````text
://localhost:8000/mcp");
let client = ClientConfig::default().serve(transport).await?;
```

The client allows up to 16 ordinary http POSTs at once. Configure this with
`StreamableHttpClientTransportConfig::with_uri(url).max_concurrent_requests(n)`;
`1` keeps ordinary POSTs serial, and `0` is treated as `1`. An open sse response
stream does not count against this limit. Cancellation and replies use a
separate queue with one extra POST slot. Configure their timeout with
`control_request_timeout` (default: five seconds). The timeout starts when the
POST starts, excluding time in the queue. Cancellation stops a queued or active
POST immediately.
For an open legacy response stream, the client stops reading but keeps the stream
alive until the cancellation send finishes or is dropped. This lets custom http
adapters handle cancellation before their stream state is removed.

Session recovery waits up to five seconds for old POSTs, then stops any that
remain. Those POSTs are not retried because the server may have processed them.
Configure this wait and the separate
reinitialization timeout with `session_recovery_timeout`. Callers still decide
which tools may run at the same time and which need approval.
````

## A252

**Question**

```text
How can you override the default behavior of `cargo new` to force the initialization of a Git repository even if you are already inside an existing Git repository?
```

**Reference answer**

```text
you can override this behavior by using `cargo new --vcs=git`
```

**Gold evidence**

`rust-book/src/ch01-03-hello-cargo.md`

```text
you can override this behavior by using `cargo new --vcs=git`.
```

**Answer**

```text
You can override the default behavior by using the `cargo new --vcs=git` flag [S1].
```

**Cited passages**

[S1] `rust-book/src/ch01-03-hello-cargo.md`

````text
! If you see an error, such as `command
not found`, look at the documentation for your method of installation to
determine how to install Cargo separately.

### Creating a Project with Cargo

Let’s create a new project using Cargo and look at how it differs from our
original “Hello, world!” project. Navigate back to your _projects_ directory
(or wherever you decided to store your code). Then, on any operating system,
run the following:

```console
$ cargo new hello_cargo
$ cd hello_cargo
```

The first command creates a new directory and project called _hello_cargo_.
We’ve named our project _hello_cargo_, and Cargo creates its files in a
directory of the same name.

Go into the _hello_cargo_ directory and list the files. You’ll see that Cargo
has generated two files and one directory for us: a _Cargo.toml_ file and a
_src_ directory with a _main.rs_ file inside.

It has also initialized a new Git repository along with a _.gitignore_ file.
Git files won’t be generated if you run `cargo new` within an existing Git
repository; you can override this behavior by using `cargo new --vcs=git`.

> Note: Git is a common version control system. You can change `cargo new` to
> use a different version control system or no version control system by using
> the `--vcs` flag. Run `cargo new --help` to see the available options.

Open _Cargo.toml_ in your text editor of choice. It should look similar to the
code in Listing 1-2.

<Listing number="1-2" file-name="Cargo.toml" caption="Contents of *Cargo.toml* generated by `cargo new`">

```toml
[package]
name = "hello_cargo"
version = "0.1.0"
edition = "2024"

[dependencies]
```

</Listing>

This file is in the [_TOML_][toml]<!-- ignore --> (_Tom’s Obvious, Minimal
Language_) format, which is Cargo’s configuration format.
````

## A253

**Question**

```text
What is the opaque identifier type for an SSE stream, and what type does read_regular_file return upon successfully reading a regular file within budget?
```

**Reference answer**

```text
The opaque identifier type for an SSE stream is `StreamId` (defined as `String`), and `read_regular_file` returns a `Vec<u8>` upon successfully reading a regular file.
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/streamable_http_server/session/store.rs`

```text
pub type StreamId = String;
```

`rmcp/crates/rmcp/src/handler/server/skill_catalog.rs`

```text
fn read_regular_file(root: &Dir, path: &str, budget: u64) -> io::Result<Vec<u8>> {
```

**Answer**

```text
The opaque identifier type for an SSE stream is `StreamId` (defined as `String`) [S1]. Upon successfully reading a regular file within budget, `read_regular_file` returns a `Vec<u8>` wrapped in an `io::Result` [S2].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/transport/streamable_http_server/session/store.rs`

```text
use std::pin::Pin;

use futures::Stream;

use crate::{
    model::InitializeRequestParams, transport::common::server_side_http::ServerSseMessage,
};

/// An opaque identifier for a persisted SSE event.
pub type EventId = String;

/// An opaque identifier for an SSE stream.
pub type StreamId = String;

/// A stream of persisted SSE events in delivery order.
pub type EventStream = Pin<Box<dyn Stream<Item = ServerSseMessage> + Send + Sync + 'static>>;

/// Type alias for boxed event store errors.
pub type EventStoreError = Box<dyn std::error::Error + Send + Sync + 'static>;

/// Persistent storage for resumable Streamable HTTP events.
///
/// Implementations typically use a database or distributed log shared by all
/// server instances. Event IDs must be globally unique across all streams, and
/// events must be committed before [`EventStore::store_event`] returns so the
/// returned ID is safe to send to a client.
#[async_trait::async_trait]
pub trait EventStore: Send + Sync + 'static {
    /// Persist an event and return the opaque ID clients should receive.
```

[S2] `rmcp/crates/rmcp/src/handler/server/skill_catalog.rs`

```text
fn read_regular_file(root: &Dir, path: &str, budget: u64) -> io::Result<Vec<u8>> {
    if !path
        .split('/')
        .all(|part| Path::new(part).file_name() == Some(part.as_ref()))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected normal relative path components",
        ));
    }
    // No-follow applies to the last component of an open. Open each directory
    // separately so an ancestor replaced since the walk cannot redirect the read.
    let mut dir = root;
    let mut child;
    for component in parent(path).split_terminator('/') {
        child = dir.open_dir_nofollow(component)?;
        dir = &child;
    }
    let mut options = OpenOptions::new();
    // Open nonblocking so we can reject a substituted FIFO before reading it.
    options.read(true).follow(FollowSymlinks::No).nonblock(true);
    let name = file_name(path);
    let file = dir.open_with(name, &options).map_err(|error| {
// Some systems reject a special file at open time. Inspect only the
        // entry type to classify that error; all reads use the opened handle.
        let check_type = match error.raw_os_error() {
            #[cfg(unix)]
            Some(libc::ENXIO | libc::ENODEV) => true,
            #[cfg(windows)]
            Some(code)
                if code as u32 == windows_sys::Win32::Foundation::ERROR_DIRECTORY_NOT_SUPPORTED =>
            {
                true
            }
            _ => matches!(
                error.kind(),
                io::ErrorKind::PermissionDenied | io::ErrorKind::Unsupported
            ),
        };
        if check_type && dir.symlink_metadata(name).is_ok_and(|m| !m.is_file()) {
            io::Error::new(io::ErrorKind::NotFound, "walked regular file was replaced")
        } else {
            error
        }
    })?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "walked regular file was replaced",
        ));
    }
    let mut bytes = Vec::new();
    file.take(budget).read_to_end(&mut bytes)?;
Ok(bytes)
}
```

## A254

**Question**

```text
What configuration method can be used on StreamableHttpClientTransportConfig to set custom HTTP headers, and what error code represents a header mismatch?
```

**Reference answer**

```text
The custom_headers method on StreamableHttpClientTransportConfig allows setting custom HTTP headers, and ErrorCode::HEADER_MISMATCH represents the error code for a header mismatch (-32020).
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
/// Set custom HTTP headers to include with every request
```

`rmcp/crates/rmcp/src/model.rs`

```text
pub const HEADER_MISMATCH: Self = Self(-32020);
```

**Answer**

```text
The `custom_headers` configuration method can be used on `StreamableHttpClientTransportConfig` to set custom HTTP headers to include with every request [S1]. 
A header mismatch is represented by the error code `ErrorCode::HEADER_MISMATCH`, which maps to `http::StatusCode::BAD_REQUEST` [S5][S8].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

````text
pub fn auth_header<T: Into<String>>(mut self, value: T) -> Self {
        // set our authorization header
        self.auth_header = Some(value.into());
        self
    }

    /// Set custom HTTP headers to include with every request
    ///
    /// # Arguments
    ///
    /// * `custom_headers` - A HashMap of header names to header values
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// use std::collections::HashMap;
    /// use http::{HeaderName, HeaderValue};
    /// use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
    ///
    /// let mut headers = HashMap::new();
    /// headers.insert(
    ///     HeaderName::from_static("x-custom-header"),
    ///     HeaderValue::from_static("custom-value")
    /// );
    ///
    /// let config = StreamableHttpClientTransportConfig::with_uri("http://localhost:8000")
    ///     .custom_headers(headers);
    /// ```
pub fn custom_headers(mut self, custom_headers: HashMap<HeaderName, HeaderValue>) -> Self {
        self.custom_headers = custom_headers;
        self
    }

    /// Set the maximum raw size of one SSE event accepted from the server.
````

[S5] `rmcp/crates/rmcp/src/transport/streamable_http_server/tower.rs`

```text
fn header_mismatch_jsonrpc_response(
    id: Option<RequestId>,
    message: impl Into<Cow<'static, str>>,
) -> BoxResponse {
    let err = JsonRpcError::new(id, ErrorData::header_mismatch(message, None));
    let body = serde_json::to_vec(&err).expect("serialize JsonRpcError");
    Response::builder()
        .status(http::StatusCode::BAD_REQUEST)
        .header(http::header::CONTENT_TYPE, JSON_MIME_TYPE)
        .body(Full::new(Bytes::from(body)).boxed())
        .expect("valid response")
}

/// Validates SEP-2243 `Mcp-Method` / `Mcp-Name` / `Mcp-Param-*` headers against the body.
///
/// Only enforced when the request declares a protocol version `>= STANDARD_HEADERS`.
/// The `initialize` handshake is exempt from *requiring* them: clients emit these
/// headers only after the version has been negotiated. But like
/// `validate_header_matches_init_body`, a *supplied* `Mcp-Method` header that
/// contradicts the body is rejected — middleboxes route on the header without
```

[S8] `rmcp/crates/rmcp/src/transport/streamable_http_server/tower.rs`

```text
fn header_mismatch_maps_to_bad_request() {
        assert_eq!(
            jsonrpc_http_status(&error_message(ErrorCode::HEADER_MISMATCH), false),
            http::StatusCode::BAD_REQUEST
        );
    }

    #[test]
```

## A255

**Question**

```text
What is the default maximum size for an individual SSE event in the Streamable HTTP clients?
```

**Reference answer**

```text
The default maximum size for an individual SSE event is 16 MiB (represented by DEFAULT_MAX_SSE_EVENT_SIZE, with json response at 16 MiB and error response at 64 KiB, while the text mentions 'The defaults are 16 MiB per SSE event').
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
The defaults are 16 MiB per SSE event, 16 MiB per JSON response, and 64 KiB
/// per HTTP diagnostic pre
```

**Answer**

```text
The default maximum size for an individual SSE event is 16 MiB (or 16 * 1024 * 1024 bytes) [S3][S9].
```

**Cited passages**

[S3] `rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
fn default() -> Self {
        Self {
            max_sse_event_size: DEFAULT_MAX_SSE_EVENT_SIZE,
            max_json_response_size: 16 * 1024 * 1024,
            max_error_response_size: 64 * 1024,
        }
    }
}

/// HTTP backend used by [`StreamableHttpClientTransport`].
///
/// The built-in reqwest and Unix socket clients enforce [`StreamableHttpResponseLimits`]
/// (defaulting to 16 MiB per complete JSON response, 64 KiB per HTTP diagnostic
/// prefix, and 16 MiB per SSE event). Limits count bytes before parsing (after
/// decompression, when enabled in reqwest). Oversized
/// JSON bodies are rejected rather than truncated and parsed (reqwest JSON 5xx
/// failures retain HTTP status metadata), while non-JSON error bodies retain at
/// most the diagnostic prefix so legacy discovery fallback still succeeds.
/// These are size limits, not timeouts for servers that stop sending data.
///
/// Custom implementations that parse SSE responses must override
/// [`Self::post_message_with_max_sse_event_size`] and
/// [`Self::get_stream_with_max_sse_event_size`] to enforce the transport's
/// configured event-size limit.
/// Implementations that buffer JSON or HTTP error responses must also override
```

[S9] `rmcp/crates/rmcp/src/transport/common/client_side_sse.rs`

```text
use std::{
    pin::Pin,
    sync::Arc,
    task::{Poll, ready},
    time::Duration,
};

use bytes::Bytes;
use futures::{Stream, StreamExt, stream::BoxStream};
use sse_stream::{Error as SseError, Sse, SseStream};
use thiserror::Error;

use crate::model::ServerJsonRpcMessage;

pub type BoxedSseResponse = BoxStream<'static, Result<Sse, SseError>>;

/// Maximum raw size of one SSE event accepted from a remote server.
pub(crate) const DEFAULT_MAX_SSE_EVENT_SIZE: usize = 16 * 1024 * 1024;

#[derive(Debug, Error)]
enum BoundedSseStreamError {
    #[error(transparent)]
    Source(Box<dyn std::error::Error + Send + Sync>),
    #[error("SSE event exceeded the maximum size of {max_size} bytes")]
    EventTooLarge { max_size: usize },
}

#[derive(Debug)]
```

## A256

**Question**

```text
What information does a skill resource carry about each file's bytes?
```

**Reference answer**

```text
One file of a skill, with the digest and size of its bytes.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/skill.rs`

```text
/// One file of a skill, with the digest and size of its bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
pub struct SkillResource {
```

**Answer**

```text
A skill resource carries a resource URI of the file, a digest starting with `sha256:` followed by 64 lowercase hex characters, and the length of the file in bytes [S3].
```

**Cited passages**

[S3] `rmcp/crates/rmcp/src/model/skill.rs`

```text
pub struct SkillResource {
    /// Resource URI of the file.
    pub uri: String,
    /// `sha256:` followed by 64 lowercase hex characters.
    pub digest: String,
    /// Length of the file in bytes.
    pub size: u64,
}
```

## A257

**Question**

```text
What is an EventId in the session store?
```

**Reference answer**

```text
An opaque identifier for a persisted SSE event.
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/streamable_http_server/session/store.rs`

```text
/// An opaque identifier for a persisted SSE event.
pub type EventId = String;
```

**Answer**

```text
An EventId is an opaque identifier for a persisted SSE event [S1]. Structurally, it consists of an `http_request_id` (which is an `Option<HttpRequestId>`) and an `index` (which is a `usize`) [S3].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/transport/streamable_http_server/session/store.rs`

```text
use std::pin::Pin;

use futures::Stream;

use crate::{
    model::InitializeRequestParams, transport::common::server_side_http::ServerSseMessage,
};

/// An opaque identifier for a persisted SSE event.
pub type EventId = String;

/// An opaque identifier for an SSE stream.
pub type StreamId = String;

/// A stream of persisted SSE events in delivery order.
pub type EventStream = Pin<Box<dyn Stream<Item = ServerSseMessage> + Send + Sync + 'static>>;

/// Type alias for boxed event store errors.
pub type EventStoreError = Box<dyn std::error::Error + Send + Sync + 'static>;

/// Persistent storage for resumable Streamable HTTP events.
///
/// Implementations typically use a database or distributed log shared by all
/// server instances. Event IDs must be globally unique across all streams, and
/// events must be committed before [`EventStore::store_event`] returns so the
/// returned ID is safe to send to a client.
#[async_trait::async_trait]
pub trait EventStore: Send + Sync + 'static {
    /// Persist an event and return the opaque ID clients should receive.
///
    /// The store assigns a globally unique ID and must retain its association
    /// with `stream_id` so a later replay only returns events from that stream.
    async fn store_event(
        &self,
        stream_id: &str,
        event: &ServerSseMessage,
    ) -> Result<EventId, EventStoreError>;

    /// Return events strictly after `last_event_id` in delivery order.
    ///
    /// Implementations must locate the stream from the globally unique event
    /// ID and yield only later events from that stream, with their originally
    /// assigned event IDs.
    ///
    /// A finite stream enables reconnect-and-poll behavior. Implementations
    /// backed by a distributed log may keep the stream open to deliver new
    /// events as they are appended by any server instance.
```

[S3] `rmcp/crates/rmcp/src/transport/streamable_http_server/session/local.rs`

```text
pub struct EventId {
    http_request_id: Option<HttpRequestId>,
    index: usize,
}
impl std::fmt::Display for EventId {
```

## A258

**Question**

```text
What is the size of a reference to a sized type on a 64-bit target, and which rule determines how input lifetimes are assigned to function parameters when references lack explicit annotations?
```

**Reference answer**

```text
On a 64-bit target, pointers and references have the same size as `usize`, which is 8 bytes. The first rule for lifetime elision assigns a distinct lifetime parameter to each input parameter that is a reference.
```

**Gold evidence**

`rust-reference/src/type-layout.md`

```text
For example, on a 32 bit target, this is 4 bytes, and on a 64 bit target, this is 8 bytes.
```

`rust-book/src/ch10-03-lifetime-syntax.md`

```text
The first rule is that the compiler assigns a lifetime parameter to each
parameter that’s a reference.
```

**Answer**

```text
On a 64-bit target, the size of a reference is 8 bytes [S5]. The first rule determines how input lifetimes are assigned, which specifies that the compiler assigns a separate lifetime parameter to each parameter that is a reference [S1].
```

**Cited passages**

[S1] `rust-book/src/ch10-03-lifetime-syntax.md`

````text
’re
a set of particular cases that the compiler will consider, and if your code
fits these cases, you don’t need to write the lifetimes explicitly.

The elision rules don’t provide full inference. If there is still ambiguity
about what lifetimes the references have after Rust applies the rules, the
compiler won’t guess what the lifetime of the remaining references should be.
Instead of guessing, the compiler will give you an error that you can resolve
by adding the lifetime annotations.

Lifetimes on function or method parameters are called _input lifetimes_, and
lifetimes on return values are called _output lifetimes_.

The compiler uses three rules to figure out the lifetimes of the references
when there aren’t explicit annotations. The first rule applies to input
lifetimes, and the second and third rules apply to output lifetimes. If the
compiler gets to the end of the three rules and there are still references for
which it can’t figure out lifetimes, the compiler will stop with an error.
These rules apply to `fn` definitions as well as `impl` blocks.

The first rule is that the compiler assigns a lifetime parameter to each
parameter that’s a reference. In other words, a function with one parameter
gets one lifetime parameter: `fn foo<'a>(x: &'a i32)`; a function with two
parameters gets two separate lifetime parameters: `fn foo<'a, 'b>(x: &'a i32,
y: &'b i32)`; and so on.

The second rule is that, if there is exactly one input lifetime parameter, that
lifetime is assigned to all output lifetime parameters: `fn foo<'a>(x: &'a i32)
-> &'a i32`.

The third rule is that, if there are multiple input lifetime parameters, but
one of them is `&self` or `&mut self` because this is a method, the lifetime of
`self` is assigned to all output lifetime parameters. This third rule makes
methods much nicer to read and write because fewer symbols are necessary.

Let’s pretend we’re the compiler. We’ll apply these rules to figure out the
lifetimes of the references in the signature of the `first_word` function in
Listing 10-25. The signature starts without any lifetimes associated with the
references:

```rust,ignore
fn first_word(s: &str) -> &str {
```

Then, the compiler applies the first rule, which specifies that each parameter
gets its own lifetime. We’ll call it `'a` as usual, so now the signature is
this:

```rust,ignore
fn first_word<'a>(s: &'a str) -> &str {
```

The second rule applies because there is exactly one input lifetime. The second
rule specifies that the lifetime of the one input parameter gets assigned to
the output lifetime, so the signature is now this:

```rust,ignore
fn first_word<'a>(s: &'a str) -> &'a str {
```
````

[S5] `rust-reference/src/type-layout.md`

```text
address on the target platform. For example, on a 32 bit target, this is 4 bytes, and on a 64 bit target, this is 8 bytes.

r[layout.primitive.size-align]
`usize` and `isize` have the same size and alignment.

r[layout.primitive.platform-specific-alignment]
The alignment of primitives is platform-specific. In most cases, their alignment is equal to their size, but it may be less. In particular, `i128` and `u128` are often aligned to 4 or 8 bytes even though their size is 16, and on many 32-bit platforms, `i64`, `u64`, and `f64` are only aligned to 4 bytes, not 8.

r[layout.primitive.integer-alignment]
Alignment is guaranteed to be the same for fixed-width signed and unsigned integer variants of the same indicated size --- that is, for a given size `N`, `align_of::<uN>() == align_of::<iN>()`.

r[layout.pointer]
```

## A259

**Question**

```text
What is the default behavior of the create_elicitation method for client handlers?
```

**Reference answer**

```text
The default implementation automatically declines all elicitation requests.
```

**Gold evidence**

`rmcp/crates/rmcp/src/handler/client.rs`

```text
The default implementation automatically declines all elicitation requests.
```

**Answer**

```text
The default implementation automatically declines all elicitation requests [S3].
```

**Cited passages**

[S3] `rmcp/crates/rmcp/src/handler/client.rs`

````text
/// * `request` - The elicitation request with message and schema
        /// * `context` - The request context
        ///
        /// # Returns
        /// The user's response including action (accept/decline/cancel) and optional data
        ///
        /// # Default Behavior
        /// The default implementation automatically declines all elicitation requests.
        /// Real clients should override this to provide user interaction.
        ///
        /// # Example
        /// ```rust,no_run
        /// use rmcp::{
        ///     ClientHandler,
        ///     model::{
        ///         ElicitRequestParams, ElicitResult, ElicitationAction, ElicitationSchema,
        ///         ErrorData as McpError,
        ///     },
        ///     service::{RequestContext, RoleClient},
        /// };
        ///
        /// # struct MyClient;
        /// #
        /// # async fn get_user_input(
        /// #     _message: String,
        /// #     _schema: ElicitationSchema,
        /// # ) -> Result<serde_json::Value, McpError> {
        /// #     std::future::pending().await
        /// # }
        /// #
/// # async fn open_url_in_browser(_url: String) -> Result<(), McpError> {
        /// #     Ok(())
        /// # }
        /// #
        /// impl ClientHandler for MyClient {
        ///     async fn create_elicitation(
        ///         &self,
        ///         request: ElicitRequestParams,
        ///         _context: RequestContext<RoleClient>,
        ///     ) -> Result<ElicitResult, McpError> {
        ///         match request {
        ///             ElicitRequestParams::FormElicitationParams {
        ///                 message,
        ///                 requested_schema,
        ///                 ..
        ///             } => {
        ///                 let input = get_user_input(message, requested_schema).await?;
        ///                 Ok(ElicitResult::new(ElicitationAction::Accept).with_content(input))
        ///             }
        ///             ElicitRequestParams::UrlElicitationParams { url, .. } => {
        ///                 open_url_in_browser(url).await?;
        ///                 Ok(ElicitResult::new(ElicitationAction::Accept))
        ///             }
        ///             _ => Ok(ElicitResult::new(ElicitationAction::Decline)),
        ///         }
        ///     }
        /// }
        /// ```
        fn create_elicitation(
&self,
            request: ElicitRequestParams,
            context: RequestContext<RoleClient>,
        ) -> impl Future<Output = Result<ElicitResult, McpError>> + MaybeSendFuture + '_ {
            // Default implementation declines all requests - real clients should override this
            let _ = (request, context);
            std::future::ready(Ok(ElicitResult {
                action: ElicitationAction::Decline,
                content: None,
                meta: None,
            }))
        }

        fn on_custom_request(
            &self,
            request: CustomRequest,
            context: RequestContext<RoleClient>,
        ) -> impl Future<Output = Result<CustomResult, McpError>> + MaybeSendFuture + '_ {
            let CustomRequest { method, .. } = request;
            let _ = context;
            std::future::ready(Err(McpError::new(
                ErrorCode::METHOD_NOT_FOUND,
                method,
                None,
            )))
        }

        fn on_cancelled(
            &self,
            params: CancelledNotificationParam,
            context: NotificationContext<RoleClient>,
        ) -> impl Future<Output = ()> + MaybeSendFuture + '_ {
            std::future::ready(())
        }
        fn on_progress(
            &self,
            params: ProgressNotificationParam,
            context: NotificationContext<RoleClient>,
        ) -> impl Future<Output = ()> + MaybeSendFuture + '_ {
````

## A260

**Question**

```text
What happens to the value of a matched variable if the condition following the pattern evaluates to false?
```

**Reference answer**

```text
The value is not moved or copied into the variable until the condition is met.
```

**Gold evidence**

`rust-reference/src/expressions/match-expr.md`

```text
Only when the guard evaluates successfully is the value moved, or copied, from the scrutinee into the variable.
```

**Answer**

```text
Only when the guard evaluates successfully is the value moved, or copied, from the scrutinee into the variable [S3].
```

**Cited passages**

[S3] `rust-reference/src/expressions/match-expr.md`

````text
; false } => {}
>     _ => {}
> }
> assert_eq!(i.get(), 2);
> ```

r[expr.match.guard.bound-variables]
A pattern guard may refer to the variables bound within the pattern they follow.

r[expr.match.guard.shared-ref]
Before evaluating the guard, a shared reference is taken to the part of the scrutinee the variable matches on. While evaluating the guard, this shared reference is then used when accessing the variable.

r[expr.match.guard.value]
Only when the guard evaluates successfully is the value moved, or copied, from the scrutinee into the variable. This allows shared borrows to be used inside guards without moving out of the scrutinee in case guard fails to match.

r[expr.match.guard.no-mutation]
Moreover, by holding a shared reference while evaluating the guard, mutation inside guards is also prevented.

r[expr.match.guard.let]
Guards can use `let` patterns to conditionally match a scrutinee and to bind new variables into scope when the pattern matches successfully.
````

## A261

**Question**

```text
Which protocol version removed the elicitation_id field?
```

**Reference answer**

```text
Protocol 2026-07-28 removed the elicitation_id field: it is empty when absent.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
Protocol `2026-07-28` removed this field: it is empty when absent.
```

**Answer**

```text
Protocol version `2026-07-28` removed the elicitation_id field [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model.rs`

```text
/// This should be clear and provide sufficient context for the user to understand
        /// what information they need to provide.
        message: String,

        /// The URL where the user can provide the requested information.
        /// The client should direct the user to this URL to complete the elicitation.
        url: String,
        /// The unique identifier for this elicitation request.
        /// Protocol `2026-07-28` removed this field: it is empty when absent.
        elicitation_id: String,
    },
}
```

## A262

**Question**

```text
What type alias represents the server's own configuration returned by `ServerHandler::get_info`, and which options struct can be used when sending requests through a peer?
```

**Reference answer**

```text
The server's configuration is represented by the `ServerConfig` type alias (which is an alias for `InitializeResult`), and request options can be configured using `PeerRequestOptions`.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
pub type ServerConfig = InitializeResult;
```

`rmcp/crates/rmcp/src/service.rs`

```text
pub struct PeerRequestOptions {
```

**Answer**

```text
`ServerConfig` is the type alias that represents the server's own configuration returned by `ServerHandler::get_info` [S1]. The `PeerRequestOptions` struct can be used when sending requests through a peer [S9][S12].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model.rs`

````text
pub fn with_protocol_version(mut self, protocol_version: ProtocolVersion) -> Self {
        self.protocol_version = protocol_version;
        self
    }
}

/// A server's own configuration: the protocol version, capabilities,
/// implementation identity, and instructions it advertises to clients.
///
/// This is what `ServerHandler::get_info` returns. It is an alias for
/// [`InitializeResult`] because the same value is sent as the `initialize`
/// response on the wire.
///
/// # Examples
///
/// ```
/// use rmcp::model::{ServerCapabilities, ServerConfig};
///
/// let config = ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
///     .with_instructions("Call `add` to sum two numbers.");
/// assert!(config.capabilities.tools.is_some());
/// ```
pub type ServerConfig = InitializeResult;

/// A client's own configuration: the protocol version, capabilities, and
/// implementation identity it advertises to servers.
///
/// This is what `ClientHandler::get_info` returns. It is an alias for
/// [`InitializeRequestParams`] because the same value is sent as the
/// `initialize` request on the wire.
///
/// # Examples
///
/// ```
/// use rmcp::model::{ClientCapabilities, ClientConfig, Implementation};
///
/// let config = ClientConfig::new(
///     ClientCapabilities::builder().enable_elicitation().build(),
///     Implementation::new("my-client", "1.0.0"),
/// );
/// assert!(config.capabilities.elicitation.is_some());
/// ```
pub type ClientConfig = InitializeRequestParams;

/// Deprecated alias for [`ServerConfig`].
///
/// The name collides with the protocol's `serverInfo` field, which is only the
/// [`Implementation`] identity, so `server_info.server_info` was easy to
/// misread (#1082).
#[deprecated(note = "use `ServerConfig` instead")]
pub type ServerInfo = InitializeResult;
/// Deprecated alias for [`ClientConfig`].
///
/// The name collides with the protocol's `clientInfo` field, which is only the
/// [`Implementation`] identity, so `client_info.client_info` was easy to
/// misread (#1082).
#[deprecated(note = "use `ClientConfig` instead")]
pub type ClientInfo = InitializeRequestParams;

/// Information negotiated about a server peer.
///
/// Unlike [`InitializeResult`], the server implementation identity is optional
/// because discovery responses are not required to provide it.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
````

[S9] `rmcp/crates/rmcp/src/service.rs`

```text
pub struct PeerRequestOptions {
    pub timeout: Option<Duration>,
    pub meta: Option<RequestMetaObject>,
    /// Reset the request timeout when a matching progress notification is received.
    pub reset_timeout_on_progress: bool,
    /// Maximum total time to wait for the request, regardless of progress notifications.
    pub max_total_timeout: Option<Duration>,
}
```

[S12] `rmcp/crates/rmcp/src/service.rs`

```text
pub async fn send_request_with_option(
        &self,
        request: R::Req,
        options: PeerRequestOptions,
    ) -> Result<RequestHandle<R>, ServiceError> {
        self.send_request_with_option_and_subscription(request, options, None)
            .await
    }
```

## A263

**Question**

```text
What are the struct definitions provided for handling the result of an elicitation request and for specifying notification categories opted into on a subscriptions/listen stream?
```

**Reference answer**

```text
The model module defines `ElicitResult` to hold a client's response to an elicitation request and `SubscriptionFilter` for notification categories opted into on a `subscriptions/listen` stream.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
/// The result returned by a client in response to an elicitation request.
```

`rmcp/crates/rmcp/src/model.rs`

```text
/// Notification categories a client opts in to on a `subscriptions/listen` stream.
```

**Answer**

```text
The struct definition provided for handling the result of an elicitation request is `ElicitResult` [S4]. The struct or type definition provided for notification categories opted into on a `subscriptions/listen` stream is `SubscriptionsListenRequestParams`, which contains a `notifications` field of type `SubscriptionFilter` [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model.rs`

```text
pub struct SubscriptionsListenRequestParams {
    /// Protocol-level metadata. Required by the 2026-07-28 wire schema.
    #[serde(rename = "_meta", skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemars",
        schemars(required, schema_with = "subscriptions_listen_request_meta_schema")
    )]
    pub meta: Option<RequestMetaObject>,
    /// Notification categories requested for this stream.
    pub notifications: SubscriptionFilter,
}
```

[S4] `rmcp/crates/rmcp/src/model.rs`

```text
pub struct ElicitResult {
    /// The user's decision on how to handle the elicitation request
    pub action: ElicitationAction,

    /// The actual data provided by the user, if they accepted the request.
    /// Must conform to the JSON schema specified in the original request.
    /// Only present when action is Accept.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<Value>,

    /// Optional protocol-level metadata for this result.
    #[serde(rename = "_meta", skip_serializing_if = "Option::is_none")]
    pub meta: Option<MetaObject>,
}
```

## A264

**Question**

```text
What distinguishes the borrow-checking behavior of RefCell<T> at runtime compared to compile-time checks, and how does pattern matching allow extracting values bound to enum variants?
```

**Reference answer**

```text
RefCell<T> allows immutable or mutable borrows checked at runtime rather than at compile time, and match arms can bind to the parts of values that match a pattern to extract values out of enum variants.
```

**Gold evidence**

`rust-book/src/ch15-05-interior-mutability.md`

```text
Cell<T>` allows
  immutable or mutable borrows checked at runtime.
```

`rust-book/src/ch06-02-match.md`

```text
Another useful feature of match arms is that they can bind to the parts of the
values that match the pattern.
```

**Answer**

```text
Unlike compile-time checks that cause a compiler error, breaking borrowing rules with `RefCell<T>` causes the program to panic and exit at runtime [S1]. Pattern matching in a `match` expression makes it easy to run different code for different values of an enum [S6].
```

**Cited passages**

[S1] `rust-book/src/ch15-05-interior-mutability.md`

```text
`RefCell<T>` type that follows the
interior mutability pattern.

<!-- Old headings. Do not remove or links may break. -->

<a id="enforcing-borrowing-rules-at-runtime-with-refcellt"></a>

### Enforcing Borrowing Rules at Runtime

Unlike `Rc<T>`, the `RefCell<T>` type represents single ownership over the data
it holds. So, what makes `RefCell<T>` different from a type like `Box<T>`?
Recall the borrowing rules you learned in Chapter 4:

- At any given time, you can have _either_ one mutable reference or any number
  of immutable references (but not both).
- References must always be valid.

With references and `Box<T>`, the borrowing rules’ invariants are enforced at
compile time. With `RefCell<T>`, these invariants are enforced _at runtime_.
With references, if you break these rules, you’ll get a compiler error. With
`RefCell<T>`, if you break these rules, your program will panic and exit.

The advantages of checking the borrowing rules at compile time are that errors
will be caught sooner in the development process, and there is no impact on
runtime performance because all the analysis is completed beforehand. For those
reasons, checking the borrowing rules at compile time is the best choice in the
majority of cases, which is why this is Rust’s default.

The advantage of checking the borrowing rules at runtime instead is that
certain memory-safe scenarios are then allowed, where they would’ve been
disallowed by the compile-time checks. Static analysis, like the Rust compiler,
is inherently conservative. Some properties of code are impossible to detect by
analyzing the code: The most famous example is the Halting Problem, which is
beyond the scope of this book but is an interesting topic to research.

Because some analysis is impossible, if the Rust compiler can’t be sure the
code complies with the ownership rules, it might reject a correct program; in
this way, it’s conservative. If Rust accepted an incorrect program, users
wouldn’t be able to trust the guarantees Rust makes. However, if Rust rejects a
correct program, the programmer will be inconvenienced, but nothing
catastrophic can occur. The `RefCell<T>` type is useful when you’re sure your
code follows the borrowing rules but the compiler is unable to understand and
guarantee that.

Similar to `Rc<T>`, `RefCell<T>` is only for use in single-threaded scenarios
and will give you a compile-time error if you try using it in a multithreaded
context. We’ll talk about how to get the functionality of `RefCell<T>` in a
multithreaded program in Chapter 16.

Here is a recap of the reasons to choose `Box<T>`, `Rc<T>`, or `RefCell<T>`:
```

[S6] `rust-book/src/ch06-00-enums.md`

```text
# Enums and Pattern Matching

In this chapter, we’ll look at enumerations, also referred to as _enums_.
Enums allow you to define a type by enumerating its possible variants. First
we’ll define and use an enum to show how an enum can encode meaning along with
data. Next, we’ll explore a particularly useful enum, called `Option`, which
expresses that a value can be either something or nothing. Then, we’ll look at
how pattern matching in the `match` expression makes it easy to run different
code for different values of an enum. Finally, we’ll cover how the `if let`
construct is another convenient and concise idiom available to handle enums in
your code.
```

## A265

**Question**

```text
How many maximum hops are allowed for cross-origin redirects in the default reqwest client configuration?
```

**Reference**: no reference.

**Answer**

```text
The default client returns a cross-origin redirect as a redirect response rather than following it across origins [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/transport/common/reqwest/streamable_http_client.rs`

```text
pub fn from_config(config: StreamableHttpClientTransportConfig) -> Self {
        StreamableHttpClientTransport::with_client(Self::default_http_client(), config)
    }

    /// Build the default reqwest client for this transport.
    ///
    /// Disables idle connection pooling to avoid ~40 ms stalls caused by
    /// TCP Delayed ACK on Linux when the previous response body was not
    /// fully consumed before the pool attempts to reuse the connection.
    ///
    /// Redirects follow [`same_origin_redirect_policy`].
fn default_http_client() -> reqwest::Client {
        reqwest::Client::builder()
            .pool_max_idle_per_host(0)
            .redirect(same_origin_redirect_policy())
            .build()
            .expect("failed to build default reqwest client")
    }
}

/// Maximum number of redirects the default client follows for one request.
const MAX_REDIRECTS: usize = 10;

/// Redirect policy for the default client.
///
/// Only same-origin 307 and 308 redirects are followed, up to
/// [`MAX_REDIRECTS`] hops. Those keep the method and body, so the JSON-RPC
/// message reaches the new location intact. A 301, 302 or 303 would turn a
/// POST into a bodyless GET and lose the message, and a cross-origin redirect
/// would replay the session id and caller-supplied custom headers to another
/// host, so both are returned to the caller as the redirect response instead.
/// A followed 308 does not update the stored URI, so each request still
/// starts at the configured one. Each followed hop is logged at `debug` level
/// so a caller can find the URI to configure instead.
fn same_origin_redirect_policy() -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(|attempt| {
        let preserves_body = matches!(
            attempt.status(),
            reqwest::StatusCode::TEMPORARY_REDIRECT | reqwest::StatusCode::PERMANENT_REDIRECT
        );
        let same_origin = attempt
            .previous()
            .first()
            .is_some_and(|original| original.origin() == attempt.url().origin());
        if !preserves_body || !same_origin {
            attempt.stop()
        } else if attempt.previous().len() > MAX_REDIRECTS {
            attempt.error(format!("exceeded {MAX_REDIRECTS} redirects"))
        } else {
            // Only paths are logged: the origin is unchanged, and a query
            // string may carry credentials.
            tracing::debug!(
                status = %attempt.status(),
                from = attempt.previous().last().map(|url| url.path()).unwrap_or_default(),
                to = attempt.url().path(),
                "following same-origin redirect"
            );
            attempt.follow()
        }
    })
}

#[cfg(test)]
```

## A266

**Question**

```text
What is the default maximum JSON response size enforced by the built-in Streamable HTTP clients, and which structure handles requests that open long-lived notification subscriptions?
```

**Reference answer**

```text
The default maximum JSON response size enforced by the built-in Streamable HTTP clients is 16 MiB (16 * 1024 * 1024 bytes), and the structure that opens a long-lived notification subscription is `SubscriptionsListenRequest` (defined as a type alias for a Request with `SubscriptionsListenRequestMethod` and `SubscriptionsListenRequestParams`).
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
The defaults are 16 MiB per SSE event, 16 MiB per JSON response, and 64 KiB
/// per HTTP diagnostic pre
```

`rmcp/crates/rmcp/src/model.rs`

```text
Request that opens a long-lived notification subscription.
```

**Answer**

```text
The default maximum JSON response size enforced by built-in clients is 16 MiB [S1][S3]. Long-lived notification subscriptions are opened by `SubscriptionsListenRequest` [S7].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
fn default() -> Self {
        Self {
            max_sse_event_size: DEFAULT_MAX_SSE_EVENT_SIZE,
            max_json_response_size: 16 * 1024 * 1024,
            max_error_response_size: 64 * 1024,
        }
    }
}

/// HTTP backend used by [`StreamableHttpClientTransport`].
///
/// The built-in reqwest and Unix socket clients enforce [`StreamableHttpResponseLimits`]
/// (defaulting to 16 MiB per complete JSON response, 64 KiB per HTTP diagnostic
/// prefix, and 16 MiB per SSE event). Limits count bytes before parsing (after
/// decompression, when enabled in reqwest). Oversized
/// JSON bodies are rejected rather than truncated and parsed (reqwest JSON 5xx
/// failures retain HTTP status metadata), while non-JSON error bodies retain at
/// most the diagnostic prefix so legacy discovery fallback still succeeds.
/// These are size limits, not timeouts for servers that stop sending data.
///
/// Custom implementations that parse SSE responses must override
/// [`Self::post_message_with_max_sse_event_size`] and
/// [`Self::get_stream_with_max_sse_event_size`] to enforce the transport's
/// configured event-size limit.
/// Implementations that buffer JSON or HTTP error responses must also override
/// [`Self::post_message_with_response_limits`] to enforce the body-size limits.
///
/// For legacy http, the transport keeps an open response stream alive until
/// its cancellation send finishes or is dropped. This lets a custom client
/// handle the cancellation using state owned by that stream.
pub trait StreamableHttpClient: Clone + Send + 'static {
    type Error: std::error::Error + Send + Sync + 'static;
```

[S3] `rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
/// The defaults are 16 MiB per SSE event, 16 MiB per JSON response, and 64 KiB
/// per HTTP diagnostic prefix. JSON bodies above their limit are rejected;
/// non-JSON and unchallenged 401/403 error bodies are truncated, preserving
/// legacy discovery fallback where applicable. A zero JSON limit accepts only
/// empty bodies, while a zero diagnostic limit skips the body. For compressed
/// responses, body limits count the decompressed bytes yielded by the HTTP
/// backend, not total memory usage.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct StreamableHttpResponseLimits {
    /// Maximum raw size of an individual SSE event.
    pub max_sse_event_size: usize,
    /// Maximum complete JSON response body, including JSON-RPC error responses.
    pub max_json_response_size: usize,
    /// Maximum diagnostic prefix of a non-success HTTP response body.
    ///
    /// Non-JSON bodies and unchallenged 401/403 error bodies are read only up to
    /// this limit. Other JSON error bodies are first bounded by
    /// `max_json_response_size` and parsed in full; only when they are not
    /// JSON-RPC errors is their diagnostic text truncated to this limit.
    pub max_error_response_size: usize,
}
```

[S7] `rmcp/crates/rmcp/src/model.rs`

```text
fn meta_mut(&mut self) -> &mut Option<RequestMetaObject> {
        &mut self.meta
    }
}

/// Request that opens a long-lived notification subscription.
pub type SubscriptionsListenRequest =
    Request<SubscriptionsListenRequestMethod, SubscriptionsListenRequestParams>;

const SUBSCRIPTION_ID_META_KEY: &str = "io.modelcontextprotocol/subscriptionId";

/// Metadata on the final result of a `subscriptions/listen` request.
#[derive(Debug, Serialize, Clone, PartialEq)]
#[serde(transparent)]
#[non_exhaustive]
```

## A267

**Question**

```text
What error variant is returned when a non-streaming HTTP response exceeds the client's byte limit?
```

**Reference answer**

```text
The StreamableHttpError enum includes a ResponseBodyTooLarge variant representing a non-streaming HTTP response that exceeded the client's byte limit.
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
/// A non-streaming HTTP response exceeded the client's byte limit.
```

`rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
#[error("HTTP response body exceeded the maximum size of {max_size} bytes")]
```

`rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
ResponseBodyTooLarge { max_size: usize },
```

**Answer**

```text
The error variant returned when a non-streaming HTTP response exceeds the client's byte limit is `ResponseBodyTooLarge { max_size: usize }` [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
pub enum StreamableHttpError<E: std::error::Error + Send + Sync + 'static> {
    #[error("SSE error: {0}")]
    Sse(#[from] SseError),
    #[error("Io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Client error: {0}")]
    Client(E),
    /// HTTP failure metadata from a transport backend.
    #[error(transparent)]
    HttpStatus(#[from] HttpStatusError),
    #[error("unexpected end of stream")]
    UnexpectedEndOfStream,
    #[error("unexpected server response: {0}")]
    UnexpectedServerResponse(Cow<'static, str>),
    /// A non-streaming HTTP response exceeded the client's byte limit.
    #[error("HTTP response body exceeded the maximum size of {max_size} bytes")]
    ResponseBodyTooLarge { max_size: usize },
    #[error("Unexpected content type: {0:?}")]
    UnexpectedContentType(Option<String>),
    #[error("Server does not support SSE")]
    ServerDoesNotSupportSse,
```

## A268

**Question**

```text
What implementation exists for ClientHandler that performs no actions while utilizing the default client configuration?
```

**Reference answer**

```text
The unit type () implements ClientHandler to perform no operations using default settings.
```

**Gold evidence**

`rmcp/crates/rmcp/src/handler/client.rs`

```text
/// Do nothing, with the default client config.
impl ClientHandler for () {}
```

**Answer**

```text
The implementation `impl ClientHandler for () {}` does nothing with the default client config [S2].
```

**Cited passages**

[S2] `rmcp/crates/rmcp/src/handler/client.rs`

```text
pub trait ClientHandler: Sized + Send + Sync + 'static {
    client_handler_methods!();
}

#[allow(unused_variables)]
#[cfg(feature = "local")]
pub trait ClientHandler: Sized + 'static {
    client_handler_methods!();
}

/// Do nothing, with the default client config.
impl ClientHandler for () {}

/// Do nothing, with a specific client config.
```

## A269

**Question**

```text
What configuration method can be used on StreamableHttpClientTransportConfig to set custom HTTP headers, and what error code represents a header mismatch?
```

**Reference answer**

```text
The custom_headers method on StreamableHttpClientTransportConfig allows setting custom HTTP headers, and ErrorCode::HEADER_MISMATCH represents the error code for a header mismatch (-32020).
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
/// Set custom HTTP headers to include with every request
```

`rmcp/crates/rmcp/src/model.rs`

```text
pub const HEADER_MISMATCH: Self = Self(-32020);
```

**Answer**

```text
The `custom_headers` configuration method can be used on `StreamableHttpClientTransportConfig` to set custom HTTP headers [S1]. A header mismatch is represented by the error code `ErrorCode::HEADER_MISMATCH`, which maps to `http::StatusCode::BAD_REQUEST` [S5][S8].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

````text
pub fn auth_header<T: Into<String>>(mut self, value: T) -> Self {
        // set our authorization header
        self.auth_header = Some(value.into());
        self
    }

    /// Set custom HTTP headers to include with every request
    ///
    /// # Arguments
    ///
    /// * `custom_headers` - A HashMap of header names to header values
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// use std::collections::HashMap;
    /// use http::{HeaderName, HeaderValue};
    /// use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
    ///
    /// let mut headers = HashMap::new();
    /// headers.insert(
    ///     HeaderName::from_static("x-custom-header"),
    ///     HeaderValue::from_static("custom-value")
    /// );
    ///
    /// let config = StreamableHttpClientTransportConfig::with_uri("http://localhost:8000")
    ///     .custom_headers(headers);
    /// ```
pub fn custom_headers(mut self, custom_headers: HashMap<HeaderName, HeaderValue>) -> Self {
        self.custom_headers = custom_headers;
        self
    }

    /// Set the maximum raw size of one SSE event accepted from the server.
````

[S5] `rmcp/crates/rmcp/src/transport/streamable_http_server/tower.rs`

```text
fn header_mismatch_jsonrpc_response(
    id: Option<RequestId>,
    message: impl Into<Cow<'static, str>>,
) -> BoxResponse {
    let err = JsonRpcError::new(id, ErrorData::header_mismatch(message, None));
    let body = serde_json::to_vec(&err).expect("serialize JsonRpcError");
    Response::builder()
        .status(http::StatusCode::BAD_REQUEST)
        .header(http::header::CONTENT_TYPE, JSON_MIME_TYPE)
        .body(Full::new(Bytes::from(body)).boxed())
        .expect("valid response")
}

/// Validates SEP-2243 `Mcp-Method` / `Mcp-Name` / `Mcp-Param-*` headers against the body.
///
/// Only enforced when the request declares a protocol version `>= STANDARD_HEADERS`.
/// The `initialize` handshake is exempt from *requiring* them: clients emit these
/// headers only after the version has been negotiated. But like
/// `validate_header_matches_init_body`, a *supplied* `Mcp-Method` header that
/// contradicts the body is rejected — middleboxes route on the header without
```

[S8] `rmcp/crates/rmcp/src/transport/streamable_http_server/tower.rs`

```text
fn header_mismatch_maps_to_bad_request() {
        assert_eq!(
            jsonrpc_http_status(&error_message(ErrorCode::HEADER_MISMATCH), false),
            http::StatusCode::BAD_REQUEST
        );
    }

    #[test]
```

## A270

**Question**

```text
How can the `move` keyword be used with async blocks in Rust, and what modifier default is used for verbatim linking?
```

**Reference answer**

```text
The `move` keyword works with async blocks just as it does with closures, and the default modifier for verbatim linking is `-verbatim`.
```

**Gold evidence**

`rust-book/src/ch17-02-concurrency-with-async.md`

```text
The same basic dynamics
apply to async blocks, so the `move` keyword works with async blocks just as it
does with closures.
```

`rust-reference/src/items/external-blocks.md`

```text
The default for this modifier is `-verbatim`.
```

**Answer**

```text
The `move` keyword works with async blocks just as it does with closures [S1]. While `async { .. }` blocks have their variable capture modes inferred from the block's content, `async move { .. }` blocks move all referenced variables into the resulting future [S3]. The default modifier for verbatim linking is `-verbatim` [S2].
```

**Cited passages**

[S1] `rust-book/src/ch17-02-concurrency-with-async.md`

````text
.
- The block can’t end because it is blocked on `trpl::join` completing, which
  takes us back to the top of this list.

Right now, the async block where we send the messages only _borrows_ `tx`
because sending a message doesn’t require ownership, but if we could _move_
`tx` into that async block, it would be dropped once that block ends. In the
[“Capturing References or Moving Ownership”][capture-or-move]<!-- ignore -->
section in Chapter 13, you learned how to use the `move` keyword with closures,
and, as discussed in the [“Using `move` Closures with
Threads”][move-threads]<!-- ignore --> section in Chapter 16, we often need to
move data into closures when working with threads. The same basic dynamics
apply to async blocks, so the `move` keyword works with async blocks just as it
does with closures.

In Listing 17-12, we change the block used to send messages from `async` to
`async move`.

<Listing number="17-12" caption="A revision of the code from Listing 17-11 that correctly shuts down when complete" file-name="src/main.rs">

```rust
{{#rustdoc_include ../listings/ch17-async-await/listing-17-12/src/main.rs:with-move}}
```

</Listing>

When we run _this_ version of the code, it shuts down gracefully after the last
message is sent and received. Next, let’s see what would need to change to send
data from more than one future.
````

[S2] `rust-reference/src/items/external-blocks.md`

```text
means that the native static library is simply not included into the archive and some higher level build system will need to add it later during linking of the final binary.

r[items.extern.attributes.link.modifiers-bundle.no-effect]
This modifier has no effect when building other targets like executables or dynamic libraries.

r[items.extern.attributes.link.modifiers-bundle.default]
The default for this modifier is `+bundle`.

More implementation details about this modifier can be found in [`bundle` documentation for rustc].

r[items.extern.attributes.link.modifiers-whole-archive]
#### Linking modifiers: `whole-archive`

r[items.extern.attributes.link.modifiers-whole-archive.allowed-kinds]
This modifier is only compatible with the `static` linking kind. Using any other kind will result in a compiler error.

r[items.extern.attributes.link.modifiers-whole-archive.behavior]
`+whole-archive` means that the static library is linked as a whole archive without throwing any object files away.

r[items.extern.attributes.link.modifiers-whole-archive.default]
The default for this modifier is `-whole-archive`.

More implementation details about this modifier can be found in [`whole-archive` documentation for rustc].

r[items.extern.attributes.link.modifiers-verbatim]
#### Linking modifiers: `verbatim`

r[items.extern.attributes.link.modifiers-verbatim.allowed-kinds]
This modifier is compatible with all linking kinds.

r[items.extern.attributes.link.modifiers-verbatim.behavior]
`+verbatim` means that rustc itself won't add any target-specified library prefixes or suffixes (like `lib` or `.a`) to the library name, and will try its best to ask for the same thing from the linker.

r[items.extern.attributes.link.modifiers-verbatim.behavior-negative]
`-verbatim` means that rustc will either add a target-specific prefix and suffix to the library name before passing it to linker, or won't prevent linker from implicitly adding it.

r[items.extern.attributes.link.modifiers-verbatim.default]
The default for this modifier is `-verbatim`.

More implementation details about this modifier can be found in [`verbatim` documentation for rustc].

r[items.extern.attributes.link.kind-raw-dylib]
```

[S3] `rust-reference/src/expressions/block-expr.md`

````text
::future::Future`] trait.

r[expr.block.async.layout-unspecified]
The actual data format for this type is unspecified.

> [!NOTE]
> The future type that rustc generates is roughly equivalent to an enum with one variant per `await` point, where each variant stores the data needed to resume from its corresponding point.

r[expr.block.async.edition2018]
> [!EDITION-2018]
> Async blocks are only available beginning with Rust 2018.

r[expr.block.async.capture]
### Capture modes

Async blocks capture variables from their environment using the same [capture modes] as closures. Like closures, when written `async { .. }` the capture mode for each variable will be inferred from the content of the block. `async move { .. }` blocks however will move all referenced variables into the resulting future.

r[expr.block.async.context]
### Async context

Because async blocks construct a future, they define an **async context** which can in turn contain [`await` expressions]. Async contexts are established by async blocks as well as the bodies of async functions, whose semantics are defined in terms of async blocks.

r[expr.block.async.function]
### Control-flow operators

r[expr.block.async.function.intro]
Async blocks act like a function boundary, much like closures.

r[expr.block.async.function.return-try]
Therefore, the `?` operator and `return` expressions both affect the output of the future, not the enclosing function or other context. That is, `return <expr>` from within an async block will return the result of `<expr>` as the output of the future. Similarly, if `<expr>?` propagates an error, that error is propagated as the result of the future.

r[expr.block.async.function.control-flow]
Finally, the `break` and `continue` keywords cannot be used to branch out from an async block. Therefore the following is illegal:

```rust,compile_fail
loop {
    async move {
        break; // error[E0267]: `break` inside of an `async` block
    }
}
```

r[expr.block.const]
````

## A271

**Question**

```text
What JSON value represents an unlimited ttl_ms for a task, and which HTTP header name is defined as HEADER_SESSION_ID?
```

**Reference answer**

```text
An unlimited ttl_ms is represented by serde_json::Value::Null (or None), and HEADER_SESSION_ID is defined as "Mcp-Session-Id".
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/task.rs`

```text
assert_eq!(value["ttlMs"], serde_json::Value::Null);
```

`rmcp/crates/rmcp/src/transport/common/http_header.rs`

```text
pub const HEADER_SESSION_ID: &str = "Mcp-Session-Id";
```

**Answer**

```text
`serde_json::Value::Null` represents an unlimited `ttl_ms` for a task [S1]. The HTTP header name defined as `HEADER_SESSION_ID` is `"Mcp-Session-Id"` [S4].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model/task.rs`

```text
fn ttl_ms_null_means_unlimited() {
        let mut task = base_task(TaskStatus::Working);
        task.ttl_ms = None;
        let value = serde_json::to_value(&task).unwrap();
        assert_eq!(value["ttlMs"], serde_json::Value::Null);
        let roundtrip: Task = serde_json::from_value(value).unwrap();
        assert_eq!(roundtrip.ttl_ms, None);
    }

    #[test]
```

[S4] `rmcp/crates/rmcp/src/transport/common/http_header.rs`

```text
pub const HEADER_SESSION_ID: &str = "Mcp-Session-Id";
pub const HEADER_LAST_EVENT_ID: &str = "Last-Event-Id";
pub const HEADER_MCP_PROTOCOL_VERSION: &str = "MCP-Protocol-Version";
pub const EVENT_STREAM_MIME_TYPE: &str = "text/event-stream";
pub const JSON_MIME_TYPE: &str = "application/json";

// SEP-2243 standard headers, gated on protocol version >= 2026-07-28.
pub const HEADER_MCP_METHOD: &str = "Mcp-Method";
pub const HEADER_MCP_NAME: &str = "Mcp-Name";
pub const HEADER_MCP_PARAM_PREFIX: &str = "Mcp-Param-";

/// Sentinel wrapping a Base64-encoded SEP-2243 header value (`=?base64?<b64>?=`).
pub const BASE64_HEADER_PREFIX: &str = "=?base64?";
pub const BASE64_HEADER_SUFFIX: &str = "?=";

/// Reserved headers that must not be overridden by user-supplied custom headers.
/// `MCP-Protocol-Version` is in this list but is allowed through because the worker
/// injects it after initialization.
#[allow(dead_code)]
pub(crate) const RESERVED_HEADERS: &[&str] = &[
    "accept",
    HEADER_SESSION_ID,
    HEADER_MCP_PROTOCOL_VERSION, // allowed through by validate_custom_header; worker injects it post-init
    HEADER_LAST_EVENT_ID,
];

/// Checks whether a custom header name is allowed.
/// Returns `Ok(())` if allowed, `Err(name)` if rejected as reserved.
/// `MCP-Protocol-Version` is reserved but allowed through (the worker injects it post-init).
#[cfg(feature = "client-side-sse")]
pub(crate) fn validate_custom_header(name: &http::HeaderName) -> Result<(), String> {
    if RESERVED_HEADERS
        .iter()
        .any(|&r| name.as_str().eq_ignore_ascii_case(r))
    {
        if name
            .as_str()
            .eq_ignore_ascii_case(HEADER_MCP_PROTOCOL_VERSION)
        {
            return Ok(());
        }
        return Err(name.to_string());
    }
    Ok(())
}

/// Extracts the `scope=` parameter from a `WWW-Authenticate` header value.
```

## A272

**Question**

```text
What is the default limit for ordinary HTTP POST requests operating simultaneously?
```

**Reference answer**

```text
The maximum number of concurrent ordinary HTTP POSTs defaults to 16.
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
Maximum number of ordinary http POSTs in progress (default: 16).
```

**Answer**

```text
The default maximum number of ordinary http POSTs in progress at once is 16 [S2].
```

**Cited passages**

[S2] `rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
pub struct StreamableHttpClientTransportConfig {
    pub uri: Arc<str>,
    pub retry_config: Arc<dyn SseRetryPolicy>,
    pub channel_buffer_capacity: usize,
    /// Maximum number of ordinary http POSTs in progress (default: 16).
    /// A POST stops counting when it completes or opens an sse response stream.
    /// Zero is treated as one. Cancellation and replies use a separate queue
    /// with one extra POST slot and use [`Self::control_request_timeout`].
    pub max_concurrent_requests: usize,
    /// Maximum time a cancellation or reply POST can run after it starts (default: five seconds).
    /// Time spent waiting in the control queue does not count toward this timeout.
    pub control_request_timeout: Duration,
    /// Maximum wait for old POSTs to finish before session recovery (default: five seconds).
    /// The new initialization handshake has a separate timeout of the same length.
    /// An unfinished old POST returns [`StreamableHttpError::SessionRecoveryTimeout`]
    /// and is not retried because the server may have processed it.
    pub session_recovery_timeout: Duration,
    /// if true, the transport will not require a session to be established
    pub allow_stateless: bool,
    /// The value to send in the authorization header
    pub auth_header: Option<String>,
```

## A273

**Question**

```text
Which function in the tool handler deserializes a JSON object into a type, and what is the error type it returns upon failure?
```

**Reference answer**

```text
The function `parse_json_object` in `rmcp/crates/rmcp/src/handler/server/tool.rs` deserializes a JSON object into a type `T: DeserializeOwned` and returns a `Result<T, crate::ErrorData>` using `serde_json::from_value`. The implementation maps deserialization errors into `crate::ErrorData::invalid_params`.
```

**Gold evidence**

`rmcp/crates/rmcp/src/handler/server/tool.rs`

```text
pub fn parse_json_object<T: DeserializeOwned>(input: JsonObject) -> Result<T, crate::ErrorData> {
```

`rmcp/crates/rmcp/src/model.rs`

```text
fn try_into(self) -> Result<CancelledNotification, Self::Error> {
```

**Answer**

```text
The `parse_json_object` function deserializes a JSON object into a type [S3]. Upon failure, it returns `crate::ErrorData` [S3].
```

**Cited passages**

[S3] `rmcp/crates/rmcp/src/handler/server/tool.rs`

```text
use std::{
    borrow::Cow,
    future::{Future, Ready},
    marker::PhantomData,
};

#[cfg(not(feature = "local"))]
use futures::future::BoxFuture;
use serde::de::DeserializeOwned;

use super::common::{AsRequestContext, FromContextPart};
pub use super::{
    common::{Extension, RequestId, schema_for_input, schema_for_output, schema_for_type},
    router::tool::{ToolRoute, ToolRouter},
};
use crate::{
    RoleServer,
    handler::server::wrapper::Parameters,
    model::{
        CallToolRequestParams, CallToolResponse, CallToolResult, InputRequiredResult, IntoContents,
        JsonObject,
    },
    service::{MaybeBoxFuture, MaybeSend, MaybeSendFuture, RequestContext},
};

/// Deserialize a JSON object into a type
pub fn parse_json_object<T: DeserializeOwned>(input: JsonObject) -> Result<T, crate::ErrorData> {
    serde_json::from_value(serde_json::Value::Object(input)).map_err(|e| {
        crate::ErrorData::invalid_params(
            format!("failed to deserialize parameters: {error}", error = e),
            None,
        )
    })
}
#[non_exhaustive]
```

## A274

**Question**

```text
Under what conditions does a closure implement an auto trait?
```

**Reference answer**

```text
Closures implement the trait if the types of all of their captures do.
```

**Gold evidence**

`rust-reference/src/special-types-and-traits.md`

```text
Closures implement the trait if the types of all of their captures do.
```

**Answer**

```text
Closures implement an auto trait if the types of all their captures do [S1]. A closure that captures `T` by shared reference and `U` by value implements any auto traits that both `&T` and `U` do [S1].
```

**Cited passages**

[S1] `rust-reference/src/special-types-and-traits.md`

```text
`Termination`] trait indicates the acceptable return types for the [main function] and [test functions].

r[lang-types.auto-traits]
## Auto traits

r[lang-types.auto-traits.intro]
The [`Send`], [`Sync`], [`Unpin`], [`UnwindSafe`], and [`RefUnwindSafe`] traits are _auto traits_. Auto traits have special properties.

r[lang-types.auto-traits.auto-impl]
If no explicit implementation or negative implementation is written out for an auto trait for a given type, then the compiler implements it automatically according to the following rules:

r[lang-types.auto-traits.builtin-composite]
* `&T`, `&mut T`, `*const T`, `*mut T`, `[T; n]`, and `[T]` implement the trait if `T` does.

r[lang-types.auto-traits.fn-item-pointer]
* Function item types and function pointers automatically implement the trait.

r[lang-types.auto-traits.aggregate]
* Structs, enums, unions, and tuples implement the trait if all of their fields do.

r[lang-types.auto-traits.closure]
* Closures implement the trait if the types of all of their captures do. A closure that captures a `T` by shared reference and a `U` by value implements any auto traits that both `&T` and `U` do.

r[lang-types.auto-traits.generic-impl]
For generic types (counting the built-in types above as generic over `T`), if a generic implementation is available, then the compiler does not automatically implement it for types that could use the implementation except that they do not meet the requisite trait bounds. For instance, the standard library implements `Send` for all `&T` where `T` is `Sync`; this means that the compiler will not implement `Send` for `&T` if `T` is `Send` but not `Sync`.

r[lang-types.auto-traits.negative]
Auto traits can also have negative implementations, shown as `impl !AutoTrait for T` in the standard library documentation, that override the automatic implementations. For example `*mut T` has a negative implementation of `Send`, and so `*mut T` is not `Send`, even if `T` is. There is currently no stable way to specify additional negative implementations; they exist only in the standard library.

r[lang-types.auto-traits.trait-object-marker]
Auto traits may be added as an additional bound to any [trait object], even though normally only one trait is allowed. For instance, `Box<dyn Debug + Send + UnwindSafe>` is a valid type.

r[lang-types.sized]
```

## A275

**Question**

```text
Which protocol version removed the elicitation_id field from URL-based elicitation requests?
```

**Reference answer**

```text
Protocol `2026-07-28` removed this field: it is empty when absent.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
Protocol `2026-07-28` removed this field: it is empty when absent.
```

**Answer**

```text
Protocol `2026-07-28` removed the elicitation_id field, making it empty when absent [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model.rs`

```text
/// This should be clear and provide sufficient context for the user to understand
        /// what information they need to provide.
        message: String,

        /// The URL where the user can provide the requested information.
        /// The client should direct the user to this URL to complete the elicitation.
        url: String,
        /// The unique identifier for this elicitation request.
        /// Protocol `2026-07-28` removed this field: it is empty when absent.
        elicitation_id: String,
    },
}
```

## A276

**Question**

```text
According to the SEP-1577 specification requirements validated by the code, what specific rule applies to messages containing tool results regarding their contents?
```

**Reference answer**

```text
Messages that include tool results are strictly prohibited from including any other types of content.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
Messages with tool result content MUST NOT contain other content types
```

**Answer**

```text
Messages with tool result content must not contain other content types [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model.rs`

```text
pub fn with_tool_choice(mut self, tool_choice: ToolChoice) -> Self {
        self.tool_choice = Some(tool_choice);
        self
    }

    /// Validate the sampling request parameters per SEP-1577 spec requirements.
    ///
    /// Checks:
    /// - ToolUse content is only allowed in assistant messages
    /// - ToolResult content is only allowed in user messages
    /// - Messages with tool result content MUST NOT contain other content types
    /// - Every assistant ToolUse must be balanced with a corresponding user ToolResult
pub fn validate(&self) -> Result<(), String> {
        for msg in &self.messages {
            for content in msg.content.iter() {
                // ToolUse only in assistant messages, ToolResult only in user messages
                match content {
                    SamplingMessageContentBlock::ToolUse(_) if msg.role != Role::Assistant => {
                        return Err("ToolUse content is only allowed in assistant messages".into());
                    }
                    SamplingMessageContentBlock::ToolResult(_) if msg.role != Role::User => {
                        return Err("ToolResult content is only allowed in user messages".into());
                    }
                    _ => {}
                }
            }

            // Tool result messages MUST NOT contain other content types
            let contents: Vec<_> = msg.content.iter().collect();
            let has_tool_result = contents
                .iter()
                .any(|c| matches!(c, SamplingMessageContentBlock::ToolResult(_)));
            if has_tool_result
                && contents
                    .iter()
                    .any(|c| !matches!(c, SamplingMessageContentBlock::ToolResult(_)))
            {
                return Err(
                    "SamplingMessage with tool result content MUST NOT contain other content types"
                        .into(),
                );
            }
        }
// Every assistant ToolUse must be balanced with a user ToolResult
        self.validate_tool_use_result_balance()?;

        Ok(())
    }
```

## A277

**Question**

```text
What is the specific integer value assigned to the ErrorCode representing an unsupported protocol version?
```

**Reference answer**

```text
The unsupported protocol version error code corresponds to the integer -32022.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
pub const UNSUPPORTED_PROTOCOL_VERSION: Self = Self(-32022);
```

**Answer**

```text
The integer value assigned to the `ErrorCode` representing an unsupported protocol version (`UNSUPPORTED_PROTOCOL_VERSION`) is `-32022` [S5].
```

**Cited passages**

[S5] `rmcp/crates/rmcp/src/model.rs`

```text
impl ErrorCode {
    /// The request used a protocol version the server does not support.
    pub const UNSUPPORTED_PROTOCOL_VERSION: Self = Self(-32022);
    /// Processing the request requires a client capability that was not declared.
    pub const MISSING_REQUIRED_CLIENT_CAPABILITY: Self = Self(-32021);
    pub const HEADER_MISMATCH: Self = Self(-32020);
    pub const RESOURCE_NOT_FOUND: Self = Self(-32002);
    pub const INVALID_REQUEST: Self = Self(-32600);
    pub const METHOD_NOT_FOUND: Self = Self(-32601);
    pub const INVALID_PARAMS: Self = Self(-32602);
    pub const INTERNAL_ERROR: Self = Self(-32603);
    pub const PARSE_ERROR: Self = Self(-32700);
}

/// Error information for JSON-RPC error responses.
///
/// This structure follows the JSON-RPC 2.0 specification for error reporting,
/// providing a standardized way to communicate errors between clients and servers.
#[derive(Default, Debug, Serialize, Deserialize, Clone, PartialEq)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[expect(clippy::exhaustive_structs, reason = "intentionally exhaustive")]
```

## A278

**Question**

```text
What is the default integer type used for enum discriminants when no explicit type is specified?
```

**Reference**: no reference.

**Answer**

```text
Enums without a primitive representation have discriminants of type `isize` [S2].
```

**Cited passages**

[S2] `rust-reference/src/items/enumerations.md`

````text
``

<span id="custom-discriminant-values-for-fieldless-enumerations"></span>
r[items.enum.discriminant]
## Discriminants

r[items.enum.discriminant.intro]
Each enum instance has a _discriminant_: an integer logically associated to it that is used to determine which variant it holds.

r[items.enum.discriminant.type]
Enums without a [primitive representation] have discriminants of type `isize`. However, the compiler may use a smaller type or another means of distinguishing variants in the actual memory layout.

```rust
# use core::mem::size_of;
enum E {
    V1 = 0isize, // OK: `isize` is the discriminant type.
    V2,
}

assert!(size_of::<E>() <= size_of::<isize>());
```

```rust,compile_fail,E0308
enum E {
    V = 0u8, // ERROR: Expected `isize`, found `u8`.
}
```
````

## A279

**Question**

```text
How long is each stable version of Rust supported?
```

**Reference answer**

```text
This means each version is supported for six weeks.
```

**Gold evidence**

`rust-book/src/appendix-07-nightly-rust.md`

```text
This means
each version is supported for six weeks.
```

**Answer**

```text
Each version of Rust is supported for six weeks [S1].
```

**Cited passages**

[S1] `rust-book/src/appendix-07-nightly-rust.md`

````text
, 1.6.
So after `stable` branches off of `beta`, the next version of `beta` branches
off of `nightly` again:

```text
nightly: * - - * - - * - - * - - * - - * - * - *
                     |                         |
beta:                * - - - - - - - - *       *
                                       |
stable:                                *
```

This is called the “train model” because every six weeks, a release “leaves the
station”, but still has to take a journey through the beta channel before it
arrives as a stable release.

Rust releases every six weeks, like clockwork. If you know the date of one Rust
release, you can know the date of the next one: it’s six weeks later. A nice
aspect of having releases scheduled every six weeks is that the next train is
coming soon. If a feature happens to miss a particular release, there’s no need
to worry: another one is happening in a short time! This helps reduce pressure
to sneak possibly unpolished features in close to the release deadline.

Thanks to this process, you can always check out the next build of Rust and
verify for yourself that it’s easy to upgrade to: if a beta release doesn’t
work as expected, you can report it to the team and get it fixed before the
next stable release happens! Breakage in a beta release is relatively rare, but
`rustc` is still a piece of software, and bugs do exist.

### Maintenance time

The Rust project supports the most recent stable version. When a new stable
version is released, the old version reaches its end of life (EOL). This means
each version is supported for six weeks.

### Unstable Features

There’s one more catch with this release model: unstable features. Rust uses a
technique called “feature flags” to determine what features are enabled in a
given release. If a new feature is under active development, it lands on the
main branch, and therefore, in nightly, but behind a _feature flag_. If you, as
a user, wish to try out the work-in-progress feature, you can, but you must be
using a nightly release of Rust and annotate your source code with the
appropriate flag to opt in.

If you’re using a beta or stable release of Rust, you can’t use any feature
flags. This is the key that allows us to get practical use with new features
before we declare them stable forever. Those who wish to opt into the bleeding
edge can do so, and those who want a rock-solid experience can stick with
stable and know that their code won’t break. Stability without stagnation.
````

## A280

**Question**

```text
How can one retrieve the PID associated with a running child process?
```

**Reference answer**

```text
Get the process ID of the child process.
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/child_process.rs`

```text
/// Get the process ID of the child process.
```

**Answer**

```text
You can retrieve the process ID of the child process by calling the `id()` method on the child process [S1][S4].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/transport/child_process.rs`

```text
async fn test_tokio_child_process_drop() {
        let r = TokioChildProcess::new(Command::new("sleep").configure(|cmd| {
            cmd.arg("30");
        }));
        assert!(r.is_ok());
        let child_process = r.unwrap();
        let id = child_process.id();
        assert!(id.is_some());
        let id = id.unwrap();
        // Drop the child process
        drop(child_process);
        // Wait a moment to allow the cleanup task to run
        tokio::time::sleep(std::time::Duration::from_secs(MAX_WAIT_ON_DROP_SECS + 1)).await;
        // Check if the process is still running
        let status = Command::new("ps")
            .arg("-p")
            .arg(id.to_string())
            .status()
            .await;
        match status {
            Ok(status) => {
                assert!(
                    !status.success(),
                    "Process with PID {} is still running",
                    id
                );
            }
            Err(e) => {
                panic!("Failed to check process status: {}", e);
            }
        }
    }

    #[cfg(unix)]
```

[S4] `rmcp/crates/rmcp/src/transport/child_process.rs`

```text
!status.success(),
            "Process with PID {} survived a cancelled graceful_shutdown",
            id
        );
    }

    #[tokio::test]
async fn test_tokio_child_process_graceful_shutdown() {
        let r = TokioChildProcess::new(Command::new("sleep").configure(|cmd| {
            cmd.arg("30");
        }));
        assert!(r.is_ok());
        let mut child_process = r.unwrap();
        let id = child_process.id();
        assert!(id.is_some());
        let id = id.unwrap();
        child_process.graceful_shutdown().await.unwrap();
        // Wait a moment to allow the cleanup task to run
        tokio::time::sleep(std::time::Duration::from_secs(MAX_WAIT_ON_DROP_SECS + 1)).await;
        // Check if the process is still running
        let status = Command::new("ps")
            .arg("-p")
            .arg(id.to_string())
            .status()
            .await;
        match status {
            Ok(status) => {
                assert!(
                    !status.success(),
                    "Process with PID {} is still running",
                    id
                );
            }
            Err(e) => {
                panic!("Failed to check process status: {}", e);
            }
        }
    }
}
```

## A281

**Question**

```text
What does spawning a TokioChildProcess builder return?
```

**Reference answer**

```text
Spawn the child process. Returns the transport plus an optional captured stderr handle.
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/child_process.rs`

```text
/// Spawn the child process. Returns the transport plus an optional captured stderr handle.
    pub fn spawn(mut self) -> std::io::Result<(TokioChildProcess, Option<ChildStderr>)> {
```

**Answer**

```text
Spawning a TokioChildProcess builder returns a `std::io::Result<(TokioChildProcess, Option<ChildStderr>)>` [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/transport/child_process.rs`

```text
pub fn spawn(mut self) -> std::io::Result<(TokioChildProcess, Option<ChildStderr>)> {
        self.cmd
            .command_mut()
            .stdin(self.stdin)
            .stdout(self.stdout)
            .stderr(self.stderr);

        let (child, stdout, stdin, stderr_opt) = child_process(self.cmd.spawn()?)?;

        let transport = AsyncRwTransport::new(stdout, stdin);
        let proc = TokioChildProcess {
            child: ChildWithCleanup { inner: Some(child) },
            transport,
        };
        Ok((proc, stderr_opt))
    }
}
impl Transport<RoleClient> for TokioChildProcess {
    type Error = std::io::Error;
```

## A282

**Question**

```text
What criteria must a string meet to be considered a valid sha256 digest?
```

**Reference answer**

```text
A valid sha256 digest begins with the prefix "sha256:" followed by exactly 64 lowercase hexadecimal characters (using digits 0 through 9 and letters a through f).
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/skill.rs`

```text
/// Whether `digest` is `sha256:` followed by 64 lowercase hex characters.
pub fn is_sha256_digest(digest: &str) -> bool {
    digest.strip_prefix("sha256:").is_some_and(|hex| {
        hex.len() == 64 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    })
}
```

**Answer**

```text
A digest is considered valid if it is `sha256:` followed by 64 lowercase hex characters [S2].
```

**Cited passages**

[S2] `rmcp/crates/rmcp/src/model/skill.rs`

```text
/// Whether `digest` is `sha256:` followed by 64 lowercase hex characters.
pub fn is_sha256_digest(digest: &str) -> bool {
    digest.strip_prefix("sha256:").is_some_and(|hex| {
        hex.len() == 64 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    })
}

/// Check every skill of a listing, including that no URI appears twice.
```

## A283

**Question**

```text
What does the symbol epsilon signify within the FIRST and LAST sets?
```

**Reference answer**

```text
It indicates that the matcher can match the empty fragment.
```

**Gold evidence**

`rust-reference/src/macro-ambiguity.md`

```text
FIRST(M) and LAST(M) may also contain a distinguished non-token element ε ("epsilon"), which indicates that M can match the empty fragment.
```

**Answer**

```text
The distinguished non-token element ε signifies that the matcher M can match the empty fragment [S3].
```

**Cited passages**

[S3] `rust-reference/src/macro-ambiguity.md`

```text
do not respect the behaviour may become invalid in a future edition of Rust. See the [tracking issue].**

r[macro.ambiguity.sets]
### FIRST and FOLLOW, informally

r[macro.ambiguity.sets.intro]
A given matcher M maps to three sets: FIRST(M), LAST(M) and FOLLOW(M).

Each of the three sets is made up of tokens. FIRST(M) and LAST(M) may also contain a distinguished non-token element ε ("epsilon"), which indicates that M can match the empty fragment. (But FOLLOW(M) is always just a set of tokens.)

Informally:

r[macro.ambiguity.sets.first]
  * FIRST(M): collects the tokens potentially used first when matching a fragment to M.

r[macro.ambiguity.sets.last]
  * LAST(M): collects the tokens potentially used last when matching a fragment to M.

r[macro.ambiguity.sets.follow]
  * FOLLOW(M): the set of tokens allowed to follow immediately after some fragment matched by M.
```

## A284

**Question**

```text
Which specific extension support can be declared using the builder implementation for ClientCapabilities?
```

**Reference answer**

```text
The ClientCapabilities builder implementation provides a method to declare support for the tasks extension in the extensions capability map.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model/capabilities.rs`

```text
pub fn enable_tasks(mut self) -> Self {
```

**Answer**

```text
The builder implementation for ClientCapabilities can declare support for the `io.modelcontextprotocol/tasks` extension (SEP-2663).
```

**Cited passages**

No passage is cited.

## A285

**Question**

```text
What is the specific default value for `ttlMs` when it is absent from the wire according to SEP-2549?
```

**Reference**: no reference.

**Answer**

```text
According to SEP-2549, an absent `ttlMs` field is accepted as `None`. [S3]
```

**Cited passages**

[S3] `rmcp/crates/rmcp/src/model.rs`

```text
pub enum CacheScope {
    /// Any client or intermediary may cache and serve the response to any user.
    #[default]
    Public,
    /// Only the requesting user's client may cache the response.
    Private,
}

/// Normalize a `ttlMs` value during deserialization.
///
/// Per SEP-2549, `ttlMs` MUST be `>= 0`; if a server returns a negative value,
/// clients SHOULD treat it as `0` (immediately stale). This tolerates that case
/// rather than erroring, while still accepting an absent field as `None`.
fn deserialize_ttl_ms<'de, D>(deserializer: D) -> Result<Option<u64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = Option::<i64>::deserialize(deserializer)?;
    Ok(value.map(|ttl_ms| ttl_ms.max(0) as u64))
}

/// Normalize a `cacheScope` value during deserialization.
///
/// Per SEP-2549, `cacheScope` MUST be `"public"`, `"private"`, or absent; some
/// servers instead send `""`. Because `ServerResult` is `#[serde(untagged)]`,
/// letting that value hard-error here would silently fall through to
/// `CustomResult` and drop the entire (otherwise valid) result. Treat an empty
/// string the same as an absent field rather than erroring.
```

## A286

**Question**

```text
What is the default value assigned to the result type when generating a paginated result struct via the macro?
```

**Reference answer**

```text
Constructors default to Some(ResultType::COMPLETE); the server handler clears the field when responding to peers that negotiated an older version.
```

**Gold evidence**

`rmcp/crates/rmcp/src/model.rs`

```text
Constructors default to `Some(ResultType::COMPLETE)`;
```

**Answer**

```text
When generating a paginated result struct via the macro, the constructor defaults the `result_type` to `Some(ResultType::COMPLETE)` [S1].
```

**Cited passages**

[S1] `rmcp/crates/rmcp/src/model.rs`

```text
macro_rules! paginated_result {
    ($t:ident {
        $i_item: ident: $t_item: ty
    }) => {
        #[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
        #[serde(rename_all = "camelCase")]
        #[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
        #[expect(clippy::exhaustive_structs, reason = "intentionally exhaustive")]
        pub struct $t {
            /// Result type discriminator (SEP-2322). Required by the [spec schema]
            /// for servers implementing protocol version `2026-07-28`, but optional
            /// here because this type also models results from older protocol
            /// versions, which do not carry the field: `None` means absent on the
            /// wire, and per the spec "the client MUST treat the absent field as
            /// `"complete"`". Constructors default to `Some(ResultType::COMPLETE)`;
            /// the server handler clears the field when responding to peers that
            /// negotiated an older version.
            ///
/// [spec schema]: https://github.com/modelcontextprotocol/modelcontextprotocol/blob/271ecc9accafdd9b83a3c869fa67c22953b2af80/schema/2026-07-28/schema.ts#L219-L235
            #[serde(default, skip_serializing_if = "Option::is_none")]
            pub result_type: Option<ResultType>,
            #[serde(rename = "_meta", default, skip_serializing_if = "Option::is_none")]
            pub meta: Option<MetaObject>,
            #[serde(default, skip_serializing_if = "Option::is_none")]
            pub next_cursor: Option<Cursor>,
            /// Time, in milliseconds, that this result may be treated as fresh (SEP-2549).
            /// Required by spec version 2026-07-28, but optional here to maintain compatibility
            /// with older spec versions.
            #[serde(
                default,
                deserialize_with = "deserialize_ttl_ms",
                skip_serializing_if = "Option::is_none"
            )]
            pub ttl_ms: Option<u64>,
            /// Scope describing who may cache this result (SEP-2549).
            /// Required by spec version 2026-07-28, but optional here to maintain compatibility
            /// with older spec versions.
            #[serde(
                default,
                deserialize_with = "deserialize_cache_scope",
skip_serializing_if = "Option::is_none"
            )]
            pub cache_scope: Option<CacheScope>,
            pub $i_item: $t_item,
        }

        impl Default for $t {
            fn default() -> Self {
                Self::with_all_items(Default::default())
            }
        }

        impl $t {
            pub fn with_all_items(items: $t_item) -> Self {
                Self {
                    result_type: Some(ResultType::COMPLETE),
                    meta: None,
                    next_cursor: None,
                    ttl_ms: None,
                    cache_scope: None,
                    $i_item: items,
                }
            }

            /// Set the time, in milliseconds, that this result may be treated as fresh.
            pub fn with_ttl_ms(mut self, ttl_ms: u64) -> Self {
                self.ttl_ms = Some(ttl_ms);
                self
            }

            /// Set the cache scope for this result.
            pub fn with_cache_scope(mut self, cache_scope: CacheScope) -> Self {
                self.cache_scope = Some(cache_scope);
                self
            }
        }
    };
}
```
