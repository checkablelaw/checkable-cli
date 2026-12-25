# Building Checkable CLI

How Checkable CLI's binary, `check`, is built, and for which platforms. A release ships one binary for each platform in the table below that it was built for.

## Build for your own machine

Requires stable Rust 1.88 or later (edition 2024).

```
cargo build --release
```

The binary is `target/release/check`. Run `target/release/check --supports` to see which standard versions it implements.

## Platforms

| Target | For | Linked against | In 0.1.0 |
|---|---|---|---|
| `aarch64-apple-darwin` | macOS on Apple silicon | `libSystem` only | yes |
| `x86_64-apple-darwin` | macOS on Intel | `libSystem` only | yes, run under Rosetta 2 |
| `x86_64-unknown-linux-musl` | Linux, x86_64 | nothing: static | yes, if the release workflow built it |
| `aarch64-unknown-linux-musl` | Linux, arm64 | nothing: static | yes, if the release workflow built it |

On Linux the musl targets give one static file that needs no library from the host. macOS has no static linking, so the macOS builds link the system library every Mac has.

```
cargo build --release --target aarch64-apple-darwin
cargo build --release --target x86_64-apple-darwin

rustup target add x86_64-unknown-linux-musl aarch64-unknown-linux-musl
cargo build --release --target x86_64-unknown-linux-musl
cargo build --release --target aarch64-unknown-linux-musl
```

No OpenSSL is linked: `--fetch` uses rustls, with `aws-lc-rs` for its cryptography, and `aws-lc-sys` compiles C. So building the Linux targets on a Mac needs a C compiler for each, such as `cargo zigbuild --release --target x86_64-unknown-linux-musl`, or a build on a Linux machine. Without the `fetch` feature (below), the build is Rust alone and links with the toolchain's own `rust-lld`:

```
CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld \
  cargo build --release --no-default-features --target x86_64-unknown-linux-musl
```

## Without the network

```
cargo build --release --no-default-features
```

This leaves out the `fetch` feature, so the binary has no `--fetch` and no code that reaches a network. It depends on `sha2` and `regex` and nothing else.

## What a release holds

- One binary per target, named `check-<version>-<target>`.
- `SHA256SUMS`, one fingerprint per binary. See [fingerprints](fingerprints.md).
- `NOTICE`, since every binary carries the schemas of VLRS and VCRS and VCRS's annexes, which are CC BY 4.0.

A version with a SemVer pre-release part, such as `0.2.0-beta.1`, becomes a pre-release on GitHub, so it is never the latest release. After 0.1.0, the release workflow never changes a release that exists. Don't run the workflow for 0.1.0 again: GitHub then uses the workflow of that tag, which replaces the published files. When a run stops halfway and leaves a draft, delete the draft on GitHub and run the workflow again.

## Tests

The tests need SEAL, VLRS and VCRS checked out beside this repository, at the commits `.github/workflows/ci.yml` pins:

```
checkablelaw/
  cli/
  seal/
  vcrs/
  vlrs/
```

From VLRS they read `core.md`, `schema/`, `releases/0.1.0-beta.1/`, `vectors/nl/` and `vectors/rows/`, the runs `runs/ca/`, `runs/ca-on/` and `runs/nl/`, `examples/level-1/` to `level-3/`, and `checker/` with the publisher's bytes in `checker/cache/`. To compare `check law` with `checker/run`, set `VLRS_VENV` to a Python environment that has jsonschema:

```
python3 -m venv /tmp/vlrs-venv && /tmp/vlrs-venv/bin/pip install 'jsonschema>=4.23'
VLRS_VENV=/tmp/vlrs-venv cargo test
cargo clippy --all-targets
```

The tests run SEAL's and VCRS's `vectors/`, hold the built-in schemas and annexes byte for byte equal to the standards' own folders, replay VCRS for PHP's frozen answers, compare `check law` with VLRS's `checker/run` on every folder it reads and on seeded rows that break each rule of core 10.5, and run `check` itself on each kind of file. CI runs them on stable Rust and on 1.88.

GitHub is short of Macs. When it finds none for a job in about 15 minutes, it cancels the job before any step runs, and a higher `timeout-minutes` doesn't change that. On `main`, `.github/workflows/retry.yml` then runs the lost job again, up to six attempts in all. It never retries a run in which a check failed. The release workflow has no such retry: use 'Re-run failed jobs' on its page.

## Crates

| Crate | Does | Builds for the browser |
|---|---|---|
| `checkable-seal` | Fingerprint, I-JSON reading, canonical JSON (RFC 8785), statement, with SEAL's refusal codes | yes, no I/O |
| `checkable-schema` | A JSON Schema 2020-12 subset that stops on any keyword it does not implement, for both standards' schemas | yes, no I/O |
| `checkable-vlrs` | VLRS: the citation check of core 5.4, the replay of core 6.5, fault rows, controls | yes, the bytes come through a `Publisher` |
| `checkable-vcrs` | VCRS: reading an export and its CSV, grading per annex, findings and coverage, the snapshot root, inclusion proofs, the manifest and the conformance statement | yes, no I/O |
| `checkable-cli` | The `check` binary; its `fetch` feature, on by default, adds `--fetch` | no |

The standards' crates are named for the standard they implement. Every crate forbids `unsafe` code. 'Builds for the browser' is the design: no wasm build has run.

## Dependencies

| Crate | Used by | Trusted for |
|---|---|---|
| `sha2` (RustCrypto) | `checkable-seal` | SHA-256 |
| `regex` | `checkable-schema` | the `pattern` keyword of the schemas |
| `ureq` | `checkable-cli`, only with the `fetch` feature | HTTPS to the publisher, over rustls with webpki-roots |
