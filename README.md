<picture>
  <source media="(prefers-color-scheme: dark)" srcset="art/readme-banner-dark.png">
  <img src="art/readme-banner-light.png" alt="Checkable CLI: Check a register, a citation or a seal on your own machine. One binary. It reads only the files you give it." width="1600">
</picture>

# Checkable CLI

Checkable CLI is `check`, one binary that checks law, registers and seals against the open standards of [Checkable Law](https://checkablelaw.org).

Checkable CLI 0.1.0 is a pre-release, under the Apache License 2.0.

## What it checks

`check law` checks against [VLRS](https://vlrs.org), `check register` against [VCRS](https://vcrs.org) and `check seal` against [Seal](https://github.com/checkablelaw/seal). The standards' vectors are the contract. Checkable CLI implements them as one program among any that pass them.

check reads only the files it is given. It reaches the network only with `--fetch`, to get publisher bytes its cache lacks: one request at a time, at most 2 a second, with the User-Agent `check/<version> (+https://checkablelaw.org)`, or the value of `CHECK_USER_AGENT` when it is set.

## Install

```
cargo install --locked --git https://github.com/checkablelaw/checkable-cli --tag v0.1.0 checkable-cli
```

This builds `check` from source with stable Rust 1.88 or later. Each release also has a binary for each platform [building](docs/building.md) lists, with `SHA256SUMS`: check its fingerprint before you run it, as [fingerprints](docs/fingerprints.md) shows.

## Use

```
check law <path>                  a citation, reference, vector, fault row, formalisation.json, a .jsonl of rows,
                                  a run's folder or a standard's folder; check says what it took the file for
check seal <statement> [<file>...] a Seal statement, and the files it points at that you give
check seal fingerprint <file>     the fingerprint of a file's bytes
check seal canonical <file>       a JSON file in its canonical form (RFC 8785)
check register <register.json>    a register's facts export, with --records=<records.csv> when the records are apart
check register export|statement|manifest|proof|verify ...
                                  the other commands of VCRS for PHP's bin/vcrs; check --help lists their options
check --supports                  which version of each standard this tool implements
```

`--json` prints one JSON object for machines. The exit code is 0 when everything checked passed, 1 when a check failed and 2 when check could not run.

## Check it

Two checkers check VLRS, and two check VCRS, and either one is enough. Neither needs the other, and neither needs Steddle. They were written apart. If they disagree, open an issue: a disagreement is a bug in one of them or a gap in the text.

**VLRS.** The other checker is the standard's own, `checker/run` in [checkablelaw/vlrs](https://github.com/checkablelaw/vlrs). It needs Python 3 and one package, jsonschema, which it installs into a local environment on its first run. `check law <run folder>` prints what `checker/run <run folder>` prints, line for line, with the same exit codes. `check law ../vlrs` prints what `checker/run` prints for the standard, after one line of its own that names the folder it checked. One exception: where a file fails a schema, both fail the same line, but `check` words the problems under it its own way. When `VLRS_VENV` names a Python environment that has jsonschema, `cargo test` compares the two outputs byte for byte, with their exit codes. It covers every folder `checker/run` reads: the standard itself, `runs/ca`, `runs/ca-on`, `runs/nl` and `examples/level-1` to `level-3`. It also covers the 40 vectors of `vectors/rows/`, each as the rows of a run, and 12 runs of references seeded to break one rule of 10.5 each, at least one for every rule. Without `VLRS_VENV`, it prints 'SKIPPED' with the reason.

**VCRS.** The other checker is [VCRS for PHP](https://github.com/checkablelaw/vcrs-php), the PHP validator for VCRS. `check register` takes over the commands of its `bin/vcrs` at `3327f79`, for VCRS 0.2.0-beta.2. `cargo test` runs these checks:

- The standard's 138 vectors all pass.
- 604 of VCRS for PHP's 606 test cases pass. 583 replay every call the PHP suite made and get the answer PHP gave, frozen in `crates/checkable-vcrs/tests/frozen/`. 7 command-line cases are in `crates/checkable-cli/tests/cli.rs`. 11 cases that check tables and versions are ported to Rust. 2 cases run VCRS for PHP's second implementation in Python; `check` gets the published fingerprints, root, manifest and proofs they check right, in `crates/checkable-vcrs/tests/vectors.rs`.
- 2 cases are counted out: PackageTest's 'installs beside the standard it reads and checks the example', once as `project` and once as `clone`. Each installs VCRS for PHP with Composer and runs its `bin/vcrs`. They check how the PHP package installs, which a Rust binary has no counterpart for.

Where the two tools differ, the text of VCRS decides, and each difference goes to the maintainers of both:

- **Exit codes.** `bin/vcrs` gives each outcome its own code. `check register` keeps check's three: 0 stays 0; 1, 4, 5 and 6 become 1; 2 and 70 become 2; 3 becomes 1 for an export that isn't valid or names a record it lacks, and 2 for a missing file. A usage error prints check's usage line, not `bin/vcrs`'s usage text.
- **A number past the largest double**, such as `1e400`. PHP reads it as infinity and refuses it later. `check` refuses the text as not JSON.
- **A proof file that names a member twice**, given to `verify`. PHP reads the proof with plain `json_decode`, takes the last value and goes on. `check` refuses it as not a proof, as it refuses a duplicate member in every file it reads.
- **Facet columns named `facet.0`, `facet.1`, … in order** in a records CSV. PHP makes the facets a list. `check` keeps them an object with the keys `0`, `1`, ….
- **A subgroup named like an integer**, such as `7`, declared in `opt_in_residents`. PHP turns the key into a number and reports `unknown_subgroup`. `check` copies this, so the two agree.
- **A map whose keys are `0` to n-1 in order**, such as record ids `0` and `1`. PHP writes it as a JSON list, and an empty map as `[]`. `check` copies this, so the two agree.

Two jobs for the standard's maintainers aren't built yet: `check register example`, to reseal the worked example, and `check register release-ready`, to guard a release.

**Seal.** Seal's own vectors check it, and `check seal` passes all of them.

The tests need Seal, VLRS and VCRS beside this repository; [building](docs/building.md) shows the folders, the crates and what each dependency is trusted for.

## Versions

Checkable CLI 0.1.0 implements Seal 1.0, VLRS 0.1.0-beta.1 and VCRS 0.2.0-beta.2, and `check --supports` prints them. A standard's version is never Checkable CLI's version. To check against a newer version of a standard without a new binary, pass `--standard <folder>`.

On `main`, and in no release yet, `check law` also implements VLRS 0.1.0-beta.2, the current draft, which is published for comment and not released. `check --supports` names VLRS 0.1.0-beta.1 as released and 0.1.0-beta.2 as the current draft. As VLRS core 9 sets out, a check runs against the version a folder names: its `formalisation.json`'s, else the first a row names. A folder that names 0.1.0-beta.1 is checked against that version's schemas, without the rules of core 10.5, and passes as it did. A folder that names 0.1.0-beta.2, or no version that is released or the current draft, is checked against the draft, with every row against the rules of 10.5. A single file is checked against the version it names in the same way.

## Changelog

See [the changelog](CHANGELOG.md).

## Contributing

[CONTRIBUTING.md](CONTRIBUTING.md) says how to comment and propose a change, [SECURITY.md](SECURITY.md) how to report a vulnerability, [CONTRIBUTORS.md](CONTRIBUTORS.md) who has worked on it, and [Checkable Law's governance](https://github.com/checkablelaw/.github/blob/main/GOVERNANCE.md) who decides and how versions change.

## Part of Checkable Law

[Checkable Law](https://checkablelaw.org) publishes open standards and tools for legal claims that anyone can check: each standard publishes its text and its test vectors, so anyone can run the check again.

Standards:

- [VCRS](https://vcrs.org): how a claimant register shows who stands behind a collective action. Source: [checkablelaw/vcrs](https://github.com/checkablelaw/vcrs).
- [VLRS](https://vlrs.org): checkable citations of law, and references resolved against a date. Source: [checkablelaw/vlrs](https://github.com/checkablelaw/vlrs).
- [Seal](https://github.com/checkablelaw/seal): the fingerprint, canonical JSON and statement that VCRS and VLRS rest on.

Tools:

- [Checkable CLI](https://github.com/checkablelaw/checkable-cli) (this repository): `check`, one binary that checks law against VLRS, registers against VCRS and seals against Seal.
- [VCRS for PHP](https://github.com/checkablelaw/vcrs-php): the PHP validator for VCRS.

## Licence

The code is under the Apache License 2.0 (see [LICENSE](LICENSE)). The binary carries the five schemas of VLRS and the three schemas and ten annexes of VCRS, which are under CC BY 4.0; [NOTICE](NOTICE) names them and where they come from, and a release ships it beside the binary.
