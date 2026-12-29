# Engineering guidance

What this codebase decided about its engineering intents, and why. Smelt wrote this file from the records in this folder and the catalogue of intents. Do not edit it. To write it again, run `smelt write --apply`.

It does not say whether the code holds each intent now. To see that, run `assay status`.

## Architecture

### Change established contracts deliberately

Design a new contract, its implementation and its tests together. Once something else relies on a contract, find out what before changing it, looking outside the local codebase as well, and ask when you cannot tell. Add to the contract rather than altering it, and when it has to break, keep the old form working until everything that relies on it has moved.

- What goes wrong otherwise: A contract changes as a side effect of other work, and breaks a system that nobody working here can see.
- What it gives: Systems on both sides of a contract keep working while it changes.
- What it costs: Finding out who relies on a contract takes time, and the old and new forms have to be maintained side by side for a while.
- How it is judged: Each change to an established contract names what relies on it, including systems outside the codebase, and shows that each one still works or has moved.
- In the catalogue: `craftsperson/change-established-contracts-deliberately`

### Enforce security controls at trust boundaries

Authenticate, authorize, validate, and safely decode at the earliest enforceable boundary, with secure framework protections enabled by default.

- What goes wrong otherwise: Authentication, authorization, request forgery protection, unsafe decoding, or secret handling is applied inconsistently after untrusted input has entered the system.
- What it gives: Untrusted callers and data receive only explicitly authorized access to application capabilities.
- What it costs: Central boundary enforcement can duplicate checks across interfaces and requires careful context propagation.
- How it is judged: Boundary tests cover unauthenticated, unauthorized, forged, malformed, and malicious inputs and verify denial before protected effects occur.
- In the catalogue: `craftsperson/enforce-security-at-trust-boundaries`

### Isolate the functional core from effects

Keep business logic pure and push mutation and side effects to a thin imperative shell.

- What goes wrong otherwise: I/O and mutation spread through domain logic and make behavior expensive or nondeterministic to test.
- What it gives: Business logic can be understood and tested without databases, networks, filesystems, or runtime orchestration.
- What it costs: Separating core and shell introduces mapping and orchestration code that can be excessive for simple CRUD.
- How it is judged: Core business tests run without real I/O, runtime services, or external infrastructure.
- How it is judged: Modules that hold the business rules perform no filesystem, network, process, or environment access, and the effectful read lives in a module of its own.
- In the catalogue: `craftsperson/rust/isolate-functional-core-from-effects`

### Keep gateways free of business logic

Limit gateway implementations to translating and forwarding data; move branching policy and transformation decisions into the core.

- What goes wrong otherwise: Policy accumulates in adapters where it becomes coupled to infrastructure and difficult to exercise without that infrastructure.
- What it gives: Business decisions remain visible, portable, and directly testable in the core.
- What it costs: Strictly thin gateways can require extra data mappings and orchestration functions for small integrations.
- How it is judged: Gateway implementations contain only boundary mechanics while domain decisions have direct core tests.
- In the catalogue: `craftsperson/keep-gateways-logic-free`

Like this:

```rust
// the gateway only translates and forwards
impl PaymentGateway for StripeGateway {
    fn charge(&self, req: Charge) -> Result<Receipt, PayErr> {
        let resp = self.client.post("/charges", req.to_form())?;
        Receipt::try_from(resp)
    }
}
// the discount decision lives in the core, tested directly
pub fn amount_due(order: &Order) -> Cents {
    if order.total() >= Cents(10_000) {
        order.total().less_percent(5)
    } else {
        order.total()
    }
}
```

Not like this:

```rust
impl PaymentGateway for StripeGateway {
    fn charge(&self, order: &Order) -> Result<Receipt, PayErr> {
        // discount policy buried in the adapter — it can only
        // be exercised through a live Stripe call now
        let mut amount = order.total();
        if amount >= Cents(10_000) {
            amount = amount.less_percent(5);
        }
        let resp = self.client.post("/charges", form(amount))?;
        Receipt::try_from(resp)
    }
}
```

### Put gateway traits at effect boundaries

Wrap third-party effects in gateway traits and keep concrete gateway structs thin.

- What goes wrong otherwise: Vendor APIs and concrete I/O clients leak into business logic and tests.
- What it gives: Core behavior can substitute controlled adapters without coupling to third-party libraries.
- What it costs: Gateway interfaces and mappings add types and ceremony when an integration is stable and trivial.
- How it is judged: Core modules depend on project-owned gateway contracts rather than concrete vendor clients.
- How it is judged: A project-owned gateway trait is declared, implemented by a concrete adapter, and depended upon by at least one module that performs no I/O.
- In the catalogue: `craftsperson/rust/put-gateways-at-effect-boundaries`

### Validate untrusted input at boundaries

Parse and validate untrusted data once at the boundary, reject invalid input explicitly, and pass narrowed domain values inward.

- What goes wrong otherwise: External, decoded, persisted, or user-supplied data is trusted and propagates malformed or hostile state inward.
- What it gives: Core code operates on values whose shape and invariants are already known.
- What it costs: Boundary schemas and validation mappings duplicate some type information and must evolve with external contracts.
- How it is judged: Malformed and adversarial inputs are rejected before they reach core operations, while valid inputs become constrained domain values.
- In the catalogue: `craftsperson/validate-untrusted-input-at-boundaries`

Like this:

```rust
pub fn handle(raw: &str) -> Result<Response, ApiError> {
    let req: TransferRequest = serde_json::from_str(raw)
        .map_err(|_| ApiError::Malformed)?;
    let amt = Cents::parse(&req.amount)
        .map_err(|_| ApiError::InvalidAmount)?;
    let acct = AccountId::parse(&req.account_id)
        .map_err(|_| ApiError::UnknownAccount)?;
    // the core receives only narrowed domain values
    core::transfer(acct, amt)
}
```

Not like this:

```rust
pub fn handle(raw: &str) -> Result<Response, ApiError> {
    let v: serde_json::Value = serde_json::from_str(raw)?;
    // raw, unvalidated strings flow inward
    core::transfer(
        v["account_id"].as_str().unwrap_or(""),
        v["amount"].as_str().unwrap_or("0"),
    )
}
// deep in the core, hostile input finally explodes
pub fn transfer(acct: &str, amt: &str) -> Result<Response, E> {
    let amt: u64 = amt.parse().unwrap(); // panics on "1e9;--"
    debit(acct, Cents(amt))
}
```

## Collaboration

### Clarify ambiguous intent before implementation

Surface consequential ambiguity with concrete options and resolve it before committing to an implementation. Before starting, say what success looks like and which edge cases and failures matter. Say what you do not know, and check it, try it or ask before relying on it.

- What goes wrong otherwise: An implementer resolves material ambiguity by guessing and turns an unexamined assumption into code.
- What it gives: Implemented behavior reflects the decision the product or domain actually requires.
- What it costs: Clarification interrupts flow and may require waiting for someone with the necessary product or domain authority.
- How it is judged: Material ambiguities are resolved in the task context, tests, or an explicit decision before implementation depends on them.
- In the catalogue: `craftsperson/clarify-ambiguous-intent-before-implementation`

Like this:

```rust
Task: "Round invoice totals."

Posted in the task thread before implementing:

  Rounding is ambiguous here. Options:
    a) half-up per line  (matches the invoices we send)
    b) banker's rounding on the total (matches the ledger)
  They differ by up to 2 cents per invoice. Which one?

Product: (a). Decision captured as a test:
  #[test] fn rounds_each_line_half_up() { ... }
```

Not like this:

```rust
Task: "Round invoice totals."

// resolved by guessing; the assumption is now silent code
fn round_total(total: f64) -> f64 {
    total.round_ties_even() // (b) was never surfaced to anyone
}

Commit: "round totals as requested"
```

### Escalate high-impact invariant changes

Pause and request authorization before raising the Rust version that a library promises its users, switching runtimes, widening unsafe or FFI, changing default features, removing public items, or adding materially risky dependencies.

- What goes wrong otherwise: An agent treats a locally convenient change as routine even though it widens unsafe code, changes compatibility, or adds material dependency risk.
- What it gives: Humans retain authority over compatibility, safety, and supply-chain decisions with broad consequences.
- What it costs: Escalation interrupts flow and can delay otherwise technically straightforward work.
- How it is judged: High-impact diffs are linked to an explicit user authorization or decision record.
- In the catalogue: `craftsperson/rust/escalate-high-impact-changes`

### Make review feedback actionable

Tie each finding to concrete evidence, explain why it matters, classify its severity, and offer alternatives with tradeoffs where useful. Start from the problem the change is meant to solve, and raise wrong behavior and missing tests before style.

- What goes wrong otherwise: Vague criticism names a dislike without locating the evidence, explaining the consequence, or offering a path forward.
- What it gives: A contributor can understand, prioritize, and resolve each review finding without guessing the reviewer's intent.
- What it costs: Detailed feedback takes longer to prepare and can over-prescribe implementation if alternatives are framed too narrowly.
- How it is judged: Each required finding identifies a location or behavior, consequence, priority, and feasible next action.
- In the catalogue: `craftsperson/make-review-feedback-actionable`

Like this:

```rust
[blocking] src/auth.rs:41 — session tokens are compared
with `==`, which is not constant-time; that leaks a timing
side-channel on login. `subtle::ConstantTimeEq` is already
in our tree. Happy to pair on it.

[suggestion] parse_config: the nested matches would flatten
with `?`; fine to leave if you prefer the explicit form.
```

