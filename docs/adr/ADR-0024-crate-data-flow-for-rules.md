# ADR-0024: Data flow for Rust rules

**Status:** Accepted, 2026-12-22

## Context

Many published bugs come from storing or acting on data before it is checked.
The check is often in a helper function, so a rule that reads one function at a
time either misses the bug or reports every caller.

## Decision

1. A small data-flow pass lives in `pcara-rules`. The snapshot does not change.
2. It covers one Cargo package at a time. Tests and mocks are left out.
3. Within a function, a value is followed from a parameter through `let` and
   `for` to the calls that use it.
4. Across functions, calls are matched by name, up to three levels deep. Traits,
   generics, macros and other crates are not followed.
5. `RUST-UNVERIFIED-001` uses the pass. It reports a public function that stores
   signed data, such as a transaction or block, before any verification call.
   It stays quiet when every caller in the workspace verifies the value first.

## Consequences

Verification through renamed values, struct fields, traits or external callers
is not seen, so each finding is a question for a reviewer. `check.json` states
this. Using the compiler was rejected because it requires building the project.
Results are in [CRYPTOSEC-BENCHMARK.md](../CRYPTOSEC-BENCHMARK.md).
