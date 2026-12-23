# Engineering guidance

What this codebase decided about its engineering intents, and why. Smelt wrote this file from the records in this folder and the catalogue of intents. Do not edit it. To write it again, run `smelt write --apply`.

It does not say whether the code holds each intent now. To see that, run `assay status`.

## Architecture

### Put gateway traits at effect boundaries

Wrap third-party effects in gateway traits and keep concrete gateway structs thin.

- What goes wrong otherwise: Vendor APIs and concrete I/O clients leak into business logic and tests.
- What it gives: Core behavior can substitute controlled adapters without coupling to third-party libraries.
- What it costs: Gateway interfaces and mappings add types and ceremony when an integration is stable and trivial.
- How it is judged: Core modules depend on project-owned gateway contracts rather than concrete vendor clients.
- How it is judged: A project-owned gateway trait is declared, implemented by a concrete adapter, and depended upon by at least one module that performs no I/O.
- In the catalogue: `craftsperson/rust/put-gateways-at-effect-boundaries`

## Documentation

### Compile public documentation as a quality gate

Run cargo doc --no-deps as an independent documentation build gate.

- What goes wrong otherwise: API changes leave rustdoc with broken references, invalid documentation attributes, or documentation-only build failures that ordinary tests miss.
- What it gives: Users can generate and navigate the crate's public API documentation from the delivered source.
- What it costs: Building documentation adds CI time and may surface warnings that require work unrelated to runtime behavior.
- How it is judged: cargo doc --no-deps completes successfully without project-owned rustdoc failures.
- How it is judged: Every pub item in the library carries a doc comment, or is a module documented by its own //! header, so rustdoc has nothing undocumented to report.
- In the catalogue: `craftsperson/rust/compile-public-documentation`

## Quality

### Centralize a curated lint policy

Declare lint policy in Cargo.toml through lints and workspace.lints and curate groups instead of enabling clippy::restriction wholesale.

- What goes wrong otherwise: Lint flags scattered through source and environment settings drift, while broad groups impose noisy or contradictory rules.
- What it gives: All workspace members apply one visible, intentional static-analysis standard.
- What it costs: A curated policy requires ongoing maintenance as Clippy adds or changes lints.
- How it is judged: Workspace lint configuration is centralized and every enabled restriction lint has an intentional rationale.
- How it is judged: Cargo.toml declares [lints] or [workspace.lints], with every workspace member inheriting the shared policy. A crate that the workspace does not list declares its own [lints].
- In the catalogue: `craftsperson/rust/centralize-curated-lint-policy`

## Reliability

### Use Result for recoverable library failures

Return Result<T, E> for recoverable failures and do not stop the process for them outside tests. Where the code cannot fail, write expect or unreachable with a message that states why, such as "non-empty, checked above".

- What goes wrong otherwise: Recoverable conditions are expressed through unwrap, expect, or panic and become uncontrolled crashes.
- What it gives: Library callers can handle expected failure modes without process termination.
- What it costs: Fallible APIs require propagation and handling code at call sites.
- How it is judged: Outside test code, nothing stops the process for a failure the caller could handle, and every stated reason why code cannot fail is true.
- How it is judged: Public functions that can fail return Result. Outside test code, the message of every expect and unreachable is written in place and says why the code cannot fail, not only what went wrong.
- How it is judged: Clippy refuses unwrap, panic, todo and unimplemented outside test code.
- Rules of clippy that carry it: `panic`, `todo`, `unimplemented`, `unwrap_used`.
- In the catalogue: `craftsperson/rust/use-results-for-recoverable-library-errors`

## Testing

### Cover edge cases and failure paths

Identify meaningful boundaries and failure modes and specify their observable outcomes with focused tests. Where behavior depends on state, cover the transitions between states too.

- What goes wrong otherwise: A happy-path suite passes while empty, malformed, extreme, concurrent, or failed interactions regress.
- What it gives: The system retains intentional behavior at boundaries and under expected failure conditions.
- What it costs: Additional cases increase suite size and can overfit hypothetical failures if selected without risk judgment.
- How it is judged: Tests cover representative valid boundaries, invalid inputs, empty cases, and expected dependency failures for changed behavior.
- How it is judged: A test of a failure says which failure it expects: it compares the error, matches its variant or reads its message, and `#[should_panic]` names the expected text. `assert!(result.is_err())` alone accepts any failure.
- In the catalogue: `craftsperson/cover-edge-cases-and-failure-paths`

Like this:

```rust
#[test]
fn parses_valid_row() {
    assert_eq!(parse("a,1").unwrap(), Row::new("a", 1));
}
#[test]
fn rejects_empty_input() {
    assert!(matches!(parse(""), Err(ParseError::Empty)));
}
#[test]
fn rejects_non_numeric_count() {
    assert!(matches!(parse("a,x"), Err(ParseError::BadCount)));
}
#[test]
fn surfaces_source_read_failure() {
    assert!(matches!(load(&FailingSrc), Err(LoadError::Io(_))));
}
```

Not like this:

