# ADR-0001: Workspace layout

**Status:** Accepted, 2026-12-05

## Context

The Rust engine replaces a Python and React application that already occupied
the repository. Contracts, fixtures and reviews are shared between the two.

## Decision

1. The Cargo workspace lives at the repository root, next to the v1
   directories. The v1 code is not moved.
2. A crate is added only when it has a tested responsibility.
3. Dependencies point one way: the CLI depends on the engine, and lower-level
   crates never depend on the CLI.
4. Published schemas live in `schemas/` and test inputs in `fixtures/`.

## Consequences

The v1 application keeps working while the engine develops, and CI has to cover
both. A separate repository was rejected because it would have duplicated
contracts and fixtures.
