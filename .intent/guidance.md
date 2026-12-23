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

## Delivery

### Keep product intent out of agent instructions

Use AGENTS.md for instructions about how to work in the repository—workflow, quality gates, safety constraints, conventions, and navigation—not for what the product does or should become. Keep product behavior, contracts, roadmap, and architecture in product-owned documents and executable specifications, with pointers from agent guidance when discovery help is needed.

- What goes wrong otherwise: Product requirements, desired architecture, or behavioral descriptions embedded in AGENTS.md retain priority after the product changes and cause agents to resist or misread the new intent.
- What it gives: Product behavior and direction can evolve without force-loaded agent instructions contradicting the current product source of truth.
- What it costs: Agents must sometimes follow a pointer and load a product artifact before acting instead of receiving the product model automatically.
- How it is judged: AGENTS.md contains no authoritative product specification, and a product change never requires a prompt that asks the agent to ignore AGENTS.md.
- In the catalogue: `craftsperson/keep-product-intent-out-of-agent-instructions`

### Load task-specific guidance on demand

Put reusable task-triggered procedures in skills, keep tool contracts with their tool descriptions, place supporting detail in skill references, and let AGENTS.md contain only durable repository-wide rules plus concise routing cues.

- What goes wrong otherwise: Specialized workflows accumulate in always-loaded repository guidance, consuming context and exerting influence even when they do not apply.
- What it gives: Agents receive detailed procedures and domain knowledge when a task needs them without imposing that context on unrelated work.
- What it costs: Activation can fail when skills, tools, and routing cues are poorly named or their triggers are ambiguous.
- How it is judged: Specialized guidance has an explicit activation path and is absent from automatically loaded context when its triggering task is not in scope.
- In the catalogue: `craftsperson/load-task-specific-guidance-on-demand`

### Match context binding to change rate

Bind stable, broadly applicable constraints most strongly; activate reusable task-specific procedures only when relevant; keep evolving product material in authoritative referenced artifacts; and supply ephemeral intent in the current task. The faster material changes, the more loosely and selectively it should be bound to agent context.

- What goes wrong otherwise: Frequently changing material is bound into high-priority or automatically loaded context, where stale guidance persists strongly and competes with current task intent.
- What it gives: Agent context stays authoritative and current without making every task carry volatile or irrelevant knowledge.
- What it costs: Looser binding reduces automatic recall and makes reliable routing, descriptive links, and context discovery more important.
- How it is judged: Each guidance source has a loading mechanism whose priority and activation scope are justified by the material's stability, applicability, and authority.
- In the catalogue: `craftsperson/match-context-binding-to-change-rate`

### Preserve the minimum supported Rust version

Detect package.rust-version, preserve it during ordinary work, recommend declaring it when absent, and require authorization before raising it.

- What goes wrong otherwise: New syntax, dependency resolution, or toolchain changes raise the effective MSRV without notice.
- What it gives: Downstream users can continue building the crate with the project's promised minimum Rust toolchain.
- What it costs: Supporting an older compiler can restrict language features and dependency upgrades.
- How it is judged: The project builds and tests on its declared minimum supported Rust version.
- In the catalogue: `craftsperson/rust/preserve-msrv`

## Dependencies

### Audit dependency vulnerabilities and policy

Run cargo audit and cargo deny check as the minimum dependency-security and policy baseline.

- What goes wrong otherwise: Transitive dependencies introduce known vulnerabilities, malicious packages, prohibited licenses, or disallowed sources.
- What it gives: The dependency graph remains free of known advisories and complies with license, source, ban, and duplication policy.
- What it costs: Policy gates can block delivery on upstream issues outside the project's direct control.
- How it is judged: cargo audit and cargo deny check complete successfully against the committed dependency graph.
- In the catalogue: `craftsperson/rust/audit-dependencies-and-policy`

### Centralize dependency versions across workspaces

Declare versions in workspace.dependencies and have members opt in with dep.workspace = true.

