# Gold span validation, reviewer 2

Source corpora at the pinned revisions:

- rust-book: https://github.com/rust-lang/book at `2771df165f092a4fbb9f46b5b2e7450f19010adb`
- rust-reference: https://github.com/rust-lang/reference at `bcd62f35e8bf480ec5b0fa569b6d12ea5924030c`
- rmcp: https://github.com/modelcontextprotocol/rust-sdk at `c644b75aafa0a437e5d814b5672d82ed6b4899ca`

## Rubric

Label every item on its own. Judge the gold spans against the question, using the source corpus at the pinned revision. The context is there to show where a span starts and ends; only the span counts.

contains (do the gold spans, as shown, state the answer to the question as asked?):
- yes: the spans state the whole answer.
- partly: they state part of it: one of two things asked, an answer that runs past the edge of the span, or one of two spans missing the piece it should give.
- no: they do not state the answer, or state a different item's.

ambiguous (could a careful reader take the question to ask about something else, or is it answered as well by another place in the corpus?):
- no: the question picks out one thing and the gold location is the place that answers it.
- possibly: it can be read two ways, or another passage probably answers it but you did not confirm one.
- yes: several items fit the question, or you found another passage that answers it as well or differently. Give that path in the note.

Fill in the labels file that comes with this sheet: one row per item, `contains` and `ambiguous` from the lists above, and an optional note. Do not open `key.json`, `benchmarks/review/`, `docs/devlog/M2.md` or the eval-set exports until both reviewers have finished, and do not discuss items with the other reviewer before then.

## S107

**Question**

```text
How does a single CPU core perform multiple operations conceptually similarly to how a tuple type has multiple fields or how task execution works?
```

**Gold span 1 of 2** `rust-book/src/ch17-00-async-await.md`

```text
On a machine
with a single CPU core, the CPU can perform only one operation at a time, but
it can still work concurrently.
```

Context, span between ⟦ and ⟧:

```text
rrency can intersect with each other, too. If you learn
that a colleague is stuck until you finish one of your tasks, you’ll probably
focus all your efforts on that task to “unblock” your colleague. You and your
coworker are no longer able to work in parallel, and you’re also no longer able
to work concurrently on your own tasks.

The same basic dynamics come into play with software and hardware. ⟦On a machine
with a single CPU core, the CPU can perform only one operation at a time, but
it can still work concurrently.⟧ Using tools such as threads, processes, and
async, the computer can pause one activity and switch to others before
eventually cycling back to that first activity again. On a machine with
multiple CPU cores, it can also do work in parallel. One core can be performing
one task while another core performs a completely unrelated one, and those
operations actually happen at the same time.

Running asy
```

**Gold span 2 of 2** `rust-reference/src/types/tuple.md`

```text
A tuple type has a number of fields equal to the length of the list of types.
```

Context, span between ⟦ and ⟧:

````text
    `(` `)`
    | `(` ( Type `,` )+ Type? `)`
```

r[type.tuple.intro]
*Tuple types* are a family of structural types[^1] for heterogeneous lists of other types.

The syntax for a tuple type is a parenthesized, comma-separated list of types.

r[type.tuple.restriction]
1-ary tuples require a comma after their element type to be disambiguated with a [parenthesized type].

r[type.tuple.field-number]
⟦A tuple type has a number of fields equal to the length of the list of types.⟧ This number of fields determines the *arity* of the tuple. A tuple with `n` fields is called an *n-ary tuple*. For example, a tuple with 2 fields is a 2-ary tuple.

r[type.tuple.field-name]
Fields of tuples are named using increasing numeric names matching their position in the list of types. The first field is `0`. The second field is `1`. And so on. The type of each field is the type of the sam
````

## S132

**Question**

```text
What happens to the size limit when it is set to zero in the client cache configuration?
```

**Gold span 1 of 1** `rmcp/crates/rmcp/src/service/client/cache.rs`

```text
A value of zero disables the size limit.
```

Context, span between ⟦ and ⟧:

```text
/ A single-principal client may leave this unset because each client owns
    /// its own in-memory store. Gateways or clients that change principals on an
    /// existing connection should set this value and update it whenever the
    /// authorization context changes.
    pub private_partition: Option<String>,
    /// Maximum number of responses retained by the in-memory cache.
    ///
    /// ⟦A value of zero disables the size limit.⟧
    pub max_entries: usize,
    /// Serves an expired cached response when a re-fetch fails.
    ///
    /// SEP-2549 permits clients to serve stale responses if errors occur while
    /// re-fetching (for example, network issues or server downtime). When this
    /// is enabled the client retains expired entries so it can fall back to the
    /// last known response instead of surfacing the tran
```

## S064

**Question**

```text
What method can be used to instantiate ReadResourceRequestParams by supplying a URI?
```

**Gold span 1 of 1** `rmcp/crates/rmcp/src/model.rs`

```text
/// Create a new ReadResourceRequestParams with the given URI.
    pub fn new(uri: impl Into<String>) -> Self {
```

Context, span between ⟦ and ⟧:

```text
 server-initiated input requests from a previous
    /// [`InputRequiredResult`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_responses: Option<InputResponses>,
    /// Opaque request state echoed back from a previous [`InputRequiredResult`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_state: Option<String>,
}

impl ReadResourceRequestParams {
    ⟦/// Create a new ReadResourceRequestParams with the given URI.
    pub fn new(uri: impl Into<String>) -> Self {⟧
        Self {
            meta: None,
            uri: uri.into(),
            input_responses: None,
            request_state: None,
        }
    }

    /// Set the metadata for this request.
    pub fn with_meta(mut self, meta: RequestMetaObject) -> Self {
        self.meta = Some(meta);
        self
    }

