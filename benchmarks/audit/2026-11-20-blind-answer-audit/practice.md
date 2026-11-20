# Answer audit, practice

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

## P001

**Question**

```text
How can a developer check at runtime whether a specific target feature is enabled?
```

**Reference answer**

```text
Whether a feature is enabled can be checked at runtime using a platform-specific macro from the standard library, for instance [`is_x86_feature_detected`] or [`is_aarch64_feature_detected`].
```

**Gold evidence**

`rust-reference/src/attributes/codegen.md`

```text
Whether a feature is enabled can be checked at runtime using a platform-specific macro from the standard library, for instance [`is_x86_feature_detected`] or [`is_aarch64_feature_detected`].
```

**Answer**

```text
A developer can check at runtime whether a feature is enabled using a platform-specific macro from the standard library [S1]. Examples of these macros include `is_x86_feature_detected` and `is_aarch64_feature_detected` [S1].
```

**Cited passages**

[S1] `rust-reference/src/attributes/codegen.md`

```text
Operation]: https://publibfp.dhe.ibm.com/epubs/pdf/a227832d.pdf

r[attributes.codegen.target_feature.info]
### Additional information

r[attributes.codegen.target_feature.remark-cfg]
See the [`target_feature` conditional compilation option] for selectively
enabling or disabling compilation of code based on compile-time settings. Note
that this option is not affected by the `target_feature` attribute, and is
only driven by the features enabled for the entire crate.

r[attributes.codegen.target_feature.remark-rt]
Whether a feature is enabled can be checked at runtime using a platform-specific macro from the standard library, for instance [`is_x86_feature_detected`] or [`is_aarch64_feature_detected`].

> [!NOTE]
> `rustc` has a default set of features enabled for each target and CPU. The CPU may be chosen with the [`-C target-cpu`] flag. Individual features may be enabled or disabled for an entire crate with the [`-C target-feature`] flag.

r[attributes.codegen.track_caller]
```

## P002

**Question**

```text
How is the `EventId` formatted when displayed as a string?
```

**Reference answer**

```text
The `EventId` is formatted by writing the index followed by an optional HTTP request ID separated by a slash if present.
```

**Gold evidence**

`rmcp/crates/rmcp/src/transport/streamable_http_server/session/local.rs`

```text
write!(f, "{}", self.index)?;
        match &self.http_request_id {
            Some(http_request_id) => write!(f, "/{http_request_id}"),
            None => write!(f, ""),
        }
```

**Answer**

```text
When displayed as a string, an `EventId` is formatted with its index, followed by an optional HTTP request ID separated by a slash (i.e., `<index>/request_id>`) [S2].
```

**Cited passages**

[S2] `rmcp/crates/rmcp/src/transport/streamable_http_server/session/local.rs`

```text
fn event_store(&self) -> Option<Arc<dyn EventStore>> {
        self.event_store.clone()
    }
}

/// `<index>/request_id>`
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct EventId {
    http_request_id: Option<HttpRequestId>,
    index: usize,
}
impl std::fmt::Display for EventId {
fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.index)?;
        match &self.http_request_id {
            Some(http_request_id) => write!(f, "/{http_request_id}"),
            None => write!(f, ""),
        }
    }
}

#[derive(Debug, Clone, Error)]
#[non_exhaustive]
pub enum EventIdParseError {
    #[error("Invalid index: {0}")]
    InvalidIndex(ParseIntError),
    #[error("Invalid numeric request id: {0}")]
    InvalidNumericRequestId(ParseIntError),
    #[error("Missing request id type")]
    InvalidRequestIdType,
    #[error("Missing request id")]
    MissingRequestId,
}
```

## P003

**Question**

```text
Why does the transport get a default client instead of the customized oauth_http_client?
```

**Reference answer**

```text
The transport gets a default client: `oauth_http_client`'s request timeout would cut long-lived SSE streams short.
```

**Gold evidence**

`rmcp/examples/clients/src/auth/oauth_client.rs`

```text
The transport gets a default client: `oauth_http_client`'s request
    // timeout would cut long-lived SSE streams short.
```

**Answer**

```text
The transport gets a default client because the request timeout of `oauth_http_client` would cut long-lived SSE streams short [S2].
```

**Cited passages**

[S2] `rmcp/examples/clients/src/auth/oauth_client.rs`

```text
// Configure the HTTP client used for OAuth discovery, registration, token
    // exchange, and refresh. Customize this builder for proxies, TLS roots,
    // default headers, or other reqwest settings required by your environment.
    let oauth_http_client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .context("Failed to build OAuth HTTP client")?;

    let mut output = BufWriter::new(tokio::io::stdout());
    output.write_all(b"\n=== MCP OAuth Client ===\n\n").await?;
    output.flush().await?;

    // Reactive discovery: attempt the real connection first. The server's
    // 401 challenge — not a probe — tells us whether and how to authorize.
    // The transport gets a default client: `oauth_http_client`'s request
    // timeout would cut long-lived SSE streams short.
    tracing::info!("Attempting connection to MCP server...");
    let client = match try_connect(reqwest::Client::default(), &server_url).await? {
        ConnectOutcome::Connected(client) => {
```

## P004

**Question**

```text
How do standard Rust installations handle tool inclusions like automatic formatting and unsafe code operations?
```

**Reference answer**

```text
Rust installations include the `rustfmt` tool by default, and similarly, unsafe Rust capabilities are enabled using the `unsafe` keyword.
```

**Gold evidence**

`rust-book/src/appendix-04-useful-development-tools.md`

```text
Rust installations include `rustfmt` by default, so you should already have the
```

`rust-book/src/ch20-01-unsafe-rust.md`

```text
To switch to unsafe Rust, use the `unsafe` keyword and then start a new block
```

