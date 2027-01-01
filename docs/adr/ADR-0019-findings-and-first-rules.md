# ADR-0019: Findings, `pcara check` and the first rules

**Status:** Accepted, 2026-12-22

## Context

PCARA needs rules for the code that contract audits often skip, and an
inventory of cryptography that quantum computers will break. Results should
work with the tools that already read the `finding` format.

## Decision

1. Rules emit ordinary `finding` `1.0.0` documents with status `candidate`.
2. `pcara check` scans, runs the rules and writes `findings.json`,
   `findings.sarif` and `check.json`.
3. `check.json` lists the rules that ran, the files checked and skipped, and
   what the rules do not cover.
4. Confidence is high when the code itself shows the fact, medium when a
   pattern usually means a problem, and low when a person has to decide.
5. Rules read the files that were scanned and never run them. Files that
   changed since the scan, failed to parse, are vendored or generated, or hold
   Rust tests are skipped and listed.
6. The first set covers a post-quantum inventory (`PQC-INV-001`) and Rust rules
   for unsafe code, secrets in debug output, unchecked arithmetic, panics on
   untrusted input and nondeterminism in consensus code.
7. Finding IDs are stable across runs and machines.
8. `--fail-on <severity>` exits `3` when a finding reaches that severity.

## Consequences

Untrusted input is recognized by names and types within a function, so some
cases are missed and some reports are wrong. Regular expressions were rejected
as a basis for rules because they cannot tell code from comments, and SARIF
alone because it cannot describe coverage.
