<img src=".github/assets/header.webp" width="840" alt="Checkable CLI">

# Checkable CLI

Checkable CLI is `check`, one binary that checks law, registers and seals against the open standards of [Checkable Law](https://checkablelaw.org).

Checkable CLI 0.1.0 is a pre-release, under the Apache License 2.0.

## Install

[Installation](https://checkablelaw.org/docs/installation) shows how to download the binary for macOS or Linux and verify its fingerprint before you run it. With stable Rust 1.88 or later and a C compiler, you can build the same release from source:

```sh
cargo install --locked --git https://github.com/checkablelaw/cli --tag v0.1.0 checkable-cli
```

## Use

Make a file and take its fingerprint:

```sh
printf 'The agreement, as both parties read it.\n' > agreement.txt
check seal fingerprint agreement.txt
```

```text
sha256:a38554524329756e535aac3b9c74bbc40de98cd8220e3b576705c4cc58d37341
```

There is one command per standard:

```text
check law <path>                     a citation, a reference or a run's folder, against VLRS
check register <register.json>       a register's facts export, against VCRS
check seal <statement> [<file>...]   a statement and the files it names, against SEAL
```

`check --help` lists the other commands, such as `check register export` and `check seal canonical`, and their options.

[Your first check](https://checkablelaw.org/docs/first-check) checks a real citation of Dutch law. Other guides cover [registers](https://checkablelaw.org/docs/checking-a-register), [seals](https://checkablelaw.org/docs/checking-a-seal) and [output and exit codes](https://checkablelaw.org/docs/output). [The documentation](https://checkablelaw.org/docs) lists them all, including the one on `check law`.

`check` reads only the files you give it and works offline. It reaches the network only with `--fetch`, to download a publisher's file its cache lacks, and with `check finding submit` and `check finding receipt` or their MCP tools, to an address you set yourself. `--fetch` sends one request at a time, at most 2 a second, with the User-Agent `check/<version> (+https://checkablelaw.org)`, or the value of `CHECK_USER_AGENT`.

The `check finding` commands and `check mcp` are on `main` and in no release. They take made-up cases only, and no public intake is open.

## What a pass leaves open

For a citation or a reference, `check law` compares fingerprints with bytes. It doesn't compare labels: change a citation of article 119a to article 120, and it still passes. Read the cited bytes yourself, and compare the article number and heading. `check law` doesn't compare the dates in a citation either: a citation whose `as_of` falls outside its own `in_force` still passes. Compare `as_of` with the period the publisher states for that version. For a run's folder, it checks the format of the rows, not the bytes behind them. No pass says what the law means or whether it applies to your case.

`check register` doesn't show that the facts in an export are true. `check seal` doesn't check a seal's timestamp proof. [What a check proves](https://checkablelaw.org/docs/what-a-check-proves) covers every kind of file.

## Versions

| Standard | Release 0.1.0 checks against |
|---|---|
| SEAL | 1.0 |
| VLRS | 0.1.0-beta.1 |
| VCRS | 0.2.0-beta.2, a draft that is not released |

Release 0.1.0 fails a file that names the VLRS 0.1.0-beta.2 draft. Support for that draft is on `main` and in no release. `check --supports` prints what your copy checks against, and [the changelog](CHANGELOG.md) lists what changed.

`check` was written apart from the standards' other checkers, so each can check the other. [How they compare](docs/comparison.md) lists the tests and the known differences.

## Contributing

[The contributing guide](CONTRIBUTING.md) says how to propose a change, and [building](docs/building.md) how to build and test. [CONTRIBUTORS.md](CONTRIBUTORS.md) names who has worked on it.

## Security

If a check passes where it should fail, report it privately, as [the security policy](SECURITY.md) says.

## Licence

The code is under the Apache License 2.0. See [the licence](LICENSE). The binary carries schemas and annexes of VLRS and VCRS, which are under CC BY 4.0. [The notice](NOTICE) names them. [A separate notice](.github/assets/NOTICE.md) covers the names in `.github/assets`.

## Part of Checkable Law

`check` checks against these three standards:

<a href="https://github.com/checkablelaw/vlrs"><picture><source media="(prefers-color-scheme: dark)" srcset=".github/assets/wordmark-vlrs-dark.png"><img src=".github/assets/wordmark-vlrs-light.png" height="50" alt="VLRS"></picture></a>
<a href="https://github.com/checkablelaw/vcrs"><picture><source media="(prefers-color-scheme: dark)" srcset=".github/assets/wordmark-vcrs-dark.png"><img src=".github/assets/wordmark-vcrs-light.png" height="50" alt="VCRS"></picture></a>
<a href="https://github.com/checkablelaw/seal"><picture><source media="(prefers-color-scheme: dark)" srcset=".github/assets/wordmark-seal-dark.png"><img src=".github/assets/wordmark-seal-light.png" height="50" alt="SEAL"></picture></a>

[Read the guides](https://checkablelaw.org/docs) or see [all standards and tools](https://github.com/checkablelaw).
