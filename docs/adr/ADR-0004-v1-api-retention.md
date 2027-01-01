# ADR-0004: Keeping the v1 API and frontend

**Status:** Accepted, 2026-12-05

## Context

The v1 FastAPI service and React frontend were the only working interface when
the Rust engine started. The engine replaces the analysis, not necessarily the
interface.

## Decision

1. The FastAPI service stays as a compatibility layer. It gets no new features,
   only security and migration fixes.
2. The frontend moves to the engine's contracts once those are stable.
3. The v1 Docker socket mount, hard-coded model and build execution are defects
   and do not carry over.
4. Removing a v1 service needs a coverage table, a migration path for stored
   data and a release note.

## Consequences

The repository contains two analysis paths for now, and each test says which
one it covers. [LEGACY-V1.md](../LEGACY-V1.md) has the coverage table.
