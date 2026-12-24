# Your first codebase

You have code, and a team that agreed on how it wants to build software. These steps
show how far the code is from that, record what this codebase decides, and tell your
coding agents about it.

A command that writes shows its plan and stops, until you add `--apply`. So you can try
each one first.

## See what the code holds

```bash
cd your-project
assay check
```

This runs the checks of the catalogue and writes nothing. The report starts with what
matters most.

## Record what you decide

```bash
assay init --name "Rate card" \
           --description "Works out what a shipment costs." --apply
assay check --apply                       # record what the checks find
assay adopt --held --apply                # adopt what is held already
```

To decide about one intent, read why it matters, and then adopt it, decline it or put it
off:

```bash
assay show prefer-fakes-at-boundaries
assay adopt prefer-fakes-at-boundaries --apply
assay decline use-structured-tracing --reason "Why it does not fit" --apply
```

Adopt an intent for the code that is still to come, too. That there is no code of some
kind today is no reason to decline an intent about it: agents are told not to bring in
what you declined.

## Tell your coding agents

```bash
smelt write                               # see what would be written
smelt write --apply                       # write it
git add AGENTS.md .intent && git commit
```

Commit the `.intent/` folder, and do not edit it by hand. Run `smelt write` again when you
have decided something, or when the catalogue has changed. `smelt status` tells you when
that is needed.

## Start a new project

```bash
assay init --name "Rate card" --apply
assay adopt --all                         # see every intent for this codebase
assay adopt --all --apply                 # adopt them
assay decline KEY --reason "Why it does not fit" --apply
smelt write --apply                       # guidance for coding agents
```

`--all` takes every intent that is [for this codebase](../guide/checking-code.md#what-nothing-checks) and has
no decision, whether it has a check or not. The plan lists them by category.

- An intent with the status `deprecated`, `contradicted` or `superseded` is not taken,
  and `--held` does not take one either. You can still adopt it by name.
- What you adopted, declined or put off stays as it is. So does an intent that a
  person said does not apply. A check that found that an intent does not apply
  decided nothing, so that intent is adopted: a new project has no tests yet.
- You can decline an intent before you adopt the rest, or after.
- When you turn down an intent for your language that specializes a general one, run it
  again. The general one is then [offered](../guide/checking-code.md#what-nothing-checks),
  because nothing stands for it any more.
- When the catalogue has grown, run it again. It shows and adopts only what is new.
- Add the first file of your language, such as `Cargo.toml` or `mix.exs`, before you
  run it. Without one, `assay` cannot tell the language, says so, and takes only the
  general intents. Run it again when the file is there.

## Look at it in a window

`alloy-desktop` shows the same intents with the reasons for them. See
[the desktop app](../guide/desktop-app.md).