Not like this:

```rust
This doesn't look right to me.

The auth code has issues, please rework.

Not a fan of the config parsing either.

(no location, no consequence, no severity, no way
forward — the author is left guessing on all three)
```

### Review with psychological safety

Critique observable code and ideas with curiosity, distinguish defects from preferences, and acknowledge sound decisions.

- What goes wrong otherwise: Judgmental feedback targets the author, asserts preference as fact, or withholds the reasoning needed for collaboration.
- What it gives: Review participants can examine correctness and design risks candidly without personal attack or defensiveness.
- What it costs: Careful framing takes time and can soften urgency if severe risks are not still stated plainly.
- How it is judged: Review comments address code and consequences rather than personal attributes and clearly distinguish required changes from suggestions.
- In the catalogue: `craftsperson/review-with-psychological-safety`

Like this:

```rust
Review comments:

  src/sync.rs:88 — I think this can deadlock if two workers
  take the locks in opposite order (a,b vs b,a). Am I
  reading the acquisition order right? If so, ordering by
  resource id would fix it. [blocking]

  Nice use of `entry().or_insert_with` in the cache — that
  removed the double-lookup cleanly.
```

Not like this:

```rust
Review comments:

  Did you even test this? Sloppy work.

  Nobody who understands concurrency would write sync.rs
  this way. Rewrite it properly.

  (targets the author, asserts preference as fact, and
  gives no location, reasoning, or path forward)
```

## Delivery

### Assemble guidance from authoritative sources

Give each kind of knowledge one authoritative home, assemble task context through explicit pointers and selective loading, and generate repeated views when duplication is unavoidable. A stronger context source should route to another authority rather than restate it.

- What goes wrong otherwise: Copying the same rule or product description into AGENTS.md, skills, tool help, and product documentation creates competing authorities that drift independently.
- What it gives: Agents can assemble the context a task needs while every decision remains owned by one maintainable source.
- What it costs: Reference-based assembly introduces navigation and requires source links to remain accurate and discoverable.
- How it is judged: For each material decision in assembled context, reviewers can identify one authoritative source and all other appearances are pointers or generated projections.
- In the catalogue: `craftsperson/assemble-guidance-from-authoritative-sources`

### Build on the current stable Rust

Declare the current stable Rust in rust-version. When a new one comes out, raise rust-version, any pinned toolchain and CI together, in a change of its own. Only a library that promises its users an older Rust keeps to that version, and its maintainers decide when to raise it.

- What goes wrong otherwise: The declared version, the toolchain and CI drift apart, or a promise to support an older Rust that nobody needs holds the language and the dependencies back.
- What it gives: Everyone who builds the project uses one known Rust version, with the language, the lints and the fixes of today.
- What it costs: Each new Rust brings some work, and nobody can build the project with an older compiler.
- How it is judged: The project builds and tests on the Rust version that it declares.
- How it is judged: The gates build and test the project on the Rust version that each rust-version declares, and no rust-toolchain.toml puts another in its place.
- In the catalogue: `craftsperson/rust/preserve-msrv`

### Cache Rust CI dependencies and build artifacts

Cache Cargo registry and git sources plus target artifacts keyed by Cargo.lock and toolchain, using sccache or a Rust cache action where effective.

- What goes wrong otherwise: Repeated registry downloads and full recompilation make quality gates prohibitively slow.
- What it gives: Nontrivial Rust projects receive timely CI feedback without rebuilding unchanged dependencies on every run.
- What it costs: Build caches consume storage, require invalidation policy, and can occasionally mask environment-sensitive build issues.
- How it is judged: CI logs show cache hits for unchanged lockfile and toolchain inputs and materially reduced warm-build duration.
- How it is judged: Each workflow job that compiles the code for a change has a cache for what Cargo downloads and builds, from a cache action or sccache.
- In the catalogue: `craftsperson/rust/cache-rust-ci-artifacts`

### Deliver in vertical slices

Choose one outcome for a stakeholder or user and build the thinnest path through every layer that delivers it. Then choose the next outcome.

- What goes wrong otherwise: Work is delivered one layer at a time, so it adds no value until the last layer arrives, and only then does anyone learn whether it was right.
- What it gives: Each delivery gives a stakeholder or user something they can use and respond to.
- What it costs: Early slices touch every layer for a small result, and later ones will rework what they share.
- How it is judged: Each delivered slice names who it is for and what they can now do that they could not do before.
- In the catalogue: `craftsperson/deliver-in-vertical-slices`

### Deliver small independent increments

Deliver one coherent reason to change at a time, keep the smallest working increment green, and separate unrelated cleanup.

- What goes wrong otherwise: Large multi-purpose changes entangle failures, hide intent, and make review or rollback ambiguous.
- What it gives: Each change can be understood, validated, integrated, and reversed without carrying unrelated risk.
- What it costs: Incremental delivery creates more integration points and may defer efficiencies available from a broader redesign.
- How it is judged: Each change set has one clear purpose, passes its gates independently, and contains no unrelated edits.
- In the catalogue: `craftsperson/deliver-small-independent-increments`

Like this:

```rust
$ git log --oneline -3
9f2c1aa refactor: extract RateTable lookup (behavior kept)
b81d044 feat: charge per-kg rate for US destinations
c3a97e0 fix: reject zero-weight parcels at intake

# each commit builds green on its own and reverts cleanly;
# the rate change can roll back without losing the fix
```

Not like this:

```rust
$ git log --oneline -1
4e19b02 US rates + intake fix + reformat + WIP retry logic

$ git show --stat 4e19b02 | tail -1
 87 files changed, 4211 insertions(+), 1980 deletions(-)

# rolling back the rate bug also reverts the intake fix,
# and review cannot tell intent from accident
```

### Inspect project invariants before substantive change

Inspect Cargo.toml, Cargo.lock, toolchain configuration, and CI workflows before substantive changes.

- What goes wrong otherwise: Work starts without inspecting manifests, lockfiles, toolchain pins, or CI and silently violates project assumptions.
- What it gives: Changes begin from an accurate understanding of the Rust project's declared compatibility and build constraints.
- What it costs: Up-front inspection adds latency even for changes that ultimately do not touch a declared invariant.
- How it is judged: Change summaries identify the inspected manifest, lockfile, toolchain, and CI constraints relevant to the work.
- In the catalogue: `craftsperson/rust/inspect-project-invariants-before-change`

### Keep product intent out of agent instructions

Use AGENTS.md for instructions about how to work in the repository—workflow, quality gates, safety constraints, conventions, and navigation—not for what the product does or should become. Keep product behavior, contracts, roadmap, and architecture in product-owned documents and executable specifications, with pointers from agent guidance when discovery help is needed.

- What goes wrong otherwise: Product requirements, desired architecture, or behavioral descriptions embedded in AGENTS.md retain priority after the product changes and cause agents to resist or misread the new intent.
- What it gives: Product behavior and direction can evolve without force-loaded agent instructions contradicting the current product source of truth.
- What it costs: Agents must sometimes follow a pointer and load a product artifact before acting instead of receiving the product model automatically.
- How it is judged: AGENTS.md contains no authoritative product specification, and a product change never requires a prompt that asks the agent to ignore AGENTS.md.
- In the catalogue: `craftsperson/keep-product-intent-out-of-agent-instructions`

### Keep unfinished work behind a release toggle

Put unfinished behavior behind a toggle that is off in production, turn it on when the behavior is ready, and delete the toggle once it stays on.

- What goes wrong otherwise: Half-finished behavior reaches users because it shipped alongside something that was ready.
- What it gives: The main line can be released at any moment, whatever is still being built on it.
- What it costs: Each toggle is a second path through the code that has to be tested until the toggle is deleted.
- How it is judged: With every unfinished toggle off, the whole gate passes and users see no sign of the unfinished behavior. No toggle remains for behavior that is on for everyone.
- In the catalogue: `craftsperson/keep-unfinished-work-behind-a-release-toggle`

### Load task-specific guidance on demand

Put reusable task-triggered procedures in skills, keep tool contracts with their tool descriptions, place supporting detail in skill references, and let AGENTS.md contain only durable repository-wide rules plus concise routing cues.

- What goes wrong otherwise: Specialized workflows accumulate in always-loaded repository guidance, consuming context and exerting influence even when they do not apply.
- What it gives: Agents receive detailed procedures and domain knowledge when a task needs them without imposing that context on unrelated work.
- What it costs: Activation can fail when skills, tools, and routing cues are poorly named or their triggers are ambiguous.
- How it is judged: Specialized guidance has an explicit activation path and is absent from automatically loaded context when its triggering task is not in scope.
- In the catalogue: `craftsperson/load-task-specific-guidance-on-demand`

### Make build configuration explicit

Declare build inputs, targets, modes, and required platform settings in the repository's canonical build configuration.

- What goes wrong otherwise: Implicit defaults, workstation state, and scattered flags make build behavior environment-dependent and difficult to diagnose.
- What it gives: A build can be understood and reproduced from versioned project configuration.
- What it costs: Explicit configuration adds maintenance and can duplicate defaults that rarely change.
- How it is judged: A clean environment can discover and execute the supported build from versioned configuration without undocumented local state.
- In the catalogue: `craftsperson/make-build-configuration-explicit`

### Match context binding to change rate

