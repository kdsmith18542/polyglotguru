# CryptoSec workflow

This guide takes a project from analyzer output to a reviewed, signed report,
and then compares it with a later audit. PCARA does
all of it on your machine. Two optional steps, marked below, run project code or
can contact an AI provider.

See [CRYPTOSEC.md](CRYPTOSEC.md) for what each part means. The commands assume
`pcara` is [installed](../README.md#install) and that you run them from the
project's root. Results go in `../audit`, outside the project, so they never
become part of what is audited:

```sh
mkdir -p ../audit
```

## 1. Build the audit

Run PCARA's rules and your own analyzer, then import both:

```sh
pcara check . --output ../audit/check-out --allow-partial
slither . --json ../audit/slither.json

pcara cryptosec audit . \
  --sarif ../audit/check-out/findings.sarif \
  --slither-json ../audit/slither.json --slither-version 0.11.5 \
  --threat-model ../audit/threat-model.json \
  --output ../audit/cryptosec-out
```

For a Rust project, leave out the Slither options. Pass `--force` to replace an
earlier audit directory.

## 2. Add evidence (optional)

Record declared dependencies and test results, and attach them:

```sh
pcara cryptosec dependencies . --output ../audit/dependencies.json

forge test --json > ../audit/forge-test.json
pcara cryptosec test-results ../audit/forge-test.json --tool-version 1.5.0 \
  --output ../audit/test-results.json

pcara cryptosec audit . \
  --sarif ../audit/check-out/findings.sarif \
  --slither-json ../audit/slither.json --slither-version 0.11.5 \
  --dependencies ../audit/dependencies.json --test-results ../audit/test-results.json \
  --output ../audit/cryptosec-out --force
```

For Rust tests, pass `cargo test` output with `--format cargo-test`, and add
`--stderr FILE` to name each test binary.

### Run the tests in the sandbox instead (Linux, runs project code)

```sh
# Make the image digest reproducible, then put it in the profile
pcara cryptosec worker prepare-image ../audit/rust-export.tar --output ../audit/rootfs.tar
pcara cryptosec worker validate-profile ../audit/worker-profile.json

pcara cryptosec worker run ../audit/worker-profile.json --command test \
  --image ../audit/rootfs.tar --repo . --out ../audit/worker-out
pcara cryptosec test-results ../audit/worker-out --from-worker --format cargo-test \
  --output ../audit/test-results.json
```

`test` is the ID of a command in your profile. Attach the run with
`--worker-result ../audit/worker-out/worker-result.json`.

### Add an AI review (may send source to a provider)

Read [AI-PROVIDERS.md](AI-PROVIDERS.md) and check the provider's retention terms
before using a hosted model. This example uses a local model server, so the
source stays on your machine:

```sh
export PCARA_LOCAL_AI_URL=http://127.0.0.1:11434/v1
pcara cryptosec ai-review ../audit/cryptosec-out --repo . \
  --provider local --model <model> --output ../audit/ai-review.json
```

A hosted provider also needs `--allow-source-egress <provider>` and
`--max-tokens` or `--max-cost`. Attach the result by building the audit again
with the same inputs and `--ai-review ../audit/ai-review.json`.

## 3. Review the findings

Use the local page, which prints a private link:

```sh
pcara cryptosec review ../audit/cryptosec-out
```

Or apply decisions from a file:

```sh
pcara cryptosec triage ../audit/cryptosec-out --decisions ../audit/decisions.json
```

Export the current decisions to share or reuse them:

```sh
pcara cryptosec decisions ../audit/cryptosec-out --output ../audit/reviewed-decisions.json
```

## 4. Report and gate

```sh
pcara cryptosec report ../audit/cryptosec-out --format html --output ../audit/report.html

# Exits 3 if an open finding is critical
pcara cryptosec gate ../audit/cryptosec-out --fail-on-severity critical

# Exits 3 until every finding has been reviewed
pcara cryptosec gate ../audit/cryptosec-out --require-reviewed
```

## 5. Sign and verify a bundle

Create a key once and keep the private half secret:

```sh
pcara cryptosec keygen --private-key ../audit/signing.key --public-key ../audit/signing.pub
```

Then bundle the audit, and verify it as the recipient would:

```sh
pcara cryptosec bundle ../audit/cryptosec-out --signing-key ../audit/signing.key \
  --output ../audit/report.tar.gz
pcara cryptosec verify-bundle ../audit/report.tar.gz --public-key ../audit/signing.pub \
  --require-post-quantum
```

### Replace a key

Add the new public key to `trusted.keys`, and the old key or its ID to
`revoked.keys`. Bundles from the new key verify, and bundles from the old key
are refused:

```sh
pcara cryptosec verify-bundle ../audit/report.tar.gz \
  --trusted-keys ../audit/trusted.keys --revoked-keys ../audit/revoked.keys
```

`pcara cryptosec inspect-key --public-key ../audit/signing.pub` prints a key's ID.

## 6. Audit again after fixes

Build a second audit the same way in another directory, then compare:

```sh
pcara cryptosec compare ../audit/cryptosec-out ../audit/current-audit --format markdown \
  --output ../audit/comparison.md
```

## In CI

```sh
set -euo pipefail
OUT="$(mktemp -d)"
pcara check . --output "$OUT/check" --allow-partial
pcara cryptosec audit . --sarif "$OUT/check/findings.sarif" \
  --output "$OUT/audit" --allow-partial
pcara cryptosec gate "$OUT/audit" --fail-on-severity high
pcara cryptosec bundle "$OUT/audit" --signing-key "$SIGNING_KEY_FILE" \
  --output "$OUT/report.tar.gz"
```

Passing the gate means that no finding broke the policy. It does not mean the
code is secure.
