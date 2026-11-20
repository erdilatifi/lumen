# Gold span validation, practice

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

## P001

**Question**

```text
What does the documentation say about macro reexports ambiguous shadow textual in the context of fn main() {}?
```

**Gold span 1 of 1** `rust-reference/src/names/name-resolution.md`

```text
Macro reexports are ambiguous when they would shadow a textual macro candidate for the same name in an [outer scope].
```

Context, span between ⟦ and ⟧:

````text
mod glob {
>     pub const AMBIG: u8 = 1;
> }
>
> mod outer {
>     pub const AMBIG: u8 = 2;
> }
>
> use outer::AMBIG;
>
> const C: () = {
>     use glob::*;
>     assert!(AMBIG == 1);
>     //      ^---- This `AMBIG` is resolved during primary resolution.
> };
> ```

r[names.resolution.expansion.imports.ambiguity.path-vs-textual-macro]
Names may not be resolved through ambiguous macro reexports. ⟦Macro reexports are ambiguous when they would shadow a textual macro candidate for the same name in an [outer scope].⟧

```rust,compile_fail,E0659
// Textual macro candidate.
macro_rules! ambig {
    () => {}
}

// Path-based macro candidate.
macro_rules! path_based {
    () => {}
}

pub fn f() {
    // This reexport of the `path_based` macro definition
    // as `ambig` may not shadow the `ambig` macro definition
    // which is resolved via textual macro scope.
    use path_based as ambig;
    ambig!(); // ERRO
````

## P002

**Question**

```text
What is the purpose of the add_offline_access_if_supported function according to SEP-2207?
```

**Gold span 1 of 1** `rmcp/crates/rmcp/src/transport/auth.rs`

```text
SEP-2207: when the AS advertises `offline_access` in `scopes_supported`, append
    /// it so OIDC-flavored Authorization Servers will issue refresh tokens.
```

Context, span between ⟦ and ⟧:

```text
  if !accumulated.is_empty() {
            return Self::dedup_scopes(accumulated);
        }

        if let Some(metadata) = &self.metadata
            && let Some(scopes_supported) = &metadata.scopes_supported
            && !scopes_supported.is_empty()
        {
            return scopes_supported.clone();
        }

        default_scopes.iter().map(|s| s.to_string()).collect()
    }

    /// ⟦SEP-2207: when the AS advertises `offline_access` in `scopes_supported`, append
    /// it so OIDC-flavored Authorization Servers will issue refresh tokens.⟧
    fn add_offline_access_if_supported(&self, scopes: &mut Vec<String>) {
        if scopes.is_empty() || scopes.iter().any(|s| s == "offline_access") {
            return;
        }
        if let Some(metadata) = &self.metadata
            && let Some(supported) = &metadata.scopes_supported
            && supported.iter().any(|s| s == "offline_access")
        {
            scopes.push("offline
```

## P003

**Question**

```text
What does the documentation say about descriptions textual literal expressions below in the context of Escapes?
```

**Gold span 1 of 1** `rust-reference/src/expressions/literal-expr.md`

```text
The descriptions of textual literal expressions below make use of several forms of _escape_.
```

Context, span between ⟦ and ⟧:

```text
presentation_ of a token is the sequence of characters from the input which matched the token's production in a *Lexer* grammar snippet.

> [!NOTE]
> This string representation never includes a character `U+000D` (CR) immediately followed by `U+000A` (LF): this pair would have been previously transformed into a single `U+000A` (LF).

r[expr.literal.escape]
## Escapes

r[expr.literal.escape.intro]
⟦The descriptions of textual literal expressions below make use of several forms of _escape_.⟧

r[expr.literal.escape.sequence]
Each form of escape is characterised by:
 * an _escape sequence_: a sequence of characters, which always begins with `U+005C` (`\`)
 * an _escaped value_: either a single character or an empty sequence of characters

In the definitions of escapes below:
 * An _octal digit_ is any of the characters in the range \[`0`-`7`].
 * A _hexadecimal digit_ is any of the cha
```

## P004

**Question**

```text
What does the documentation say about remaining methods scope looked up in the context of assert!(1.14 < log_pi && log_pi < 1.15)?
```

**Gold span 1 of 1** `rust-reference/src/expressions/method-call-expr.md`

```text
Then all remaining methods in scope are looked up.
```

Context, span between ⟦ and ⟧:

````text
inally `&mut [i32]`.

r[expr.method.candidate-search]
Then, for each candidate type `T`, search for a [visible] method with a receiver of that type in the following places:

1. `T`'s inherent methods (methods implemented directly on `T`).
1. Any of the methods provided by a [visible] trait implemented by `T`. If `T` is a type parameter, methods provided by trait bounds on `T` are looked up first. ⟦Then all remaining methods in scope are looked up.⟧

> [!NOTE]
> The lookup is done for each type in order, which can occasionally lead to surprising results. The below code will print "In trait impl!", because `&self` methods are looked up first, the trait method is found before the struct's `&mut self` method is found.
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
>     println!("In str
````

## P005

**Question**

```text
What does the documentation say about assert results expect in the context of How to Write Tests?
```

**Gold span 1 of 1** `rust-book/src/ch11-01-writing-tests.md`

```text
- Assert that the results are what you expect.
```

Context, span between ⟦ and ⟧:

```text
## How to Write Tests

_Tests_ are Rust functions that verify that the non-test code is functioning in
the expected manner. The bodies of test functions typically perform these three
actions:

- Set up any needed data or state.
- Run the code you want to test.
⟦- Assert that the results are what you expect.⟧

Let’s look at the features Rust provides specifically for writing tests that
take these actions, which include the `test` attribute, a few macros, and the
`should_panic` attribute.

<!-- Old headings. Do not remove or links may break. -->

<a id="the-anatomy-of-a-test-function"></a>

### Structuring Test Functions

At its simplest, a test in Rust is a function that’s annotated with the `test`
at
```