```rust
// the suite is green and says nothing about the edges
#[test]
fn parses_row() {
    assert_eq!(parse("a,1").unwrap(), Row::new("a", 1));
}
// empty input, malformed counts, and source failures all
// regress without a single test noticing
```

### Prefer fakes and mock only boundaries

Prefer in-memory fakes; when mocking is necessary, mock only gateway traits after wrapping third-party crates.

- What goes wrong otherwise: Mocks of internal or third-party implementation details make tests brittle and reward the current structure rather than behavior.
- What it gives: Tests remain deterministic while exercising meaningful behavior through stable project-owned contracts.
- What it costs: Maintaining realistic fakes can require substantial code and behavioral alignment with production adapters.
- How it is judged: Test doubles implement project-owned edge contracts and do not intercept library internals.
- How it is judged: Tests substitute a collaborator by implementing a project-owned trait with an in-memory fake rather than intercepting library internals.
- In the catalogue: `craftsperson/rust/prefer-fakes-at-boundaries`

### Test observable behavior, not implementation

Drive the system through public or domain boundaries and assert outcomes visible to its consumers.

- What goes wrong otherwise: Tests mirror private calls, incidental structure, or framework mechanics and fail during harmless refactoring.
- What it gives: Tests detect meaningful regressions while allowing implementation structure to improve.
- What it costs: Behavior-level tests can require broader fixtures and make a low-level defect harder to localize.
- How it is judged: Tests fail when required behavior is absent and remain valid across behavior-preserving refactors.
- How it is judged: Every test asserts an outcome, so it can fail. A test that only runs the code, or only prints what it got, does not count.
- In the catalogue: `craftsperson/test-observable-behavior`

Like this:

```rust
#[test]
fn deduplicates_case_insensitive_emails() {
    let mut list = MailingList::new();
    list.subscribe("A@example.com");
    list.subscribe("a@example.com");
    assert_eq!(list.recipient_count(), 1); // visible outcome
}
```

Not like this:

```rust
#[test]
fn subscribe_normalizes_then_inserts() {
    let mut list = MailingList::new();
    list.subscribe("A@example.com");
    // asserts private structure; breaks when the map is
    // swapped for a sorted vec though behavior is identical
    assert!(list.index.contains_key("a@example.com"));
    assert_eq!(list.normalize_calls, 1);
}
```

### Use purpose-specific Rust test layers

Use inline unit tests for pure logic, tests/*.rs for wiring and cross-module behavior, and a doctest on every public function of a library to show how to call it. Mark an example no_run where it would do I/O. No test that cargo test runs by default does I/O, in src or in tests/. A test that needs a real tool, process or file system is in tests/*.rs, carries #[ignore = "integration: <what it needs>"], and runs on purpose with cargo test -- --ignored, never in the gates.

- What goes wrong otherwise: One test style is used for everything, producing either slow suites or gaps in integration and documentation behavior.
- What it gives: Pure behavior, boundary wiring, cross-module flows, and published examples are each verified at the cheapest useful layer.
- What it costs: Multiple test layers create more harness structure and can duplicate setup. A fault that only a real tool, process or file system shows is found when someone runs the ignored tests, not on every build. An example on every public function takes work to write and lengthens the build, because doctests are compiled apart from the other tests.
- How it is judged: Behavior is covered at the appropriate unit, integration, or doctest layer without redundant implementation coupling.
- How it is judged: Every public function and method that a library offers its callers has a doctest in its documentation, which cargo test --doc compiles. A change to a public function that has none adds one. An example that would do I/O is marked no_run, and none is marked ignore or text to get past the compiler. A program's own functions need none, because nobody calls them from outside.
- How it is judged: No test that cargo test runs by default starts a process, opens a socket or terminal, reads or writes a file, temporary files too, reads the environment, sleeps, or uses the real clock or randomness, itself or through the code that it calls. Each decision that an ignored integration test shows is also proven without I/O, with file contents, listings, process output and times passed in as plain data.
- How it is judged: Unit behaviour is exercised in #[cfg(test)] modules under src and cross-module wiring in tests/*.rs. The tests under src do not call the file system, the network, other processes, the process environment, the real clock, sleep or randomness. A test that needs one of those is in tests/*.rs and is marked #[ignore]. A test in tests/*.rs that reaches outside the process and is not marked refutes the intent. Each public function and method that a library offers its callers has an example in its documentation that rustdoc compiles. One without refutes the intent, unless only the program of the same package can use the library: then a person decides.
- In the catalogue: `craftsperson/rust/use-purpose-specific-test-layers`

## Decided against

Do not bring these in. If one now seems right, ask for the decision to be changed first.

### Use structured tracing for observability

- Why not: Alloy's Rust code is command-line tools and the libraries behind them. No running service needs tracing.
- What it would have us do: Send diagnostic messages, which someone reads later to find out what happened, through the tracing ecosystem rather than raw log or prints, and put their data in named fields. What a command-line program prints for the person who runs it is not a diagnostic message: answers go to standard output and notices to standard error.
- In the catalogue: `craftsperson/rust/use-structured-tracing`