    /// Sets the input responses for an MRTR retry.
    pub fn with_input_responses(m
```

## S128

**Question**

```text
What is the purpose of elicitation in tool execution?
```

**Gold span 1 of 1** `rmcp/crates/rmcp/src/model/capabilities.rs`

```text
Elicitation allows servers to request interactive input from users during tool execution.
```

Context, span between ⟦ and ⟧:

```text
extprotocol/pull/2577>.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
pub struct RootsCapabilities {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub list_changed: Option<bool>,
}

/// Capability for handling elicitation requests from servers.
/// ⟦Elicitation allows servers to request interactive input from users during tool execution.⟧
/// This capability indicates that a client can handle elicitation requests and present
/// appropriate UI to users for collecting the requested information.
///
/// Capability for form mode elicitation.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
pub struct
```

## S069

**Question**

```text
Under what conditions does a closure implement an auto trait?
```

**Gold span 1 of 1** `rust-reference/src/special-types-and-traits.md`

```text
Closures implement the trait if the types of all of their captures do.
```

Context, span between ⟦ and ⟧:

```text
-traits.builtin-composite]
* `&T`, `&mut T`, `*const T`, `*mut T`, `[T; n]`, and `[T]` implement the trait if `T` does.

r[lang-types.auto-traits.fn-item-pointer]
* Function item types and function pointers automatically implement the trait.

r[lang-types.auto-traits.aggregate]
* Structs, enums, unions, and tuples implement the trait if all of their fields do.

r[lang-types.auto-traits.closure]
* ⟦Closures implement the trait if the types of all of their captures do.⟧ A closure that captures a `T` by shared reference and a `U` by value implements any auto traits that both `&T` and `U` do.

r[lang-types.auto-traits.generic-impl]
For generic types (counting the built-in types above as generic over `T`), if a generic implementation is available, then the compiler does not automatically implement it for types that could use the implementation except that they do n
```

## S108

**Question**

```text
What does the documentation say about others while cases faster site in the context of Racing Two URLs Against Each Other Concurrently?
```

**Gold span 1 of 1** `rust-book/src/ch17-01-futures-and-syntax.md`

```text
than others, while in other cases the faster site varies from run to run.
```

Context, span between ⟦ and ⟧:

```text
` we can resolve, we can still
print a meaningful message. With that information available, we wrap up by
updating our `println!` output to indicate both which URL finished first and
what, if any, the `<title>` is for the web page at that URL.

You have built a small working web scraper now! Pick a couple URLs and run the
command line tool. You may discover that some sites are consistently faster
⟦than others, while in other cases the faster site varies from run to run.⟧ More
importantly, you’ve learned the basics of working with futures, so now we can
dig deeper into what we can do with async.

[impl-trait]: ch10-02-traits.html#traits-as-parameters
[iterators-lazy]: ch13-02-iterators.html
[thread-spawn]: ch16-01-threads.html#creating-a-new-thread-with-spawn
[cli-args]: ch12-01-accepting-command-line-arguments.html

<!-- TODO: map source link version to version o
```

## S059

**Question**

```text
What does the ProtocolVersion struct represent in the MCP protocol?
```

**Gold span 1 of 1** `rmcp/crates/rmcp/src/model.rs`

```text
/// Represents the MCP protocol version used for communication.
```

Context, span between ⟦ and ⟧:

```text
n!("const"));
                schema_map.insert("const".to_string(), json!($value));

                schemars::Schema::from(schema_map)
            }
        }
    };
}

const_string!(JsonRpcVersion2_0 = "2.0");

// =============================================================================
// CORE PROTOCOL TYPES
// =============================================================================

⟦/// Represents the MCP protocol version used for communication.⟧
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

## S110

**Question**

```text
Which chapter discusses iterators in more detail while mentioning that Chapter 13 covers them, and which chapter covers how to use the async model to solve challenges similar to those in Chapter 16?
```

**Gold span 1 of 2** `rust-book/src/ch04-03-slices.md`

```text
We’ll discuss iterators in more detail in [Chapter 13][ch13]<
```

Context, span between ⟦ and ⟧:

````text
e is a space, we’ll convert our `String` to an array of bytes using the
`as_bytes` method.

```rust,ignore
{{#rustdoc_include ../listings/ch04-understanding-ownership/listing-04-07/src/main.rs:as_bytes}}
```

Next, we create an iterator over the array of bytes using the `iter` method:

```rust,ignore
{{#rustdoc_include ../listings/ch04-understanding-ownership/listing-04-07/src/main.rs:iter}}
```

⟦We’ll discuss iterators in more detail in [Chapter 13][ch13]<⟧!-- ignore -->.
For now, know that `iter` is a method that returns each element in a collection
and that `enumerate` wraps the result of `iter` and returns each element as
part of a tuple instead. The first element of the tuple returned from
`enumerate` is the index, and the second element is a reference to the element.
This is a bit more convenient than calculating the index ourselves.

Because t
````

**Gold span 2 of 2** `rust-book/src/ch17-00-async-await.md`

```text
How to use the async model to solve some of the same challenges we looked at
  in Chapter 
```

Context, span between ⟦ and ⟧:

```text
ber of tasks
that we’d like our program to complete and allow the runtime to choose the best
order and manner in which to run them.

That is exactly what Rust’s _async_ (short for _asynchronous_) abstraction
gives us. In this chapter, you’ll learn all about async as we cover the
following topics:

- How to use Rust’s `async` and `await` syntax and execute asynchronous
  functions with a runtime
- ⟦How to use the async model to solve some of the same challenges we looked at
  in Chapter ⟧16
- How multithreading and async provide complementary solutions that you can
  combine in many cases

Before we see how async works in practice, though, we need to take a short
detour to discuss the differences between parallelism and concurrency.

## Parallelism and Concurrency

We’ve treated parallelism and concurrency as mostly interchangeable so far. Now
we need to distinguish between them m
```

## S085

**Question**

```text
What does the documentation say about async functions work called instead in the context of Async functions?
```

**Gold span 1 of 1** `rust-reference/src/items/functions.md`

```text
Async functions do no work when called: instead, they capture their arguments into a future.
```

Context, span between ⟦ and ⟧:

````text
/behavior-considered-undefined.md

r[items.fn.const]
## Const functions

See [const functions] for the definition of const functions.

r[items.fn.async]
## Async functions

r[items.fn.async.intro]
Functions may be qualified as async, and this can also be combined with the `unsafe` qualifier:

```rust
async fn regular_example() { }
async unsafe fn unsafe_example() { }
```

r[items.fn.async.future]
⟦Async functions do no work when called: instead, they capture their arguments into a future.⟧ When polled, that future will execute the function's body.

r[items.fn.async.desugar-brief]
An async function is roughly equivalent to a function that returns [`impl Future`] and with an [`async move` block][async-blocks] as its body:

```rust
// Source
async fn example(x: &str) -> usize {
    x.len()
}
```

is roughly equivalent to:

```rust
# use std::future::Future;
// Desugared
fn example<'a>
````

## S124

**Question**

```text
What function is used to locate the document containing metadata for a secured resource?
```

**Gold span 1 of 3** `rmcp/crates/rmcp/src/transport/auth.rs`

```text
/// Look for the protected resource metadata document, reading it where it is
```

Context, span between ⟦ and ⟧:

```text
ed.path();
        let actual_path = actual.path();

        // Query parameters may carry transport hints rather than resource identity.
        if expected_path == actual_path {
            return true;
        }

        expected_path.starts_with(actual_path)
            && (actual_path.ends_with('/')
                || expected_path.as_bytes().get(actual_path.len()) == Some(&b'/'))
    }

    ⟦/// Look for the protected resource metadata document, reading it where it is⟧
    /// found so that a candidate answering with something else only costs that
    /// candidate.
    async fn discover_resource_metadata(
        &self,
    ) -> Result<Option<(Url, ResourceServerMetadata)>, AuthError> {
        // A url the resource points at can also be one of the candidates below.
        let mut requested = HashSet::new();

        if let Some(advertised_url) = self.probe_r
```

**Gold span 2 of 3** `rmcp/crates/rmcp/src/transport/auth.rs`

```text
/// found so that a candidate answering with something else only costs that
```

Context, span between ⟦ and ⟧:

```text
ay carry transport hints rather than resource identity.
        if expected_path == actual_path {
            return true;
        }

        expected_path.starts_with(actual_path)
            && (actual_path.ends_with('/')
                || expected_path.as_bytes().get(actual_path.len()) == Some(&b'/'))
    }

    /// Look for the protected resource metadata document, reading it where it is
    ⟦/// found so that a candidate answering with something else only costs that⟧
    /// candidate.
    async fn discover_resource_metadata(
        &self,
    ) -> Result<Option<(Url, ResourceServerMetadata)>, AuthError> {
        // A url the resource points at can also be one of the candidates below.
        let mut requested = HashSet::new();

        if let Some(advertised_url) = self.probe_resource_endpoint_for_challenge().await? {
            requested.insert(advertise
```

**Gold span 3 of 3** `rmcp/crates/rmcp/src/transport/auth.rs`

```text
/// candidate.
```

Context, span between ⟦ and ⟧:

```text
 == actual_path {
            return true;
        }

        expected_path.starts_with(actual_path)
            && (actual_path.ends_with('/')
                || expected_path.as_bytes().get(actual_path.len()) == Some(&b'/'))
    }

    /// Look for the protected resource metadata document, reading it where it is
    /// found so that a candidate answering with something else only costs that
    ⟦/// candidate.⟧
    async fn discover_resource_metadata(
        &self,
    ) -> Result<Option<(Url, ResourceServerMetadata)>, AuthError> {
        // A url the resource points at can also be one of the candidates below.
        let mut requested = HashSet::new();

        if let Some(advertised_url) = self.probe_resource_endpoint_for_challenge().await? {
            requested.insert(advertised_url.clone());
   
```

## S054

**Question**

```text
What are the specific memory size and alignment requirements for a boolean value?
```

**Gold span 1 of 1** `rust-reference/src/types/boolean.md`

```text
An object with the boolean type has a [size and alignment] of 1 each.
```

Context, span between ⟦ and ⟧:

```text
he *boolean type* or *bool* is a primitive data type that can take on one of two values, called *true* and *false*.

r[type.bool.literal]
Values of this type may be created using a [literal expression] using the keywords `true` and `false` corresponding to the value of the same name.

r[type.bool.namespace]
This type is a part of the [language prelude] with the [name] `bool`.

r[type.bool.layout]
⟦An object with the boolean type has a [size and alignment] of 1 each.⟧

r[type.bool.repr]
The value false has the bit pattern `0x00` and the value true has the bit pattern `0x01`. It is [undefined behavior] for an object with the boolean type to have any other bit pattern.

r[type.bool.use]
The boolean type is the type of many operands in various [expressions]:

r[type.bool.use-in-condition]
* The condition operand in [if expressions] and [while expressions]

r[type
```

## S035

**Question**

```text
What does the documentation say about _literal patterns_ match exactly same in the context of Literal patterns?
```

**Gold span 1 of 1** `rust-reference/src/patterns.md`

```text
_Literal patterns_ match exactly the same value as what is created by the literal.
```

Context, span between ⟦ and ⟧:

````text
ern

if let (a, 3) = (1, 2) {           // "(a, 3)" is refutable, and will not match
    panic!("Shouldn't reach here");
} else if let (a, 4) = (3, 4) {    // "(a, 4)" is refutable, and will match
    println!("Matched ({}, 4)", a);
}
```

r[patterns.literal]
## Literal patterns

r[patterns.literal.syntax]
```grammar,patterns
LiteralPattern -> `-`? LiteralExpression
```

r[patterns.literal.intro]
⟦_Literal patterns_ match exactly the same value as what is created by the literal.⟧ Since negative numbers are not [literals], literals in patterns may be prefixed by an optional minus sign, which acts like the negation operator.

> [!WARNING]
> C string and raw C string literals are accepted in literal patterns, but `&CStr` doesn't implement structural equality (`#[derive(Eq, PartialEq)]`) and therefore any such `match` on a `&CStr` will be rejected with a type error.

r[patter
````

## S043

**Question**

```text
What does the documentation say about first segment attribute path name in the context of Tool attributes?
```

**Gold span 1 of 1** `rust-reference/src/attributes.md`

```text
The first segment of the attribute path is the name of the tool, with one or more additional segments whose interpretation is up to the tool.
```

Context, span between ⟦ and ⟧:

````text
g, *active attributes* remove themselves from the form they are on while *inert attributes* stay on.

The [`cfg`] and [`cfg_attr`] attributes are active. [Attribute macros] are active. All other attributes are inert.

r[attributes.tool]
## Tool attributes

r[attributes.tool.intro]
The compiler may allow attributes for external tools where each tool resides in its own module in the [tool prelude]. ⟦The first segment of the attribute path is the name of the tool, with one or more additional segments whose interpretation is up to the tool.⟧

r[attributes.tool.ignored]
When a tool is not in use, the tool's attributes are accepted without a warning. When the tool is in use, the tool is responsible for processing and interpretation of its attributes.

r[attributes.tool.prelude]
Tool attributes are not available if the [`no_implicit_prelude`] attribute is used.

```rust
// Tells the rustfmt tool to not format the following element.
#[ru
````

## S080

**Question**

```text
What does the documentation say about function calls sugar explicit fully in the context of Disambiguating function calls?
```

**Gold span 1 of 1** `rust-reference/src/expressions/call-expr.md`

```text
All function calls are sugar for a more explicit [fully-qualified syntax].
```

Context, span between ⟦ and ⟧:

````text
expr.call.autoref-deref]
An automatic borrow will be taken if needed. The function operand will also be [automatically dereferenced] as required.

Some examples of call expressions:

```rust
# fn add(x: i32, y: i32) -> i32 { 0 }
let three: i32 = add(1i32, 2i32);
let name: &'static str = (|| "Rust")();
```

r[expr.call.desugar]
## Disambiguating function calls

r[expr.call.desugar.fully-qualified]
⟦All function calls are sugar for a more explicit [fully-qualified syntax].⟧

r[expr.call.desugar.ambiguity]
Function calls may need to be fully qualified, depending on the ambiguity of a call in light of in-scope items.

> [!NOTE]
> In the past, the terms "Unambiguous Function Call Syntax", "Universal Function Call Syntax", or "UFCS", have been used in documentation, issues, RFCs, and other community writings. However, these terms lack descriptive power and potentially c
````

## S140

**Question**

```text
What is the definition of a workspace in the context of Cargo?
```

**Gold span 1 of 1** `rust-book/src/ch14-03-cargo-workspaces.md`

```text
A _workspace_ is a set of packages that share the same _Cargo.lock_ and output
directory.
```

Context, span between ⟦ and ⟧:

```text
spaces

In Chapter 12, we built a package that included a binary crate and a library
crate. As your project develops, you might find that the library crate
continues to get bigger and you want to split your package further into
multiple library crates. Cargo offers a feature called _workspaces_ that can
help manage multiple related packages that are developed in tandem.

### Creating a Workspace

⟦A _workspace_ is a set of packages that share the same _Cargo.lock_ and output
directory.⟧ Let’s make a project using a workspace—we’ll use trivial code so
that we can concentrate on the structure of the workspace. There are multiple
ways to structure a workspace, so we'll just show one common way. We’ll have a
workspace containing a binary and two libraries. The binary, which will provide
the main functionality, will depend on the two libraries. One library will
provide an `add_one` f
```

## S037

**Question**

```text
Can I delete a crate version from crates.io after publishing it?
```

**Gold span 1 of 1** `rust-book/src/ch14-02-publishing-to-crates-io.md`

```text
The version can never be
overwritten, and the code cannot be deleted except in certain circumstances.
```

Context, span between ⟦ and ⟧:

```text
 that others can discover and use your crate
more easily.

### Publishing to Crates.io

Now that you’ve created an account, saved your API token, chosen a name for
your crate, and specified the required metadata, you’re ready to publish!
Publishing a crate uploads a specific version to
[crates.io](https://crates.io/)<!-- ignore --> for others to use.

Be careful, because a publish is _permanent_. ⟦The version can never be
overwritten, and the code cannot be deleted except in certain circumstances.⟧
One major goal of Crates.io is to act as a permanent archive of code so that
builds of all projects that depend on crates from
[crates.io](https://crates.io/)<!-- ignore --> will continue to work. Allowing
version deletions would make fulfilling that goal impossible. However, there is
no limit to the number of crate versions you can publish.

Run the `cargo publish` command again. It should succe
```

## S116

**Question**

```text
What does the documentation say about rather doing work figuring out in the context of Ensuring Reproducible Builds?
```

**Gold span 1 of 1** `rust-book/src/ch02-00-guessing-game-tutorial.md`

```text
rather than doing all the work of figuring out versions again.
```

Context, span between ⟦ and ⟧:

```text
ile the first
time you run `cargo build`, so we now have this in the _guessing_game_
directory.

When you build a project for the first time, Cargo figures out all the versions
of the dependencies that fit the criteria and then writes them to the
_Cargo.lock_ file. When you build your project in the future, Cargo will see
that the _Cargo.lock_ file exists and will use the versions specified there
⟦rather than doing all the work of figuring out versions again.⟧ This lets you
have a reproducible build automatically. In other words, your project will
remain at 0.10.1 until you explicitly upgrade, thanks to the _Cargo.lock_ file.
Because the _Cargo.lock_ file is important for reproducible builds, it’s often
checked into source control with the rest of the code in your project.

#### Updating a Crate to Get a New Version

When you _do_ want to update a crat
```

## S017

**Question**

```text
How is the syntax for accessing associated items through a specific trait implementation structured?
```

**Gold span 1 of 1** `rust-reference/src/items/implementations.md`

```text
The path to the associated items is `<` followed by a path to the implementing type followed by `as` followed by a path to the trait followed by `>` as a path component followed by the associated item's path component.
```

Context, span between ⟦ and ⟧:

````text
-trait]
The trait is known as the _implemented trait_. The implementing type implements the implemented trait.

r[items.impl.trait.def-requirement]
A trait implementation must define all non-default associated items declared by the implemented trait, may redefine default associated items defined by the implemented trait, and cannot define any other items.

r[items.impl.trait.associated-item-path]
⟦The path to the associated items is `<` followed by a path to the implementing type followed by `as` followed by a path to the trait followed by `>` as a path component followed by the associated item's path component.⟧

r[items.impl.trait.safety]
[Unsafe traits] require the trait implementation to begin with the `unsafe` keyword.

```rust
# #[derive(Copy, Clone)]
# struct Point {x: f64, y: f64};
# type Surface = i32;
# struct BoundingBox {x: f64, y: f64, width: f64, height: f64};
# trait Shape { fn draw(&self, s: Surface); fn bounding_box(&self) -> BoundingBox; }
# fn do_draw_circle(s: Surface, c: Circle) { }
s
````

## S133

**Question**

```text
What standard I/O error kind is returned when a JsonRpcMessageCodecError exceeds the maximum line length?
```

**Gold span 1 of 1** `rmcp/crates/rmcp/src/transport/async_rw.rs`

```text
JsonRpcMessageCodecError::MaxLineLengthExceeded => {
                std::io::Error::new(std::io::ErrorKind::InvalidData, value)
            }
```

Context, span between ⟦ and ⟧:

```text
non_exhaustive]
pub enum JsonRpcMessageCodecError {
    #[error("max line length exceeded")]
    MaxLineLengthExceeded,
    #[error("serde error {0}")]
    Serde(#[from] serde_json::Error),
    #[error("io error {0}")]
    Io(#[from] std::io::Error),
}

impl From<JsonRpcMessageCodecError> for std::io::Error {
    fn from(value: JsonRpcMessageCodecError) -> Self {
        match value {
            ⟦JsonRpcMessageCodecError::MaxLineLengthExceeded => {
                std::io::Error::new(std::io::ErrorKind::InvalidData, value)
            }⟧
            JsonRpcMessageCodecError::Serde(e) => e.into(),
            JsonRpcMessageCodecError::Io(e) => e,
        }
    }
}

impl<T: DeserializeOwned> Decoder for JsonRpcMessageCodec<T> {
    type Item = T;

    type Error = JsonRpcMessageCodecError;

    fn decode(
        &mut self,
        buf: &mut BytesMut,
    ) -> Result<Option<Self::Item>, JsonRpcMessageCodecError> {
        loop {
  
```

## S084

**Question**

```text
How can I check if Cargo is installed on my system?
```

**Gold span 1 of 1** `rust-book/src/ch01-03-hello-cargo.md`

```text
check whether Cargo is installed by entering the
following in your terminal:
```

Context, span between ⟦ and ⟧:

````text
endencies, and if you start a project
using Cargo, adding dependencies will be much easier to do.

Because the vast majority of Rust projects use Cargo, the rest of this book
assumes that you’re using Cargo too. Cargo comes installed with Rust if you
used the official installers discussed in the
[“Installation”][installation]<!-- ignore --> section. If you installed Rust
through some other means, ⟦check whether Cargo is installed by entering the
following in your terminal:⟧

```console
$ cargo --version
```

If you see a version number, you have it! If you see an error, such as `command
not found`, look at the documentation for your method of installation to
determine how to install Cargo separately.

### Creating a Project with Cargo

Let’s create a new project using Cargo and look at how it differs from our
original “Hello, world!” project. Navigate back to your _
````

## S102

**Question**

```text
What command does the output suggest running to test using the MCP Inspector?
```

**Gold span 1 of 1** `rmcp/examples/servers/src/completion_stdio.rs`

```text
npx @modelcontextprotocol/inspector cargo run -p mcp-server-examples --example servers_completion_stdio
```

Context, span between ⟦ and ⟧:

```text
    println!("2. Choose table name (users, orders, products)");
    println!("3. Only relevant fields appear based on your operation!");
    println!("   • SELECT/UPDATE: shows columns field");
    println!("   • INSERT: shows values field");
    println!("   • All operations: optional WHERE clause after step 2");
    println!();
    println!("To test with MCP Inspector:");
    println!(
        "⟦npx @modelcontextprotocol/inspector cargo run -p mcp-server-examples --example servers_completion_stdio⟧"
    );
    println!();

    let server = SqlQueryServer::new();
    let service = server.serve(stdio()).await.inspect_err(|e| {
        tracing::error!("Server error: {:?}", e);
    })?;

    service.waiting().await?;
    Ok(())
}

```

## S115

**Question**

```text
What does the documentation say about declare use derive macro helper in the context of The `proc_macro_derive` attribute?
```

**Gold span 1 of 1** `rust-reference/src/procedural-macros.md`

```text
They can also declare and use [derive macro helper attributes].
```

Context, span between ⟦ and ⟧:

````text
tions]
- [Trait definitions]

<!-- template:attributes -->
r[macro.proc.derive]
## The `proc_macro_derive` attribute

r[macro.proc.derive.intro]
Applying the *`proc_macro_derive` [attribute]* to a function defines a *derive macro* that can be invoked by the [`derive` attribute]. These macros are given the token stream of a [struct], [enum], or [union] definition and can emit new [items] after it. ⟦They can also declare and use [derive macro helper attributes].⟧

> [!EXAMPLE]
> This derive macro ignores its input and appends tokens that define a function.
>
> <!-- ignore: test doesn't support proc-macro -->
> ```rust,ignore
> # #![crate_type = "proc-macro"]
> extern crate proc_macro;
> use proc_macro::TokenStream;
>
> #[proc_macro_derive(AnswerFn)]
> pub fn derive_answer_fn(_item: TokenStream) -> TokenStream {
>     "fn answer() -> u32 { 42 }".parse().un
````

## S103

**Question**

```text
What method checks if the initialization process failed due to needing auth?
```

**Gold span 1 of 1** `rmcp/crates/rmcp/src/service/client.rs`

```text
pub fn is_authorization_required(&self) -> bool {
```

Context, span between ⟦ and ⟧:

```text
or>() {
                return Some(&insufficient_scope.www_authenticate_header);
            }
            source = current.source();
        }
        None
    }

    /// Returns whether client initialization failed because authorization is required.
    ///
    /// This covers both missing or expired local OAuth authorization and an HTTP
    /// authorization challenge from the MCP server.
    ⟦pub fn is_authorization_required(&self) -> bool {⟧
        match self {
            Self::TransportError { error, .. } => error.is_authorization_required(),
            Self::LegacyFallbackFailed { fallback, .. } => fallback.is_authorization_required(),
            _ => false,
        }
    }
}

/// Helper function to get the next message from the stream
async fn expect_next_message<T>(
    transport: &mut T,
    context: &str,
) -> Result<Server
```

## S142

**Question**

```text
What do all packages within a single workspace share?
```

**Gold span 1 of 1** `rust-book/src/ch14-03-cargo-workspaces.md`

```text
A _workspace_ is a set of packages that share the same _Cargo.lock_ and output
directory.
```

Context, span between ⟦ and ⟧:

```text
spaces

In Chapter 12, we built a package that included a binary crate and a library
crate. As your project develops, you might find that the library crate
continues to get bigger and you want to split your package further into
multiple library crates. Cargo offers a feature called _workspaces_ that can
help manage multiple related packages that are developed in tandem.

### Creating a Workspace

⟦A _workspace_ is a set of packages that share the same _Cargo.lock_ and output
directory.⟧ Let’s make a project using a workspace—we’ll use trivial code so
that we can concentrate on the structure of the workspace. There are multiple
ways to structure a workspace, so we'll just show one common way. We’ll have a
workspace containing a binary and two libraries. The binary, which will provide
the main functionality, will depend on the two libraries. One library will
provide an `add_one` f
```

## S141

**Question**

```text
What does the documentation say about dependencies ahead time run following in the context of Working Offline with This Book?
```

**Gold span 1 of 1** `rust-book/src/ch01-01-installation.md`

```text
dependencies ahead of time, you can run the following commands.
```

Context, span between ⟦ and ⟧:

````text
pport for Rust. You
can always find a fairly current list of many editors and IDEs on [the tools
page][tools] on the Rust website.

### Working Offline with This Book

In several examples, we will use Rust packages beyond the standard library. To
work through those examples, you will either need to have an internet connection
or to have downloaded those dependencies ahead of time. To download the
⟦dependencies ahead of time, you can run the following commands.⟧ (We’ll explain
what `cargo` is and what each of these commands does in detail later.)

<!-- When updating the version of `rand` used, also update the version of
`rand` used in these files so they all match:

* ch02-00-guessing-game-tutorial.md
* ch07-04-bringing-paths-into-scope-with-the-use-keyword.md
* ch14-03-cargo-workspaces.md
-->

```console
$ cargo new get-dependencies
$ cd get-dependencie
````

## S031

**Question**

```text
What error message is sent to the handler if a streamable HTTP response stream closes before its final response and was not cancelled?
```

**Gold span 1 of 1** `rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
streamable HTTP response stream closed before its final response
```

Context, span between ⟦ and ⟧:

```text
                       .is_some_and(|registration| registration.token().is_cancelled());
                        if pending_stream_response_ids.remove(&request_id) && !cancelled {
                            context
                                .send_to_handler(ServerJsonRpcMessage::error(
                                    ErrorData::transport_closed(
                                        "⟦streamable HTTP response stream closed before its final response⟧",
                                    ),
                                    Some(request_id),
                                ))
                                .await?;
                        }
                    }
                    if result.is_err() {
                        tracing::warn!(
                            "sse client event stream terminated with error: {:?}",
                
```

## S147

**Question**

```text
How can you override the default behavior of `cargo new` to force the initialization of a Git repository even if you are already inside an existing Git repository?
```

**Gold span 1 of 1** `rust-book/src/ch01-03-hello-cargo.md`

```text
you can override this behavior by using `cargo new --vcs=git`.
```

Context, span between ⟦ and ⟧:

```text
 in a
directory of the same name.

Go into the _hello_cargo_ directory and list the files. You’ll see that Cargo
has generated two files and one directory for us: a _Cargo.toml_ file and a
_src_ directory with a _main.rs_ file inside.

It has also initialized a new Git repository along with a _.gitignore_ file.
Git files won’t be generated if you run `cargo new` within an existing Git
repository; ⟦you can override this behavior by using `cargo new --vcs=git`.⟧

> Note: Git is a common version control system. You can change `cargo new` to
> use a different version control system or no version control system by using
> the `--vcs` flag. Run `cargo new --help` to see the available options.

Open _Cargo.toml_ in your text editor of choice. It should look similar to the
code in Listing 1-2.

<Listing number="1-2" file-name="Cargo.toml" caption="Contents of 
```

## S079

**Question**

```text
How are array and slice indexing expressions written in Rust, and what type must the indexing expression be?
```

**Gold span 1 of 2** `rust-reference/src/expressions/array-expr.md`

```text
IndexExpression -> Expression `[` Expression `]`
```

Context, span between ⟦ and ⟧:

````text
tly once, and then the result is copied the length operand's value times.

```rust
[1, 2, 3, 4];
["a", "b", "c", "d"];
[0; 128];              // array with 128 zeros
[0u8, 0u8, 0u8, 0u8,];
[[1, 0, 0], [0, 1, 0], [0, 0, 1]]; // 2D array
const EMPTY: Vec<i32> = Vec::new();
[EMPTY; 2];
```

r[expr.array.index]
## Array and slice indexing expressions

r[expr.array.index.syntax]
```grammar,expressions
⟦IndexExpression -> Expression `[` Expression `]`⟧
```

r[expr.array.index.array]
[Array] and [slice]-typed values can be indexed by writing a square-bracket-enclosed expression of type `usize` (the index) after them. When the array is mutable, the resulting [memory location] can be assigned to.

r[expr.array.index.trait]
For other types an index expression `a[b]` is equivalent to `*std::ops::Index::index(&a, b)`, or `*std::ops::IndexMut::index_m
````

**Gold span 2 of 2** `rust-reference/src/expressions/array-expr.md`

```text
[Array] and [slice]-typed values can be indexed by writing a square-bracket-enclosed expression of type `usize` (the index) after them.
```

Context, span between ⟦ and ⟧:

````text
st
[1, 2, 3, 4];
["a", "b", "c", "d"];
[0; 128];              // array with 128 zeros
[0u8, 0u8, 0u8, 0u8,];
[[1, 0, 0], [0, 1, 0], [0, 0, 1]]; // 2D array
const EMPTY: Vec<i32> = Vec::new();
[EMPTY; 2];
```

r[expr.array.index]
## Array and slice indexing expressions

r[expr.array.index.syntax]
```grammar,expressions
IndexExpression -> Expression `[` Expression `]`
```

r[expr.array.index.array]
⟦[Array] and [slice]-typed values can be indexed by writing a square-bracket-enclosed expression of type `usize` (the index) after them.⟧ When the array is mutable, the resulting [memory location] can be assigned to.

r[expr.array.index.trait]
For other types an index expression `a[b]` is equivalent to `*std::ops::Index::index(&a, b)`, or `*std::ops::IndexMut::index_mut(&mut a, b)` in a mutable place expression context, except that when the index expression undergoes [temporary lifetime extension], the indexed expression `a` also h
````

## S045

**Question**

```text
Which specific term was used to verify that the search function returns no results when a word is absent from the text?
```

**Gold span 1 of 1** `rust-book/src/ch12-04-testing-the-librarys-functionality.md`

```text
such as _monomorphization_
```

Context, span between ⟦ and ⟧:

````text
.

```console
{{#include ../listings/ch12-an-io-project/no-listing-02-using-search-in-run/output.txt}}
```

Cool! Now let’s try a word that will match multiple lines, like _body_:

```console
{{#include ../listings/ch12-an-io-project/output-only-03-multiple-matches/output.txt}}
```

And finally, let’s make sure that we don’t get any lines when we search for a
word that isn’t anywhere in the poem, ⟦such as _monomorphization_⟧:

```console
{{#include ../listings/ch12-an-io-project/output-only-04-no-matches/output.txt}}
```

Excellent! We’ve built our own mini version of a classic tool and learned a lot
about how to structure applications. We’ve also learned a bit about file input
and output, lifetimes, testing, and command line parsing.

To round out this project, we’ll briefly demonstrate how to work with
environment 
````

## S077

**Question**

```text
What does the documentation say about tell rust compiler mangle name in the context of Calling Rust Functions from Other Languages?
```

**Gold span 1 of 1** `rust-book/src/ch20-01-unsafe-rust.md`

```text
to tell the Rust compiler not to mangle the name of this function.
```

Context, span between ⟦ and ⟧:

```text
y to make sure that promise is kept!

#### Calling Rust Functions from Other Languages

We can also use `extern` to create an interface that allows other languages to
call Rust functions. Instead of creating a whole `extern` block, we add the
`extern` keyword and specify the ABI to use just before the `fn` keyword for
the relevant function. We also need to add an `#[unsafe(no_mangle)]` annotation
⟦to tell the Rust compiler not to mangle the name of this function.⟧ _Mangling_
is when a compiler changes the name we’ve given a function to a different name
that contains more information for other parts of the compilation process to
consume but is less human readable. Every programming language compiler mangles
names slightly differently, so for a Rust function to be nameable by other
languages, we must disable the Rust compiler’s name mangling. This is unsafe

```

## S073

**Question**

```text
How does the newtype pattern bypass the orphan rule when implementing an external trait on an external type like Vec<T>, and what defines a trait implementation syntactically?
```

**Gold span 1 of 2** `rust-book/src/ch20-02-advanced-traits.md`

```text
It’s possible to get around this
restriction using the newtype pattern, which involves creating a new type in a
tuple struct.
```

Context, span between ⟦ and ⟧:

```text
a>
<a id="using-the-newtype-pattern-to-implement-external-traits"></a>

### Implementing External Traits with the Newtype Pattern

In the [“Implementing a Trait on a Type”][implementing-a-trait-on-a-type]<!--
ignore --> section in Chapter 10, we mentioned the orphan rule that states
we’re only allowed to implement a trait on a type if either the trait or the
type, or both, are local to our crate. ⟦It’s possible to get around this
restriction using the newtype pattern, which involves creating a new type in a
tuple struct.⟧ (We covered tuple structs in the [“Creating Different Types with
Tuple Structs”][tuple-structs]<!-- ignore --> section in Chapter 5.) The tuple
struct will have one field and be a thin wrapper around the type for which we
want to implement a trait. Then, the wrapper type is local to our crate, and we
can implement the trait on the wrapper. _Newtype_ is a term that originates
from the Haskell prog
```

**Gold span 2 of 2** `rust-reference/src/items/implementations.md`

```text
A _trait implementation_ is defined like an inherent implementation except that the optional generic type declarations are followed by a [trait], followed by the keyword `for`, followed by a path to a nominal type.
```

Context, span between ⟦ and ⟧:

````text
e same module.
    color::Color::WHITE;

    // Impl blocks in different modules are still accessed through a path to the type.
    color::Color::red();

    // Re-exported paths to the implementing type also work.
    Color::red();

    // Does not work, because use in `values` is not pub.
    // values::Color::red();
}
```

r[items.impl.trait]
## Trait implementations

r[items.impl.trait.intro]
⟦A _trait implementation_ is defined like an inherent implementation except that the optional generic type declarations are followed by a [trait], followed by the keyword `for`, followed by a path to a nominal type.⟧

<!-- To understand this, you have to back-reference to the previous section. :( -->

r[items.impl.trait.implemented-trait]
The trait is known as the _implemented trait_. The implementing type implements the implemented trait.

r[items.impl.trait.def-requirement]
A trait implementation must define all non-default associated items declared by the implemented trait, may redefine default associated 
````

## S125

**Question**

```text
What does the documentation say about happen automatically specific locations highly in the context of Type coercions?
```

**Gold span 1 of 1** `rust-reference/src/type-coercions.md`

```text
They happen automatically at specific locations and are highly restricted in what types actually coerce.
```

Context, span between ⟦ and ⟧:

```text
r[coerce]
# Type coercions

r[coerce.intro]
**Type coercions** are implicit operations that change the type of a value. ⟦They happen automatically at specific locations and are highly restricted in what types actually coerce.⟧

r[coerce.as]
Any conversions allowed by coercion can also be explicitly performed by the [type cast operator], `as`.

Coercions are originally defined in [RFC 401] and expanded upon in [RFC 1558].

r[coerce.site]
## Coercion sites

r[coerce.site.intro]
A coercion can only occur at certain coercion sites in a program; these are typically places where the desired type is explicit or can be derived
```

## S126

**Question**

```text
What type alias is used for ServerConfig?
```

**Gold span 1 of 1** `rmcp/crates/rmcp/src/model.rs`

```text
pub type ServerConfig = InitializeResult;
```

Context, span between ⟦ and ⟧:

````text
 [`InitializeResult`] because the same value is sent as the `initialize`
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
⟦pub type ServerConfig = InitializeResult;⟧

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
/// use rmcp::model::{ClientCapabilities, ClientConfig, 
````

## S101

**Question**

```text
What function is used to create a customized educational journey based on individual choices?
```

**Gold span 1 of 1** `rmcp/examples/servers/src/prompt_stdio.rs`

```text
/// Learning path prompt that uses server state
```

Context, span between ⟦ and ⟧:

```text
ole::Assistant,
            "Let's debug this systematically. First, let me understand the error context better.",
        ));

        Ok(GetPromptResult::new(messages).with_description(format!(
            "Debugging {} error in {}",
            args.error_message.chars().take(50).collect::<String>(),
            args.stack.first().map(|s| s.as_str()).unwrap_or("unknown")
        )))
    }

    ⟦/// Learning path prompt that uses server state⟧
    #[prompt(
        name = "learning_path",
        description = "Generate a personalized learning path based on user preferences"
    )]
    async fn learning_path(&self) -> Result<Vec<PromptMessage>, McpError> {
        let prefs = self.user_preferences.read().await;

        Ok(vec![
            PromptMessage::new_text(
                Role::Assistant,
                format!(
             
```

## S067

**Question**

```text
Does yanking a crate version delete the code or secrets that were uploaded?
```

**Gold span 1 of 1** `rust-book/src/ch14-02-publishing-to-crates-io.md`

```text
A yank _does not_ delete any code. It cannot, for example, delete accidentally
uploaded secrets.
```

Context, span between ⟦ and ⟧:

````text
--version 2.1.0
cargo yank carol-test --version 2.1.0 --undo
-->

```console
$ cargo yank --vers 1.0.1
    Updating crates.io index
        Yank guessing_game@1.0.1
```

By adding `--undo` to the command, you can also undo a yank and allow projects
to start depending on a version again:

```console
$ cargo yank --vers 1.0.1 --undo
    Updating crates.io index
      Unyank guessing_game@1.0.1
```

⟦A yank _does not_ delete any code. It cannot, for example, delete accidentally
uploaded secrets.⟧ If that happens, you must reset those secrets immediately.

[spdx]: https://spdx.org/licenses/
[semver]: https://semver.org/

````

## S007

**Question**

```text
What does the documentation say about error use reserved_raw_lifetime token in the context of Lifetimes and loop labels?
```

**Gold span 1 of 1** `rust-reference/src/tokens.md`

```text
It is an error to use the [RESERVED_RAW_LIFETIME] token.
```

Context, span between ⟦ and ⟧:

````text
an be used in macros.

r[lex.token.life.raw.intro]
A raw lifetime is like a normal lifetime, but its identifier is prefixed by `r#`. (Note that the `r#` prefix is not included as part of the actual lifetime.)

r[lex.token.life.raw.allowed]
Unlike a normal lifetime, a raw lifetime may be any strict or reserved keyword except the ones listed above for `RAW_LIFETIME`.

r[lex.token.life.raw.reserved]
⟦It is an error to use the [RESERVED_RAW_LIFETIME] token.⟧

r[lex.token.life.raw.edition2021]
> [!EDITION-2021]
> Raw lifetimes are accepted in the 2021 edition or later. In earlier editions the token `'r#lt` is lexed as `'r # lt`.

r[lex.token.punct]
## Punctuation

r[lex.token.punct.intro]
Punctuation tokens are used as operators, separators, and other parts of the grammar.

r[lex.token.punct.syntax]
```grammar,lexer
PUNCTUATION ->
      `...`
    | `.
````

## S123

**Question**

```text
What is the default protocol version for the ProtocolVersion struct?
```

**Gold span 1 of 1** `rmcp/crates/rmcp/src/model.rs`

```text
fn default() -> Self {
        Self::LATEST
    }
```

Context, span between ⟦ and ⟧:

```text
ts the MCP protocol version used for communication.
///
/// This ensures compatibility between clients and servers by specifying
/// which version of the Model Context Protocol is being used.
#[derive(Debug, Clone, Eq, PartialEq, Hash, PartialOrd)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct ProtocolVersion(Cow<'static, str>);

impl Default for ProtocolVersion {
    ⟦fn default() -> Self {
        Self::LATEST
    }⟧
}

impl std::fmt::Display for ProtocolVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl ProtocolVersion {
    pub const V_2026_07_28: Self = Self(Cow::Borrowed("2026-07-28"));
    pub const V_2025_11_25: Self = Self(Cow::Borrowed("2025-11-25"));
    pub const V_2025_06_18: Self = Self(Cow::Borrowed("2025-06-18"));
    pub const 
```

## S093

**Question**

```text
Which specific items in Rust accept inner attributes?
```

**Gold span 1 of 1** `rust-reference/src/attributes.md`

```text
All [item declarations] accept outer attributes while [external blocks], [functions], [implementations], and [modules] accept inner attributes.
```

Context, span between ⟦ and ⟧:

```text
g attributes are unsafe:

* [`export_name`]
* [`link_section`]
* [`naked`]
* [`no_mangle`]

r[attributes.kind]
Attributes can be classified into the following kinds:

* [Built-in attributes]
* [Proc macro attributes][attribute macros]
* [Derive macro helper attributes]
* [Tool attributes](#tool-attributes)

r[attributes.allowed-position]
Attributes may be applied to many forms in the language:

* ⟦All [item declarations] accept outer attributes while [external blocks], [functions], [implementations], and [modules] accept inner attributes.⟧
* Most [statements] accept outer attributes (see [Expression Attributes] for limitations on expression statements).
* [Block expressions] accept outer and inner attributes, but only when they are the outer expression of an [expression statement] or the final expression of another block expression.
* [Enum] variants and [struct] and [union] fields accept outer attributes.
* [Match expression arms]
```

## S013

**Question**

```text
What does the documentation say about tasks same time improve performance in the context of Using Threads to Run Code Simultaneously?
```

**Gold span 1 of 1** `rust-book/src/ch16-01-threads.md`

```text
tasks at the same time can improve performance, but it also adds complexity.
```

Context, span between ⟦ and ⟧:

```text
ting system will manage multiple processes at once.
Within a program, you can also have independent parts that run simultaneously.
The features that run these independent parts are called _threads_. For
example, a web server could have multiple threads so that it can respond to
more than one request at the same time.

Splitting the computation in your program into multiple threads to run multiple
⟦tasks at the same time can improve performance, but it also adds complexity.⟧
Because threads can run simultaneously, there’s no inherent guarantee about the
order in which parts of your code on different threads will run. This can lead
to problems, such as:

- Race conditions, in which threads are accessing data or resources in an
  inconsistent order
- Deadlocks, in which two threads are waiting for each other, preventing both
  threads from continuing
- Bugs that only h
```

## S098

**Question**

```text
What method is used to send the notifications/resources/list_changed message?
```

**Gold span 1 of 1** `rmcp/crates/rmcp/src/service/server.rs`

```text
Send `notifications/resources/list_changed`.
```

Context, span between ⟦ and ⟧:

```text
/// # Errors
    ///
    /// See [`Self::send`].
    pub async fn notify_prompt_list_changed(&self) -> Result<(), SubscriptionSendError> {
        self.send(ServerNotification::PromptListChangedNotification(
            PromptListChangedNotification {
                method: Default::default(),
                extensions: Default::default(),
            },
        ))
        .await
    }

    /// ⟦Send `notifications/resources/list_changed`.⟧
    ///
    /// # Errors
    ///
    /// See [`Self::send`].
    pub async fn notify_resource_list_changed(&self) -> Result<(), SubscriptionSendError> {
        self.send(ServerNotification::ResourceListChangedNotification(
            ResourceListChangedNotification {
                method: Default::default(),
                extensions: Default::default(),
            },
        ))
        .aw
```

## S078

**Question**

```text
What does the documentation say about s _src_ directory contains _main in the context of Packages and Crates?
```

**Gold span 1 of 1** `rust-book/src/ch07-01-packages-and-crates.md`

```text
There’s also a _src_ directory that contains _main.
```

Context, span between ⟦ and ⟧:

````text
at happens when we create a package. First, we enter the
command `cargo new my-project`:

```console
$ cargo new my-project
     Created binary (application) `my-project` package
$ ls my-project
Cargo.toml
src
$ ls my-project/src
main.rs
```

After we run `cargo new my-project`, we use `ls` to see what Cargo creates. In
the _my-project_ directory, there’s a _Cargo.toml_ file, giving us a package.
⟦There’s also a _src_ directory that contains _main.⟧rs_. Open _Cargo.toml_ in
your text editor and note that there’s no mention of _src/main.rs_. Cargo
follows a convention that _src/main.rs_ is the crate root of a binary crate
with the same name as the package. Likewise, Cargo knows that if the package
directory contains _src/lib.rs_, the package contains a library crate with the
same name as the package, and _src/lib.rs_ is its crate root. Cargo 
````

## S048

**Question**

```text
Why is duplicating code to find the largest number in multiple lists considered a problem?
```

**Gold span 1 of 1** `rust-book/src/ch10-00-generics.md`

```text
Although this code works, duplicating code is tedious and error-prone.
```

Context, span between ⟦ and ⟧:

````text
mbers. To do so, we can choose to duplicate the code in Listing 10-1 and use
the same logic at two different places in the program, as shown in Listing 10-2.

<Listing number="10-2" file-name="src/main.rs" caption="Code to find the largest number in *two* lists of numbers">

```rust
{{#rustdoc_include ../listings/ch10-generic-types-traits-and-lifetimes/listing-10-02/src/main.rs}}
```

</Listing>

⟦Although this code works, duplicating code is tedious and error-prone.⟧ We also
have to remember to update the code in multiple places when we want to change
it.

To eliminate this duplication, we’ll create an abstraction by defining a
function that operates on any list of integers passed in as a parameter. This
solution makes our code clearer and lets us express the concept of finding the
largest number in a list abstractly.

In Listing 10-3, we extract the code tha
````

## S002

**Question**

```text
What is the required expansion outcome for expressions found inside meta items?
```

**Gold span 1 of 1** `rust-reference/src/attributes.md`

```text
Expressions in meta items must macro-expand to literal expressions, which must not include integer or float type suffixes.
```

Context, span between ⟦ and ⟧:

````text
tem" is the syntax used for the [Attr] rule by most [built-in attributes]. It has the following grammar:

r[attributes.meta.syntax]
```grammar,attributes
@root MetaItem ->
      SimplePath
    | SimplePath `=` Expression
    | SimplePath `(` MetaSeq? `)`

MetaSeq ->
    MetaItemInner ( `,` MetaItemInner )* `,`?

MetaItemInner ->
      MetaItem
    | Expression
```

r[attributes.meta.literal-expr]
⟦Expressions in meta items must macro-expand to literal expressions, which must not include integer or float type suffixes.⟧ Expressions which are not literal expressions will be syntactically accepted (and can be passed to proc-macros), but will be rejected after parsing.

r[attributes.meta.order]
Note that if the attribute appears within another macro, it will be expanded after that outer macro. For example, the following code will expand the `Serialize` proc-macro first, which must preserve the `include_str!` call i
````

## S127

**Question**

```text
What does the documentation say about office managers see everything restaurant in the context of Paths for Referring to an Item in the Module Tree?
```

**Gold span 1 of 1** `rust-book/src/ch07-03-paths-for-referring-to-an-item-in-the-module-tree.md`

```text
office managers can see and do everything in the restaurant they operate.
```

Context, span between ⟦ and ⟧:

```text
ide child modules, but
items in child modules can use the items in their ancestor modules. This is
because child modules wrap and hide their implementation details, but the child
modules can see the context in which they’re defined. To continue with our
metaphor, think of the privacy rules as being like the back office of a
restaurant: What goes on in there is private to restaurant customers, but
⟦office managers can see and do everything in the restaurant they operate.⟧

Rust chose to have the module system function this way so that hiding inner
implementation details is the default. That way, you know which parts of the
inner code you can change without breaking the outer code. However, Rust does
give you the option to expose inner parts of child modules’ code to outer
ancestor modules by using the `pub` keyword to make an item public.

### Exposing Paths with 
```

## S109

**Question**

```text
What error does ClientInitializeError represent when a conflict occurs with the initialized response id?
```

**Gold span 1 of 1** `rmcp/crates/rmcp/src/service/client.rs`

```text
#[error("conflict initialized response id: expected {0}, got {1}")]
    ConflictInitResponseId(RequestId, RequestId),
```

Context, span between ⟦ and ⟧:

```text
ent_with_ct` or `serve_client` with `Result<RunningService<RoleClient, S>, ClientError>`
#[derive(Error, Debug)]
#[non_exhaustive]
pub enum ClientInitializeError {
    #[error("expect initialized response, but received: {0:?}")]
    ExpectedInitResponse(Option<ServerJsonRpcMessage>),

    #[error("expect initialized result, but received: {0:?}")]
    ExpectedInitResult(Option<ServerResult>),

    ⟦#[error("conflict initialized response id: expected {0}, got {1}")]
    ConflictInitResponseId(RequestId, RequestId),⟧

    #[error(
        "uncorrelated error response: expected id {expected}, error response carried {received}"
    )]
    UncorrelatedErrorResponse {
        expected: RequestId,
        received: RequestId,
    },

    #[error("connection closed: {0}")]
    ConnectionClosed(String),

    #[error("Send message error {error}, when {context}")]
    TransportError {
        error: DynamicTransportEr
```

## S121

**Question**

```text
What is the canonical name for the base case of a cons list's recursion?
```

**Gold span 1 of 1** `rust-book/src/ch15-01-box.md`

```text
The canonical name to denote the base case of the recursion is
`Nil`.
```

Context, span between ⟦ and ⟧:

````text
mple, here’s a pseudocode representation of a cons list containing the
list `1, 2, 3` with each pair in parentheses:

```text
(1, (2, (3, Nil)))
```

Each item in a cons list contains two elements: the value of the current item
and of the next item. The last item in the list contains only a value called
`Nil` without a next item. A cons list is produced by recursively calling the
`cons` function. ⟦The canonical name to denote the base case of the recursion is
`Nil`.⟧ Note that this is not the same as the “null” or “nil” concept discussed
in Chapter 6, which is an invalid or absent value.

The cons list isn’t a commonly used data structure in Rust. Most of the time
when you have a list of items in Rust, `Vec<T>` is a better choice to use.
Other, more complex recursive data types _are_ useful in various situations,
but by starting with the cons list in this cha
````

## S058

**Question**

```text
What does the documentation say about types valid particular situation in the context of Using Trait Objects to Abstract over Shared Behavior?
```

**Gold span 1 of 1** `rust-book/src/ch18-02-trait-objects.md`

```text
types that are valid in a particular situation.
```

Context, span between ⟦ and ⟧:

```text
eadsheetCell` enum that had variants to hold integers, floats,
and text. This meant we could store different types of data in each cell and
still have a vector that represented a row of cells. This is a perfectly good
solution when our interchangeable items are a fixed set of types that we know
when our code is compiled.

However, sometimes we want our library user to be able to extend the set of
⟦types that are valid in a particular situation.⟧ To show how we might achieve
this, we’ll create an example graphical user interface (GUI) tool that iterates
through a list of items, calling a `draw` method on each one to draw it to the
screen—a common technique for GUI tools. We’ll create a library crate called
`gui` that contains the structure of a GUI library. This crate might include
some types for people to use, such as `Button` or `TextFi
```

## S129

**Question**

```text
What are the three conditions that must be present for a data race to occur?
```

**Gold span 1 of 3** `rust-book/src/ch04-02-references-and-borrowing.md`

```text
Two or more pointers access the same data at the same time.
```

Context, span between ⟦ and ⟧:

```text
utable references to the same data at the
same time allows for mutation but in a very controlled fashion. It’s something
that new Rustaceans struggle with because most languages let you mutate
whenever you’d like. The benefit of having this restriction is that Rust can
prevent data races at compile time. A _data race_ is similar to a race
condition and happens when these three behaviors occur:

- ⟦Two or more pointers access the same data at the same time.⟧
- At least one of the pointers is being used to write to the data.
- There’s no mechanism being used to synchronize access to the data.

Data races cause undefined behavior and can be difficult to diagnose and fix
when you’re trying to track them down at runtime; Rust prevents this problem by
refusing to compile code with data races!

As always, we can use curly brackets to create a new scope, al
```

**Gold span 2 of 3** `rust-book/src/ch04-02-references-and-borrowing.md`

```text
At least one of the pointers is being used to write to the data.
```

Context, span between ⟦ and ⟧:

```text
 mutation but in a very controlled fashion. It’s something
that new Rustaceans struggle with because most languages let you mutate
whenever you’d like. The benefit of having this restriction is that Rust can
prevent data races at compile time. A _data race_ is similar to a race
condition and happens when these three behaviors occur:

- Two or more pointers access the same data at the same time.
- ⟦At least one of the pointers is being used to write to the data.⟧
- There’s no mechanism being used to synchronize access to the data.

Data races cause undefined behavior and can be difficult to diagnose and fix
when you’re trying to track them down at runtime; Rust prevents this problem by
refusing to compile code with data races!

As always, we can use curly brackets to create a new scope, allowing for
multiple mutable references, just not _simultaneous_ one
```

**Gold span 3 of 3** `rust-book/src/ch04-02-references-and-borrowing.md`

```text
There’s no mechanism being used to synchronize access to the data.
```

Context, span between ⟦ and ⟧:

````text
 Rustaceans struggle with because most languages let you mutate
whenever you’d like. The benefit of having this restriction is that Rust can
prevent data races at compile time. A _data race_ is similar to a race
condition and happens when these three behaviors occur:

- Two or more pointers access the same data at the same time.
- At least one of the pointers is being used to write to the data.
- ⟦There’s no mechanism being used to synchronize access to the data.⟧

Data races cause undefined behavior and can be difficult to diagnose and fix
when you’re trying to track them down at runtime; Rust prevents this problem by
refusing to compile code with data races!

As always, we can use curly brackets to create a new scope, allowing for
multiple mutable references, just not _simultaneous_ ones:

```rust
{{#rustdoc_include ../listings/ch04-understanding-ownersh
````

## S096

**Question**

```text
What does the documentation say about attribute consists path followed optional in the context of Attributes?
```

**Gold span 1 of 1** `rust-reference/src/attributes.md`

```text
The attribute consists of a path to the attribute, followed by an optional delimited token tree whose interpretation is defined by the attribute.
```

Context, span between ⟦ and ⟧:

````text
utes_ apply to the form that follows the attribute.

> [!EXAMPLE]
> ```rust
> // A function marked as a unit test
> #[test]
> fn test_foo() {
>     /* ... */
> }
>
> // A conditionally-compiled module
> #[cfg(target_os = "linux")]
> mod bar {
>     /* ... */
> }
>
> // A lint attribute used to suppress a warning/error
> #[allow(non_camel_case_types)]
> type int8_t = i8;
> ```

r[attributes.input]
⟦The attribute consists of a path to the attribute, followed by an optional delimited token tree whose interpretation is defined by the attribute.⟧ Attributes other than macro attributes also allow the input to be an equals sign (`=`) followed by an expression. See the [meta item syntax](#meta-item-attribute-syntax) below for more details.

r[attributes.safety]
An attribute may be unsafe to apply. To avoid undefined behavior when using these attributes, certain obligations that cannot be checked by the compiler must be met. To assert these h
````

## S114

**Question**

```text
What error string or ServiceError is returned when a protocol mismatch or unexpected response occurs, such as when protected resource discovery encounters a mismatched resource or when a client receives an unexpected response during discovery?
```

**Gold span 1 of 2** `rmcp/crates/rmcp/src/transport/auth.rs`

```text
Protected resource metadata resource mismatch: reference 'https://mcp.example.com/mcp', permitted 'https://real.example.com/mcp'
```

Context, span between ⟦ and ⟧:

```text
Manager::new_with_oauth_http_client(
            "https://mcp.example.com/mcp",
            Arc::new(client.clone()),
        )
        .await
        .unwrap();

        let error = manager.resolve_metadata().await.unwrap_err();

        assert_eq!(
            error.to_string(),
            "Protected resource metadata at https://mcp.example.com/.well-known/oauth-protected-resource is unusable: ⟦Protected resource metadata resource mismatch: reference 'https://mcp.example.com/mcp', permitted 'https://real.example.com/mcp'⟧"
        );
        assert!(
            matches!(
                &error,
                AuthError::ProtectedResourceMetadataInvalid {
                    url,
                    reason
                } if url.as_str() == "https://mcp.example.com/.well-known/oauth-protected-resource"
                    && matches!(
                        reason.as_ref(),
                        ProtectedRes
```

**Gold span 2 of 2** `rmcp/crates/rmcp/src/service/client.rs`

```text
_ => Err(ServiceError::UnexpectedResponse),
```

Context, span between ⟦ and ⟧:

```text
$Resp, ServiceError> {
            let result = self
                .send_request_cancel_on_drop(ClientRequest::$Req($Req {
                    method: Default::default(),
                    params,
                    extensions: Default::default(),
                }))
                .await?;
            match result {
                ServerResult::$Resp(result) => Ok(result),
                ⟦_ => Err(ServiceError::UnexpectedResponse),⟧
            }
        }
    };
    ($(#[$meta:meta])* peer_req $method:ident $Req:ident($Param: ident)) => {
        $(#[$meta])*
        pub async fn $method(&self, params: $Param) -> Result<(), ServiceError> {
            let result = self
                .send_request_cancel_on_drop(ClientRequest::$Req($Req {
                    method: Default::default(),
                    params,
         
```

## S046

**Question**

```text
What happens when MCP error responses are received without an ID?
```

**Gold span 1 of 2** `rmcp/crates/rmcp/src/service.rs`

```text
// MCP error responses without an id (e.g. Parse error / Invalid Request)
```

Context, span between ⟦ and ⟧:

```text
der.responder.send(Ok(result));
                        if let Err(_error) = response_result {
                            tracing::warn!(%id, "Error sending response");
                        }
                    }
                }
                Event::PeerMessage(JsonRpcMessage::Error(JsonRpcError { error, id, .. })) => {
                    let Some(id) = id else {
                        ⟦// MCP error responses without an id (e.g. Parse error / Invalid Request)⟧
                        // can't be routed back to a pending request — log and drop.
                        tracing::debug!(?error, "received id-less peer error");
                        continue;
                    };
                    if let Some(responder) =
                        remove_pending_request(&mut local_responder_pool, &id)
                    {
                        let ser
```

**Gold span 2 of 2** `rmcp/crates/rmcp/src/service.rs`

```text
// can't be routed back to a pending request — log and drop.
```

Context, span between ⟦ and ⟧:

```text
                         tracing::warn!(%id, "Error sending response");
                        }
                    }
                }
                Event::PeerMessage(JsonRpcMessage::Error(JsonRpcError { error, id, .. })) => {
                    let Some(id) = id else {
                        // MCP error responses without an id (e.g. Parse error / Invalid Request)
                        ⟦// can't be routed back to a pending request — log and drop.⟧
                        tracing::debug!(?error, "received id-less peer error");
                        continue;
                    };
                    if let Some(responder) =
                        remove_pending_request(&mut local_responder_pool, &id)
                    {
                        let service_error = if error.is_transport_closed() {
                            ServiceErro
```

## S066

**Question**

```text
How can I run multiple tests at once using cargo test?
```

**Gold span 1 of 1** `rust-book/src/ch11-02-running-tests.md`

```text
We can specify part of a test name, and any test whose name matches that value
will be run.
```

Context, span between ⟦ and ⟧:

````text

```

Only the test with the name `one_hundred` ran; the other two tests didn’t match
that name. The test output lets us know we had more tests that didn’t run by
displaying `2 filtered out` at the end.

We can’t specify the names of multiple tests in this way; only the first value
given to `cargo test` will be used. But there is a way to run multiple tests.

#### Filtering to Run Multiple Tests

⟦We can specify part of a test name, and any test whose name matches that value
will be run.⟧ For example, because two of our tests’ names contain `add`, we can
run those two by running `cargo test add`:

```console
{{#include ../listings/ch11-writing-automated-tests/output-only-03-multiple-tests/output.txt}}
```

This command ran all tests with `add` in the name and filtered out the test
named `one_hundred`. Also note that the module in which a test appears becomes
part of the test’s nam
````

## S088

**Question**

```text
What does the documentation say about function_ lisp constructs new pair in the context of Understanding the Cons List?
```

**Gold span 1 of 1** `rust-book/src/ch15-01-box.md`

```text
function_) in Lisp that constructs a new pair from its two arguments.
```

Context, span between ⟦ and ⟧:

````text
nvolving recursive types.

<!-- Old headings. Do not remove or links may break. -->

<a id="more-information-about-the-cons-list"></a>

#### Understanding the Cons List

A _cons list_ is a data structure that comes from the Lisp programming language
and its dialects, is made up of nested pairs, and is the Lisp version of a
linked list. Its name comes from the `cons` function (short for _construct
⟦function_) in Lisp that constructs a new pair from its two arguments.⟧ By
calling `cons` on a pair consisting of a value and another pair, we can
construct cons lists made up of recursive pairs.

For example, here’s a pseudocode representation of a cons list containing the
list `1, 2, 3` with each pair in parentheses:

```text
(1, (2, (3, Nil)))
```

Each item in a cons list contains two elements: the value of the current item
and of the next item. The last item in 
````

## S149

**Question**

```text
What are the two categories of statements that introduce new identifiers into a block?
```

**Gold span 1 of 1** `rust-reference/src/statements.md`

```text
The two kinds of declaration statements are item declarations and `let` statements.
```

Context, span between ⟦ and ⟧:

```text
expression] or [function].

r[statement.kind]
Rust has two kinds of statement: [declaration statements](#declaration-statements) and [expression statements](#expression-statements).

r[statement.decl]
## Declaration statements

A *declaration statement* is one that introduces one or more *names* into the enclosing statement block. The declared names may denote new variables or new [items][item].

⟦The two kinds of declaration statements are item declarations and `let` statements.⟧

r[statement.item]
### Item declarations

r[statement.item.intro]
An *item declaration statement* has a syntactic form identical to an [item declaration][item] within a [module].

r[statement.item.scope]
Declaring an item within a statement block restricts its [scope] to the block containing the statement. The item is not given a [canonical path] nor are any sub-items it may declare.

r[statement
```

## S087

**Question**

```text
What does the documentation say about data hello grayed out because in the context of Scope and Assignment?
```

**Gold span 1 of 1** `rust-book/src/ch04-01-what-is-ownership.md`

```text
data (hello) grayed out because it cannot be accessed anymore.
```

Context, span between ⟦ and ⟧:

```text
 with the value
`"hello"`. Then, we immediately create a new `String` with the value `"ahoy"`
and assign it to `s`. At this point, nothing is referring to the original value
on the heap at all. Figure 4-5 illustrates the stack and heap data now:

<img alt="One table representing the string value on the stack, pointing to
the second piece of string data (ahoy) on the heap, with the original string
⟦data (hello) grayed out because it cannot be accessed anymore.⟧"
src="img/trpl04-05.svg" class="center" style="width: 50%;" />

<span class="caption">Figure 4-5: The representation in memory after the initial
value has been replaced in its entirety</span>

The original string thus immediately goes out of scope. Rust will run the `drop`
function on it and its memory will be freed right away. When we print the value
at the end, it will be `"ahoy, world!"`.

<!-
```

## S047

**Question**

```text
Why do we not need to annotate types when using associated types in a trait implementation?
```

**Gold span 1 of 1** `rust-book/src/ch20-02-advanced-traits.md`

```text
With associated types, we don’t need to annotate types, because we can’t
implement a trait on a type multiple times.
```

Context, span between ⟦ and ⟧:

```text
er type, we could have multiple
implementations of `Iterator` for `Counter`. In other words, when a trait has a
generic parameter, it can be implemented for a type multiple times, changing
the concrete types of the generic type parameters each time. When we use the
`next` method on `Counter`, we would have to provide type annotations to
indicate which implementation of `Iterator` we want to use.

⟦With associated types, we don’t need to annotate types, because we can’t
implement a trait on a type multiple times.⟧ In Listing 20-13 with the
definition that uses associated types, we can choose what the type of `Item`
will be only once because there can be only one `impl Iterator for Counter`. We
don’t have to specify that we want an iterator of `u32` values everywhere we
call `next` on `Counter`.

Associated types also become part of the trait’s contract: Implementors of the
trait must provide a type to stan
```

## S136

**Question**

```text
What is the primary benefit of using the check command over the build command during development?
```

**Gold span 1 of 1** `rust-book/src/ch01-03-hello-cargo.md`

```text
Often, `cargo check` is much faster than
`cargo build` because it skips the step of producing an executable.
```

Context, span between ⟦ and ⟧:

````text
unning `target/debug/hello_cargo`
Hello, world!
```

Cargo also provides a command called `cargo check`. This command quickly checks
your code to make sure it compiles but doesn’t produce an executable:

```console
$ cargo check
   Checking hello_cargo v0.1.0 (file:///projects/hello_cargo)
    Finished dev [unoptimized + debuginfo] target(s) in 0.32 secs
```

Why would you not want an executable? ⟦Often, `cargo check` is much faster than
`cargo build` because it skips the step of producing an executable.⟧ If you’re
continually checking your work while writing the code, using `cargo check` will
speed up the process of letting you know if your project is still compiling! As
such, many Rustaceans run `cargo check` periodically as they write their
program to make sure it compiles. Then, they run `cargo build` when they’re
ready to use the executable.

Let’s recap what we’ve learned so far about Cargo:
````

## S118

**Question**

```text
What does the documentation say about eventually cycling back first activity in the context of Parallelism and Concurrency?
```

**Gold span 1 of 1** `rust-book/src/ch17-00-async-await.md`

```text
eventually cycling back to that first activity again.
```

Context, span between ⟦ and ⟧:

```text
e to work in parallel, and you’re also no longer able
to work concurrently on your own tasks.

The same basic dynamics come into play with software and hardware. On a machine
with a single CPU core, the CPU can perform only one operation at a time, but
it can still work concurrently. Using tools such as threads, processes, and
async, the computer can pause one activity and switch to others before
⟦eventually cycling back to that first activity again.⟧ On a machine with
multiple CPU cores, it can also do work in parallel. One core can be performing
one task while another core performs a completely unrelated one, and those
operations actually happen at the same time.

Running async code in Rust usually happens concurrently. Depending on the
hardware, the operating system, and the async runtime we are using (more on
async runtimes shortly), that 
```

## S143

**Question**

```text
What does the documentation say about concurrency mistake has caused compile in the context of Transferring Ownership Through Channels?
```

**Gold span 1 of 1** `rust-book/src/ch16-02-message-passing.md`

```text
Our concurrency mistake has caused a compile-time error.
```

Context, span between ⟦ and ⟧:

````text
n sent to another
thread, that thread could modify or drop it before we try to use the value
again. Potentially, the other thread’s modifications could cause errors or
unexpected results due to inconsistent or nonexistent data. However, Rust gives
us an error if we try to compile the code in Listing 16-9:

```console
{{#include ../listings/ch16-fearless-concurrency/listing-16-09/output.txt}}
```

⟦Our concurrency mistake has caused a compile-time error.⟧ The `send` function
takes ownership of its parameter, and when the value is moved the receiver
takes ownership of it. This stops us from accidentally using the value again
after sending it; the ownership system checks that everything is okay.

<!-- Old headings. Do not remove or links may break. -->

<a id="sending-multiple-values-and-seeing-the-receiver-waiting"></a>

### Sending Multiple Values
````

## S111

**Question**

```text
What is the specific integer value assigned to the error code representing an unsupported protocol version?
```

**Gold span 1 of 1** `rmcp/crates/rmcp/src/model.rs`

```text
pub const UNSUPPORTED_PROTOCOL_VERSION: Self = Self(-32022);
```

Context, span between ⟦ and ⟧:

```text
ng across all MCP implementations.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(transparent)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[expect(clippy::exhaustive_structs, reason = "intentionally exhaustive")]
pub struct ErrorCode(pub i32);

impl ErrorCode {
    /// The request used a protocol version the server does not support.
    ⟦pub const UNSUPPORTED_PROTOCOL_VERSION: Self = Self(-32022);⟧
    /// Processing the request requires a client capability that was not declared.
    pub const MISSING_REQUIRED_CLIENT_CAPABILITY: Self = Self(-32021);
    pub const HEADER_MISMATCH: Self = Self(-32020);
    pub const RESOURCE_NOT_FOUND: Self = Self(-32002);
    pub const INVALID_REQUEST: Self = Self(-32600);
    pub const METHOD_NOT_FOUND: Self = Self(-32601);
    pub const INVALID_PARAMS: Sel
```

## S113

**Question**

```text
How can a field expression be utilized within a function call to avoid parsing errors?
```

**Gold span 1 of 1** `rust-reference/src/expressions/field-expr.md`

```text
Wrap the field expression in a [parenthesized expression] to use it in a call expression.
```

Context, span between ⟦ and ⟧:

````text
field.form]
The syntax for a field expression is an expression, called the *container operand*, then a `.`, and finally an [identifier].

r[expr.field.not-method-call]
Field expressions cannot be followed by a parenthetical comma-separated list of expressions, as that is instead parsed as a [method call expression]. That is, they cannot be the function operand of a [call expression].

> [!NOTE]
> ⟦Wrap the field expression in a [parenthesized expression] to use it in a call expression.⟧
>
> ```rust
> # struct HoldsCallable<F: Fn()> { callable: F }
> let holds_callable = HoldsCallable { callable: || () };
>
> // Invalid: Parsed as calling the method "callable"
> // holds_callable.callable();
>
> // Valid
> (holds_callable.callable)();
> ```

Examples:

<!-- ignore: needs lots of support code -->
```rust,ignore
mystruct.myfield;
foo().x;
(Struct {a: 10, b: 20}).a;
(mystruct.functi
````

## S024

**Question**

```text
What does the documentation say about certain forms expressions called constant in the context of Constant expressions?
```

**Gold span 1 of 1** `rust-reference/src/const_eval.md`

```text
Certain forms of expressions, called constant expressions, can be evaluated at compile time.
```

Context, span between ⟦ and ⟧:

```text
r[const-eval]
# Constant evaluation

r[const-eval.intro]
Constant evaluation is the process of computing the result of [expressions] during compilation. Only a subset of all expressions can be evaluated at compile-time.

r[const-eval.const-expr]
## Constant expressions

r[const-eval.const-expr.intro]
⟦Certain forms of expressions, called constant expressions, can be evaluated at compile time.⟧

r[const-eval.const-expr.const-context]
Expressions in a [const context] must be constant expressions.

r[const-eval.const-expr.evaluation]
Expressions in const contexts are always evaluated at compile time.

r[const-eval.const-expr.runtime-context]
Outside of const contexts, constant expressions *may* be, but are not guaranteed to be, evaluated at compile time.

r[const-eval.const-expr.error]
Be
```

## S081

**Question**

```text
What is the specific integer value assigned to the ErrorCode representing an unsupported protocol version?
```

**Gold span 1 of 1** `rmcp/crates/rmcp/src/model.rs`

```text
pub const UNSUPPORTED_PROTOCOL_VERSION: Self = Self(-32022);
```

Context, span between ⟦ and ⟧:

```text
ng across all MCP implementations.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(transparent)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[expect(clippy::exhaustive_structs, reason = "intentionally exhaustive")]
pub struct ErrorCode(pub i32);

impl ErrorCode {
    /// The request used a protocol version the server does not support.
    ⟦pub const UNSUPPORTED_PROTOCOL_VERSION: Self = Self(-32022);⟧
    /// Processing the request requires a client capability that was not declared.
    pub const MISSING_REQUIRED_CLIENT_CAPABILITY: Self = Self(-32021);
    pub const HEADER_MISMATCH: Self = Self(-32020);
    pub const RESOURCE_NOT_FOUND: Self = Self(-32002);
    pub const INVALID_REQUEST: Self = Self(-32600);
    pub const METHOD_NOT_FOUND: Self = Self(-32601);
    pub const INVALID_PARAMS: Sel
```

## S049

**Question**

```text
What happens to other tasks if an asynchronous block performs extensive processing without yielding?
```

**Gold span 1 of 1** `rust-book/src/ch17-03-more-futures.md`

```text
that future will block any other futures from making progress.
```

Context, span between ⟦ and ⟧:

```text
gnore -->
section that at each await point, Rust gives a runtime a chance to pause the
task and switch to another one if the future being awaited isn’t ready. The
inverse is also true: Rust _only_ pauses async blocks and hands control back to
a runtime at an await point. Everything between await points is synchronous.

That means if you do a bunch of work in an async block without an await point,
⟦that future will block any other futures from making progress.⟧ You may sometimes
hear this referred to as one future _starving_ other futures. In some cases,
that may not be a big deal. However, if you are doing some kind of expensive
setup or long-running work, or if you have a future that will keep doing some
particular task indefinitely, you’ll need to think about when and where to hand
control back to the runtime.

Let’s simulate a long-running operation
```

## S117

**Question**

```text
What should the `timeout` function return if the future completes successfully versus if the timeout elapses?
```

**Gold span 1 of 1** `rust-book/src/ch17-03-more-futures.md`

```text
If the future completes successfully, the
  `Result` will be `Ok` with the value produced by the future. If the timeout
  elapses first, the `Result` will be `Err` with the duration that the timeout
  waited for.
```

Context, span between ⟦ and ⟧:

````text
this! To begin, let’s think about the API for `timeout`:

- It needs to be an async function itself so we can await it.
- Its first parameter should be a future to run. We can make it generic to allow
  it to work with any future.
- Its second parameter will be the maximum time to wait. If we use a `Duration`,
  that will make it easy to pass along to `trpl::sleep`.
- It should return a `Result`. ⟦If the future completes successfully, the
  `Result` will be `Ok` with the value produced by the future. If the timeout
  elapses first, the `Result` will be `Err` with the duration that the timeout
  waited for.⟧

Listing 17-19 shows this declaration.

<!-- This is not tested because it intentionally does not compile. -->

<Listing number="17-19" caption="Defining the signature of `timeout`" file-name="src/main.rs">

```rust,ignore,does_not_compile
{{#rustdoc_include ../listings/ch17-async-await/listing-17-19/src/main.rs:declaration}}
```

</Listing>

That satisfies our goals for the types. Now let’s thin
````

## S005

**Question**

```text
What is the name of the prompt designed to create a custom study curriculum from user settings?
```

**Gold span 1 of 1** `rmcp/examples/servers/src/prompt_stdio.rs`

```text
Learning path prompt that uses server state
```

Context, span between ⟦ and ⟧:

```text
:Assistant,
            "Let's debug this systematically. First, let me understand the error context better.",
        ));

        Ok(GetPromptResult::new(messages).with_description(format!(
            "Debugging {} error in {}",
            args.error_message.chars().take(50).collect::<String>(),
            args.stack.first().map(|s| s.as_str()).unwrap_or("unknown")
        )))
    }

    /// ⟦Learning path prompt that uses server state⟧
    #[prompt(
        name = "learning_path",
        description = "Generate a personalized learning path based on user preferences"
    )]
    async fn learning_path(&self) -> Result<Vec<PromptMessage>, McpError> {
        let prefs = self.user_preferences.read().await;

        Ok(vec![
            PromptMessage::new_text(
                Role::Assistant,
                format!(
             
```

## S027

**Question**

```text
What happens to the value of a matched variable if the condition following the pattern evaluates to false?
```

**Gold span 1 of 1** `rust-reference/src/expressions/match-expr.md`

```text
Only when the guard evaluates successfully is the value moved, or copied, from the scrutinee into the variable.
```

Context, span between ⟦ and ⟧:

````text
(i.get(), 2);
> ```

r[expr.match.guard.bound-variables]
A pattern guard may refer to the variables bound within the pattern they follow.

r[expr.match.guard.shared-ref]
Before evaluating the guard, a shared reference is taken to the part of the scrutinee the variable matches on. While evaluating the guard, this shared reference is then used when accessing the variable.

r[expr.match.guard.value]
⟦Only when the guard evaluates successfully is the value moved, or copied, from the scrutinee into the variable.⟧ This allows shared borrows to be used inside guards without moving out of the scrutinee in case guard fails to match.

r[expr.match.guard.no-mutation]
Moreover, by holding a shared reference while evaluating the guard, mutation inside guards is also prevented.

r[expr.match.guard.let]
Guards can use `let` patterns to conditionally match a scrutinee and to bind new variables into scope when the pa
````

## S009

**Question**

```text
What is NumberOrString used for?
```

**Gold span 1 of 1** `rmcp/crates/rmcp/src/model.rs`

```text
A flexible identifier type that can be either a number or a string.
```

Context, span between ⟦ and ⟧:

```text
k(ProtocolVersion::V_2024_11_05),
            "2025-03-26" => return Ok(ProtocolVersion::V_2025_03_26),
            "2025-06-18" => return Ok(ProtocolVersion::V_2025_06_18),
            "2025-11-25" => return Ok(ProtocolVersion::V_2025_11_25),
            "2026-07-28" => return Ok(ProtocolVersion::V_2026_07_28),
            _ => {}
        }
        Ok(ProtocolVersion(Cow::Owned(s)))
    }
}

/// ⟦A flexible identifier type that can be either a number or a string.⟧
///
/// This is commonly used for request IDs and other identifiers in JSON-RPC
/// where the specification allows both numeric and string values.
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
#[expect(clippy::exhaustive_enums, reason = "intentionally exhaustive")]
pub enum NumberOrString {
    /// A numeric identifier
    Number(i64),
    /// A string identifier
    String(Arc<str>),
}

impl Numb
```

## S034

**Question**

```text
What is the maximum JSON response body size limit configured for streamable HTTP client requests, and how is it related to authenticating and decoding request state bodies?
```

**Gold span 1 of 2** `rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
Maximum complete JSON response body (default: 16 MiB).
```

Context, span between ⟦ and ⟧:

```text
st
    pub custom_headers: HashMap<HeaderName, HeaderValue>,
    /// Maximum raw size of one SSE event accepted from the server.
    ///
    /// The built-in reqwest and Unix socket clients enforce this value. Custom
    /// [`StreamableHttpClient`] implementations must override the corresponding
    /// `*_with_max_sse_event_size` methods to enforce it.
    pub max_sse_event_size: usize,
    /// ⟦Maximum complete JSON response body (default: 16 MiB).⟧
    ///
    /// Built-in clients enforce this before decoding, including initialization,
    /// discovery, control requests and session recovery. Custom clients must
    /// override [`StreamableHttpClient::post_message_with_response_limits`].
    /// Zero accepts only an empty body; increase this for larger tool results.
    pub max_json_response_size: usize,
    /// Maximum HTTP error diagnost
```

**Gold span 2 of 2** `rmcp/crates/rmcp/src/model/request_state.rs`

```text
// The body is now authenticated, so its framing can be trusted.
```

Context, span between ⟦ and ⟧:

```text
      // Authentication must not short-circuit based on tag bytes.
        Self::mac_v2(key, kid.as_bytes(), associated_data, &body)
            .verify_slice(&tag)
            .map_err(|_| RequestStateError::IntegrityCheckFailed)?;

        Self::open_authenticated_body(body, now_ms)
    }

    fn open_authenticated_body(body: Vec<u8>, now_ms: i64) -> Result<Vec<u8>, RequestStateError> {
        ⟦// The body is now authenticated, so its framing can be trusted.⟧
        if body.len() < EXPIRY_LEN {
            return Err(RequestStateError::MalformedFormat);
        }
        let expiry = i64::from_be_bytes(body[..EXPIRY_LEN].try_into().expect("checked length"));
        if expiry != 0 && now_ms > expiry {
            return Err(RequestStateError::Expired);
        }

        Ok(body[EXPIRY_LEN..].to_vec())
    }

    fn mac_v1(key: &[u8], associated_data
```

## S016

**Question**

```text
How does a machine with a single CPU core handle concurrency?
```

**Gold span 1 of 1** `rust-book/src/ch17-00-async-await.md`

```text
On a machine
with a single CPU core, the CPU can perform only one operation at a time, but
it can still work concurrently.
```

Context, span between ⟦ and ⟧:

```text
rrency can intersect with each other, too. If you learn
that a colleague is stuck until you finish one of your tasks, you’ll probably
focus all your efforts on that task to “unblock” your colleague. You and your
coworker are no longer able to work in parallel, and you’re also no longer able
to work concurrently on your own tasks.

The same basic dynamics come into play with software and hardware. ⟦On a machine
with a single CPU core, the CPU can perform only one operation at a time, but
it can still work concurrently.⟧ Using tools such as threads, processes, and
async, the computer can pause one activity and switch to others before
eventually cycling back to that first activity again. On a machine with
multiple CPU cores, it can also do work in parallel. One core can be performing
one task while another core performs a completely unrelated one, and those
operations actually happen at the same time.

Running asy
```

## S074

**Question**

```text
What does the documentation say about doesn t return value need in the context of Returning Errors from `run`?
```

**Gold span 1 of 1** `rust-book/src/ch12-03-improving-error-handling-and-modularity.md`

```text
only; it doesn’t return a value we need.
```

Context, span between ⟦ and ⟧:

````text
r the caller to handle.

Third, the `run` function now returns an `Ok` value in the success case.
We’ve declared the `run` function’s success type as `()` in the signature,
which means we need to wrap the unit type value in the `Ok` value. This
`Ok(())` syntax might look a bit strange at first. But using `()` like this is
the idiomatic way to indicate that we’re calling `run` for its side effects
⟦only; it doesn’t return a value we need.⟧

When you run this code, it will compile but will display a warning:

```console
{{#include ../listings/ch12-an-io-project/listing-12-12/output.txt}}
```

Rust tells us that our code ignored the `Result` value and the `Result` value
might indicate that an error occurred. But we’re not checking to see whether or
not there was an error, and the compiler reminds us that we probably meant to
have som
````

## S144

**Question**

```text
What method can be used to create a new `ReadResourceRequestParams` with a specified URI?
```

**Gold span 1 of 1** `rmcp/crates/rmcp/src/model.rs`

```text
/// Create a new ReadResourceRequestParams with the given URI.
```

Context, span between ⟦ and ⟧:

```text
 server-initiated input requests from a previous
    /// [`InputRequiredResult`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_responses: Option<InputResponses>,
    /// Opaque request state echoed back from a previous [`InputRequiredResult`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_state: Option<String>,
}

impl ReadResourceRequestParams {
    ⟦/// Create a new ReadResourceRequestParams with the given URI.⟧
    pub fn new(uri: impl Into<String>) -> Self {
        Self {
            meta: None,
            uri: uri.into(),
            input_responses: None,
            request_state: None,
        }
    }

    /// Set the metadata for this request.
    pub fn with_meta(mut self, meta: RequestMetaObject) -> Self {
        self.meta = Some(meta);
        self
    }

    /// Sets the input responses for
```

## S008

**Question**

```text
What does the `NeverRetry` retry policy return when the `retry` method is called?
```

**Gold span 1 of 1** `rmcp/crates/rmcp/src/transport/common/client_side_sse.rs`

```text
fn retry(&self, _current_times: usize) -> Option<Duration> {
        None
    }
```

Context, span between ⟦ and ⟧:

```text
ease).
        let multiplier = 2u32.saturating_pow(current_times as u32);
        let delay = self.base_duration.saturating_mul(multiplier);
        Some(match self.max_delay {
            Some(max_delay) => delay.min(max_delay),
            None => delay,
        })
    }
}

#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub struct NeverRetry;

impl SseRetryPolicy for NeverRetry {
    ⟦fn retry(&self, _current_times: usize) -> Option<Duration> {
        None
    }⟧
}

#[derive(Debug, Default)]
pub struct NeverReconnect<E> {
    error: Option<E>,
}

impl<E: std::error::Error + Send> SseStreamReconnect for NeverReconnect<E> {
    type Error = E;
    type Future = futures::future::Ready<Result<BoxedSseResponse, Self::Error>>;
    fn retry_connection(&mut self, _last_event_id: Option<&str>) -> Self::Future {
        futures::future::ready(Err(self.error.take().
```

## S055

**Question**

```text
What happens in the completion example when a special case matches the first two letters, and how does the authorization session handle client registration and scope selection during its creation?
```

**Gold span 1 of 2** `rmcp/examples/servers/src/completion_stdio.rs`

```text
// Special case: if query is 2 chars and we only got 1 char, try matching first 2 letters
```

Context, span between ⟦ and ⟧:

```text
percase())
                .map(|c| c.to_lowercase().next().unwrap_or('\0'))
                .collect();

            // If no uppercase letters found, just use first letter
            if first_chars.is_empty()
                && let Some(first) = candidate.chars().next()
            {
                first_chars.push(first.to_lowercase().next().unwrap_or('\0'));
            }
        }

        ⟦// Special case: if query is 2 chars and we only got 1 char, try matching first 2 letters⟧
        if query_chars.len() == 2
            && first_chars.len() == 1
            && let Some(first) = candidate.chars().next()
            && let Some(second) = candidate.chars().nth(1)
        {
            first_chars = vec![
                first.to_lowercase().next().unwrap_or('\0'),
                second.to_lowercase().next().unwrap_or('\0'),
            ];
        }

        if query_ch
```

**Gold span 2 of 2** `rmcp/crates/rmcp/src/transport/auth.rs`

```text
/// Create a new authorization session, selecting a client registration
```

Context, span between ⟦ and ⟧:

```text
string())
        })?;

        Ok(Self {
            code,
            csrf_token,
            issuer,
        })
    }
}

/// oauth2 authorization session, for guiding user to complete the authorization process
#[non_exhaustive]
pub struct AuthorizationSession {
    pub auth_manager: AuthorizationManager,
    pub auth_url: String,
    pub redirect_uri: String,
}

impl AuthorizationSession {
    ⟦/// Create a new authorization session, selecting a client registration⟧
    /// mechanism per the [MCP authorization specification](https://modelcontextprotocol.io/specification/2026-07-28/basic/authorization/client-registration)
    /// priority order:
    ///
    /// 1. Pre-registered client information
    ///    ([`AuthorizationRequest::with_preregistered_client`]), when available
    /// 2. Client ID Metadata Documents
    ///    ([`AuthorizationRequest::with_cl
```

## S082

**Question**

```text
What does the documentation say about shown elsewhere chapter several types in the context of Precedence with other undelimited patterns?
```

**Gold span 1 of 1** `rust-reference/src/patterns.md`

```text
As shown elsewhere in this chapter, there are several types of patterns that are syntactically undelimited, including identifier patterns, reference patterns, and or-patterns.
```

Context, span between ⟦ and ⟧:

```text

1. The dynamic semantics of pattern matching a scrutinee expression `e_s` against a pattern `c(p | q, ..rest)` at depth `d` where `c` is some constructor, `p` and `q` are arbitrary patterns, and `rest` is optionally any remaining potential factors in `c`, is defined as being the same as that of `c(p, ..rest) | c(q, ..rest)`.

r[patterns.precedence]
### Precedence with other undelimited patterns

⟦As shown elsewhere in this chapter, there are several types of patterns that are syntactically undelimited, including identifier patterns, reference patterns, and or-patterns.⟧ Or-patterns always have the lowest-precedence. This allows us to reserve syntactic space for a possible future type ascription feature and also to reduce ambiguity. For example, `x @ A(..) | B(..)` will result in an error that `x` is not bound in all patterns. `&A(x) | B(x)` will result in a type mismatch between `x` in the different subpatterns.

[PR #138458]: https://github.com/rust-lang/rust/p
```

## S006

**Question**

```text
Which tools does rustc currently recognize for tool attributes?
```

**Gold span 1 of 1** `rust-reference/src/attributes.md`

```text
`rustc` currently recognizes the tools "clippy", "rustfmt", "diagnostic", "miri", and "rust_analyzer".
```

Context, span between ⟦ and ⟧:

````text
ing and interpretation of its attributes.

r[attributes.tool.prelude]
Tool attributes are not available if the [`no_implicit_prelude`] attribute is used.

```rust
// Tells the rustfmt tool to not format the following element.
#[rustfmt::skip]
struct S {
}

// Controls the "cyclomatic complexity" threshold for the clippy tool.
#[clippy::cyclomatic_complexity = "100"]
pub fn f() {}
```

> [!NOTE]
> ⟦`rustc` currently recognizes the tools "clippy", "rustfmt", "diagnostic", "miri", and "rust_analyzer".⟧

r[attributes.builtin]
## Built-in attributes index

The following is an index of all built-in attributes.

- Conditional compilation
  - [`cfg`] --- Controls conditional compilation.
  - [`cfg_attr`] --- Conditionally includes attributes.

- Testing
  - [`test`] --- Marks a function as a test.
  - [`ignore`] --- Disables a test function.
  - [`should_panic`] --- Indicates a test should generate 
````

## S092

**Question**

```text
What function is used by spawn_session_worker to handle sessions?
```

**Gold span 1 of 1** `rmcp/crates/rmcp/src/transport/streamable_http_server/tower.rs`

```text
Spawn a task that runs `serve_server_with_ct` for the given session,
    /// waits for it to finish, and then calls `close_session`.
```

Context, span between ⟦ and ⟧:

```text
sage_response(first, status);
        }

        Ok(self.stateless_sse_response(Some(first), receiver, request_ct))
    }

    /// Looks up `name`'s input schema for SEP-2243 `Mcp-Param-*` validation.
    fn tool_schema(&self, name: &str) -> Option<Arc<JsonObject>> {
        self.get_service()
            .ok()?
            .get_tool(name)
            .map(|tool| tool.input_schema)
    }

    /// ⟦Spawn a task that runs `serve_server_with_ct` for the given session,
    /// waits for it to finish, and then calls `close_session`.⟧
    ///
    /// The session inherits the server's cancellation token so cancelling the
    /// server terminates stateful sessions as well as their response streams.
    ///
    /// `init_done_tx`: when `Some`, the sender is fired after the handshake
    /// completes successfully, signalling to the caller that the session is
    /// ready. Used by `try_restore_from_store` to synchronise with the
```

## S025

**Question**

```text
Which protocol version eliminated the elicitation identifier field for URL elicitations?
```

**Gold span 1 of 1** `rmcp/crates/rmcp/src/model.rs`

```text
Protocol `2026-07-28` removed this field: it is empty when absent.
```

Context, span between ⟦ and ⟧:

```text
 clear and provide sufficient context for the user to understand
        /// what information they need to provide.
        message: String,

        /// The URL where the user can provide the requested information.
        /// The client should direct the user to this URL to complete the elicitation.
        url: String,
        /// The unique identifier for this elicitation request.
        /// ⟦Protocol `2026-07-28` removed this field: it is empty when absent.⟧
        elicitation_id: String,
    },
}

impl RequestParamsMeta for ElicitRequestParams {
    fn meta(&self) -> Option<&RequestMetaObject> {
        match self {
            ElicitRequestParams::FormElicitationParams { meta, .. } => meta.as_ref(),
            ElicitRequestParams::UrlElicitationParams { meta, .. } => meta.as_ref(),
        }
    }
    fn meta_mut(&mut self) -> &mut Option<Request
```

## S038

**Question**

```text
Why is the SamplingMessage struct marked as deprecated?
```

**Gold span 1 of 1** `rmcp/crates/rmcp/src/model.rs`

```text
Sampling is deprecated by SEP-2577 and will be removed in a future release. See https://github.com/modelcontextprotocol/modelcontextprotocol/pull/2577
```

Context, span between ⟦ and ⟧:

```text
    #[default]
    Auto,
    /// Model must use at least one tool
    Required,
    /// Model must not use tools
    None,
}

/// Tool choice configuration (SEP-1577).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
#[deprecated(
    since = "2.0.0",
    note = "⟦Sampling is deprecated by SEP-2577 and will be removed in a future release. See https://github.com/modelcontextprotocol/modelcontextprotocol/pull/2577⟧"
)]
pub struct ToolChoice {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<ToolChoiceMode>,
}

impl ToolChoice {
    pub fn auto() -> Self {
        Self {
            mode: Some(ToolChoiceMode::Auto),
        }
    }

    pub fn required() -> Self {
        Self {
            mode: Some(ToolChoiceMode::Required),
        }
    }

    pub fn none() -> Self {
        Se
```

## S139

**Question**

```text
What enum variant represents a subscription channel lagging because the consumer did not drain notifications before the channel filled, and what is the default capacity for one subscription?
```

**Gold span 1 of 2** `rmcp/crates/rmcp/src/service/client.rs`

```text
/// The consumer did not drain notifications before the channel filled.
    Lagged { capacity: usize },
```

Context, span between ⟦ and ⟧:

```text
Eq)]
#[non_exhaustive]
pub enum SubscriptionEnd {
    /// The server returned a final `SubscriptionsListenResult`.
    Graceful(SubscriptionsListenResult),
    /// The transport closed without a final result. Call `Peer::listen` again
    /// after reconnecting; subscription streams are not resumable.
    Abrupt,
    /// The subscription was explicitly cancelled by either peer.
    Cancelled,
    ⟦/// The consumer did not drain notifications before the channel filled.
    Lagged { capacity: usize },⟧
}

/// Handle for one active `subscriptions/listen` request.
#[derive(Debug)]
pub struct Subscription {
    id: RequestId,
    acknowledged: SubscriptionFilter,
    notifications: tokio::sync::mpsc::Receiver<ServerNotification>,
    request: Option<RequestHandle<RoleClient>>,
    end: Option<SubscriptionEnd>,
}

type SubscriptionResponse =
    Result<Result<ServerResult, ServiceError>, tokio::syn
```

**Gold span 2 of 2** `rmcp/crates/rmcp/src/service/client.rs`

```text
pub const DEFAULT_SUBSCRIPTION_CHANNEL_CAPACITY: usize = 64;
```

Context, span between ⟦ and ⟧:

```text
otification::ToolListChangedNotification(_) => {
                peer.invalidate_tool_cache().await;
            }
            ServerNotification::PromptListChangedNotification(_) => {
                peer.invalidate_prompt_cache().await;
            }
            _ => {}
        }
    }
}

pub type ServerSink = Peer<RoleClient>;

/// Default number of notifications buffered for one subscription.
⟦pub const DEFAULT_SUBSCRIPTION_CHANNEL_CAPACITY: usize = 64;⟧

/// How a client-side subscription stream ended.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum SubscriptionEnd {
    /// The server returned a final `SubscriptionsListenResult`.
    Graceful(SubscriptionsListenResult),
    /// The transport closed without a final result. Call `Peer::listen` again
    /// after reconnecting; subscription streams are not resumable.
    Abrupt,
    
```

## S050

**Question**

```text
What does the documentation say about following attributes control behavior external in the context of Attributes on extern blocks?
```

**Gold span 1 of 1** `rust-reference/src/items/external-blocks.md`

```text
The following [attributes] control the behavior of external blocks.
```

Context, span between ⟦ and ⟧:

```text
havior][undefined].

r[items.extern.variadic.conventions]
Variadic parameters can only be specified within `extern` blocks with the following ABI strings or their corresponding [`-unwind` variants][items.fn.extern.unwind]:

- `"aapcs"`
- `"C"`
- `"cdecl"`
- `"efiapi"`
- `"system"`
- `"sysv64"`
- `"win64"`

r[items.extern.attributes]
## Attributes on extern blocks

r[items.extern.attributes.intro]
⟦The following [attributes] control the behavior of external blocks.⟧

r[items.extern.attributes.link]
### The `link` attribute

r[items.extern.attributes.link.intro]
The *`link` attribute* specifies the name of a native library that the compiler should link with for the items within an `extern` block.

r[items.extern.attributes.link.syntax]
It uses the [MetaListNameValueStr] syntax to specify its inputs. The `name` key is the name of the native library to link. Th
```

## S075

**Question**

```text
What does the documentation say about rely everything cover next generally in the context of The `Stream` Trait?
```

**Gold span 1 of 1** `rust-book/src/ch17-05-traits-for-async.md`

```text
so you can rely on it, and everything we cover next should generally apply!
```

Context, span between ⟦ and ⟧:

```text
ype
combines `Poll` with `Option`. The outer type is `Poll`, because it has to be
checked for readiness, just as a future does. The inner type is `Option`,
because it needs to signal whether there are more messages, just as an iterator
does.

Something very similar to this definition will likely end up as part of Rust’s
standard library. In the meantime, it’s part of the toolkit of most runtimes,
⟦so you can rely on it, and everything we cover next should generally apply!⟧

In the examples we saw in the [“Streams: Futures in Sequence”][streams]<!--
ignore --> section, though, we didn’t use `poll_next` _or_ `Stream`, but
instead used `next` and `StreamExt`. We _could_ work directly in terms of the
`poll_next` API by hand-writing our own `Stream` state machines, of course,
just as we _could_ work with futures directly via their `poll` method. Using
`await` is much ni
```

## S083

**Question**

```text
What struct holds fields like http_client and scope_upgrade_config, and how is an OAuthClient initialized with an auth_url?
```

**Gold span 1 of 2** `rmcp/crates/rmcp/src/transport/auth.rs`

```text
pub struct AuthorizationManager {
```

Context, span between ⟦ and ⟧:

```text
rade_attempts: 3,
            auto_upgrade: true,
        }
    }
}

#[derive(Default)]
struct InitialScopeState {
    /// Initial resource challenge only; None means the resource has not been observed yet.
    challenge_scopes: Option<Vec<String>>,
    /// Protected resource scopes from the current discovery, including an empty result.
    resource_scopes: Vec<String>,
}

/// oauth2 auth manager
⟦pub struct AuthorizationManager {⟧
    http_client: Arc<dyn OAuthHttpClient>,
    // Preserve legacy reqwest refresh behavior without weakening custom clients.
    refresh_redirect_policy: OAuthHttpRedirectPolicy,
    metadata: Option<AuthorizationMetadata>,
    oauth_client: Option<OAuthClient>,
    credential_store: Arc<dyn CredentialStore>,
    state_store: Arc<dyn StateStore>,
    base_url: Url,
    current_scopes: RwLock<Vec<
```

**Gold span 2 of 2** `rmcp/crates/rmcp/src/transport/auth.rs`

```text
let auth_url = AuthUrl::new(metadata.authorization_endpoint.clone())
```

Context, span between ⟦ and ⟧:

```text
or> {
        if self.metadata.is_none() {
            return Err(AuthError::NoAuthorizationSupport);
        }

        // SEP-837: only override application_type when the config sets one
        if let Some(application_type) = &config.application_type {
            self.application_type = Some(application_type.clone());
        }

        let metadata = self.metadata.as_ref().unwrap();

        ⟦let auth_url = AuthUrl::new(metadata.authorization_endpoint.clone())⟧
            .map_err(|e| AuthError::OAuthError(format!("Invalid authorization URL: {}", e)))?;

        let token_url = TokenUrl::new(metadata.token_endpoint.clone())
            .map_err(|e| AuthError::OAuthError(format!("Invalid token URL: {}", e)))?;

        let client_id = ClientId::new(config.client_id);
        let redirect_url = RedirectUrl::new(config.redirect_uri.clone())
            .m
```

## S022

**Question**

```text
What length constraints must tool names adhere to during validation?
```

**Gold span 1 of 1** `rmcp/crates/rmcp/src/handler/server/tool_name_validation.rs`

```text
Tool name length must be between 1 and 128 characters
```

Context, span between ⟦ and ⟧:

```text
tring(),
        );

        return ToolNameValidationResult::new(false, warnings);
    }

    // Verify the pattern matches (double check with character-by-character validation)
    // We've already validated characters above, just need to verify length is within bounds
    if name.is_empty() || name.len() > 128 {
        return ToolNameValidationResult::new(
            false,
            vec!["⟦Tool name length must be between 1 and 128 characters⟧".to_string()],
        );
    }

    ToolNameValidationResult::new(true, warnings)
}

/// Issues warnings for non-conforming tool names.
fn issue_tool_name_warning(name: &str, warnings: &[String]) {
    tracing::warn!("Tool name validation warning for \"{}\":", name);
    for warning in warnings {
        tracing::warn!("  - {}", warning);
    }
    tracing::warn!("Tool registration will proceed,
```

## S135

**Question**

```text
What does the documentation say about first erroneous while second intentional in the context of Integer overflow?
```

**Gold span 1 of 1** `rust-reference/src/behavior-not-considered-unsafe.md`

```text
The first is erroneous, while the second is intentional.
```

Context, span between ⟦ and ⟧:

```text
 them undesirable, unexpected, or erroneous.

- Deadlocks
- Leaks of memory and other resources
- Exiting without calling destructors
- Exposing randomized base addresses through pointer leaks

## Integer overflow

If a program contains arithmetic overflow, the programmer has made an error. In the following discussion, we maintain a distinction between arithmetic overflow and wrapping arithmetic. ⟦The first is erroneous, while the second is intentional.⟧

When the programmer has enabled `debug_assert!` assertions (for example, by enabling a non-optimized build), implementations must insert dynamic checks that `panic` on overflow. Other kinds of builds may result in `panics` or silently wrapped values on overflow, at the implementation's discretion.

In the case of implicitly-wrapped overflow, implementations must provide well-defined (even if sti
```

## S052

**Question**

```text
What does the documentation say about patterns used match values against in the context of Patterns?
```

**Gold span 1 of 1** `rust-reference/src/patterns.md`

```text
Patterns are used to match values against structures and to, optionally, bind variables to values inside these structures.
```

Context, span between ⟦ and ⟧:

````text
    | WildcardPattern
    | RestPattern
    | ReferencePattern
    | StructPattern
    | TupleStructPattern
    | TuplePattern
    | GroupedPattern
    | SlicePattern
    | PathPattern
    | MacroInvocation
    | ObsoleteRangePattern[^obsolete-range-edition]
```

[^obsolete-range-edition]: The [ObsoleteRangePattern] syntax is semantically invalid in the 2021 edition and beyond.

r[patterns.intro]
⟦Patterns are used to match values against structures and to, optionally, bind variables to values inside these structures.⟧ They are also used in variable declarations and parameters for functions and closures.

The pattern in the following example does four things:

* Tests if `person` has the `car` field filled with something.
* Tests if the person's `age` field is between 13 and 19, and binds its value to the `person_age` variable.
* Binds a reference to the `name` field to the variable `person_name`.
* Ignores the
````

## S028

**Question**

```text
Which attributes are considered unsafe to apply in Rust?
```

**Gold span 1 of 1** `rust-reference/src/attributes.md`

```text
The following attributes are unsafe:
```

Context, span between ⟦ and ⟧:

```text
(`=`) followed by an expression. See the [meta item syntax](#meta-item-attribute-syntax) below for more details.

r[attributes.safety]
An attribute may be unsafe to apply. To avoid undefined behavior when using these attributes, certain obligations that cannot be checked by the compiler must be met. To assert these have been, the attribute is wrapped in `unsafe(..)`, e.g. `#[unsafe(no_mangle)]`.

⟦The following attributes are unsafe:⟧

* [`export_name`]
* [`link_section`]
* [`naked`]
* [`no_mangle`]

r[attributes.kind]
Attributes can be classified into the following kinds:

* [Built-in attributes]
* [Proc macro attributes][attribute macros]
* [Derive macro helper attributes]
* [Tool attributes](#tool-attributes)

r[attributes.allowed-position]
Attributes may be applied to many forms in the language:

* All [item declarations] 
```

## S026

**Question**

```text
What happens if a trait method parameter has an anonymous parameter like fn foo(u8) in the 2018 edition, and can associated types be defined in inherent implementations?
```

**Gold span 1 of 2** `rust-reference/src/items/associated-items.md`

```text
This is deprecated and an error as of the 2018 edition.
```

Context, span between ⟦ and ⟧:

````text
n draw(&self, _: Surface) {}
#   fn bounding_box(&self) -> BoundingBox { 0i32 }
}

# impl Circle {
#     fn new() -> Circle { Circle{} }
# }
#
let circle_shape = Circle::new();
let bounding_box = circle_shape.bounding_box();
```

r[items.associated.fn.params.edition2018]
> [!EDITION-2018]
> In the 2015 edition, it is possible to declare trait methods with anonymous parameters (e.g. `fn foo(u8)`). ⟦This is deprecated and an error as of the 2018 edition.⟧ All parameters must have an argument name.

r[items.associated.fn.param-attributes]
#### Attributes on method parameters

Attributes on method parameters follow the same rules and restrictions as [regular function parameters].

r[items.associated.type]
## Associated types

r[items.associated.type.intro]
*Associated types* are [type aliases] associated with another type.

r[items.associated.type.r
````

**Gold span 2 of 2** `rust-reference/src/items/associated-items.md`

```text
Associated types cannot be defined in [inherent implementations] nor can they be given a default implementation in traits.
```

Context, span between ⟦ and ⟧:

```text
rs must have an argument name.

r[items.associated.fn.param-attributes]
#### Attributes on method parameters

Attributes on method parameters follow the same rules and restrictions as [regular function parameters].

r[items.associated.type]
## Associated types

r[items.associated.type.intro]
*Associated types* are [type aliases] associated with another type.

r[items.associated.type.restrictions]
⟦Associated types cannot be defined in [inherent implementations] nor can they be given a default implementation in traits.⟧

r[items.associated.type.decl]
An *associated type declaration* declares a signature for associated type definitions. It is written in one of the following forms, where `Assoc` is the name of the associated type, `Params` is a comma-separated list of type, lifetime or const parameters, `Bounds` is a plus-separated list of trait bounds that the associated type must meet, and `WhereBounds` is a com
```

## S095

**Question**

```text
What does the documentation say about await point either next end in the context of The `Pin` Type and the `Unpin` Trait?
```

**Gold span 1 of 1** `rust-book/src/ch17-05-traits-for-async.md`

```text
await point and either the next await point or the end of the async block.
```

Context, span between ⟦ and ⟧:

```text
te to `Unpin`, and why does `Future` need
`self` to be in a `Pin` type to call `poll`?

Remember from earlier in this chapter that a series of await points in a future
get compiled into a state machine, and the compiler makes sure that state
machine follows all of Rust’s normal rules around safety, including borrowing
and ownership. To make that work, Rust looks at what data is needed between one
⟦await point and either the next await point or the end of the async block.⟧ It
then creates a corresponding variant in the compiled state machine. Each
variant gets the access it needs to the data that will be used in that section
of the source code, whether by taking ownership of that data or by getting a
mutable or immutable reference to it.

So far, so good: if we get anything wrong about the ownership or references in
a given async block, the borrow checker will tell
```

## S004

**Question**

```text
Which Cargo feature enables the worker/in-process transport used for embedding or testing without real I/O, which defines structures like `WorkerSendRequest` in `rmcp/crates/rmcp/src/transport/worker.rs`?
```

**Gold span 1 of 2** `rmcp/README.md`

```text
| **Worker / in-process**      | `transport-worker`                           | For embedding or testing without real I/O.
```

Context, span between ⟦ and ⟧:

````text
lient)   | `transport-child-process`                    | Spawn a server binary and talk to it over its stdio. |
| **Streamable HTTP** (server) | `transport-streamable-http-server`           | The current HTTP transport. Exposes a Tower service you can mount on any router. |
| **Streamable HTTP** (client) | `transport-streamable-http-client-reqwest`   | HTTP client transport built on `reqwest`. |
⟦| **Worker / in-process**      | `transport-worker`                           | For embedding or testing without real I/O.⟧ |

### stdio

```rust,ignore
use rmcp::{ServiceExt, transport::stdio};

// Server: serve over stdin/stdout.
let server = MyServer.serve(stdio()).await?;
server.waiting().await?;
```

```rust,ignore
use rmcp::{ServiceExt, transport::{TokioChildProcess, ConfigureCommandExt}};
use tokio::process::Command;

// Client: launch a server binary and talk to it over its stdio.
let transport = TokioChildPro
````

**Gold span 2 of 2** `rmcp/crates/rmcp/src/transport/worker.rs`

```text
pub struct WorkerSendRequest<W: Worker> {
```

Context, span between ⟦ and ⟧:

```text

}

impl Drop for RequestCancellationRegistration {
    fn drop(&mut self) {
        self.lifetime.cancel();
        let mut pending = self.pending.lock().unwrap_or_else(PoisonError::into_inner);
        if pending
            .get(&self.id)
            .is_some_and(|current| std::ptr::eq(current.as_ptr(), self))
        {
            pending.remove(&self.id);
        }
    }
}

#[non_exhaustive]
⟦pub struct WorkerSendRequest<W: Worker> {⟧
    pub message: TxJsonRpcMessage<W::Role>,
    pub responder: tokio::sync::oneshot::Sender<Result<(), W::Error>>,
    cancellation: Option<Arc<RequestCancellationRegistration>>,
    control_generation: u64,
}

impl<W: Worker> WorkerSendRequest<W> {
    /// Return the token registered before this request entered the send queue.
    ///
    /// This is present only for requests sent to a worker th
```

## S065

**Question**

```text
What is the default behavior of the create_elicitation method for client handlers?
```

**Gold span 1 of 1** `rmcp/crates/rmcp/src/handler/client.rs`

```text
The default implementation automatically declines all elicitation requests.
```

Context, span between ⟦ and ⟧:

````text
input according to the requested schema, and return the result.
        ///
        /// # Arguments
        /// * `request` - The elicitation request with message and schema
        /// * `context` - The request context
        ///
        /// # Returns
        /// The user's response including action (accept/decline/cancel) and optional data
        ///
        /// # Default Behavior
        /// ⟦The default implementation automatically declines all elicitation requests.⟧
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
        ///     service::{Re
````

## S150

**Question**

```text
What condition regarding the issuers will cause `exchange_id_jag` to return an invalid request error?
```

**Gold span 1 of 1** `rmcp/crates/rmcp/src/transport/auth/enterprise.rs`

```text
if self.idp.issuer == self.resource_as.issuer {
            return Err(EmaError::InvalidRequest(
                "IdP and resource AS issuers must differ",
            ));
        }
```

Context, span between ⟦ and ⟧:

```text
 pub async fn exchange_id_jag(
        self,
        idp_http: &dyn OAuthHttpClient,
    ) -> Result<EmaIdJag, EmaError> {
        for endpoint in [
            self.resource,
            &self.idp.issuer,
            &self.idp.token_endpoint,
            &self.resource_as.issuer,
            &self.resource_as.token_endpoint,
        ] {
            validate_endpoint(endpoint)?;
        }
        ⟦if self.idp.issuer == self.resource_as.issuer {
            return Err(EmaError::InvalidRequest(
                "IdP and resource AS issuers must differ",
            ));
        }⟧
        if self.idp.client_id.trim().is_empty()
            || self.resource_as.client_id.trim().is_empty()
            || self.subject_token.secret().trim().is_empty()
        {
            return Err(EmaError::InvalidRequest(
                "client IDs and subject token must not be empty",
            ));
        }
        self.idp.client_authentication.validate()?;
        self.resource_as.cl
```

## S012

**Question**

```text
How can you hand back control to the runtime without actually sleeping?
```

**Gold span 1 of 1** `rust-book/src/ch17-03-more-futures.md`

```text
We can do that
directly, using the `trpl::yield_now` function.
```

Context, span between ⟦ and ⟧:

````text
efore ever calling `trpl::sleep`, but after that the futures
swap back and forth each time one of them hits an await point. In this case, we
have done that after every call to `slow`, but we could break up the work in
whatever way makes the most sense to us.

We don’t really want to _sleep_ here, though: we want to make progress as fast
as we can. We just need to hand back control to the runtime. ⟦We can do that
directly, using the `trpl::yield_now` function.⟧ In Listing 17-17, we replace
all those `trpl::sleep` calls with `trpl::yield_now`.

<Listing number="17-17" caption="Using `yield_now` to let operations switch off making progress" file-name="src/main.rs">

```rust
{{#rustdoc_include ../listings/ch17-async-await/listing-17-17/src/main.rs:yields}}
```

</Listing>

This code is both clearer about the actual intent and can be significantly
faster th
````

## S001

**Question**

```text
What does the documentation say about concrete type ends up substituting in the context of In Method Definitions?
```

**Gold span 1 of 1** `rust-book/src/ch10-01-syntax.md`

```text
concrete type ends up substituting for the generic type.
```

Context, span between ⟦ and ⟧:

```text
t the type in the
angle brackets in `Point` is a generic type rather than a concrete type. We
could have chosen a different name for this generic parameter than the generic
parameter declared in the struct definition, but using the same name is
conventional. If you write a method within an `impl` that declares a generic
type, that method will be defined on any instance of the type, no matter what
⟦concrete type ends up substituting for the generic type.⟧

We can also specify constraints on generic types when defining methods on the
type. We could, for example, implement methods only on `Point<f32>` instances
rather than on `Point<T>` instances with any generic type. In Listing 10-10, we
use the concrete type `f32`, meaning we don’t declare any types after `impl`.

<Listing number="10-10" file-name="src/main.rs" caption="An `impl` block that only 
```

## S057

**Question**

```text
What method on ServerCapabilities checks if the io.modelcontextprotocol/tasks extension is declared?
```

**Gold span 1 of 1** `rmcp/crates/rmcp/src/model/capabilities.rs`

```text
Returns `true` if the `io.modelcontextprotocol/tasks` extension
    /// (SEP-2663) is declared in [`Self::extensions`].
```

Context, span between ⟦ and ⟧:

````text
lity for LLM sampling requests (SEP-1577, deprecated by SEP-2577).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sampling: Option<SamplingCapability>,
    /// Capability to handle elicitation requests from servers for interactive user input
    #[serde(skip_serializing_if = "Option::is_none")]
    pub elicitation: Option<ElicitationCapability>,
}

impl ClientCapabilities {
    /// ⟦Returns `true` if the `io.modelcontextprotocol/tasks` extension
    /// (SEP-2663) is declared in [`Self::extensions`].⟧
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
//
````

## S120

**Question**

```text
What does the documentation say about passing references have different concrete in the context of In Function Signatures?
```

**Gold span 1 of 1** `rust-book/src/ch10-03-lifetime-syntax.md`

```text
passing in references that have different concrete lifetimes.
```

Context, span between ⟦ and ⟧:

````text
her words, the generic lifetime `'a` will get the concrete
lifetime that is equal to the smaller of the lifetimes of `x` and `y`. Because
we’ve annotated the returned reference with the same lifetime parameter `'a`,
the returned reference will also be valid for the length of the smaller of the
lifetimes of `x` and `y`.

Let’s look at how the lifetime annotations restrict the `longest` function by
⟦passing in references that have different concrete lifetimes.⟧ Listing 10-22 is
a straightforward example.

<Listing number="10-22" file-name="src/main.rs" caption="Using the `longest` function with references to `String` values that have different concrete lifetimes">

```rust
{{#rustdoc_include ../listings/ch10-generic-types-traits-and-lifetimes/listing-10-22/src/main.rs:here}}
```

</Listing>

In this example, `string1` is valid until the end of the outer
````

## S100

**Question**

```text
What does the documentation say about array access constant expression bounds in the context of y;?
```

**Gold span 1 of 1** `rust-reference/src/expressions/array-expr.md`

```text
Array access is a [constant expression], so bounds can be checked at compile-time with a constant index value.
```

Context, span between ⟦ and ⟧:

````text
 may be used in subsequent
// statements.
let x = &vec![()][0];
# x;
```

```rust,compile_fail,E0716
// The temporary holding the result of `vec![()]` is dropped at the
// end of the statement, so it's an error to use `y` after.
let y = &*std::ops::Index::index(&vec![()], 0); // ERROR
# y;
```

r[expr.array.index.zero-index]
Indices are zero-based for arrays and slices.

r[expr.array.index.const]
⟦Array access is a [constant expression], so bounds can be checked at compile-time with a constant index value.⟧ Otherwise a check will be performed at run-time that will put the thread in a [_panicked state_][panic] if it fails.

```rust,should_panic
// lint is deny by default.
#![warn(unconditional_panic)]

([1, 2, 3, 4])[2];        // Evaluates to 3

let b = [[1, 0, 0], [0, 1, 0], [0, 0, 1]];
b[1][2];                  // multidimensional array indexing

let x = (["a", "b"])[10]; // warning: index out of 
````

## S130

**Question**

```text
Where does the compiler look for the code of a submodule declared in a file other than the crate root?
```

**Gold span 1 of 2** `rust-book/src/ch07-02-defining-modules-to-control-scope-and-privacy.md`

```text
In the file _src/garden/vegetables.rs_
```

Context, span between ⟦ and ⟧:

```text
den/mod.rs_
- **Declaring submodules**: In any file other than the crate root, you can
  declare submodules. For example, you might declare `mod vegetables;` in
  _src/garden.rs_. The compiler will look for the submodule’s code within the
  directory named for the parent module in these places:
  - Inline, directly following `mod vegetables`, within curly brackets instead
    of the semicolon
  - ⟦In the file _src/garden/vegetables.rs_⟧
  - In the file _src/garden/vegetables/mod.rs_
- **Paths to code in modules**: Once a module is part of your crate, you can
  refer to code in that module from anywhere else in that same crate, as long
  as the privacy rules allow, using the path to the code. For example, an
  `Asparagus` type in the garden vegetables module would be found at
  `crate::garden::vegetables::Asparagus`.
- **Private 
```

**Gold span 2 of 2** `rust-book/src/ch07-02-defining-modules-to-control-scope-and-privacy.md`

```text
In the file _src/garden/vegetables/mod.rs_
```

Context, span between ⟦ and ⟧:

```text
any file other than the crate root, you can
  declare submodules. For example, you might declare `mod vegetables;` in
  _src/garden.rs_. The compiler will look for the submodule’s code within the
  directory named for the parent module in these places:
  - Inline, directly following `mod vegetables`, within curly brackets instead
    of the semicolon
  - In the file _src/garden/vegetables.rs_
  - ⟦In the file _src/garden/vegetables/mod.rs_⟧
- **Paths to code in modules**: Once a module is part of your crate, you can
  refer to code in that module from anywhere else in that same crate, as long
  as the privacy rules allow, using the path to the code. For example, an
  `Asparagus` type in the garden vegetables module would be found at
  `crate::garden::vegetables::Asparagus`.
- **Private vs. public**: Code within a module is private f
```

## S040

**Question**

```text
What does the documentation say about struct expressions fields visible even in the context of Functional update syntax?
```

**Gold span 1 of 1** `rust-reference/src/expressions/struct-expr.md`

```text
As with all struct expressions, all of the fields of the struct must be [visible], even those not explicitly named.
```

Context, span between ⟦ and ⟧:

````text
 to denote a functional update.

r[expr.struct.update.base-same-type]
The expression following `..` (the base) must have the same struct type as the new struct type being formed.

r[expr.struct.update.fields]
The entire expression uses the given values for the fields that were specified and moves or copies the remaining fields from the base expression.

r[expr.struct.update.visibility-constraint]
⟦As with all struct expressions, all of the fields of the struct must be [visible], even those not explicitly named.⟧

```rust
# struct Point3d { x: i32, y: i32, z: i32 }
let mut base = Point3d {x: 1, y: 2, z: 3};
let y_ref = &mut base.y;
Point3d {y: 0, z: 10, .. base}; // OK, only base.x is accessed
drop(y_ref);
```

r[expr.struct.brace-restricted-positions]
Struct expressions can't be used directly in a [loop] or [if] expression's head, or in the [scrutinee] of an [if let] or [match] expression. However, struc
````

## S062

**Question**

```text
What does the documentation say about resulting function unsafe call like in the context of Combining `async` and `unsafe`?
```

**Gold span 1 of 1** `rust-reference/src/items/functions.md`

```text
The resulting function is unsafe to call and (like any async function) returns a future.
```

Context, span between ⟦ and ⟧:

````text
`async` blocks][async-blocks].

[async-blocks]: ../expressions/block-expr.md#async-blocks
[`impl Future`]: ../types/impl-trait.md

r[items.fn.async.edition2018]
> [!EDITION-2018]
> Async functions are only available beginning with Rust 2018.

r[items.fn.async.safety]
### Combining `async` and `unsafe`

r[items.fn.async.safety.intro]
It is legal to declare a function that is both async and unsafe. ⟦The resulting function is unsafe to call and (like any async function) returns a future.⟧ This future is just an ordinary future and thus an `unsafe` context is not required to "await" it:

```rust
// Returns a future that, when awaited, dereferences `x`.
//
// Soundness condition: `x` must be safe to dereference until
// the resulting future is complete.
async unsafe fn unsafe_example(x: *const i32) -> i32 {
  *x
}

async fn safe_example() {
    // An `unsafe` block is required to in
````

## S029

**Question**

```text
Where can someone looking for the Rust Book in Ukrainian find its documentation, and where does the Rust compiler look for a declared module like 'garden' in a crate root file?
```

**Gold span 1 of 2** `rust-book/src/appendix-06-translation.md`

```text
 [Українська](https://rust-lang-ua.github.io/rustbook_ukrainian)
```

Context, span between ⟦ and ⟧:

```text
]: https://github.com/rust-lang/book/issues?q=is%3Aopen+is%3Aissue+label%3ATranslations

- [Português](https://github.com/rust-br/rust-book-pt-br) (BR)
- [Português](https://github.com/nunojesus/rust-book-pt-pt) (PT)
- 简体中文: [KaiserY/trpl-zh-cn](https://github.com/KaiserY/trpl-zh-cn), [gnu4cn/rust-lang-Zh_CN](https://github.com/gnu4cn/rust-lang-Zh_CN)
- [正體中文](https://github.com/rust-tw/book-tw)
-⟦ [Українська](https://rust-lang-ua.github.io/rustbook_ukrainian)⟧
- [Español](https://github.com/thecodix/book), [alternate](https://github.com/ManRR/rust-book-es), [Español por RustLangES](https://github.com/RustLangES/rust-book-es)
- [Русский](https://github.com/rust-lang-ru/book)
- [한국어](https://github.com/rust-kr/doc.rust-kr.org)
- [日本語](https://github.com/rust-lang-ja/book-ja)
- [Français](https://github.com/Jimskapt/rust-book-fr)
- [Polski](https://github
```

**Gold span 2 of 2** `rust-book/src/ch07-02-defining-modules-to-control-scope-and-privacy.md`

```text
- In the file _src/garden.rs_
```

Context, span between ⟦ and ⟧:

```text
oot file (usually _src/lib.rs_ for a library crate and
  _src/main.rs_ for a binary crate) for code to compile.
- **Declaring modules**: In the crate root file, you can declare new modules;
  say you declare a “garden” module with `mod garden;`. The compiler will look
  for the module’s code in these places:
  - Inline, within curly brackets that replace the semicolon following `mod
    garden`
  ⟦- In the file _src/garden.rs_⟧
  - In the file _src/garden/mod.rs_
- **Declaring submodules**: In any file other than the crate root, you can
  declare submodules. For example, you might declare `mod vegetables;` in
  _src/garden.rs_. The compiler will look for the submodule’s code within the
  directory named for the parent module in these places:
  - Inline, directly following `mod vegetables`, within curly brackets instead

```

## S145

**Question**

```text
Which standard library function is used to read command line arguments in Rust?
```

**Gold span 1 of 1** `rust-book/src/ch12-01-accepting-command-line-arguments.md`

```text
we’ll need the `std::env::args` function provided in Rust’s standard
library
```

Context, span between ⟦ and ⟧:

```text
gram generated by `cargo new` cannot process arguments we
give it. Some existing libraries on [crates.io](https://crates.io/) can help
with writing a program that accepts command line arguments, but because you’re
just learning this concept, let’s implement this capability ourselves.

### Reading the Argument Values

To enable `minigrep` to read the values of command line arguments we pass to
it, ⟦we’ll need the `std::env::args` function provided in Rust’s standard
library⟧. This function returns an iterator of the command line arguments passed
to `minigrep`. We’ll cover iterators fully in [Chapter 13][ch13]<!-- ignore
-->. For now, you only need to know two details about iterators: Iterators
produce a series of values, and we can call the `collect` method on an iterator
to turn it into a collection, such as a vector, which contains all the elements
the iterator pro
```

## S003

**Question**

```text
What macro can be used for a tools-only server to skip the separate ServerHandler implementation?
```

**Gold span 1 of 1** `rmcp/README.md`

```text
For a tools-only server you can use `#[tool_router(server_handler)]` to skip the separate `ServerHandler` impl:
```

Context, span between ⟦ and ⟧:

````text

Tools let servers expose callable functions to clients. Each tool has a name, description, and a JSON Schema for its parameters. Clients discover tools via `list_tools` and invoke them via `call_tool`.

**MCP Spec:** [Tools](https://modelcontextprotocol.io/specification/2026-07-28/server/tools)

### Server-side

The `#[tool]`, `#[tool_router]`, and `#[tool_handler]` macros handle all the wiring. ⟦For a tools-only server you can use `#[tool_router(server_handler)]` to skip the separate `ServerHandler` impl:⟧

```rust,ignore
use rmcp::{handler::server::wrapper::Parameters, schemars, tool, tool_router, ServiceExt, transport::stdio};

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
struct AddParams {
    a: i32,
    b: i32,
}

#[derive(Clone)]
struct Calculator;

#[tool_router(server_handler)]
impl Calculator {
    #[tool(description = "Add two numbers")]
    fn add(&self, Parameters(AddParam
````

## S105

**Question**

```text
What does the documentation say about note attribute appears within another in the context of Meta item attribute syntax?
```

**Gold span 1 of 1** `rust-reference/src/attributes.md`

```text
Note that if the attribute appears within another macro, it will be expanded after that outer macro.
```

Context, span between ⟦ and ⟧:

````text
mInner )* `,`?

MetaItemInner ->
      MetaItem
    | Expression
```

r[attributes.meta.literal-expr]
Expressions in meta items must macro-expand to literal expressions, which must not include integer or float type suffixes. Expressions which are not literal expressions will be syntactically accepted (and can be passed to proc-macros), but will be rejected after parsing.

r[attributes.meta.order]
⟦Note that if the attribute appears within another macro, it will be expanded after that outer macro.⟧ For example, the following code will expand the `Serialize` proc-macro first, which must preserve the `include_str!` call in order for it to be expanded:

```rust ignore
#[derive(Serialize)]
struct Foo {
    #[doc = include_str!("x.md")]
    x: u32
}
```

r[attributes.meta.order-macro]
Additionally, macros in attributes will be expanded only after all other attributes applied to the item:

```rus
````

## S072

**Question**

```text
What does the documentation say about closures flexible in the context of Moving Captured Values Out of Closures?
```

**Gold span 1 of 1** `rust-book/src/ch13-01-closures.md`

```text
closures and is as flexible as it can be.
```

Context, span between ⟦ and ⟧:

```text
 called once, take no arguments, and return a `T`.
Using `FnOnce` in the trait bound expresses the constraint that
`unwrap_or_else` will not call `f` more than once. In the body of
`unwrap_or_else`, we can see that if the `Option` is `Some`, `f` won’t be
called. If the `Option` is `None`, `f` will be called once. Because all
closures implement `FnOnce`, `unwrap_or_else` accepts all three kinds of
⟦closures and is as flexible as it can be.⟧

> Note: If what we want to do doesn’t require capturing a value from the
> environment, we can use the name of a function rather than a closure where we
> need something that implements one of the `Fn` traits. For example, on an
> `Option<Vec<T>>` value, we could call `unwrap_or_else(Vec::new)` to get a
> new, empty vector if the value is `None`. The compiler automatically
> implements whichever
```

## S036

**Question**

```text
What error message is produced when a request state value carries an elapsed TTL?
```

**Gold span 1 of 1** `rmcp/crates/rmcp/src/model/request_state.rs`

```text
/// The value carried a TTL that has already elapsed.
```

Context, span between ⟦ and ⟧:

```text
or uses an unsupported format")]
    MalformedFormat,

    /// A section of the value was not valid base64url.
    #[error("request state is not valid base64url")]
    InvalidEncoding,

    /// The HMAC tag did not match; the value was forged, tampered with, or
    /// opened with the wrong associated data.
    #[error("request state failed integrity verification")]
    IntegrityCheckFailed,

    ⟦/// The value carried a TTL that has already elapsed.⟧
    #[error("request state has expired")]
    Expired,

    /// The token names (or, for rs1, requires) a key this codec does not hold.
    #[error("request state was sealed with an unknown key")]
    UnknownKeyId,

    /// The decoded rs2 key id was empty, too long, or not valid UTF-8.
    #[error("request state contains an invalid key identifier")]
    InvalidKeyId,

    /// An invalid keyring 
```

## S089

**Question**

```text
What does the documentation say about two separate threads talking over in the context of Sending Multiple Values?
```

**Gold span 1 of 1** `rust-book/src/ch16-02-message-passing.md`

```text
two separate threads were talking to each other over the channel.
```

Context, span between ⟦ and ⟧:

````text
ed the receiver
takes ownership of it. This stops us from accidentally using the value again
after sending it; the ownership system checks that everything is okay.

<!-- Old headings. Do not remove or links may break. -->

<a id="sending-multiple-values-and-seeing-the-receiver-waiting"></a>

### Sending Multiple Values

The code in Listing 16-8 compiled and ran, but it didn’t clearly show us that
⟦two separate threads were talking to each other over the channel.⟧

In Listing 16-10, we’ve made some modifications that will prove the code in
Listing 16-8 is running concurrently: The spawned thread will now send multiple
messages and pause for a second between each message.

<Listing number="16-10" file-name="src/main.rs" caption="Sending multiple messages and pausing between each one">

```rust,noplayground
{{#rustdoc_include ../listings/ch16-fearless-concur
````

## S070

**Question**

```text
Why is a fixed set of types insufficient for the GUI library example?
```

**Gold span 1 of 1** `rust-book/src/ch18-02-trait-objects.md`

```text
However, sometimes we want our library user to be able to extend the set of
types that are valid in a particular situation.
```

Context, span between ⟦ and ⟧:

```text
nly one type. We created a workaround in Listing 8-9 where
we defined a `SpreadsheetCell` enum that had variants to hold integers, floats,
and text. This meant we could store different types of data in each cell and
still have a vector that represented a row of cells. This is a perfectly good
solution when our interchangeable items are a fixed set of types that we know
when our code is compiled.

⟦However, sometimes we want our library user to be able to extend the set of
types that are valid in a particular situation.⟧ To show how we might achieve
this, we’ll create an example graphical user interface (GUI) tool that iterates
through a list of items, calling a `draw` method on each one to draw it to the
screen—a common technique for GUI tools. We’ll create a library crate called
`gui` that contains the structure of a GUI library. This crate might include
some types for people to use, such as `Button` or `TextFi
```

## S021

**Question**

```text
What does the documentation say about braces used last segment path in the context of Brace syntax?
```

**Gold span 1 of 1** `rust-reference/src/items/use-declarations.md`

```text
Braces can be used in the last segment of the path to import multiple entities from the previous segment, or, if there are no previous segments, from the current scope.
```

Context, span between ⟦ and ⟧:

````text
pecify an external crate dependency the same way `extern crate` can.

r[items.use.as]
## `as` renames

The `as` keyword can be used to change the name of an imported entity. For example:

```rust
// Creates a non-public alias `bar` for the function `foo`.
use inner::foo as bar;

mod inner {
    pub fn foo() {}
}
```

r[items.use.multiple-syntax]
## Brace syntax

r[items.use.multiple-syntax.intro]
⟦Braces can be used in the last segment of the path to import multiple entities from the previous segment, or, if there are no previous segments, from the current scope.⟧ Braces can be nested, creating a tree of paths, where each grouping of segments is logically combined with its parent to create a full path.

```rust
// Creates bindings to:
// - `std::collections::BTreeSet`
// - `std::collections::hash_map`
// - `std::collections::hash_map::HashMap`
use std::collections::{BTreeSet, hash_map::{self, HashMap}};
```

r[items.use.multiple-syntax.empty]
An empty brac
````

## S020

**Question**

```text
What is the default HTTP timeout duration defined for OAuth operations, and which client-side notification handler uses a Future returning type that involves MaybeSendFuture?
```

**Gold span 1 of 2** `rmcp/crates/rmcp/src/transport/auth.rs`

```text
const DEFAULT_HTTP_TIMEOUT: Duration = Duration::from_secs(30);
```

Context, span between ⟦ and ⟧:

```text
Url,
    header::{AUTHORIZATION, CONTENT_TYPE, LOCATION, WWW_AUTHENTICATE},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;
use tokio::sync::{Mutex, RwLock};
use tracing::{debug, warn};
use url::Host;

use crate::transport::common::http_header::HEADER_MCP_PROTOCOL_VERSION;

#[cfg(feature = "auth-enterprise-managed")]
pub mod enterprise;
mod metadata_resolver;

⟦const DEFAULT_HTTP_TIMEOUT: Duration = Duration::from_secs(30);⟧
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
pub enum OAuthHttpRedirectPolic
```

**Gold span 2 of 2** `rmcp/crates/rmcp/src/handler/client.rs`

```text
) -> impl Future<Output = ()> + MaybeSendFuture + '_ {
```

Context, span between ⟦ and ⟧:

```text
       &self,
            params: SubscriptionsAcknowledgedNotificationParams,
            context: NotificationContext<RoleClient>,
        ) -> impl Future<Output = ()> + MaybeSendFuture + '_ {
            std::future::ready(())
        }

        fn on_task_status(
            &self,
            params: TaskStatusNotificationParams,
            context: NotificationContext<RoleClient>,
        ⟦) -> impl Future<Output = ()> + MaybeSendFuture + '_ {⟧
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
 
```

## S090

**Question**

```text
What does the documentation say about changes ve made code compiles in the context of Signaling to the Threads to Stop Listening for Jobs?
```

**Gold span 1 of 1** `rust-book/src/ch21-03-graceful-shutdown-and-cleanup.md`

```text
With all the changes we’ve made, our code compiles without any warnings.
```

Context, span between ⟦ and ⟧:

```text
esolves the compiler error and does not require any other changes to our
code. Note that, because drop can be called when panicking, the unwrap
could also panic and cause a double panic, which immediately crashes the
program and ends any cleanup in progress. This is fine for an example program,
but it isn’t recommended for production code.

### Signaling to the Threads to Stop Listening for Jobs

⟦With all the changes we’ve made, our code compiles without any warnings.⟧
However, the bad news is that this code doesn’t function the way we want it to
yet. The key is the logic in the closures run by the threads of the `Worker`
instances: At the moment, we call `join`, but that won’t shut down the threads,
because they `loop` forever looking for jobs. If we try to drop our
`ThreadPool` with our current implementation of `drop`, the main thread will
block forever, wai
```

## S014

**Question**

```text
Which protocol version removed the elicitation_id field from URL-based elicitation requests?
```

**Gold span 1 of 1** `rmcp/crates/rmcp/src/model.rs`

```text
Protocol `2026-07-28` removed this field: it is empty when absent.
```

Context, span between ⟦ and ⟧:

```text
 clear and provide sufficient context for the user to understand
        /// what information they need to provide.
        message: String,

        /// The URL where the user can provide the requested information.
        /// The client should direct the user to this URL to complete the elicitation.
        url: String,
        /// The unique identifier for this elicitation request.
        /// ⟦Protocol `2026-07-28` removed this field: it is empty when absent.⟧
        elicitation_id: String,
    },
}

impl RequestParamsMeta for ElicitRequestParams {
    fn meta(&self) -> Option<&RequestMetaObject> {
        match self {
            ElicitRequestParams::FormElicitationParams { meta, .. } => meta.as_ref(),
            ElicitRequestParams::UrlElicitationParams { meta, .. } => meta.as_ref(),
        }
    }
    fn meta_mut(&mut self) -> &mut Option<Request
```

## S146

**Question**

```text
Do iterators and closures in Rust impose a runtime performance penalty?
```

**Gold span 1 of 1** `rust-book/src/ch13-04-performance.md`

```text
They
make code seem like it’s higher level but don’t impose a runtime performance
penalty for doing so.
```

Context, span between ⟦ and ⟧:

```text
’t use, you don’t pay for. And further: What you do use, you couldn’t hand
> code any better.

In many cases, Rust code using iterators compiles to the same assembly you’d
write by hand. Optimizations such as loop unrolling and eliminating bounds
checking on array access apply and make the resultant code extremely efficient.
Now that you know this, you can use iterators and closures without fear! ⟦They
make code seem like it’s higher level but don’t impose a runtime performance
penalty for doing so.⟧

## Summary

Closures and iterators are Rust features inspired by functional programming
language ideas. They contribute to Rust’s capability to clearly express
high-level ideas at low-level performance. The implementations of closures and
iterators are such that runtime performance is not affected. This is part of
Rust’s goal to strive to provide zero-cost abstractions.

Now that we’ve improved 
```

## S015

**Question**

```text
What does the documentation say about listing shows example using integer in the context of Variables and Data Interacting with Move?
```

**Gold span 1 of 1** `rust-book/src/ch04-01-what-is-ownership.md`

```text
Listing 4-2 shows an example using an integer.
```

Context, span between ⟦ and ⟧:

````text
pected in more
complicated situations when we want to have multiple variables use the data
we’ve allocated on the heap. Let’s explore some of those situations now.

<!-- Old headings. Do not remove or links may break. -->

<a id="ways-variables-and-data-interact-move"></a>

#### Variables and Data Interacting with Move

Multiple variables can interact with the same data in different ways in Rust.
⟦Listing 4-2 shows an example using an integer.⟧

<Listing number="4-2" caption="Assigning the integer value of variable `x` to `y`">

```rust
{{#rustdoc_include ../listings/ch04-understanding-ownership/listing-04-02/src/main.rs:here}}
```

</Listing>

We can probably guess what this is doing: “Bind the value `5` to `x`; then, make
a copy of the value in `x` and bind it to `y`.” We now have two variables, `x`
and `y`, and both equal `5`. This i
````

## S076

**Question**

```text
How are bounds determined when a generic associated type is utilized by several methods within a single trait?
```

**Gold span 1 of 1** `rust-reference/src/items/associated-items.md`

```text
When there are multiple functions in a trait that use the GAT, then the *intersection* of the bounds from the different functions are used, rather than the union.
```

Context, span between ⟦ and ⟧:

````text
he GAT itself.

```rust
trait LendingIterator {
    type Item<'x> where Self: 'x;
    fn next<'a>(&'a mut self) -> Self::Item<'a>;
}
```

In the above, on the `next` function, we can prove that `Self: 'a`, because of the implied bounds from `&'a mut self`; therefore, we must write the equivalent bound on the GAT itself: `where Self: 'x`.

r[items.associated.type.generic-where-clause.intersection]
⟦When there are multiple functions in a trait that use the GAT, then the *intersection* of the bounds from the different functions are used, rather than the union.⟧

```rust
trait Check<T> {
    type Checker<'x>;
    fn create_checker<'a>(item: &'a T) -> Self::Checker<'a>;
    fn do_check(checker: Self::Checker<'_>);
}
```

In this example, no bounds are required on the `type Checker<'a>;`. While we know that `T: 'a` on `create_checker`, we do not know that on `do_check`. However, if `do_check` was commented out, then the `where T: 'x` bound would be require
````

## S134

**Question**

```text
What method should be implemented to check the existence and activity status of a specific session?
```

**Gold span 1 of 1** `rmcp/crates/rmcp/src/transport/streamable_http_server/session.rs`

```text
Return `true` if a session with the given ID exists and is active.
```

Context, span between ⟦ and ⟧:

```text
    fn create_session(
        &self,
    ) -> impl Future<Output = Result<(SessionId, Self::Transport), Self::Error>> + Send;

    /// Forward the first message (the `initialize` request) to the session.
    fn initialize_session(
        &self,
        id: &SessionId,
        message: ClientJsonRpcMessage,
    ) -> impl Future<Output = Result<ServerJsonRpcMessage, Self::Error>> + Send;

    /// ⟦Return `true` if a session with the given ID exists and is active.⟧
    fn has_session(&self, id: &SessionId)
    -> impl Future<Output = Result<bool, Self::Error>> + Send;

    /// Close and remove the session. Corresponds to an HTTP DELETE request
    /// with `Mcp-Session-Id`.
    fn close_session(&self, id: &SessionId)
    -> impl Future<Output = Result<(), Self::Error>> + Send;

    /// Route a client request into the session and return an SSE stream
    ///
```

## S063

**Question**

```text
What does the documentation say about grasp features rust has offer in the context of Advanced Features?
```

**Gold span 1 of 1** `rust-book/src/ch20-00-advanced-features.md`

```text
grasp of all the features Rust has to offer.
```

Context, span between ⟦ and ⟧:

```text
programming
language. Before we do one more project, in Chapter 21, we’ll look at a few
aspects of the language you might run into every once in a while but may not
use every day. You can use this chapter as a reference for when you encounter
any unknowns. The features covered here are useful in very specific situations.
Although you might not reach for them often, we want to make sure you have a
⟦grasp of all the features Rust has to offer.⟧

In this chapter, we’ll cover:

- Unsafe Rust: How to opt out of some of Rust’s guarantees and take
  responsibility for manually upholding those guarantees
- Advanced traits: Associated types, default type parameters, fully qualified
  syntax, supertraits, and the newtype pattern in relation to traits
- Advanced types: More about the newtype pattern, type aliases, the never type,
  and dynamical
```

## S104

**Question**

```text
Why are string literals considered immutable?
```

**Gold span 1 of 1** `rust-book/src/ch04-01-what-is-ownership.md`

```text
the
text is hardcoded directly into the final executable.
```

Context, span between ⟦ and ⟧:

````text
kind of string _can_ be mutated:

```rust
{{#rustdoc_include ../listings/ch04-understanding-ownership/no-listing-01-can-mutate-string/src/main.rs:here}}
```

So, what’s the difference here? Why can `String` be mutated but literals
cannot? The difference is in how these two types deal with memory.

### Memory and Allocation

In the case of a string literal, we know the contents at compile time, so ⟦the
text is hardcoded directly into the final executable.⟧ This is why string
literals are fast and efficient. But these properties only come from the string
literal’s immutability. Unfortunately, we can’t put a blob of memory into the
binary for each piece of text whose size is unknown at compile time and whose
size might change while running the program.

With the `String` type, in order to support a mutable, growable piece of text,
we need to allocate
````

## S112

**Question**

```text
Which specific Rust crate implementation of the MCP library is used in the server examples, and what feature flag enables the reqwest-based streamable HTTP client transport in the rmcp crate?
```

**Gold span 1 of 2** `rmcp/examples/servers/README.md`

```text
mcp`: Rust implementation of the MCP server library
```

Context, span between ⟦ and ⟧:

````text
le servers_simple_auth_streamhttp

# Run the complex auth streamable HTTP server
cargo run -p mcp-server-examples --example servers_complex_auth_streamhttp
```

## Testing with MCP Inspector

Many of these servers can be tested using the MCP Inspector tool:
See [inspector](https://github.com/modelcontextprotocol/inspector)

## Dependencies

These examples use the following main dependencies:

- `r⟦mcp`: Rust implementation of the MCP server library⟧
- `tokio`: Asynchronous runtime
- `serde` and `serde_json`: For JSON serialization and deserialization
- `tracing` and `tracing-subscriber`: For logging
- `anyhow`: Error handling
- `axum`: Web framework for HTTP-based transports
- `tokio-util`: Utilities for async programming
- `schemars`: JSON Schema generation (used in elicitation examples)

## Common Module

The `common/` directory contains s
````

**Gold span 2 of 2** `rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
rmcp = { version = "0.5", features = ["transport-streamable-http-client-reqwest"] }
```

Context, span between ⟦ and ⟧:

````text
s transport allows you to choose your preferred HTTP client implementation
/// by implementing the [`StreamableHttpClient`] trait. The transport handles
/// session management, SSE streaming, and automatic reconnection.
///
/// # Usage
///
/// ## Using reqwest
///
/// ```rust,no_run
/// use rmcp::transport::StreamableHttpClientTransport;
///
/// // Enable the reqwest feature in Cargo.toml:
/// // ⟦rmcp = { version = "0.5", features = ["transport-streamable-http-client-reqwest"] }⟧
///
/// let transport = StreamableHttpClientTransport::from_uri("http://localhost:8000/mcp");
/// ```
///
/// ## Using a custom HTTP client
///
/// ```rust,no_run
/// use rmcp::transport::streamable_http_client::{
///     StreamableHttpClient,
///     StreamableHttpClientTransport,
///     StreamableHttpClientTransportConfig
/// };
/// use std::sync::Arc;
/// use std::collections::HashMap;
/// us
````

## S056

**Question**

```text
What does the documentation say about enum variants struct union fields in the context of Attributes?
```

**Gold span 1 of 1** `rust-reference/src/attributes.md`

```text
* [Enum] variants and [struct] and [union] fields accept outer attributes.
```

Context, span between ⟦ and ⟧:

```text
utes while [external blocks], [functions], [implementations], and [modules] accept inner attributes.
* Most [statements] accept outer attributes (see [Expression Attributes] for limitations on expression statements).
* [Block expressions] accept outer and inner attributes, but only when they are the outer expression of an [expression statement] or the final expression of another block expression.
⟦* [Enum] variants and [struct] and [union] fields accept outer attributes.⟧
* [Match expression arms][match expressions] accept outer attributes.
* [Generic lifetime or type parameter][generics] accept outer attributes.
* Expressions accept outer attributes in limited situations, see [Expression Attributes] for details.
* [Function][functions], [closure] and [function pointer] parameters accept outer attributes. This includes attributes on variadic parameters denoted wit
```

## S061

**Question**

```text
What does the documentation say about suitable purposes in the context of Our First Async Program?
```

**Gold span 1 of 1** `rust-book/src/ch17-01-futures-and-syntax.md`

```text
there, and they may be more suitable for your purposes.
```

Context, span between ⟦ and ⟧:

```text
tions
you’ll need, primarily from the [`futures`][futures-crate]<!-- ignore --> and
[`tokio`][tokio]<!-- ignore --> crates. The `futures` crate is an official home
for Rust experimentation for async code, and it’s actually where the `Future`
trait was originally designed. Tokio is the most widely used async runtime in
Rust today, especially for web applications. There are other great runtimes out
⟦there, and they may be more suitable for your purposes.⟧ We use the `tokio`
crate under the hood for `trpl` because it’s well tested and widely used.

In some cases, `trpl` also renames or wraps the original APIs to keep you
focused on the details relevant to this chapter. If you want to understand what
the crate does, we encourage you to check out [its source code][crate-source].
You’ll be able to see what crate each re-export comes from, and we’ve le
```

## S010

**Question**

```text
Which Model Context Protocol version introduced the standard HTTP headers and replaced the initialize handshake, and what issue or SEP governs tool name formats referenced in the warnings?
```

**Gold span 1 of 2** `rmcp/crates/rmcp/src/model.rs`

```text
First protocol version that requires SEP-2243 standard HTTP headers.
```

Context, span between ⟦ and ⟧:

```text
8"));
    pub const V_2025_11_25: Self = Self(Cow::Borrowed("2025-11-25"));
    pub const V_2025_06_18: Self = Self(Cow::Borrowed("2025-06-18"));
    pub const V_2025_03_26: Self = Self(Cow::Borrowed("2025-03-26"));
    pub const V_2024_11_05: Self = Self(Cow::Borrowed("2024-11-05"));

    /// The newest protocol version known to this SDK.
    pub const LATEST: Self = Self::V_2026_07_28;

    /// ⟦First protocol version that requires SEP-2243 standard HTTP headers.⟧
    pub const STANDARD_HEADERS: Self = Self::V_2026_07_28;

    /// First protocol version that replaced the `initialize` handshake with
    /// per-request `_meta` (SEP-2567).
    pub const NO_INITIALIZE: Self = Self::V_2026_07_28;

    /// The newest protocol version that still has an `initialize` handshake.
    ///
    /// From [`Self::NO_INITIALIZE`] onward the lifecycle moved into per-reques
```

**Gold span 2 of 2** `rmcp/crates/rmcp/src/handler/server/tool_name_validation.rs`

```text
See SEP: Specify Format for Tool Names (https://github.com/modelcontextprotocol/modelcontextprotocol/issues/986) for more details.
```

Context, span between ⟦ and ⟧:

```text
tr, warnings: &[String]) {
    tracing::warn!("Tool name validation warning for \"{}\":", name);
    for warning in warnings {
        tracing::warn!("  - {}", warning);
    }
    tracing::warn!("Tool registration will proceed, but this may cause compatibility issues.");
    tracing::warn!("Consider updating the tool name to conform to the MCP tool naming standard.");
    tracing::warn!(
        "⟦See SEP: Specify Format for Tool Names (https://github.com/modelcontextprotocol/modelcontextprotocol/issues/986) for more details.⟧"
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
mod tests {
    use super::*;

    #[test]
    fn test_valid_tool_names() {
   
```

## S051

**Question**

```text
What are the two kinds of declaration statements in Rust?
```

**Gold span 1 of 1** `rust-reference/src/statements.md`

```text
The two kinds of declaration statements are item declarations and `let` statements.
```

Context, span between ⟦ and ⟧:

```text
expression] or [function].

r[statement.kind]
Rust has two kinds of statement: [declaration statements](#declaration-statements) and [expression statements](#expression-statements).

r[statement.decl]
## Declaration statements

A *declaration statement* is one that introduces one or more *names* into the enclosing statement block. The declared names may denote new variables or new [items][item].

⟦The two kinds of declaration statements are item declarations and `let` statements.⟧

r[statement.item]
### Item declarations

r[statement.item.intro]
An *item declaration statement* has a syntactic form identical to an [item declaration][item] within a [module].

r[statement.item.scope]
Declaring an item within a statement block restricts its [scope] to the block containing the statement. The item is not given a [canonical path] nor are any sub-items it may declare.

r[statement
```

## S032

**Question**

```text
What are the performance implications of using trait objects compared to static dispatch?
```

**Gold span 1 of 2** `rust-book/src/ch18-02-trait-objects.md`

```text
This lookup incurs a runtime cost that doesn’t occur with static dispatch.
```

Context, span between ⟦ and ⟧:

```text
, the compiler emits code that at runtime will know which method to call.

When we use trait objects, Rust must use dynamic dispatch. The compiler doesn’t
know all the types that might be used with the code that’s using trait objects,
so it doesn’t know which method implemented on which type to call. Instead, at
runtime, Rust uses the pointers inside the trait object to know which method to
call. ⟦This lookup incurs a runtime cost that doesn’t occur with static dispatch.⟧
Dynamic dispatch also prevents the compiler from choosing to inline a method’s
code, which in turn prevents some optimizations, and Rust has some rules about
where you can and cannot use dynamic dispatch, called _dyn compatibility_. Those
rules are beyond the scope of this discussion, but you can read more about them
[in the reference][dyn-compatibility]<!-- ignore -->. However, we did get extra

```

**Gold span 2 of 2** `rust-book/src/ch18-02-trait-objects.md`

```text
Dynamic dispatch also prevents the compiler from choosing to inline a method’s
code, which in turn prevents some optimizations
```

Context, span between ⟦ and ⟧:

```text
When we use trait objects, Rust must use dynamic dispatch. The compiler doesn’t
know all the types that might be used with the code that’s using trait objects,
so it doesn’t know which method implemented on which type to call. Instead, at
runtime, Rust uses the pointers inside the trait object to know which method to
call. This lookup incurs a runtime cost that doesn’t occur with static dispatch.
⟦Dynamic dispatch also prevents the compiler from choosing to inline a method’s
code, which in turn prevents some optimizations⟧, and Rust has some rules about
where you can and cannot use dynamic dispatch, called _dyn compatibility_. Those
rules are beyond the scope of this discussion, but you can read more about them
[in the reference][dyn-compatibility]<!-- ignore -->. However, we did get extra
flexibility in the code that we wrote in Listing 18-5 and were able to support
in Listing 18-9, so it’s a trade-off to consider
```

## S011

**Question**

```text
What does the documentation say about lifetime parameters loop labels use in the context of Lifetimes and loop labels?
```

**Gold span 1 of 1** `rust-reference/src/tokens.md`

```text
Lifetime parameters and [loop labels] use LIFETIME_OR_LABEL tokens.
```

Context, span between ⟦ and ⟧:

````text
imes and loop labels

r[lex.token.life.syntax]
```grammar,lexer
LIFETIME_TOKEN ->
      RAW_LIFETIME
    | `'` IDENTIFIER_OR_KEYWORD !`'`

LIFETIME_OR_LABEL ->
      RAW_LIFETIME
    | `'` NON_KEYWORD_IDENTIFIER !`'`

RAW_LIFETIME ->
    `'r#` ^ IDENTIFIER_OR_KEYWORD !`'`

RESERVED_RAW_LIFETIME -> `'r#` (`_` | `crate` | `self` | `Self` | `super`) !(`'` | XID_Continue)
```

r[lex.token.life.intro]
⟦Lifetime parameters and [loop labels] use LIFETIME_OR_LABEL tokens.⟧ Any LIFETIME_TOKEN will be accepted by the lexer, and for example, can be used in macros.

r[lex.token.life.raw.intro]
A raw lifetime is like a normal lifetime, but its identifier is prefixed by `r#`. (Note that the `r#` prefix is not included as part of the actual lifetime.)

r[lex.token.life.raw.allowed]
Unlike a normal lifetime, a raw lifetime may be any strict or reserved keyword except the o
````

## S030

**Question**

```text
Why does the compiler allow passing a reference to a String where a string slice is expected?
```

**Gold span 1 of 1** `rust-book/src/ch08-02-strings.md`

```text
The reason we’re able to use `&s2` in the call to `add` is that the compiler
can coerce the `&String` argument into a `&str`.
```

Context, span between ⟦ and ⟧:

```text
operator.

First, `s2` has an `&`, meaning that we’re adding a reference of the second
string to the first string. This is because of the `s` parameter in the `add`
function: We can only add a string slice to a `String`; we can’t add two
`String` values together. But wait—the type of `&s2` is `&String`, not `&str`,
as specified in the second parameter to `add`. So, why does Listing 8-18
compile?

⟦The reason we’re able to use `&s2` in the call to `add` is that the compiler
can coerce the `&String` argument into a `&str`.⟧ When we call the `add` method,
Rust uses a deref coercion, which here turns `&s2` into `&s2[..]`. We’ll
discuss deref coercion in more depth in Chapter 15. Because `add` does not take
ownership of the `s` parameter, `s2` will still be a valid `String` after this
operation.

Second, we can see in the signature that `add` takes ownership of `self`
because `self` does _not_ have an `&`. This means `
```

## S039

**Question**

```text
What does the documentation say about project reproduced listing in the context of Clarifying Code with Iterator Adapters?
```

**Gold span 1 of 1** `rust-book/src/ch13-03-improving-our-io-project.md`

```text
project, which is reproduced here in Listing 13-21 as it was in Listing 12-19.
```

Context, span between ⟦ and ⟧:

````text
the value. If it returns `None`, it means
not enough arguments were given, and we return early with an `Err` value. We do
the same thing for the `file_path` value.

<!-- Old headings. Do not remove or links may break. -->

<a id="making-code-clearer-with-iterator-adapters"></a>

### Clarifying Code with Iterator Adapters

We can also take advantage of iterators in the `search` function in our I/O
⟦project, which is reproduced here in Listing 13-21 as it was in Listing 12-19.⟧

<Listing number="13-21" file-name="src/lib.rs" caption="The implementation of the `search` function from Listing 12-19">

```rust,ignore
{{#rustdoc_include ../listings/ch12-an-io-project/listing-12-19/src/lib.rs:ch13}}
```

</Listing>

We can write this code in a more concise way using iterator adapter methods.
Doing so also lets us avoid having a mutable intermediate `results` vector. The
funct
````

## S138

**Question**

```text
What happens when the declared content length exceeds the maximum allowed limit in the bounded body reader function?
```

**Gold span 1 of 1** `rmcp/crates/rmcp/src/transport/common/client_side_http.rs`

```text
if content_length.is_some_and(|length| length > max_size as u64) {
        return Err(StreamableHttpError::ResponseBodyTooLarge { max_size });
    }
```

Context, span between ⟦ and ⟧:

```text
tes before retaining them; a length hint can reject a body early,
/// but never replaces the streamed check or determines allocation size.
pub(super) async fn read_bounded_body<S, E>(
    stream: S,
    content_length: Option<u64>,
    max_size: usize,
) -> Result<Vec<u8>, StreamableHttpError<E>>
where
    S: Stream<Item = Result<Bytes, E>>,
    E: std::error::Error + Send + Sync + 'static,
{
    ⟦if content_length.is_some_and(|length| length > max_size as u64) {
        return Err(StreamableHttpError::ResponseBodyTooLarge { max_size });
    }⟧

    futures::pin_mut!(stream);
    let mut body = Vec::new();
    while let Some(chunk) = stream
        .try_next()
        .await
        .map_err(StreamableHttpError::Client)?
    {
        if chunk.len() > max_size - body.len() {
            return Err(StreamableHttpError::ResponseBodyTooLarge { max_size });
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

/// Read at 
```

## S094

**Question**

```text
How does the `enumerate` method affect the data structure yielded by an iterator?
```

**Gold span 1 of 1** `rust-book/src/ch19-01-all-the-places-for-patterns.md`

```text
We adapt an iterator using the `enumerate` method so that it produces a value
and the index for that value, placed into a tuple.
```

Context, span between ⟦ and ⟧:

````text
eak
apart, a tuple as part of the `for` loop.


<Listing number="19-5" caption="Using a pattern in a `for` loop to destructure a tuple">

```rust
{{#rustdoc_include ../listings/ch19-patterns-and-matching/listing-19-05/src/main.rs:here}}
```

</Listing>

The code in Listing 19-5 will print the following:


```console
{{#include ../listings/ch19-patterns-and-matching/listing-19-05/output.txt}}
```

⟦We adapt an iterator using the `enumerate` method so that it produces a value
and the index for that value, placed into a tuple.⟧ The first value produced is
the tuple `(0, 'a')`. When this value is matched to the pattern `(index,
value)`, index will be `0` and value will be `'a'`, printing the first line of
the output.


### Function Parameters

Function parameters can also be patterns. The code in Listing 19-6, which
declares a function named `foo` that takes one parameter named `x` of type
`i32`, should by now look famil
````

## S019

**Question**

```text
What kind of language construct can accept outer attributes, and what can happen during a method call when multiple candidates are found for it?
```

**Gold span 1 of 2** `rust-reference/src/attributes.md`

```text
Expressions accept outer attributes in limited situations, see [Expression Attributes] for details.
```

Context, span between ⟦ and ⟧:

```text
lock expressions] accept outer and inner attributes, but only when they are the outer expression of an [expression statement] or the final expression of another block expression.
* [Enum] variants and [struct] and [union] fields accept outer attributes.
* [Match expression arms][match expressions] accept outer attributes.
* [Generic lifetime or type parameter][generics] accept outer attributes.
* ⟦Expressions accept outer attributes in limited situations, see [Expression Attributes] for details.⟧
* [Function][functions], [closure] and [function pointer] parameters accept outer attributes. This includes attributes on variadic parameters denoted with `...` in function pointers and [external blocks][variadic functions].
* [Inline assembly] template strings and operands accept outer attributes. Only certain attributes are accepted semantically; for details, see [asm.attributes.supported-attri
```

**Gold span 2 of 2** `rust-reference/src/expressions/method-call-expr.md`

```text
If this results in multiple possible candidates, then it is an error, and the receiver must be [converted][disambiguate call] to an appropriate receiver type to make the method call.
```

Context, span between ⟦ and ⟧:

````text
ait method is found before the struct's `&mut self` method is found.
>
> ```rust
> struct Foo {}
>
> trait Bar {
>   fn bar(&self);
> }
>
> impl Foo {
>   fn bar(&mut self) {
>     println!("In struct impl!")
>   }
> }
>
> impl Bar for Foo {
>   fn bar(&self) {
>     println!("In trait impl!")
>   }
> }
>
> fn main() {
>   let mut f = Foo{};
>   f.bar();
> }
> ```

r[expr.method.ambiguous-target]
⟦If this results in multiple possible candidates, then it is an error, and the receiver must be [converted][disambiguate call] to an appropriate receiver type to make the method call.⟧

r[expr.method.receiver-constraints]
This process does not take into account the mutability or lifetime of the receiver, or whether a method is `unsafe`. Once a method is looked up, if it can't be called for one (or more) of those reasons, the result is a compiler error.

r[expr.method.ambiguous-search]
If a step is reached where there is more than one possible method, such as where generic metho
````

## S099

**Question**

```text
What does the documentation say about change names out scope in the context of Packages, Crates, and Modules?
```

**Gold span 1 of 1** `rust-book/src/ch07-00-managing-growing-projects-with-packages-crates-and-modules.md`

```text
change which names are in or out of scope.
```

Context, span between ⟦ and ⟧:

```text
ep in your head.

A related concept is scope: The nested context in which code is written has a
set of names that are defined as “in scope.” When reading, writing, and
compiling code, programmers and compilers need to know whether a particular
name at a particular spot refers to a variable, function, struct, enum, module,
constant, or other item and what that item means. You can create scopes and
⟦change which names are in or out of scope.⟧ You can’t have two items with the
same name in the same scope; tools are available to resolve name conflicts.

Rust has a number of features that allow you to manage your code’s
organization, including which details are exposed, which details are private,
and what names are in each scope in your programs. These features, sometimes
collectively referred to as the _module system_, include:

* **Pac
```

## S137

**Question**

```text
What does the documentation say about well create own traits chapter in the context of Adding Functionality with Derived Traits?
```

**Gold span 1 of 1** `rust-book/src/ch05-02-example-structs.md`

```text
well as how to create your own traits in Chapter 10.
```

Context, span between ⟦ and ⟧:

```text
 macro can be really helpful when you’re trying to
figure out what your code is doing!

In addition to the `Debug` trait, Rust has provided a number of traits for us
to use with the `derive` attribute that can add useful behavior to our custom
types. Those traits and their behaviors are listed in [Appendix C][app-c]<!--
ignore -->. We’ll cover how to implement these traits with custom behavior as
⟦well as how to create your own traits in Chapter 10.⟧ There are also many
attributes other than `derive`; for more information, see [the “Attributes”
section of the Rust Reference][attributes].

Our `area` function is very specific: It only computes the area of rectangles.
It would be helpful to tie this behavior more closely to our `Rectangle` struct
because it won’t work with any other type. Let’s look at how we can continue to
refactor this code 
```

## S086

**Question**

```text
What types of entities can serve as the parent for `self` when it appears as the last segment of a path?
```

**Gold span 1 of 1** `rust-reference/src/paths.md`

```text
The preceding path must resolve to a [module], [enumeration], or [trait].
```

Context, span between ⟦ and ⟧:

````text
hs.qualifiers.mod-self.intro]
`self` resolves the path relative to the current module.

r[paths.qualifiers.mod-self.restriction]
`self` may only be used as the first segment of a path (without a preceding `::`) or as the last segment (preceded by `::`).

r[paths.qualifiers.mod-self.trailing]
When `self` appears as the last segment of a path, it refers to the entity named by the preceding segment. ⟦The preceding path must resolve to a [module], [enumeration], or [trait].⟧

```rust
mod m {
    pub enum E { V1 }
    pub trait Tr {}
    pub(in crate::m::self) fn g() {} // OK: Modules can be parents of `self`.
}
type Ty = m::E::self; // OK: Enumerations can be parents of `self`.
fn f<T: m::Tr::self>() {} // OK: Traits can be parents of `self`.
# fn main() { let _: Ty = m::E::V1; }
```

```rust,compile_fail,E0223
struct S;
type Ty = S::self; // ERROR: Structs cannot be
````

## S053

**Question**

```text
How are raw pointers evaluated when determining equality?
```

**Gold span 1 of 1** `rust-reference/src/types/pointer.md`

```text
When comparing raw pointers they are compared by their address, rather than by what they point to.
```

Context, span between ⟦ and ⟧:

```text
 the lifecycle of any other value.

r[type.pointer.raw.safety]
Dereferencing a raw pointer is an [`unsafe` operation].

This can also be used to convert a raw pointer to a reference by reborrowing it (`&*` or `&mut *`). Raw pointers are generally discouraged; they exist to support interoperability with foreign code, and writing performance-critical or low-level functions.

r[type.pointer.raw.cmp]
⟦When comparing raw pointers they are compared by their address, rather than by what they point to.⟧ When comparing raw pointers to [dynamically sized types] they also have their additional data compared.

r[type.pointer.raw.constructor]
Raw pointers can be created directly using `&raw const` for `*const` pointers and `&raw mut` for `*mut` pointers.

r[type.pointer.smart]
## Smart pointers

The standard library contains additional 'smart pointer' types beyond references and raw pointers.

r[type
```

## S041

**Question**

```text
How do you assert that the obligations for an unsafe attribute have been met?
```

**Gold span 1 of 1** `rust-reference/src/attributes.md`

```text
To assert these have been, the attribute is wrapped in `unsafe(..)`, e.g. `#[unsafe(no_mangle)]`.
```

Context, span between ⟦ and ⟧:

```text
by the attribute. Attributes other than macro attributes also allow the input to be an equals sign (`=`) followed by an expression. See the [meta item syntax](#meta-item-attribute-syntax) below for more details.

r[attributes.safety]
An attribute may be unsafe to apply. To avoid undefined behavior when using these attributes, certain obligations that cannot be checked by the compiler must be met. ⟦To assert these have been, the attribute is wrapped in `unsafe(..)`, e.g. `#[unsafe(no_mangle)]`.⟧

The following attributes are unsafe:

* [`export_name`]
* [`link_section`]
* [`naked`]
* [`no_mangle`]

r[attributes.kind]
Attributes can be classified into the following kinds:

* [Built-in attributes]
* [Proc macro attributes][attribute macros]
* [Derive macro helper attributes]
* [Tool attributes](#tool-attributes)

r[attributes.allowed-position]
Attributes may be applied to many forms in the
```

## S023

**Question**

```text
What does the documentation say about assertion serves example format typical in the context of Structuring Test Functions?
```

**Gold span 1 of 1** `rust-book/src/ch11-01-writing-tests.md`

```text
assertion serves as an example of the format for a typical test.
```

Context, span between ⟦ and ⟧:

````text
function, so the test
runner knows to treat this function as a test. We might also have non-test
functions in the `tests` module to help set up common scenarios or perform
common operations, so we always need to indicate which functions are tests.

The example function body uses the `assert_eq!` macro to assert that `result`,
which contains the result of calling `add` with 2 and 2, equals 4. This
⟦assertion serves as an example of the format for a typical test.⟧ Let’s run it
to see that this test passes.

The `cargo test` command runs all tests in our project, as shown in Listing
11-2.

<Listing number="11-2" caption="The output from running the automatically generated test">

```console
{{#include ../listings/ch11-writing-automated-tests/listing-11-01/output.txt}}
```

</Listing>

Cargo compiled and ran the test. We see the line `running 1 test`. The ne
````

## S091

**Question**

```text
What is the default maximum JSON response size enforced by the built-in Streamable HTTP clients, and which structure handles requests that open long-lived notification subscriptions?
```

**Gold span 1 of 2** `rmcp/crates/rmcp/src/transport/streamable_http_client.rs`

```text
The defaults are 16 MiB per SSE event, 16 MiB per JSON response, and 64 KiB
/// per HTTP diagnostic pre
```

Context, span between ⟦ and ⟧:

```text
or)) => error.error,
        _ => ErrorData::invalid_request(
            format!("server/discover rejected with HTTP {status}: {body}"),
            None,
        ),
    };
    Some(StreamableHttpPostResponse::Json(
        ServerJsonRpcMessage::error(error, Some(request.id.clone())),
        None,
    ))
}

/// Byte limits enforced by the built-in Streamable HTTP clients before parsing.
///
/// ⟦The defaults are 16 MiB per SSE event, 16 MiB per JSON response, and 64 KiB
/// per HTTP diagnostic pre⟧fix. JSON bodies above their limit are rejected;
/// non-JSON and unchallenged 401/403 error bodies are truncated, preserving
/// legacy discovery fallback where applicable. A zero JSON limit accepts only
/// empty bodies, while a zero diagnostic limit skips the body. For compressed
/// responses, body limits count the decompressed bytes yielded by the HTTP
/// backend, not total memory usage.
#[d
```

**Gold span 2 of 2** `rmcp/crates/rmcp/src/model.rs`

```text
Request that opens a long-lived notification subscription.
```

Context, span between ⟦ and ⟧:

```text
 protocol-level request metadata.
    pub fn with_meta(mut self, meta: RequestMetaObject) -> Self {
        self.meta = Some(meta);
        self
    }
}

impl RequestParamsMeta for SubscriptionsListenRequestParams {
    fn meta(&self) -> Option<&RequestMetaObject> {
        self.meta.as_ref()
    }

    fn meta_mut(&mut self) -> &mut Option<RequestMetaObject> {
        &mut self.meta
    }
}

/// ⟦Request that opens a long-lived notification subscription.⟧
pub type SubscriptionsListenRequest =
    Request<SubscriptionsListenRequestMethod, SubscriptionsListenRequestParams>;

const SUBSCRIPTION_ID_META_KEY: &str = "io.modelcontextprotocol/subscriptionId";

/// Metadata on the final result of a `subscriptions/listen` request.
#[derive(Debug, Serialize, Clone, PartialEq)]
#[serde(transparent)]
#[non_exhaustive]
pub struct SubscriptionsListenResultMeta(
```

## S106

**Question**

```text
What configuration options or components are available in rmcp transport modules for handling OAuth2 credentials and configuring a Streamable HTTP server?
```

**Gold span 1 of 2** `rmcp/crates/rmcp/src/transport/auth.rs`

```text
Trait for storing and retrieving OAuth2 credentials
```

Context, span between ⟦ and ⟧:

```text
is value releases the guard.
#[must_use = "dropping the guard releases refresh coordination"]
pub struct CredentialRefreshGuard {
    _guard: Box<dyn Send>,
}

impl CredentialRefreshGuard {
    /// Wrap a guard whose lifetime coordinates access to the stored credentials.
    pub fn new(guard: impl Send + 'static) -> Self {
        Self {
            _guard: Box::new(guard),
        }
    }
}

/// ⟦Trait for storing and retrieving OAuth2 credentials⟧
///
/// Implementations of this trait can provide custom storage backends
/// for OAuth2 credentials, such as file-based storage, keychain integration,
/// or database storage.
///
/// Return [`AuthError::CredentialStoreError`] for backend or locking failures
/// so they remain distinct from errors requiring reauthorization.
#[async_trait]
pub trait CredentialStore: Send + Sync {
    async fn loa
```

**Gold span 2 of 2** `rmcp/crates/rmcp/src/transport/streamable_http_server/tower.rs`

```text
pub struct StreamableHttpServerConfig {
```

Context, span between ⟦ and ⟧:

```text
    *self.0
    }
}

impl From<BoxResponse> for ErrorResponse {
    fn from(response: BoxResponse) -> Self {
        Self(Box::new(response))
    }
}

type HttpResult<T> = Result<T, ErrorResponse>;
type RestoreResultSender = tokio::sync::watch::Sender<Option<bool>>;
type PendingRestores = Arc<tokio::sync::RwLock<HashMap<SessionId, RestoreResultSender>>>;

#[non_exhaustive]
#[derive(Debug, Clone)]
⟦pub struct StreamableHttpServerConfig {⟧
    /// The ping message duration for SSE connections.
    pub sse_keep_alive: Option<Duration>,
    /// The retry interval for SSE priming events.
    pub sse_retry: Option<Duration>,
    /// If true, the server will create a session for each request and keep it alive.
    /// When enabled, SSE priming events are sent to enable client reconnection.
    ///
    /// Only applies to legacy protocol
```

## S060

**Question**

```text
What does the documentation say about code point surrogate in the context of Character type?
```

**Gold span 1 of 1** `rust-reference/src/types/char.md`

```text
, a code point that is not a surrogate).
```

Context, span between ⟦ and ⟧:

````text
r[type.char]
# Character type

r[type.char.intro]
The `char` type represents a single [Unicode scalar value] (i.e.⟦, a code point that is not a surrogate).⟧

> [!EXAMPLE]
> ```rust
> let c: char = 'a';
> let emoji: char = '😀';
> let unicode: char = '\u{1F600}';
> ```

> [!NOTE]
> See [the standard library docs][`char`] for information on the impls of the `char` type.

r[type.char.value]
A value of type `char` is represented as a 32-bit unsigned word in the 0x0000 to 0xD7FF or 0xE000 to 0x10FFFF range. It is immediate [undefined behavior] to create a 
````

## S097

**Question**

```text
What is the default value for the default_ttl field in ClientCacheConfig?
```

**Gold span 1 of 1** `rmcp/crates/rmcp/src/service/client/cache.rs`

```text
The default is zero, which leaves such responses immediately stale.
```

Context, span between ⟦ and ⟧:

```text
ion. Private responses are additionally
/// partitioned by `private_partition`; changing the partition drops every
/// private entry while preserving public entries.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ClientCacheConfig {
    /// Enables cache reads and writes.
    pub enabled: bool,
    /// TTL used when a backwards-compatible server omits `ttlMs`.
    ///
    /// ⟦The default is zero, which leaves such responses immediately stale.⟧
    pub default_ttl: Duration,
    /// Upper bound applied to both server-provided and default TTLs.
    pub max_ttl: Duration,
    /// Stable opaque identity for the current authorization context.
    ///
    /// A single-principal client may leave this unset because each client owns
    /// its own in-memory store. Gateways or clients that change principals on an
    /// existing connection sho
```

## S044

**Question**

```text
What does the documentation say about actor particularly tricky scene in the context of Testing with Mock Objects?
```

**Gold span 1 of 1** `rust-book/src/ch15-05-interior-mutability.md`

```text
for an actor to do a particularly tricky scene.
```

Context, span between ⟦ and ⟧:

```text
="a-use-case-for-interior-mutability-mock-objects"></a>

#### Testing with Mock Objects

Sometimes during testing a programmer will use a type in place of another type,
in order to observe particular behavior and assert that it’s implemented
correctly. This placeholder type is called a _test double_. Think of it in the
sense of a stunt double in filmmaking, where a person steps in and substitutes
⟦for an actor to do a particularly tricky scene.⟧ Test doubles stand in for other
types when we’re running tests. _Mock objects_ are specific types of test
doubles that record what happens during a test so that you can assert that the
correct actions took place.

Rust doesn’t have objects in the same sense as other languages have objects,
and Rust doesn’t have mock object functionality built into the standard library
as some other languages do. 
```

## S018

**Question**

```text
What error is returned during resource token validation if the authorization_details field is present and not empty?
```

**Gold span 1 of 1** `rmcp/crates/rmcp/src/transport/auth/enterprise.rs`

```text
return Err(invalid("authorization_details is not supported"));
```

Context, span between ⟦ and ⟧:

```text
   .map_err(|_| invalid("malformed ID-JAG header"))?;
        let claims: IdJagClaims = serde_json::from_slice(&decode(payload)?)
            .map_err(|_| invalid("malformed ID-JAG claims"))?;
        if [&self.authorization_details, &claims.authorization_details]
            .into_iter()
            .any(|details| details.as_ref().is_some_and(|details| !details.is_empty()))
        {
            ⟦return Err(invalid("authorization_details is not supported"));⟧
        }
        if header.alg.trim().is_empty()
            || header.alg.eq_ignore_ascii_case("none")
            || header.typ.as_deref() != Some("oauth-id-jag+jwt")
            || claims.iss != request.idp.issuer
            || !claims.aud.is_exact(&request.resource_as.issuer)
            || claims.client_id != request.resource_as.client_id
            || claims.sub.trim().is_empty()
       
```

## S033

**Question**

```text
What are the struct definitions provided for handling the result of an elicitation request and for specifying notification categories opted into on a subscriptions/listen stream?
```

**Gold span 1 of 2** `rmcp/crates/rmcp/src/model.rs`

```text
/// The result returned by a client in response to an elicitation request.
```

Context, span between ⟦ and ⟧:

```text
ationParams { meta, .. } => meta.as_ref(),
            ElicitRequestParams::UrlElicitationParams { meta, .. } => meta.as_ref(),
        }
    }
    fn meta_mut(&mut self) -> &mut Option<RequestMetaObject> {
        match self {
            ElicitRequestParams::FormElicitationParams { meta, .. } => meta,
            ElicitRequestParams::UrlElicitationParams { meta, .. } => meta,
        }
    }
}

⟦/// The result returned by a client in response to an elicitation request.⟧
///
/// Contains the user's decision (accept/decline/cancel) and optionally their input data
/// if they chose to accept the request.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
pub struct ElicitResult {
    /// The user's decision on how to handle the elicitation re
```

**Gold span 2 of 2** `rmcp/crates/rmcp/src/model.rs`

```text
/// Notification categories a client opts in to on a `subscriptions/listen` stream.
```

Context, span between ⟦ and ⟧:

```text
  meta: None,
        }
    }
}

/// Notification sent when a subscribed resource is updated
pub type ResourceUpdatedNotification =
    Notification<ResourceUpdatedNotificationMethod, ResourceUpdatedNotificationParam>;

// =============================================================================
// SUBSCRIPTIONS
// =============================================================================

⟦/// Notification categories a client opts in to on a `subscriptions/listen` stream.⟧
#[derive(Debug, Default, Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[non_exhaustive]
pub struct SubscriptionFilter {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemars", schemars(with = "bool"))]
    pub tools_list_changed: Option<bool>,
    #[serd
```

## S068

**Question**

```text
What happens to the cached tool list when a change notification is processed?
```

**Gold span 1 of 1** `rmcp/crates/rmcp/src/handler/client.rs`

```text
The client's cached `tools/list` response is invalidated on either
        /// path.
```

Context, span between ⟦ and ⟧:

```text
erBuilder::tools_list_changed),
        /// then read the notifications from the returned subscription.
        /// Notifications routed to a subscription are not delivered to this
        /// callback, so it mainly sees notifications without a matching
        /// subscription: from servers on earlier protocol versions, or from
        /// servers that send them unscoped.
        ///
        /// ⟦The client's cached `tools/list` response is invalidated on either
        /// path.⟧ See `examples/clients/src/subscriptions_streamhttp.rs`.
        fn on_tool_list_changed(
            &self,
            context: NotificationContext<RoleClient>,
        ) -> impl Future<Output = ()> + MaybeSendFuture + '_ {
            std::future::ready(())
        }
        /// Called for a `notifications/prompts/list_changed` notification that is
        /// not routed to a [`Subscription`](c
```

## S042

**Question**

```text
How does the resolution of `use` paths differ between the 2015 and 2018 editions of Rust?
```

**Gold span 1 of 1** `rust-reference/src/items/use-declarations.md`

```text
In the 2015 edition, `use` paths are relative to the crate root.
```

Context, span between ⟦ and ⟧:

````text
 following illustrates creating bindings for the same name in two namespaces:

```rust
mod stuff {
    pub struct Foo(pub i32);
}

// Imports the `Foo` type and the `Foo` constructor.
use stuff::Foo;

fn example() {
    let ctor = Foo; // Uses `Foo` from the value namespace.
    let x: Foo = ctor(123); // Uses `Foo` From the type namespace.
}
```

r[items.use.path.edition2018]
> [!EDITION-2018]
> ⟦In the 2015 edition, `use` paths are relative to the crate root.⟧ For example:
>
> ```rust,edition2015
> mod foo {
>     pub mod example { pub mod iter {} }
>     pub mod baz { pub fn foobaz() {} }
> }
> mod bar {
>     // Resolves `foo` from the crate root.
>     use foo::example::iter;
>     // The `::` prefix explicitly resolves `foo`
>     // from the crate root.
>     use ::foo::baz::foobaz;
> }
>
> # fn main() {}
> ```
>
> The 2015 edition does not allow 
````

## S148

**Question**

```text
In what context is the `$crate` identifier permitted to appear as the initial segment of a path?
```

**Gold span 1 of 1** `rust-reference/src/paths.md`

```text
[`$crate`] is only used within [macro transcribers], and can only be used as the first segment, without a preceding `::`.
```

Context, span between ⟦ and ⟧:

````text
`

r[paths.qualifiers.crate.intro]
`crate` resolves the path relative to the current crate.

r[paths.qualifiers.crate.allowed-positions]
`crate` can only be used as the first segment, without a preceding `::`.

```rust
fn foo() {}
mod a {
    fn bar() {
        crate::foo();
    }
}
# fn main() {}
```

r[paths.qualifiers.macro-crate]
### `$crate`

r[paths.qualifiers.macro-crate.allowed-positions]
⟦[`$crate`] is only used within [macro transcribers], and can only be used as the first segment, without a preceding `::`.⟧

r[paths.qualifiers.macro-crate.hygiene]
[`$crate`] will expand to a path to access items from the top level of the crate where the macro is defined, regardless of which crate the macro is invoked.

```rust
pub fn increment(x: u32) -> u32 {
    x + 1
}

#[macro_export]
macro_rules! inc {
    ($x:expr) => ( $crate::increment($x) )
}
# fn main() { }
```

r[paths.canonical]
## Canonical paths

r[pat
````

## S119

**Question**

```text
What does the documentation say about needs async function itself await in the context of Building Our Own Async Abstractions?
```

**Gold span 1 of 1** `rust-book/src/ch17-03-more-futures.md`

```text
- It needs to be an async function itself so we can await it.
```

Context, span between ⟦ and ⟧:

````text
 how we would expect this `timeout` to work with a slow
future.

<Listing number="17-18" caption="Using our imagined `timeout` to run a slow operation with a time limit" file-name="src/main.rs">

```rust,ignore,does_not_compile
{{#rustdoc_include ../listings/ch17-async-await/listing-17-18/src/main.rs:here}}
```

</Listing>

Let’s implement this! To begin, let’s think about the API for `timeout`:

⟦- It needs to be an async function itself so we can await it.⟧
- Its first parameter should be a future to run. We can make it generic to allow
  it to work with any future.
- Its second parameter will be the maximum time to wait. If we use a `Duration`,
  that will make it easy to pass along to `trpl::sleep`.
- It should return a `Result`. If the future completes successfully, the
  `Result` will be `Ok` with the value produced by the future. If the timeout
````

## S071

**Question**

```text
What method is used to populate instructions on an InitializeResult instance?
```

**Gold span 1 of 1** `rmcp/crates/rmcp/src/model.rs`

```text
/// Set instructions on this result.
    pub fn with_instructions(mut self, instructions: impl Into<String>) -> Self {
```

Context, span between ⟦ and ⟧:

```text
esult {
    /// Create a new `InitializeResult` with default protocol version and the given capabilities.
    pub fn new(capabilities: ServerCapabilities) -> Self {
        Self {
            protocol_version: ProtocolVersion::default(),
            capabilities,
            server_info: Implementation::from_build_env(),
            instructions: None,
            meta: None,
        }
    }

    ⟦/// Set instructions on this result.
    pub fn with_instructions(mut self, instructions: impl Into<String>) -> Self {⟧
        self.instructions = Some(instructions.into());
        self
    }

    /// Set the server info on this result.
    pub fn with_server_info(mut self, server_info: Implementation) -> Self {
        self.server_info = server_info;
        self
    }

    /// Set the protocol version on this result.
    pub fn with_protocol_version(mut self, protocol_version: ProtocolVersion) -> Self {
      
```

## S122

**Question**

```text
What error message is produced when the authorization server definitively rejects the refresh token?
```

**Gold span 1 of 1** `rmcp/crates/rmcp/src/transport/auth.rs`

```text
#[error("OAuth refresh token was rejected: {0}")]
```

Context, span between ⟦ and ⟧:

```text
ange failed: {0}")]
    TokenExchangeFailed(String),

    /// The refresh attempt failed without a definitive refresh-token rejection.
    ///
    /// Callers may retry this error because it includes transient request and provider failures.
    #[error("OAuth token refresh failed: {0}")]
    TokenRefreshFailed(String),

    /// The authorization server definitively rejected the refresh token.
    ⟦#[error("OAuth refresh token was rejected: {0}")]⟧
    TokenRefreshRejected(String),

    #[error("OAuth credential store failed: {0}")]
    CredentialStoreError(String),

    #[error("HTTP error: {0}")]
    HttpError(#[from] reqwest::Error),

    #[error("OAuth error: {0}")]
    OAuthError(String),

    #[error("Metadata error: {0}")]
    MetadataError(String),

    /// An OAuth discovery request failed before usable metadata could be read.
    
```

## S131

**Question**

```text
What determines the resulting data type of a match construct?
```

**Gold span 1 of 1** `rust-reference/src/expressions/match-expr.md`

```text
The type of the overall `match` expression is the [least upper bound] of the individual match arms.
```

Context, span between ⟦ and ⟧:

````text
ge Pattern], not a [Range Expression]. Thus, only those types of ranges supported by range patterns can be used in match arms.

r[expr.match.or-patterns-restriction]
Every binding in each `|` separated pattern must appear in all of the patterns in the arm.

r[expr.match.binding-restriction]
Every binding of the same name must have the same type, and have the same binding mode.

r[expr.match.type]
⟦The type of the overall `match` expression is the [least upper bound] of the individual match arms.⟧

r[expr.match.empty]
If there are no match arms, then the `match` expression is [diverging] and the type is [`!`].

> [!EXAMPLE]
> ```rust
> enum Empty {}
>
> fn diverging_match_no_arms(e: Empty) -> ! {
>     match e {}
> }
> ```


r[expr.match.diverging]
If either the scrutinee expression or all of the match arms diverge, then the entire `match` expression also diverges.

r[expr.match.guard]
## 
````
