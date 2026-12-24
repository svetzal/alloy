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

The build stops for what got worse: an adopted intent that was held before and is broken
now. It does not stop for an intent that the code does not hold yet, so you can adopt
intents on the first day and add this step at once. The report lists them as "Adopted, not
held yet".

What was held before is in the records. When the code holds more intents than before, run
`assay check --apply` and commit `.intent/`. From then on, the build guards those too. Before you
record a run, read what it says is broken. When a check only looks for faults, a new fault
stops the build only until it is recorded.

[The exit codes](../reference/assay.md#exit-codes) say exactly what stops the build.

## Check the guidance

Run `smelt status` with a checkout of the catalogue beside the code. It ends with 1 when the
guidance does not match the decisions. Give that checkout a `ref`, or a change in the
catalogue stops your build.

## Check a catalogue

```yaml
- uses: actions/checkout@v5
- run: assay validate --catalogue .
- run: assay calibrate --catalogue .
```

The second command [tries the checks](editing-a-catalogue.md#prove-the-checks) of the language
packs, so it needs the toolchains that they need. Give it `--language` to try one pack in a job.

Install `assay` before these steps, as [here](../getting-started/installation.md).