Bind stable, broadly applicable constraints most strongly; activate reusable task-specific procedures only when relevant; keep evolving product material in authoritative referenced artifacts; and supply ephemeral intent in the current task. The faster material changes, the more loosely and selectively it should be bound to agent context.

- What goes wrong otherwise: Frequently changing material is bound into high-priority or automatically loaded context, where stale guidance persists strongly and competes with current task intent.
- What it gives: Agent context stays authoritative and current without making every task carry volatile or irrelevant knowledge.
- What it costs: Looser binding reduces automatic recall and makes reliable routing, descriptive links, and context discovery more important.
- How it is judged: Each guidance source has a loading mechanism whose priority and activation scope are justified by the material's stability, applicability, and authority.
- In the catalogue: `craftsperson/match-context-binding-to-change-rate`

### Move to a new Rust edition deliberately

Use the current stable edition and the resolver that belongs to it, which is resolver 3 for Rust 2024. Move to a new edition in a change of its own: run cargo fix --edition, format, and pass every gate. A feature change leaves the edition and the resolver alone. A library that promises its users an older Rust stays on an edition which that Rust has.

- What goes wrong otherwise: An edition or resolver change that comes along with other work alters the language, the choice of dependencies or the formatting unseen. A project that never moves keeps writing the Rust of years ago.
- What it gives: The project is on the current Rust edition, with the resolver that belongs to it, and each move to a new one can be reviewed by itself.
- What it costs: Each move costs a change that touches many files, mostly through formatting.
- How it is judged: A change of the edition or the resolver is a change of its own, with no feature work in it.
- How it is judged: A workspace whose packages have edition 2024 resolves its dependencies with resolver 3.
- In the catalogue: `craftsperson/rust/preserve-edition-and-resolver`

### Work directly on the main line

Commit small working changes straight to the main line, pulling what others have landed before each one.

- What goes wrong otherwise: Work drifts away from the main line unseen, and the conflicts surface only when it is brought back.
- What it gives: Work done in parallel comes together without a separate effort to reconcile it.
- What it costs: Unfinished work reaches the main line, so it has to be kept out of users' way until it is ready.
- How it is judged: The history shows small changes landing on the main line one after another, with no long-lived branches and no commits whose only purpose is to reconcile them.
- In the catalogue: `craftsperson/work-directly-on-the-main-line`

### Write descriptive commit messages

Describe the behavior or decision changed in a concise imperative subject and preserve non-obvious rationale in the body.

- What goes wrong otherwise: Generic or implementation-only messages make history useless for diagnosis, archaeology, and safe reversal.
- What it gives: Future maintainers can recover the purpose and rationale of a change from version history.
- What it costs: Writing decision-rich messages takes time and can repeat information already captured durably elsewhere.
- How it is judged: The commit message identifies the coherent change and explains any rationale not evident from the diff.
- In the catalogue: `craftsperson/write-descriptive-commit-messages`

Like this:

```rust
fix: reject transfers from frozen accounts

Compliance requires frozen accounts to be fully inert
(REG-114). Only outgoing wires were blocked; internal
transfers slipped through the older path in ledger::apply.

The check now lives in Account::debit so every path
inherits it. Test: frozen_account_rejects_internal_xfer
```

Not like this:

```rust
$ git log --oneline -4
8a3f2c1 fix
7b21e90 update code
5c99a01 more changes
1d04b77 wip

# six months later: which commit introduced the frozen-
# account bypass, and was it intentional? history has
# nothing to say
```

## Dependencies

### Audit dependency vulnerabilities and policy

Run cargo deny check with all its parts: advisories, bans, licenses and sources. Set unmaintained = "all" and unsound = "all" under [advisories] in deny.toml, because by default it says nothing of such a crate when another crate brings it in. Give a reason for each advisory that you ignore.

- What goes wrong otherwise: Transitive dependencies introduce known vulnerabilities, malicious packages, prohibited licenses, or disallowed sources.
- What it gives: The dependency graph remains free of known advisories and complies with license, source, ban, and duplication policy.
- What it costs: Policy gates can block delivery on upstream issues outside the project's direct control.
- How it is judged: cargo deny check completes successfully against the committed dependency graph, and the reason for each ignored advisory still holds.
- How it is judged: The gates run cargo deny check with its parts on advisories, bans, licenses and sources, for a change or on a timetable, and a failure stops them. Its deny.toml has unmaintained = "all" and unsound = "all", and a reason for each advisory that it ignores.
- In the catalogue: `craftsperson/rust/audit-dependencies-and-policy`

### Centralize dependency versions across workspaces

Declare versions in workspace.dependencies and have members opt in with dep.workspace = true. Put only the features that every member needs in the workspace entry, because a member can add features to it and cannot take any away. Each member names the rest.

- What goes wrong otherwise: Repeated per-crate version declarations drift and encode the same version decision in multiple places.
- What it gives: Workspace members share one coherent dependency policy and can be upgraded together.
- What it costs: Centralization can couple crates that would otherwise evolve dependency versions independently.
- How it is judged: Shared workspace dependencies have a single version declaration at the workspace root.
- How it is judged: A dependency that two crates of the workspace use has its version in [workspace.dependencies], and each crate takes it from there with workspace = true.
- In the catalogue: `craftsperson/rust/centralize-workspace-dependencies`

### Minimize dependency surface

Add a dependency only when its maintained capability clearly outweighs implementing or using an existing local or platform capability. Before adding one, check that it is maintained, and look at its security record, its license, what else it brings in and what it adds to build time and size.

- What goes wrong otherwise: Convenience dependencies add transitive code, upgrade constraints, vulnerabilities, and operational behavior disproportionate to their value.
- What it gives: The system retains a small, understandable supply-chain and compatibility surface.
- What it costs: Avoiding a dependency can create locally maintained code that is less mature than a well-supported library.
- How it is judged: Each new dependency has a current use, maintenance rationale, and no simpler adequate existing alternative.
- In the catalogue: `craftsperson/minimize-dependency-surface`

Like this:

```rust
# Cargo.toml — nothing here without a current use
[dependencies]
serde = { version = "1", features = ["derive"] }

# Commit message: considered `padding-helpers` for the report
# column layout; `format!` width specifiers already do it:
pub fn pad_left(s: &str, width: usize) -> String {
    format!("{s:>width$}")
}
```

Not like this:

```rust
# Cargo.toml — ~90 transitive crates to avoid 6 lines of std
[dependencies]
padding-helpers = "0.2"   # pads strings; unmaintained 2023
envy = "0.4"              # reads one env var
config = "0.14"           # also reads that env var
chrono = "0.4"            # only used for Utc::now()
rand = "0.8"              # one shuffle in a test helper
```

### Use dependency resolution appropriate to the artifact

Commit Cargo.lock for binaries and applications while expressing library dependencies as compatible SemVer ranges.

- What goes wrong otherwise: A single dependency-pinning policy either makes applications drift or overconstrains library consumers.
- What it gives: Applications build reproducibly while libraries remain compatible with downstream dependency resolution.
- What it costs: Mixed workspaces require nuanced policy and may surprise contributors expecting one universal lockfile rule.
- How it is judged: Lockfile policy and dependency requirements match whether the package is deployed or consumed as a library.
- How it is judged: A program has a Cargo.lock that git does not ignore, and a published library asks for no exact version of a package that is not its own.
- In the catalogue: `craftsperson/rust/use-lockfiles-and-semver-ranges-by-artifact`

## Design

### Answer an unknown with an experiment you throw away

Build the smallest trial that answers one stated question, write down the answer, delete the trial, and build the real thing from what you learned.

- What goes wrong otherwise: An unknown stalls the work, or a rough trial is kept and becomes permanent code.
- What it gives: The team can find out whether something works without the trial becoming the product.
- What it costs: Some code is written twice, and it is tempting to polish the trial instead.
- How it is judged: The question and its answer are recorded, and none of the trial code is in the delivered change.
- In the catalogue: `craftsperson/answer-unknowns-with-a-throwaway-experiment`

### Apply simple design priorities in order

Prioritize passing behavioral tests, revealing intent, eliminating duplicated knowledge, and only then minimizing structural entities.

- What goes wrong otherwise: Simplicity becomes a vague aesthetic and trades correctness or clarity for fewer lines or fewer types.
- What it gives: Design decisions resolve toward the smallest structure that completely and clearly supports required behavior.
- What it costs: The ordered heuristic may retain more structure than a code-size-first definition of simplicity would permit.
- How it is judged: Simplifications preserve behavior and clarity before reducing duplication or structure.
- In the catalogue: `craftsperson/apply-simple-design-priorities`

Like this:

```rust
// duplication removed only after behavior and intent held
fn net_price(base: Cents, discount: Discount) -> Cents {
    base.apply(discount)
}

fn invoice_total(lines: &[Line]) -> Cents {
    lines.iter().map(|l| net_price(l.base, l.discount)).sum()
}

#[test]
fn totals_apply_each_line_discount() {
    assert_eq!(invoice_total(&sample_lines()), Cents(900));
}
```

Not like this:

```rust
// "simpler": fewer lines, but units and rounding are gone
fn t(v: &[(i64, f64)]) -> i64 {
    // pricing, discounting, rounding fused into one expr;
    // float truncation now loses cents the tests once caught
    v.iter().map(|(b, d)| (*b as f64 * (1.0 - d)) as i64).sum()
}
```

### Avoid introducing async-std

