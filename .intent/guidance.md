# Engineering guidance

What this codebase decided about its engineering intents, and why. Smelt wrote this file from the records in this folder and the catalogue of intents. Do not edit it. To write it again, run `smelt write --apply`.

It does not say whether the code holds each intent now. To see that, run `assay status`.

## Architecture

### Keep Ecto queries in contexts

Place all Ecto queries in the appropriate application context and call contexts from LiveViews.

- What goes wrong otherwise: Queries embedded in LiveViews duplicate authorization and persistence knowledge across UI modules.
- What it gives: Data-access policy remains reusable and independent of LiveView lifecycle and presentation.
- What it costs: Simple page-specific queries require a context API and an additional navigation hop.
- How it is judged: LiveView modules contain no Ecto.Query construction or direct Repo access and context tests cover query policy.
- How it is judged: No controller, LiveView, plug or other module of the web layer builds an Ecto query or calls the repository. It calls a function of a context.
- In the catalogue: `craftsperson/elixir/phoenix/keep-ecto-queries-in-contexts`

### Prevent unbounded atom creation

Never call String.to_atom/1 on user input; keep values as strings or map against an allowlist of existing atoms.

- What goes wrong otherwise: Converting arbitrary user strings to atoms permanently consumes atom-table entries and enables denial of service.
- What it gives: The BEAM atom table remains bounded by application-known identifiers.
- What it costs: String keys and explicit allowlist conversion require extra matching and may be less convenient than atom-key APIs.
- How it is judged: Fuzzing with distinct user strings leaves the atom count stable and static analysis finds no tainted String.to_atom call.
- How it is judged: Text from a request, a message, a file or another system never becomes a new atom, whether through `String.to_atom/1`, JSON decoded with `keys: :atoms`, or `Code.string_to_quoted/2` without `:existing_atoms_only` or `:static_atoms_encoder`. Keep it as text, or look it up among the names the project knows.
- In the catalogue: `craftsperson/elixir/prevent-unbounded-atom-creation`

### Prevent untrusted code evaluation

Never pass untrusted input to Code.eval_string, EEx.eval_string, or equivalent evaluation APIs.

- What goes wrong otherwise: Dynamic evaluation converts untrusted input into remote code execution.
- What it gives: User-controlled text cannot execute code with application privileges.
- What it costs: User-programmable features require a constrained parser or sandbox rather than convenient native evaluation.
- How it is judged: Tainted-input analysis and adversarial tests show user-controlled text reaches only data parsers, never evaluation sinks.
- How it is judged: Text from a request, a message, a file or another system never reaches `Code.eval_string/3`, `EEx.eval_string/3` or another function that runs it as code. Parse it as data.
- In the catalogue: `craftsperson/elixir/prevent-untrusted-code-evaluation`

### Protect system-owned fields from casting

Exclude programmatically assigned fields from cast and set them explicitly from trusted structs or scope.

- What goes wrong otherwise: Including system-owned fields in cast lets request parameters overwrite user_id or equivalent authority data.
- What it gives: Ownership and other privileged fields can only be assigned from trusted server context.
- What it costs: Internal creation paths need explicit field assignment outside the generic changeset pipeline.
- How it is judged: Submitting privileged field parameters does not change the persisted trusted value, while server-side assignment succeeds.
- How it is judged: No `cast` permits a field that the system owns, such as `user_id`, `is_admin` or `confirmed_at`, when it gets the parameters of a request. The code sets such a field itself, with `put_change/3` or on the struct.
- In the catalogue: `craftsperson/elixir/phoenix/protect-system-owned-fields-from-cast`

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
- How it is judged: Public functions that can fail return Result. Outside test code there is no unwrap, panic, todo or unimplemented, and the message of every expect and unreachable is written in place and says why the code cannot fail, not only what went wrong.
- In the catalogue: `craftsperson/rust/use-results-for-recoverable-library-errors`

## Testing

### Cover edge cases and failure paths

Identify meaningful boundaries and failure modes and specify their observable outcomes with focused tests. Where behavior depends on state, cover the transitions between states too.

- What goes wrong otherwise: A happy-path suite passes while empty, malformed, extreme, concurrent, or failed interactions regress.
- What it gives: The system retains intentional behavior at boundaries and under expected failure conditions.
- What it costs: Additional cases increase suite size and can overfit hypothetical failures if selected without risk judgment.
- How it is judged: Tests cover representative valid boundaries, invalid inputs, empty cases, and expected dependency failures for changed behavior.
- How it is judged: A test of a failure says which failure it expects: it compares the error, matches its variant or reads its message, and `#[should_panic]` names the expected text. `assert!(result.is_err())` alone accepts any failure.
- How it is judged: A test of a failure says which failure it expects: `assert {:error, :not_found} = ..`, or `assert_raise` with the project's own exception or with the message. `assert {:error, _} = ..` accepts any failure.
- In the catalogue: `craftsperson/cover-edge-cases-and-failure-paths`