**Answer**

```text
Rust installations include `rustfmt` by default [S1][S3].
```

**Cited passages**

[S1] `rust-book/src/appendix-04-useful-development-tools.md`

````text
## Appendix D: Useful Development Tools

In this appendix, we talk about some useful development tools that the Rust
project provides. We’ll look at automatic formatting, quick ways to apply
warning fixes, a linter, and integrating with IDEs.

### Automatic Formatting with `rustfmt`

The `rustfmt` tool reformats your code according to the community code style.
Many collaborative projects use `rustfmt` to prevent arguments about which
style to use when writing Rust: Everyone formats their code using the tool.

Rust installations include `rustfmt` by default, so you should already have the
programs `rustfmt` and `cargo-fmt` on your system. These two commands are
analogous to `rustc` and `cargo` in that `rustfmt` allows finer grained control
and `cargo-fmt` understands conventions of a project that uses Cargo. To format
any Cargo project, enter the following:

```console
$ cargo fmt
```

Running this command reformats all the Rust code in the current crate. This
should only change the code style, not the code semantics. For more information
on `rustfmt`, see [its documentation][rustfmt].

### Fix Your Code with `rustfix`

The `rustfix` tool is included with Rust installations and can automatically
fix compiler warnings that have a clear way to correct the problem that’s
likely what you want. You’ve probably seen compiler warnings before. For
example, consider this code:

<span class="filename">Filename: src/main.rs</span>

```rust
fn main() {
    let mut x = 42;
    println!("{x}");
}
```

Here, we’re defining the variable `x` as mutable, but we never actually mutate
it. Rust warns us about that:

```console
$ cargo build
   Compiling myprogram v0.1.0 (file:///projects/myprogram)
warning: variable does not need to be mutable
 --> src/main.rs:2:9
  |
2 |     let mut x = 0;
  |         ----^
  |         |
  |         help: remove this `mut`
  |
  = note: `#[warn(unused_mut)]` on by default
```
````

[S3] `rust-book/src/ch01-02-hello-world.md`

````text
brackets around all
function bodies. It’s good style to place the opening curly bracket on the same
line as the function declaration, adding one space in between.

> Note: If you want to stick to a standard style across Rust projects, you can
> use an automatic formatter tool called `rustfmt` to format your code in a
> particular style (more on `rustfmt` in
> [Appendix D][devtools]<!-- ignore -->). The Rust team has included this tool
> with the standard Rust distribution, as `rustc` is, so it should already be
> installed on your computer!

The body of the `main` function holds the following code:

```rust
println!("Hello, world!");
```

This line does all the work in this little program: It prints text to the
screen. There are three important details to notice here.
````

## P005

**Question**

```text
What is the default lifetime for a trait object when the trait definition lacks any lifetime parameters?
```

**Reference answer**

```text
the lifetime is inferred in expressions and is `'static` outside of expressions
```

**Gold evidence**

`rust-reference/src/lifetime-elision.md`

```text
If the trait has no lifetime bounds, then the lifetime is inferred in expressions and is `'static` outside of expressions.
```

**Answer**

```text
If the trait has no lifetime bounds, the lifetime is inferred in expressions and is `'static` outside of expressions [S1].
```

**Cited passages**

[S1] `rust-reference/src/lifetime-elision.md`

````text
parameter.

# trait Example {
// Cannot infer, because there are no parameters to infer from.
fn get_str() -> &str;                                 // ILLEGAL

// Cannot infer, ambiguous if it is borrowed from the first or second parameter.
fn frob(s: &str, t: &str) -> &str;                    // ILLEGAL
# }
```

r[lifetime-elision.trait-object]
## Default trait object lifetimes

r[lifetime-elision.trait-object.intro]
The assumed lifetime of references held by a [trait object] is called its _default object lifetime bound_. These were defined in [RFC 599] and amended in [RFC 1156].

r[lifetime-elision.trait-object.explicit-bound]
These default object lifetime bounds are used instead of the lifetime parameter elision rules defined above when the lifetime bound is omitted entirely.

r[lifetime-elision.trait-object.explicit-placeholder]
If `'_` is used as the lifetime bound then the bound follows the usual elision rules.

r[lifetime-elision.trait-object.containing-type]
If the trait object is used as a type argument of a generic type then the containing type is first used to try to infer a bound.

r[lifetime-elision.trait-object.containing-type-unique]
* If there is a unique bound from the containing type then that is the default.

r[lifetime-elision.trait-object.containing-type-explicit]
* If there is more than one bound from the containing type then an explicit bound must be specified.

r[lifetime-elision.trait-object.trait-bounds]
If neither of those rules apply, then the bounds on the trait are used:

r[lifetime-elision.trait-object.trait-unique]
* If the trait is defined with a single lifetime _bound_ then that bound is used.

r[lifetime-elision.trait-object.static-lifetime]
* If `'static` is used for any lifetime bound then `'static` is used.

r[lifetime-elision.trait-object.default]
* If the trait has no lifetime bounds, then the lifetime is inferred in expressions and is `'static` outside of expressions.

```rust
// For the following trait...
trait Foo { }

// These two are the same because Box<T> has no lifetime bound on T
type T1 = Box<dyn Foo>;
type T2 = Box<dyn Foo + 'static>;

// ...and so are these:
impl dyn Foo {}
impl dyn Foo + 'static {}

// ...so are these, because &'a T requires T: 'a
type T3<'a> = &'a dyn Foo;
type T4<'a> = &'a (dyn Foo + 'a);

// std::cell::Ref<'a, T> also requires T: 'a, so these are the same
type T5<'a> = std::cell::Ref<'a, dyn Foo>;
type T6<'a> = std::cell::Ref<'a, dyn Foo + 'a>;
```
````