Do not introduce async-std; flag existing usage to the user for a deliberate migration decision.

- What goes wrong otherwise: New work introduces a discontinued runtime and inherits declining maintenance and compatibility.
- What it gives: Async code depends on an actively supported runtime ecosystem.
- What it costs: Avoiding async-std may require adapting examples, selecting a less familiar runtime, or deferring migration of existing code.
- How it is judged: New dependency graphs and source imports contain no newly introduced async-std usage.
- How it is judged: No Cargo.toml in the project names async-std, under its own name or another, and the Cargo.lock does not have it.
- Also adopted, and covered by this: Use language and ecosystem idioms deliberately.
- In the catalogue: `craftsperson/rust/avoid-new-async-std-usage`

### Avoid speculative capability

Build only capability required by current accepted behavior and remove unused speculative machinery.

- What goes wrong otherwise: Hypothetical future needs add paths, configuration, extension points, and maintenance obligations that may never be used.
- What it gives: The product and codebase stay focused on behavior with demonstrated value.
- What it costs: A later requirement may require revisiting the design instead of activating a prebuilt extension.
- How it is judged: Every added feature and extension point maps to a current requirement or an observed variation.
- In the catalogue: `craftsperson/avoid-speculative-capability`

Like this:

```rust
// the one accepted behavior, implemented directly
pub fn export_csv(rows: &[Row], out: &mut impl Write)
    -> io::Result<()> {
    for row in rows {
        writeln!(out, "{},{}", row.id, row.name)?;
    }
    Ok(())
}
```

Not like this:

```rust
// registry + trait for formats nobody has requested
pub trait Exporter {
    fn export(&self, rows: &[Row]) -> Vec<u8>;
}
pub struct ExporterRegistry {
    by_name: HashMap<String, Box<dyn Exporter>>,
}
impl ExporterRegistry {
    pub fn register(&mut self, n: &str, e: Box<dyn Exporter>) {
        self.by_name.insert(n.into(), e); // only "csv" exists
    }
}
```

### Delay abstraction until evidence justifies it

Tolerate local duplication and extract an abstraction only after repeated evidence reveals a stable concept or variation point.

- What goes wrong otherwise: Premature indirection freezes guessed similarities into interfaces that resist actual requirements.
- What it gives: The design remains easy to change while its real variation points are still being discovered.
- What it costs: Some duplication and later refactoring are accepted while evidence accumulates.
- How it is judged: Each new abstraction is justified by demonstrated repetition, variation, or substitution rather than hypothetical reuse.
- In the catalogue: `craftsperson/delay-abstraction-until-evidence`

Like this:

```rust
// two variants stay inline; extraction waits for a third
// real case to reveal the actual variation point
fn shipping(dest: &Dest) -> Cents {
    match dest {
        Dest::Domestic(kg) => Cents(500) + per_kg(*kg, 120),
        Dest::Us(kg) => Cents(900) + per_kg(*kg, 180),
    }
}
```

Not like this:

```rust
// one implementor; guessed similarity frozen into a trait
pub trait RateStrategy {
    fn base(&self) -> Cents;
    fn per_kg_rate(&self) -> Cents;
    fn surcharge(&self, _kg: u32) -> Cents { Cents(0) } // unused
}
pub struct DomesticRates; // the only implementor anywhere
impl RateStrategy for DomesticRates {
    fn base(&self) -> Cents { Cents(500) }
    fn per_kg_rate(&self) -> Cents { Cents(120) }
}
```

### Encapsulate unsafe code behind safe APIs

Minimize unsafe scope and expose unsafe implementation details through a narrowly validated safe API.

- What goes wrong otherwise: Unsafe operations spread through callers and widen the surface where memory-safety assumptions can be violated.
- What it gives: Most of the codebase can rely on compiler-enforced safety without revalidating low-level invariants.
- What it costs: Safe wrappers can add validation cost and may expose less flexibility than the underlying primitive.
- How it is judged: Unsafe operations are localized, and external callers use safe interfaces with enforced preconditions.
- How it is judged: No library makes a native function or a static mut public, outside a module or a package whose name says that it is raw.
- Also adopted, and covered by this: Use language and ecosystem idioms deliberately.
- In the catalogue: `craftsperson/rust/encapsulate-unsafe-behind-safe-apis`

### Exhaust safe alternatives before using unsafe

Pause before adding unsafe and verify that no practical safe Rust design meets the requirement.

- What goes wrong otherwise: Unsafe is introduced as a local convenience before ownership, API, or performance alternatives are investigated.
- What it gives: The codebase retains compiler-enforced memory safety wherever a safe design can satisfy the requirement.
- What it costs: Safe alternatives may require extra allocation, copying, API constraints, or investigation time.
- How it is judged: Each newly introduced unsafe surface records the safe alternatives considered and why they cannot meet the requirement.
- Also adopted, and covered by this: Use language and ecosystem idioms deliberately.
- In the catalogue: `craftsperson/rust/exhaust-safe-alternatives-before-unsafe`

### Follow Rust 2024 unsafe syntax rules

Use unsafe extern blocks and unsafe-marked attributes as required by Rust 2024.

- What goes wrong otherwise: Legacy syntax hides unsafe obligations or fails when a project adopts Rust 2024.
- What it gives: Unsafe and FFI code remains valid and explicit under the Rust 2024 language model.
- What it costs: Edition-specific syntax creates conditional guidance for multi-edition workspaces.
- How it is judged: Rust 2024 crates compile without unsafe-operation edition diagnostics.
- How it is judged: rustc reports extern blocks and attributes that lack unsafe, and unsafe operations outside an unsafe block.
- Rules of rustc that carry it: `missing_unsafe_on_extern`, `unsafe_attr_outside_unsafe`, `unsafe_op_in_unsafe_fn`.
- Also adopted, and covered by this: Use language and ecosystem idioms deliberately.
- In the catalogue: `craftsperson/rust/follow-rust-2024-unsafe-rules`

### Instrument meaningful operation boundaries

Create spans at logical service and operation boundaries rather than on every function.

- What goes wrong otherwise: Instrumenting every function floods traces with low-value spans and obscures the operations that matter.
- What it gives: Telemetry remains legible and economical enough to reveal significant operations.
- What it costs: Sparse instrumentation may omit detail needed for diagnosing an unexpected lower-level failure.
- How it is judged: Representative traces emphasize domain operations without deep noise from trivial helper functions.
- Also adopted, and covered by this: Use language and ecosystem idioms deliberately.
- In the catalogue: `craftsperson/rust/instrument-logical-boundaries-only`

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

### Make invalid states explicit

Model domain alternatives and absence explicitly, validate construction, and require exhaustive handling where the implementation medium permits it.

- What goes wrong otherwise: Loose flags, nullable fields, unchecked strings, or partially initialized objects admit combinations the domain cannot interpret safely.
- What it gives: Invalid combinations are rejected at construction or handled as visible alternatives rather than circulating as ordinary domain state.
- What it costs: More precise models add types, constructors, validation, or branches and can complicate serialization and framework integration.
- How it is judged: Invalid combinations cannot enter core operations silently and every valid alternative has an intentional handling path.
- In the catalogue: `craftsperson/make-invalid-states-explicit`

Like this:

```rust
// a contact is either verified or pending — never both,
// never neither
pub enum Contact {
    Verified { email: Email, verified_at: DateTime },
    Pending { email: Email, token: VerifyToken },
}
impl Email {
    pub fn parse(raw: &str) -> Result<Email, EmailError> {
        raw.contains('@')
            .then(|| Email(raw.to_owned()))
            .ok_or(EmailError::Malformed)
    }
}
```

Not like this:

```rust
// flags and options admit combinations the domain cannot
// interpret
pub struct Contact {
    email: String,                 // unchecked at construction
    verified: bool,
    verified_at: Option<DateTime>, // may disagree w/ verified
    verify_token: Option<String>,  // set while verified?
}
// verified=true + verified_at=None circulates as ordinary
// state until something downstream panics on it
```

### Place code where readers will look for it

Name modules after the domain concepts they implement, make file paths follow from module names, and use the ecosystem's conventional layout for everything else.

- What goes wrong otherwise: Code sits wherever its author happened to put it, so nobody can predict where a behavior is decided.
- What it gives: Someone who knows the domain can go straight to the code for a behavior without searching the whole codebase.
- What it costs: Code has to move when a domain concept is renamed or split, which disturbs imports and makes file history harder to follow.
- How it is judged: Given the name of a changed behavior, a reviewer who did not write it reaches the deciding code from module and file names alone.
- In the catalogue: `craftsperson/place-code-where-readers-will-look`

### Prefer composition over inheritance

Compose small collaborators behind explicit contracts and reserve inheritance-like mechanisms for genuine substitutability.

- What goes wrong otherwise: Inheritance for code reuse entangles contracts with implementation and makes local changes ripple through descendants.
- What it gives: Behavior can evolve through replaceable collaborators without coupling change through a deep hierarchy.
- What it costs: Composition requires explicit delegation and can introduce more small objects, functions, or wiring.
- How it is judged: Reuse is expressed through focused collaborators and contracts rather than deep implementation inheritance.
- In the catalogue: `craftsperson/prefer-composition-over-inheritance`

Like this:

```rust
// behavior varies through a replaceable collaborator
pub trait Notifier {
    fn notify(&self, user: &User, msg: &str);
}
pub struct SignupFlow<N: Notifier> {
    notifier: N,
}
impl<N: Notifier> SignupFlow<N> {
    pub fn complete(&self, user: &User) {
        self.notifier.notify(user, "welcome");
    }
}
```

Not like this:

```rust
// Deref-based pseudo-inheritance: every "subclass" now
// depends on BaseFlow's internals
pub struct BaseFlow { pub log: Vec<String> }
impl BaseFlow {
    pub fn notify(&mut self, m: &str) { self.log.push(m.into()) }
}
pub struct SignupFlow { base: BaseFlow }
impl std::ops::Deref for SignupFlow {
    type Target = BaseFlow;
    fn deref(&self) -> &BaseFlow { &self.base }
}
// a change to BaseFlow's log format ripples through every
// flow that "inherits" it
```

### Prefer immutable values

Make values immutable by default, express change as a new value, and confine mutation to a place that can justify it.

- What goes wrong otherwise: Code changes a value that other code still holds, so behavior depends on what ran earlier.
- What it gives: A reader can rely on a value staying as it was when they first saw it.
- What it costs: Expressing change as a new value copies data, which can cost too much on a measured hot path.
- How it is judged: Domain values cannot be changed after construction, and every mutable one states why it has to be and who owns it.
- In the catalogue: `craftsperson/prefer-immutable-values`

### Prefer simple ownership flows

Choose straightforward ownership and borrowing even when more elaborate lifetime techniques could avoid a move or allocation.

- What goes wrong otherwise: Clever lifetime relationships make data flow fragile and hard to modify.
- What it gives: Developers can reason locally about who owns data and how long borrows remain valid.
- What it costs: Simpler ownership may introduce cloning, allocation, or less general APIs.
- How it is judged: Ownership relationships are evident from function signatures and do not require non-obvious lifetime gymnastics.
- In the catalogue: `craftsperson/rust/prefer-simple-ownership-flows`

### Single-source each decision

Represent each decision once and derive or delegate all other uses from that source. Leave identical code alone when each copy has its own reason to change.

- What goes wrong otherwise: Duplicated knowledge drifts and produces contradictory behavior or configuration.
- What it gives: A domain or engineering decision can change consistently from one authoritative representation.
- What it costs: Centralization can create an indirection or dependency that is not worthwhile for coincidentally similar values.
- How it is judged: A change to one decision requires editing one authoritative representation rather than coordinated copies.
- In the catalogue: `craftsperson/single-source-each-decision`

Like this:

```rust
// the 90-day retention decision exists exactly once
pub const RETENTION: Duration =
    Duration::from_secs(90 * 24 * 60 * 60);

pub fn is_expired(age: Duration) -> bool {
    age > RETENTION
}
pub fn purge_cutoff(now: SystemTime) -> SystemTime {
    now - RETENTION // derived from the single source
}
```

Not like this:

```rust
// "90 days" is decided in three places that drift apart
pub fn is_expired(age: Duration) -> bool {
    age.as_secs() > 90 * 86_400
}
pub fn purge_cutoff(now: SystemTime) -> SystemTime {
    now - Duration::from_secs(7_776_000) // also 90 days
}
// docs/retention.md meanwhile promises "60 days" — which
// one is the decision?
```

## Documentation

### Compile public documentation as a quality gate

Run cargo doc --no-deps as a gate of its own, with warnings denied, so a broken link or a wrong attribute stops the change. What the documentation has to say is for the intent on names and types.

- What goes wrong otherwise: API changes leave rustdoc with broken references, invalid documentation attributes, or documentation-only build failures that ordinary tests miss.
- What it gives: Users can generate and navigate the crate's public API documentation from the delivered source.
- What it costs: Building documentation adds CI time and may surface warnings that require work unrelated to runtime behavior.
- How it is judged: cargo doc --no-deps completes without a warning of rustdoc about the project's own code.
- How it is judged: A gate builds the documentation of the libraries with cargo doc and with its warnings denied, by RUSTDOCFLAGS, by rustdocflags in the settings of cargo, or by the rustdoc lints of the project.
- In the catalogue: `craftsperson/rust/compile-public-documentation`

### Document every unsafe contract at the call site

Forbid unsafe code in a package that needs none, so that there is no contract to document. Elsewhere, require a SAFETY comment on every unsafe block that states required invariants and why they hold at that call site.

- What goes wrong otherwise: Unsafe code depends on implicit assumptions that drift or become false during later changes.
- What it gives: Reviewers and maintainers can verify the invariants that make each unsafe operation sound.
- What it costs: Safety comments add maintenance burden and can become misleading if not updated with code changes.
- How it is judged: Every unsafe block is immediately accompanied by a specific SAFETY rationale covering its invariants.
- How it is judged: Clippy refuses an unsafe block or an unsafe impl without a SAFETY comment. A package that sets unsafe_code to forbid holds this without the rule.
- Rules of clippy that carry it: `undocumented_unsafe_blocks`.
- Also adopted, and covered by this: Use comments to preserve rationale.
- In the catalogue: `craftsperson/rust/document-every-unsafe-contract`

Like this:

```rust
// Retry only 3 times: the vendor rate-limits at 5/min and
// bans the key for 24h past that (support ticket #4411).
// Raising this cap requires their paid tier.
const MAX_RETRIES: u32 = 3;

fn subtotal(items: &[Item]) -> Cents {
    items.iter().map(Item::price).sum()
}
```

Not like this:

```rust
// set max retries to 3
const MAX_RETRIES: u32 = 3;

// loop over the items and sum the prices
fn subtotal(items: &[Item]) -> Cents {
    // return the sum
    items.iter().map(Item::price).sum()
}
// the *why* behind 3 (vendor ban threshold) is gone
```

### Document FFI memory and concurrency assumptions

Assume foreign functions are unsafe and document pointer validity, thread-safety, and memory-model requirements.

- What goes wrong otherwise: Callers treat foreign functions as safe while pointer, threading, or memory-model preconditions remain unstated.
- What it gives: Foreign-function boundaries remain sound across language and runtime assumptions.
- What it costs: Thorough FFI contracts take substantial effort and may still depend on incomplete upstream documentation.
- How it is judged: Each FFI surface documents its pointer, lifetime, ownership, thread, and memory-model contract.
- How it is judged: Each function that is declared in an extern block or offered to other languages, and that has raw pointers, has documentation or a comment beside it.
- In the catalogue: `craftsperson/rust/document-ffi-assumptions`

### Keep mdBook documentation aligned with implementation

Update book/src whenever public APIs or behavior change, remove obsolete material, explain why and how from a user perspective, and keep practical examples compilable.

- What goes wrong otherwise: Public APIs and features change while examples and explanations retain obsolete behavior.
- What it gives: Users can rely on the project's documentation to describe the behavior actually shipped.
- What it costs: Documentation synchronization increases the scope and delivery time of otherwise small implementation changes.
- How it is judged: Affected mdBook pages match the implementation, explain its use in user or business terms, and include practical examples that compile and run.
- In the catalogue: `craftsperson/rust/keep-mdbook-aligned-with-implementation`

### Let names and types carry the contract

Make a public interface usable from its names and types alone. When it is not, first find a better name or a more precise type. Write documentation only for what a signature cannot show: when it panics or fails in a way that no type says, units and limits, side effects, the order of calls, what a missing value means, and a rationale that is not obvious.

- What goes wrong otherwise: A consumer has to guess what a name or type leaves open, or reads comments that repeat the signature and miss the fact that matters.
- What it gives: Consumers can use a public interface correctly without reading its implementation.
- What it costs: A precise name or type takes longer to find than a comment takes to write, a language with fewer types leaves more to documentation, and whether a name says enough is a judgement.
- How it is judged: A person can use each changed public item correctly from its name, its types and its documentation, without its implementation. No comment only repeats the signature.
- How it is judged: Clippy refuses a public function that can panic and does not say when under `# Panics`, because no signature shows a panic. Take the panic out where you can, and document it where you cannot.
- Rules of clippy that carry it: `missing_panics_doc`.
- In the catalogue: `craftsperson/document-public-contracts`

Like this:

```rust
/// Holds stock for [`HOLD_TIME`], and then releases it.
///
/// A second call for the same order replaces its first hold.
pub fn reserve(&mut self, order: OrderId, sku: &Sku, units: NonZeroU32)
    -> Result<ReservationId, ReserveError>;

// No comment: the names say it.
pub enum ReserveError {
    UnknownSku,
    Insufficient { available: u32 },
}
```

Not like this:

```rust
/// Reserves stock.
///
/// `id` is the id of the order, `s` is the SKU and `n` is the
/// quantity, which must not be 0. Returns the id of the
/// reservation, or an error.
pub fn reserve(&mut self, id: u64, s: &str, n: u32)
    -> Result<u64, String>;
// The comment stands in for names and types, and leaves out
// what neither can show: the hold ends after 15 minutes.
```

## Performance

### Benchmark performance-sensitive code

Use Criterion benchmarks under benches for stable-channel microbenchmarks and regression tracking.

- What goes wrong otherwise: Optimization decisions rely on intuition and silently degrade throughput or latency.
- What it gives: Performance-sensitive behavior can be changed with measured evidence of regressions or improvements.
- What it costs: Microbenchmarks require stable environments and can encourage optimization of isolated metrics over system outcomes.
- How it is judged: Relevant benchmark distributions are recorded and compared for performance-sensitive changes.
- Also adopted, and covered by this: Optimize from measurement.
- In the catalogue: `craftsperson/rust/benchmark-performance-sensitive-code`

