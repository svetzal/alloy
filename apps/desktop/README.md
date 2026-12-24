# `alloy-desktop`

The desktop app of Alloy. It shows a catalogue of engineering intents with the
reasons for them, and how those intents stand in a codebase. It edits the catalogue,
and records what the codebase decides.

```bash
cargo install --locked --path apps/desktop
```

[The desktop app](../../book/src/guide/desktop-app.md) in the book,
<https://vetzal.ca/alloy/>, says how to use it. [`AGENTS.md`](AGENTS.md) is for work on the
app itself.

## Screens

The tests can render the window to PNG files, in light and in dark:

```bash
cargo test -p alloy-desktop --test screens -- --ignored
```

The files go to `target/screens/`. `AGENTS.md` says how to render a real catalogue.