Like this:

```elixir
describe "parse_quantity/1" do
  test "accepts a plain integer string" do
    assert {:ok, 3} = Parser.parse_quantity("3")
  end

  test "rejects zero, negatives, and garbage" do
    assert {:error, _} = Parser.parse_quantity("0")
    assert {:error, _} = Parser.parse_quantity("-2")
    assert {:error, _} = Parser.parse_quantity("lots")
  end

  test "empty input is its own distinct outcome" do
    assert {:error, :empty} = Parser.parse_quantity("")
  end
end
```

Not like this:

```elixir
describe "parse_quantity/1" do
  # only the happy path; what "", "-2", or "lots" do is
  # unspecified and free to regress silently
  test "parses a quantity" do
    assert {:ok, 3} = Parser.parse_quantity("3")
  end
end
```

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

### Synchronize process tests with observable signals

Use monitors and DOWN assertions for termination and :sys.get_state/1 as a message-processing synchronization barrier.

- What goes wrong otherwise: Sleep durations and liveness polling race the scheduler and create flaky, slow tests.
- What it gives: Concurrent tests deterministically observe when processing or termination has occurred.
- What it costs: Signal-based synchronization exposes OTP mechanics and requires more explicit test choreography.
- How it is judged: Process tests contain no synchronization sleeps or alive polling and pass repeatedly under randomized ordering and load.
- How it is judged: No test sleeps for a fixed time to let a process catch up, and none asks `Process.alive?/1` again and again. It waits for a message, a `:DOWN` from a monitor, or the answer to a call such as `:sys.get_state/1`.
- In the catalogue: `craftsperson/elixir/synchronize-tests-with-process-signals`

### Test observable behavior, not implementation

Drive the system through public or domain boundaries and assert outcomes visible to its consumers.

- What goes wrong otherwise: Tests mirror private calls, incidental structure, or framework mechanics and fail during harmless refactoring.
- What it gives: Tests detect meaningful regressions while allowing implementation structure to improve.
- What it costs: Behavior-level tests can require broader fixtures and make a low-level defect harder to localize.
- How it is judged: Tests fail when required behavior is absent and remain valid across behavior-preserving refactors.
- How it is judged: Every test asserts an outcome, so it can fail. A test that only runs the code, or only prints what it got, does not count.
- How it is judged: Every ExUnit test asserts an outcome, so it can fail: an `assert`, a match that the result has to fit, a message that has to arrive. A test that only runs the code, or only prints what it got, does not count.
- In the catalogue: `craftsperson/test-observable-behavior`

Like this:

```elixir
test "checkout charges the discounted total exactly once" do
  cart = build(:cart, total: 100, coupon: "SAVE10")

  {:ok, receipt} = Checkout.run(cart)

  # outcomes a consumer can observe; internals stay free
  assert receipt.charged == 90
  assert [%Charge{amount: 90}] = Payments.charges(cart)
end
```

Not like this:

```elixir
test "checkout runs its private steps in order" do
  {:ok, _} = Checkout.run(build(:cart))

  # welded to internals: any harmless refactor —
  # renaming a step, merging two — fails this test
  # while behavior is unchanged
  state = :sys.get_state(Checkout.Server)
  assert state.steps_run ==
           [:validate, :apply_discounts_p, :persist]
end
```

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

Use inline unit tests for pure logic, tests/*.rs for wiring and cross-module behavior, and doctests for compilable examples.

- What goes wrong otherwise: One test style is used for everything, producing either slow suites or gaps in integration and documentation behavior.
- What it gives: Pure behavior, boundary wiring, cross-module flows, and published examples are each verified at the cheapest useful layer.
- What it costs: Multiple test layers create more harness structure and can duplicate setup.
- How it is judged: Behavior is covered at the appropriate unit, integration, or doctest layer without redundant implementation coupling.
- How it is judged: Unit behaviour is exercised in #[cfg(test)] modules under src and cross-module wiring in tests/*.rs. The tests under src do not call the file system, the network, other processes, the process environment, the real clock, sleep or randomness. A test that needs one of those is in tests/*.rs.
- In the catalogue: `craftsperson/rust/use-purpose-specific-test-layers`

## Decided against

Do not bring these in. If one now seems right, ask for the decision to be changed first.

### Use structured tracing for observability

- Why not: Alloy's Rust code is command-line tools and the libraries behind them. No running service needs tracing.
- What it would have us do: Send diagnostic messages, which someone reads later to find out what happened, through the tracing ecosystem rather than raw log or prints, and put their data in named fields. What a command-line program prints for the person who runs it is not a diagnostic message: answers go to standard output and notices to standard error.
- In the catalogue: `craftsperson/rust/use-structured-tracing`