Like this:

```rust
Requirement: p95 import under 2s for 50k rows.

$ cargo bench import_50k              # baseline
import_50k    time: [3.41 s 3.44 s 3.48 s]
# profile: 78% of time in per-row String allocation

Change: reuse a single row buffer across iterations.

$ cargo bench import_50k              # compared after
import_50k    time: [1.58 s 1.62 s 1.66 s]   # target met
```

Not like this:

```rust
// no requirement, no baseline, no profile — "felt slow"
fn import(input: &[u8]) -> Vec<Row> {
    // hand-rolled unsafe parser replacing the clear one;
    // a later measurement put 92% of wall time in the
    // network fetch this function never touches
    unsafe { simd_split_unchecked(input) }
        .iter()
        .map(Row::from_chunk)
        .collect()
}
```

## Quality

### Centralize a curated lint policy

Declare lint policy in Cargo.toml through lints and workspace.lints and curate groups instead of enabling clippy::restriction wholesale.

- What goes wrong otherwise: Lint flags scattered through source and environment settings drift, while broad groups impose noisy or contradictory rules.
- What it gives: All workspace members apply one visible, intentional static-analysis standard.
- What it costs: A curated policy requires ongoing maintenance as Clippy adds or changes lints.
- How it is judged: Workspace lint configuration is centralized and every enabled restriction lint has an intentional rationale.
- How it is judged: Cargo.toml declares [lints] or [workspace.lints], with every workspace member inheriting the shared policy. A crate that the workspace does not list declares its own [lints].
- In the catalogue: `craftsperson/rust/centralize-curated-lint-policy`

### Detect memory and race faults with sanitizers

Run the applicable nightly address, memory, or thread sanitizer for high-risk native test targets.

- What goes wrong otherwise: Use-after-free, out-of-bounds access, leaks, or data races occur only under runtime conditions ordinary tests do not diagnose.
- What it gives: Native high-risk execution can expose memory corruption, leaks, and concurrency races before release.
- What it costs: Sanitizer builds are slow, platform-constrained, resource-intensive, and can alter timing or memory behavior.
- How it is judged: Selected sanitizer runs complete without findings for representative supported targets, with platform limitations documented.
- How it is judged: Where a package builds native code, calls it and has tests, a gate runs them with a sanitizer, or the project writes about one.
- In the catalogue: `craftsperson/rust/detect-memory-and-race-faults-with-sanitizers`

### Detect undefined behavior with Miri

Run applicable tests under nightly Miri for unsafe, FFI, or otherwise memory-model-sensitive code.

- What goes wrong otherwise: Undefined behavior remains latent because ordinary tests observe only successful native executions.
- What it gives: Unsafe and FFI code can be exercised against Rust's interpreter-level validity rules.
- What it costs: Miri is slow, requires nightly, does not support every platform interaction, and explores only executed paths.
- How it is judged: cargo +nightly miri test passes for the supported high-risk test surface, with exclusions documented.
- How it is judged: Where a package has unsafe code and tests, and no native code, a gate runs cargo miri test, or the project writes about Miri.
- In the catalogue: `craftsperson/rust/detect-undefined-behavior-with-miri`

### Enforce zero curated warnings in CI

Run Clippy for all targets and features with warnings denied after selecting an appropriate lint set.

- What goes wrong otherwise: Warnings accumulate until they hide new defects and normalize bypassing automated feedback.
- What it gives: New compiler and Clippy diagnostics remain visible and actionable instead of accumulating as background noise.
- What it costs: Toolchain upgrades can unexpectedly block CI on newly introduced lints.
- How it is judged: cargo clippy --all-targets --all-features -- -D warnings succeeds.
- How it is judged: The gates run Clippy with warnings denied, for all targets and for the features that are off by default, and a failure stops them.
- In the catalogue: `craftsperson/rust/enforce-zero-curated-warnings`

### Keep the main line green

Run the project's whole gate before each push, and when CI fails on the main line, fix it before any other work.

- What goes wrong otherwise: A broken main line passes its failure on to everyone who starts from it.
- What it gives: Anyone can start work from the main line and trust that a failure they see is their own.
- What it costs: A CI failure interrupts whatever else was under way, even when it has nothing to do with that work.
- How it is judged: The whole gate passed on each change before it was pushed, and the next push after a CI failure on the main line is its fix.
- In the catalogue: `craftsperson/keep-the-main-line-green`

### Match specialized validation to high-risk code

Assess unsafe, FFI, concurrent, parser, decoder, protocol, and security-critical changes and select Miri, sanitizers, or fuzzing according to the identified risk.

- What goes wrong otherwise: A standard stable-toolchain gate is assumed sufficient for rare but severe low-level, concurrent, or adversarial-input failures.
- What it gives: High-risk code receives validation proportional to failure modes that ordinary tests cannot expose.
- What it costs: Risk classification and specialized gate selection add review effort and may still omit an unrecognized failure mode.
- How it is judged: Each high-risk change records the relevant failure mode, the specialized gate selected for it, and any documented platform or nightly constraint.
- In the catalogue: `craftsperson/rust/validate-high-risk-code-with-specialized-tools`

### Prevent formatting-edition churn

Run cargo fmt --check and align rustfmt style_edition with the project's declared edition.

- What goes wrong otherwise: Rust 2024 formatting defaults trigger an unrelated mass reformat during feature work.
- What it gives: Formatting checks produce stable, reviewable diffs across toolchain and edition changes.
- What it costs: Pinning formatting behavior delays adoption of newer formatting improvements.
- How it is judged: cargo fmt --check succeeds and feature diffs contain no unexplained repository-wide reformatting.
- How it is judged: The gates run cargo fmt --check, and a style_edition in the settings of rustfmt is the edition of the packages.
- In the catalogue: `craftsperson/rust/prevent-formatting-edition-churn`

### Run a complete default Rust quality gate

Default to cargo fmt --check, Clippy with denied warnings, cargo test, cargo doc, cargo llvm-cov, and cargo deny check.

- What goes wrong otherwise: A narrow test command passes while defects remain in another quality dimension.
- What it gives: A Rust change is checked for formatting, static correctness, behavior, documentation, coverage, vulnerabilities, and dependency policy before delivery.
- What it costs: The full gate is slow and requires several auxiliary tools that small projects may not already install.
- How it is judged: All applicable default commands complete successfully or each omission has a stated repository-specific reason.
- How it is judged: The gates run cargo fmt --check, Clippy with warnings denied, cargo test, cargo doc, cargo llvm-cov and cargo deny check, or the project writes about each one that they leave out.
- In the catalogue: `craftsperson/rust/run-complete-default-quality-gate`

### Run doctests alongside cargo nextest

Run cargo test --doc separately whenever cargo nextest is the primary test command.

- What goes wrong otherwise: Teams assume nextest covers all cargo test behavior and silently stop running doctests.
- What it gives: Documentation examples remain compiled and behaviorally verified when the project uses a faster test runner.
- What it costs: A separate doctest invocation adds CI time and another command to maintain.
- How it is judged: CI configuration using nextest includes an explicit successful doctest step.
- How it is judged: Where the gates run cargo nextest and a crate has a library, they also run the doctests.
- Also adopted, and covered by this: Require passing tests before completion.
- In the catalogue: `craftsperson/rust/run-doctests-alongside-nextest`

Like this:

```rust
$ cargo test --workspace
test result: ok. 212 passed; 0 failed

# a failure surfaced mid-work and was fixed before done:
#   orders::rounds_half_up — regressed by the rate change

Report: full workspace suite green in the completion
environment; no tests skipped or newly ignored.
```

Not like this:

```rust
$ cargo test --workspace
test result: FAILED. 209 passed; 3 failed

// "probably already broken" — silenced to reach green
#[ignore] // TODO: flaky? revisit someday
#[test]
fn rounds_half_up() { /* was protecting real behavior */ }

Report: "Done, tests passing."
```

### Treat compiler diagnostics as design feedback

Use borrow-checker diagnostics as design feedback and consult rustc --explain for unfamiliar error codes.

- What goes wrong otherwise: Contributors silence unfamiliar compiler errors without understanding the underlying violated model.
- What it gives: Ownership and type constraints improve the design instead of being bypassed by tactical workarounds.
- What it costs: Revisiting design takes longer than applying a local clone, wrapper, or suppression.
- How it is judged: Fixes address the ownership or type design and do not merely obscure the triggering diagnostic.
- In the catalogue: `craftsperson/rust/treat-compiler-errors-as-design-feedback`

### Verify before declaring completion

Self-review the diff, run proportionate evidence, inspect the results, and disclose exactly what was and was not verified. When you knowingly leave something below standard, say what it is, why, what it affects and what would put it right.

- What goes wrong otherwise: A contributor assumes the change works, reports success from partial checks, or hides limitations behind a confident summary.
- What it gives: Completion claims accurately describe working, checked behavior rather than implementation effort or expectation.
- What it costs: Thorough verification adds latency and can expose unrelated failures that complicate an otherwise focused task.
- How it is judged: The completion report names the checks run, their outcomes, and any unverified or blocked evidence.
- In the catalogue: `craftsperson/verify-before-declaring-completion`

Like this:

```rust
Completion report:

  Ran: cargo test --workspace    -> 212 passed
  Ran: cargo clippy -D warnings  -> clean
  Manually exercised: CSV import with the 50k fixture;
  spot-checked 5 rows against the source file.

  NOT verified: Windows path handling — no Windows
  environment here; flagged for the CI matrix.
```

Not like this:

```rust
Completion report:

  "Done! Import now handles the new format."

  (cargo check passed; the test suite was never run, the
  new code path was never executed, and the summary
  mentions neither — the first real CSV fails on row 1)
```

## Refactoring

### Preserve feature-flag and default-feature semantics

Treat feature flags and default-features behavior as compatibility invariants and require authorization for default changes.

- What goes wrong otherwise: Ordinary changes alter feature membership or defaults and silently expand or remove consumer behavior.
- What it gives: Consumers can opt into and out of crate capabilities without unexpected compatibility changes.
- What it costs: Stable feature semantics can constrain cleanup and make the feature matrix more expensive to maintain.
- How it is judged: Representative feature combinations compile and tests verify default-feature behavior remains stable.
- How it is judged: A gate builds each published library with each feature that callers can switch on.
- Also adopted, and covered by this: Preserve behavior during refactoring.
- In the catalogue: `craftsperson/rust/preserve-feature-semantics`

Like this:

```rust
$ cargo test pricing::            # green baseline first
test result: ok. 14 passed

# step 1: extract RateTable         -> cargo test: ok
# step 2: inline the dead branch    -> cargo test: ok
# step 3: rename to quote()         -> cargo test: ok

# the intended behavior change ships separately in the
# next commit, with its own test
```

Not like this:

```rust
# one "refactor" commit: moved modules, renamed functions,
# AND changed rounding from half-up to banker's

$ cargo test
test pricing::rounds_half_up ... FAILED

# test edited to match the new output so the suite passes:
-    assert_eq!(quote(&cart), Cents(1001));
+    assert_eq!(quote(&cart), Cents(1000));
# regression or intention? the diff can no longer say
```

### Preserve public API and SemVer promises

Treat public API behavior as an invariant, require authorization before removals, and use cargo-semver-checks where appropriate.

- What goes wrong otherwise: Refactoring removes public items or changes observable behavior while appearing locally safe.
- What it gives: Downstream consumers can upgrade without unannounced source or behavioral breakage.
- What it costs: Compatibility obligations preserve APIs that the project might otherwise simplify or replace.
- How it is judged: SemVer compatibility checks and behavior tests show no unauthorized public regression.
- How it is judged: Where a gate publishes a library, a gate also compares its public API with the last release, as cargo semver-checks does.
- Also adopted, and covered by this: Preserve behavior during refactoring.
- In the catalogue: `craftsperson/rust/preserve-public-api-semantics`

Like this:

```rust
$ cargo test pricing::            # green baseline first
test result: ok. 14 passed

# step 1: extract RateTable         -> cargo test: ok
# step 2: inline the dead branch    -> cargo test: ok
# step 3: rename to quote()         -> cargo test: ok

# the intended behavior change ships separately in the
# next commit, with its own test
```

Not like this:

```rust
# one "refactor" commit: moved modules, renamed functions,
# AND changed rounding from half-up to banker's

$ cargo test
test pricing::rounds_half_up ... FAILED

# test edited to match the new output so the suite passes:
-    assert_eq!(quote(&cart), Cents(1001));
+    assert_eq!(quote(&cart), Cents(1000));
# regression or intention? the diff can no longer say
```

## Reliability

### Aggregate errors only at application boundaries

Preserve context through core layers and aggregate errors only at an application or process boundary.

- What goes wrong otherwise: Early conversion into a generic application error destroys context needed for diagnosis or recovery.
- What it gives: Applications can present unified failures without losing the causal information generated in lower layers.
- What it costs: Maintaining error sources and conversions creates extra mapping code across layers.
- How it is judged: Boundary-level errors retain source chains or structured context from the originating failure.
- How it is judged: No public function that a library offers to other packages returns the general error of anyhow or eyre.
- In the catalogue: `craftsperson/rust/aggregate-errors-only-at-boundaries`

### Bound concurrent work and apply backpressure

Set explicit concurrency, queue, retry, and timeout bounds and propagate backpressure to producers.

- What goes wrong otherwise: Unbounded tasks, queues, retries, or parallel enumeration exhaust memory, connections, schedulers, or downstream capacity.
- What it gives: The system remains responsive when offered more work than it can process immediately.
- What it costs: Bounds can reduce peak throughput and require product decisions about delay, rejection, and fairness.
- How it is judged: Overload tests show bounded resource growth, observable pressure, and controlled rejection or delay rather than collapse.
- In the catalogue: `craftsperson/bound-concurrent-work`

### Keep blocking work out of async tasks

Use runtime-approved blocking isolation such as Tokio spawn_blocking and account for its non-abortable execution.

- What goes wrong otherwise: Blocking operations occupy executor threads and stall other futures.
- What it gives: The async runtime can continue scheduling unrelated work responsively under load.
- What it costs: Blocking isolation adds task handoff overhead and cannot guarantee cancellation after work begins.
- How it is judged: Potentially blocking calls in async flows are isolated or proven non-blocking, with cancellation semantics documented.
- How it is judged: No async code in a library or a server calls a function of the standard library that blocks its thread, such as std::thread::sleep or std::fs::read.
- In the catalogue: `craftsperson/rust/keep-blocking-work-out-of-async-tasks`

### Manage resource lifetimes explicitly

Give each resource one clear owner, bind cleanup to that owner's lifetime, and make transfer or cancellation semantics explicit.

- What goes wrong otherwise: Implicit or mismatched ownership leaks resources, outlives the work that needs them, or cleans them up from the wrong context.
- What it gives: Files, connections, processes, tasks, subscriptions, and other resources are released deterministically on every exit path.
- What it costs: Explicit ownership and cleanup add structure and can constrain otherwise convenient sharing.
- How it is judged: Success, failure, cancellation, and early-return paths release owned resources exactly once from the correct context.
- In the catalogue: `craftsperson/manage-resource-lifetimes-explicitly`

Like this:

```rust
pub struct TempWorkspace { dir: PathBuf }
impl TempWorkspace {
    pub fn create() -> io::Result<Self> {
        let dir = std::env::temp_dir().join(unique_name());
        fs::create_dir(&dir)?;
        Ok(Self { dir })
    }
}
impl Drop for TempWorkspace {
    // one owner; cleanup bound to its lifetime on every path
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}
```

Not like this:

```rust
pub fn build(job: &Job) -> io::Result<Artifact> {
    let dir = std::env::temp_dir().join(unique_name());
    fs::create_dir(&dir)?;
    let artifact = compile(job, &dir)?; // early Err leaks dir
    fs::remove_dir_all(&dir)?;          // happy path only
    Ok(artifact)
}
```

### Move data to the task that owns it

Prefer transferring ownership to the responsible task or thread over sharing mutable state.

- What goes wrong otherwise: Shared mutable state introduces contention, synchronization complexity, and race-prone reasoning.
- What it gives: Concurrent code has clear ownership and minimizes coordination hazards.
- What it costs: Ownership transfer can require channels, data movement, or architectural changes that add latency or plumbing.
- How it is judged: Concurrent flows use message or ownership transfer where feasible, with shared mutation justified explicitly.
- In the catalogue: `craftsperson/rust/move-data-to-owning-task`

### Preserve the project's async runtime

Detect and preserve the existing async runtime and require explicit authorization before changing runtime dependencies.

- What goes wrong otherwise: A change introduces a second runtime or replaces the existing runtime, fragmenting execution and dependency semantics.
- What it gives: Async code remains interoperable with the runtime, scheduling, and operational model already chosen by the project.
- What it costs: The project may retain a runtime that is not optimal for a particular new feature.
- How it is judged: Dependency and source diffs introduce no additional async runtime without an explicit approved decision.
- How it is judged: No package here always depends on two async runtimes, unless a comment or a Markdown file writes about it.
- In the catalogue: `craftsperson/rust/preserve-async-runtime`

### Protect persistent data integrity

Encode durable invariants in the persistence layer and use transactions or atomic operations for changes that must succeed together.

- What goes wrong otherwise: Application-only checks and multi-step writes allow invalid, duplicated, or partially committed state.
- What it gives: Persistent state remains valid across concurrent writes, retries, partial failures, and multiple application entry points.
- What it costs: Database constraints and transactions add schema complexity, contention, and storage-specific coupling.
- How it is judged: Persistence tests exercise conflicting, partial, and retried writes and demonstrate that durable invariants still hold.
- In the catalogue: `craftsperson/protect-persistent-data-integrity`

### Use Result for recoverable failures

In libraries and programs, return Result<T, E> for recoverable failures and do not stop the process for them outside tests. A program hands such a failure up to its entry point, which reports it and sets the exit code. Where the code cannot fail, write expect or unreachable with a message that states why, such as "non-empty, checked above".

- What goes wrong otherwise: Recoverable conditions are expressed through unwrap, expect, or panic and become uncontrolled crashes.
- What it gives: The caller of a library can handle expected failure modes, and a program can report them and end in an orderly way.
- What it costs: Fallible APIs require propagation and handling code at call sites.
- How it is judged: Outside test code, nothing stops the process for a failure the caller could handle, and every stated reason why code cannot fail is true.
- How it is judged: Public functions that can fail return Result. Outside test code, the message of every expect and unreachable is written in place and says why the code cannot fail, not only what went wrong.
- How it is judged: Clippy refuses unwrap, panic, todo and unimplemented outside test code.
- Rules of clippy that carry it: `panic`, `todo`, `unimplemented`, `unwrap_used`.
- In the catalogue: `craftsperson/rust/use-results-for-recoverable-library-errors`

