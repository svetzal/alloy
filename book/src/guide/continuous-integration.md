# Continuous integration

## Check the code

Check out the catalogue beside the code, and let the exit code decide:

```yaml
- uses: actions/checkout@v5
- uses: actions/checkout@v5
  with:
    repository: your-organization/guidelines
    path: .catalogue
- run: assay check --catalogue .catalogue
```

To use the same catalogue each time, give the second checkout a `ref`.

[The exit codes](../reference/assay.md#exit-codes) say what stops the build.

## Check the guidance

Run `smelt status` with a checkout of the catalogue beside the code. It ends with 1 when the
guidance does not match the decisions. Give that checkout a `ref`, or a change in the
catalogue stops your build.

## Check a catalogue

```yaml
- uses: actions/checkout@v5
- run: assay validate --catalogue .
```

Install `assay` before this step, as [here](../getting-started/installation.md).
