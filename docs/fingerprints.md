# Fingerprints

Check that a `check` binary is the one a release published before you run it.

## What a release publishes

Each release publishes `SHA256SUMS` beside its binaries, with one line per binary. A fingerprint is spelled as in SEAL: `sha256:` and 64 lowercase hex digits.

```
sha256:<64 lowercase hex>  check-0.1.0-aarch64-apple-darwin
sha256:<64 lowercase hex>  check-0.1.0-x86_64-apple-darwin
sha256:<64 lowercase hex>  check-0.1.0-x86_64-unknown-linux-musl
sha256:<64 lowercase hex>  check-0.1.0-aarch64-unknown-linux-musl
```

The `sha256:` prefix means `sha256sum -c` can't read the file as it stands. Compare one line at a time instead.

## Check a binary before use

1. Download the binary for your platform and `SHA256SUMS` from the same release.
2. Take the fingerprint your copy should have, and the one it has. On Linux:

   ```
   bin=check-0.1.0-x86_64-unknown-linux-musl
   want=$(grep "  $bin\$" SHA256SUMS | cut -d' ' -f1)
   got="sha256:$(sha256sum "$bin" | cut -d' ' -f1)"
   [ "$got" = "$want" ] && echo "fingerprint matches" || echo "fingerprint differs"
   ```

   On macOS, use `shasum -a 256` in place of `sha256sum`.
3. Run the binary only when it prints `fingerprint matches`.

Use your system's own SHA-256 tool for this step, not `check seal fingerprint`, because a binary can't vouch for itself. Once one copy matches, `check seal fingerprint <file>` prints the same spelling for any other file.

## Pin one version

A project that runs `check` in its build should pin one version and the fingerprint of each binary it uses, in its own configuration. An upgrade changes the pin and is reviewed like any other change. When the fingerprint differs, the build stops before it runs the binary.