### Use structured tracing for observability

Send diagnostic messages, which someone reads later to find out what happened, through the tracing ecosystem rather than raw log or prints, and put their data in named fields. What a command-line program prints for the person who runs it is not a diagnostic message: answers go to standard output and notices to standard error.

- What goes wrong otherwise: Flat formatted log messages lose span relationships and encode data in strings that are difficult to search.
- What it gives: Operators can correlate nested service operations and query their context.
- What it costs: Structured instrumentation adds dependencies, annotations, and decisions about field cardinality and sensitive data.
- How it is judged: Representative operations produce correlated tracing spans whose identifiers and outcomes are independently queryable fields.
- How it is judged: Diagnostic messages are trace events, and their data is in named fields. There is no dbg, no print tagged like a log line such as [debug] or DEBUG:, and no message sent through the log crate. A library prints nothing unless a command-line program in the same workspace uses it. Ordinary output, warnings and errors that such a program prints for the person who runs it are fine.
- In the catalogue: `craftsperson/rust/use-structured-tracing`

## Testing

### Do not unit-test logicless gateways

Test decisions in the core and verify gateway behavior with focused integration or contract tests only where the boundary adds real risk.

- What goes wrong otherwise: Unit tests for mechanical adapters mirror implementation details and create maintenance cost without protecting meaningful behavior.
- What it gives: The test suite spends effort on decisions and integration contracts rather than reproducing trivial forwarding code.
- What it costs: A very thin adapter can still contain a wiring defect that is found only by an integration test or production exercise.
- How it is judged: Gateway tests cover translation or integration risk, while trivial forwarding wrappers have no mirrored unit tests.
- In the catalogue: `craftsperson/do-not-unit-test-logicless-gateways`

Like this:

```rust
// forwarding-only gateway: no mirrored unit test
impl UserStore for PgUserStore {
    fn find(&self, id: UserId) -> Result<User, StoreError> {
        self.pool.query_one(FIND_USER, &[&id.0])?.try_into()
    }
}
// the real risk is translation — one contract test covers it
#[test]
fn pg_row_maps_uuid_and_email_into_user() {
    let user = with_test_db(|db| PgUserStore::new(db)
        .find(seeded_user_id()))
        .unwrap();
    assert_eq!(user.email.as_str(), "seed@example.com");
}
```

Not like this:

```rust
// unit test restates the forwarding line with a mock pool
#[test]
fn find_calls_query_one_with_find_user_sql() {
    let mut pool = MockPool::new();
    pool.expect_query_one()
        .with(eq(FIND_USER), eq(params(7)))
        .times(1)
        .returning(|_, _| Ok(user_row()));
    PgUserStore { pool }.find(UserId(7)).unwrap();
    // mirrors the implementation; protects no behavior and
    // breaks on any harmless rewrite of the adapter
}
```

### Fuzz adversarial input surfaces

Maintain cargo-fuzz targets for parser, decoder, protocol, and comparable security-sensitive input surfaces.

- What goes wrong otherwise: Malformed or adversarial inputs trigger panics, hangs, memory faults, or violated invariants outside hand-written examples.
- What it gives: Parsers, decoders, and protocol handlers remain robust across inputs humans did not anticipate.
- What it costs: Fuzzing consumes substantial compute, depends on platform and LLVM sanitizer support, and cannot prove the absence of defects.
- How it is judged: Relevant cargo fuzz targets run for a defined budget without reproducible crashes, hangs, sanitizer findings, or invariant violations.
- How it is judged: Where the project has fuzz targets, a gate runs them, and does not only build them. A timetable counts.
- Also adopted, and covered by this: Cover edge cases and failure paths.
- In the catalogue: `craftsperson/rust/fuzz-adversarial-input-surfaces`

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

### Make tests readable behavioral specifications

Give each test one behavior, intention-revealing names, visible arrange-act-assert flow, and assertions on meaningful outcomes. Group related cases under the condition they share.

- What goes wrong otherwise: Opaque names, oversized arrangements, and incidental assertions hide what a test protects.
- What it gives: A reader can learn required behavior and diagnose a failure directly from the test suite.
- What it costs: More explicit test structure can repeat setup and produce longer suites.
- How it is judged: Each test states one behavior and its failure identifies the violated expectation without reading implementation code.
- In the catalogue: `craftsperson/make-tests-readable-specifications`

Like this:

```rust
#[test]
fn expired_coupon_is_rejected_at_checkout() {
    let coupon = Coupon::expired_days_ago(1);
    let cart = Cart::with_total(Cents(5_000));

    let result = cart.apply(&coupon);

    assert_eq!(result, Err(CouponError::Expired));
}
```

Not like this:

```rust
#[test]
fn test2() {
    let mut h = Harness::default_setup_full(); // 40-line setup
    h.step(1); h.step(2); h.flag = true; h.step(3);
    assert!(h.ok());               // which expectation failed?
    assert_eq!(h.state.len(), 7);  // incidental
    assert!(h.log.contains("x"));  // incidental
}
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

Use inline unit tests for pure logic, tests/*.rs for wiring and cross-module behavior, and a doctest on every public function of a library to show how to call it. Mark an example no_run where it would do I/O. No test that cargo test runs by default does I/O, in src or in tests/. A test that needs a real tool, process or file system is in tests/*.rs, carries #[ignore = "integration: <what it needs>"], and runs with cargo test -- --ignored every night and before a release, never in the gates. One that costs money, or needs an account or a device that the timetable does not have, says so in its reason and runs when someone starts it.

- What goes wrong otherwise: One test style is used for everything, producing either slow suites or gaps in integration and documentation behavior.
- What it gives: Pure behavior, boundary wiring, cross-module flows, and published examples are each verified at the cheapest useful layer.
- What it costs: Multiple test layers create more harness structure and can duplicate setup. A fault that only a real tool, process or file system shows is found in the night or before a release, and not on every build, and somebody has to look at a failure in the night. An example on every public function takes work to write and lengthens the build, because doctests are compiled apart from the other tests.
- How it is judged: Behavior is covered at the appropriate unit, integration, or doctest layer without redundant implementation coupling.
- How it is judged: Every public function and method that a library offers its callers has a doctest in its documentation, which cargo test --doc compiles. A change to a public function that has none adds one. An example that would do I/O is marked no_run, and none is marked ignore or text to get past the compiler. A program's own functions need none, because nobody calls them from outside.
- How it is judged: No test that cargo test runs by default starts a process, opens a socket or terminal, reads or writes a file, temporary files too, reads the environment, sleeps, or uses the real clock or randomness, itself or through the code that it calls. Each decision that an ignored integration test shows is also proven without I/O, with file contents, listings, process output and times passed in as plain data.
- How it is judged: Unit behaviour is exercised in #[cfg(test)] modules under src and cross-module wiring in tests/*.rs. The tests under src do not call the file system, the network, other processes, the process environment, the real clock, sleep or randomness. A test that needs one of those is in tests/*.rs and is marked #[ignore]. A test in tests/*.rs that reaches outside the process and is not marked refutes the intent. Each public function and method that a library offers its callers has an example in its documentation that rustdoc compiles. One without refutes the intent, unless only the program of the same package can use the library: then a person decides.
- In the catalogue: `craftsperson/rust/use-purpose-specific-test-layers`

### Use tarpaulin only when project or environment requires it

Default to LLVM instrumentation and retain tarpaulin only for repositories already standardized on it or constrained environments where it fits.

- What goes wrong otherwise: A Linux-oriented ptrace coverage tool is introduced where its platform limitations make results unavailable or misleading.
- What it gives: Coverage tooling works consistently across the project's target environments.
- What it costs: LLVM coverage setup can be more involved than following an existing tarpaulin recipe.
- How it is judged: The selected coverage tool runs successfully on every required CI platform or has an explicit scoped exception.
- In the catalogue: `craftsperson/rust/use-tarpaulin-only-when-appropriate`

### Verify shared boundary contracts on both sides

Verify both sides against the same versioned executable contract set, covering consumer needs and supported versions in required gates.

- What goes wrong otherwise: Independent mocks and local tests pass while the two sides assume different interface behavior.
- What it gives: Provider and consumer can change independently while preserving their declared compatibility.
- What it costs: Contract maintenance takes work and establishes compatibility only for the declared cases; integration checks still test wiring and user journeys.
- How it is judged: Changed boundaries identify the contract version or hash, provider and consumer commits, and passing verification results for both sides.
- How it is judged: Contracts cover relevant errors, optional fields and supported versions; test doubles derive from the verified contracts.
- In the catalogue: `craftsperson/verify-shared-boundary-contracts`

## Decided against

Do not bring these in. If one now seems right, ask for the decision to be changed first.

### Record dependency audit provenance for high assurance

- Why not: cargo vet is for high assurance. Alloy would start by exempting most of its 466 packages, and each update would need a review or another exemption. cargo audit and cargo deny are the baseline here.
- What it would have us do: Use cargo-vet to maintain structured audit provenance for dependencies when the repository's assurance level warrants it.
- In the catalogue: `craftsperson/rust/record-dependency-audit-provenance`
