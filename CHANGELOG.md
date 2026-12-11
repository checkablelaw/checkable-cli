# Changelog

## [Unreleased]

## [0.1.0] - 2026-12-11

**Added**
- `check law`: checks law against VLRS 0.1.0-beta.1, with the output of the standard's own checker, `checker/run`, line for line, for the standard and for a run's folder. In a run's folder, a `.jsonl` file other than the three it reads fails.
- Two choices in `check law` that the standard's checker never meets: a file that names no `standard` gets no version line, where its schema allows that; and a standard's folder whose `core.md` names no version is a usage error, exit 2.
- `check seal`: checks a Seal 1.0 statement, and prints a file's fingerprint or a JSON file's canonical form.
- `check register`: checks a register against VCRS 0.2.0-beta.2, with the commands of `checkablelaw/vcrs-php`'s `bin/vcrs` under exit codes 0, 1 and 2. The README lists where the two tools differ.
- `--json`, `--fetch`, `--cache`, `--standard` and `--supports`. `--fetch` sends the User-Agent `check/0.1.0 (+https://checkablelaw.org)`, or `CHECK_USER_AGENT`.
- The code is under the Apache License 2.0, with a NOTICE: 'Copyright 2026 The Checkable Law contributors'. The bundled schemas and annexes are CC BY 4.0.
