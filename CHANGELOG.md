# Changelog

## [Unreleased]

**Added**
- `check law` implements VLRS 0.1.0-beta.2, the current draft, published for comment and not released, beside the released 0.1.0-beta.1. It checks a folder against the version the folder names, with that version's schemas (core 9), so a folder made under 0.1.0-beta.1, such as the Dutch run, passes as it did.
- Under 0.1.0-beta.2, every row of a run's three files is checked against the rules of core 10.5, on a line of its own. Two more lines check the folder as a whole: rule 6, one id per row, and rule 9, one end per target. A reference is read in the columns of a fault row, with its resolution's `basis`, as the standard's own checker reads it.
- The draft's schemas bring its new fields and caveats: W, `read_by`, `source_coverage_from`, `source_regulation_dated`, `target_regulation_dated`, `reads`, `retroactive_commencement` and `ended_on_coverage_start`. The replay of core 6.5 knows `source_date_unknown`.
- `check law` on the standard reads `vectors/rows/`: each vector's rows must break exactly the rules it lists.
- `check finding validate`, `check finding submit` and `check finding receipt`, for the private intake's 0.1 draft contract. It takes made-up cases only, and no public intake is open. `submit` shows the submission and its fingerprint, and sends it only with that fingerprint in `--confirm`. The address and the token come from `CHECK_API_URL` and `CHECK_TOKEN`; neither has a default.
- `check mcp` serves the same three over MCP on stdin and stdout, as `validate_finding`, `submit_finding` and `get_finding_receipt`.
- The schema validator implements `maxProperties`, which the draft's vector schema uses.
- `cargo test` compares `check law` with the standard's `checker/run` byte for byte, with exit codes, on every folder `checker/run` reads, on each vector of `vectors/rows/` as a run's rows, and on references seeded to break each rule of 10.5. CI pins VLRS at the commit the comparison was made against.

**Changed**
- A file or folder that names no version VLRS has released or drafted is checked against the current draft, 0.1.0-beta.2, as the standard's checker does. Checkable CLI 0.1.0 checked it against 0.1.0-beta.1.
- `check --supports` names VLRS 0.1.0-beta.1 as released and 0.1.0-beta.2 as the current draft.
- The VCRS schemas `check register` carries name the standard's address, `https://checkablelaw.org/standards/vcrs/schema/0.2.0-beta.2/`, in place of vcrs.org, as the standard's folder does. Its output does not change.
- The schemas of the VLRS draft `check law` carries name `https://checkablelaw.org/standards/vlrs/schema/0.1.0-beta.2/`, in place of vlrs.org. On a standard's folder other than 0.1.0-beta.1, `check law` tests each schema's `$id`, as the standard's checker does. The schemas of 0.1.0-beta.1 stay as released.
- A single fault row, reference or `.jsonl` of rows that names 0.1.0-beta.2, or no version, also gets a line per row for the rules of 10.5.
- The repository is `checkablelaw/cli`. The package stays `checkable-cli` and the command `check`, and GitHub redirects the old address.
- The README links to the guides at checkablelaw.org/docs. Its comparison with the other checkers, with where `check register` and `bin/vcrs` differ, moved to `docs/comparison.md`.

**Fixed**
- In a run's folder, a row or `formalisation.json` with a number past the largest double, such as `1e400`, is not JSON (`not_finite`), as the standard's checker reads it. `check law` used to pass such a row.

## [0.1.0] - 2026-12-11

**Added**
- `check law`: checks law against VLRS 0.1.0-beta.1, with the output of the standard's own checker, `checker/run`, line for line, for the standard and for a run's folder. In a run's folder, a `.jsonl` file other than the three it reads fails.
- Two choices in `check law` that the standard's checker never meets: a file that names no `standard` gets no version line, where its schema allows that; and a standard's folder whose `core.md` names no version is a usage error, exit 2.
- `check seal`: checks a Seal 1.0 statement, and prints a file's fingerprint or a JSON file's canonical form.
- `check register`: checks a register against VCRS 0.2.0-beta.2, with the commands of `checkablelaw/vcrs-php`'s `bin/vcrs` under exit codes 0, 1 and 2. The README lists where the two tools differ.
- `--json`, `--fetch`, `--cache`, `--standard` and `--supports`. `--fetch` sends the User-Agent `check/0.1.0 (+https://checkablelaw.org)`, or `CHECK_USER_AGENT`.
- The code is under the Apache License 2.0, with a NOTICE: 'Copyright 2026 The Checkable Law contributors'. The bundled schemas and annexes are CC BY 4.0.