- What goes wrong otherwise: Repeated per-crate version declarations drift and encode the same version decision in multiple places.
- What it gives: Workspace members share one coherent dependency policy and can be upgraded together.
- What it costs: Centralization can couple crates that would otherwise evolve dependency versions independently.
- How it is judged: Shared workspace dependencies have a single version declaration at the workspace root.
- In the catalogue: `craftsperson/rust/centralize-workspace-dependencies`

## Design

### Keep code units cohesive

Give each code unit one cohesive responsibility and split it when its reasons to change diverge. Take a function much past twenty lines, or a boolean parameter that switches behavior, as a prompt to look for a split.

- What goes wrong otherwise: Functions, modules, classes, or components accumulate unrelated responsibilities and become change magnets.
- What it gives: Each unit can be understood and changed for one coherent reason without unrelated behavior moving with it.
- What it costs: Smaller cohesive units increase navigation, naming, and composition overhead.
- How it is judged: Each changed unit has a concise purpose and its members support that purpose.
- In the catalogue: `craftsperson/keep-code-units-cohesive`

Like this:

```rust
// one reason to change per unit
pub struct PriceList { rates: HashMap<Sku, Cents> }
impl PriceList {
    pub fn quote(&self, cart: &Cart) -> Cents {
        cart.items().map(|i| self.rates[&i.sku] * i.qty).sum()
    }
}
pub struct ReceiptPrinter;
impl ReceiptPrinter {
    pub fn render(&self, total: Cents) -> String {
        format!("TOTAL {total}")
    }
}
```

Not like this:

```rust
// pricing, rendering, retry policy, and audit in one magnet
impl OrderManager {
    pub fn handle(&mut self, cart: &Cart) -> Result<(), Error> {
        let total: Cents = cart.items()
            .map(|i| self.rates[&i.sku] * i.qty).sum();
        let receipt = format!("TOTAL {total}");
        for attempt in 0..3 {                 // retry policy
            if self.smtp.send(&receipt).is_ok() { break; }
            std::thread::sleep(RETRY_DELAY * attempt);
        }
        self.audit_log.push(receipt);         // audit trail
        Ok(())
    }
}
```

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

### Run a complete default Rust quality gate

Default to cargo fmt --check, Clippy with denied warnings, cargo test, cargo doc, cargo llvm-cov, cargo audit, and cargo deny check.

- What goes wrong otherwise: A narrow test command passes while defects remain in another quality dimension.
- What it gives: A Rust change is checked for formatting, static correctness, behavior, documentation, coverage, vulnerabilities, and dependency policy before delivery.
- What it costs: The full gate is slow and requires several auxiliary tools that small projects may not already install.
- How it is judged: All applicable default commands complete successfully or each omission has a stated repository-specific reason.
- In the catalogue: `craftsperson/rust/run-complete-default-quality-gate`

## Reliability

### Aggregate errors only at application boundaries

Preserve context through core layers and aggregate errors only at an application or process boundary.

- What goes wrong otherwise: Early conversion into a generic application error destroys context needed for diagnosis or recovery.
- What it gives: Applications can present unified failures without losing the causal information generated in lower layers.
- What it costs: Maintaining error sources and conversions creates extra mapping code across layers.
- How it is judged: Boundary-level errors retain source chains or structured context from the originating failure.
- In the catalogue: `craftsperson/rust/aggregate-errors-only-at-boundaries`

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

### Prioritize coverage of critical business paths

Use LLVM-based coverage, target high coverage of business logic, and justify uncovered critical paths.

- What goes wrong otherwise: Coverage effort chases 100 percent mechanically while important paths remain weak or exclusions go unexplained.
- What it gives: Business-critical logic has measurable regression protection without treating a percentage as the objective.
- What it costs: Coverage instrumentation costs CI time and judgment about criticality can vary among reviewers.
- How it is judged: cargo-llvm-cov reports critical modules covered and any uncovered critical branch has an explicit justification.
- In the catalogue: `craftsperson/rust/cover-critical-business-paths`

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
