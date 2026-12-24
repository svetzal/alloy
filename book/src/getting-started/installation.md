# Install Alloy

You need:

- git, and a git checkout of a **catalogue**: the shared intents of your team and the
  checks that go with them
- what the checks of that catalogue need, such as a Rust toolchain for a check of Rust

`assay` and `smelt` come together, in one release and with one version:

```bash
brew install svetzal/tap/alloy
```

The desktop app is not in the releases. To install it, or to use the newest state of
the command-line tools, use a checkout of
[the repository](https://github.com/svetzal/alloy). You need a Rust toolchain and a C
compiler:

```bash
cargo install --locked --path apps/assay
cargo install --locked --path apps/smelt
cargo install --locked --path apps/desktop
```

Then say where the catalogue is. Put this in the settings of your shell:

```bash
export ALLOY_CATALOGUE_DIR=~/guidelines   # a git checkout of the catalogue
```

Windows is built and not tested. The checks in a catalogue are programs that
start with `#!`, which Windows does not run by itself.

Next: [your first codebase](first-codebase.md).
