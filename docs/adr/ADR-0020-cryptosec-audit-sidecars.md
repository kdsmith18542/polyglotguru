# ADR-0020: Evidence attached to audits

**Status:** Accepted, 2026-12-18

## Context

Dependency records and test results were separate files. Nothing tied them to an
audit, and bundle signatures did not cover them.

## Decision

1. `audit --dependencies` and `--test-results` attach these files. Each is
   limited to 16 MiB, checked against its schema and rewritten in a fixed form.
2. `audit.json` gains an optional `sidecars` section with a summary and digest
   of each file. Older audits stay valid.
3. Attached evidence is context. It does not change the audit ID, status,
   findings, gate or comparison. Warnings are listed under unknowns.
4. An audit whose attached file is missing or changed fails to load. Triage
   keeps the files.
5. Bundles include the files in a fixed order, so the bundle ID and signature
   cover them.

## Consequences

A recipient sees the same evidence the reviewer saw. Later records use the same
mechanism for worker results, AI reviews and economic inputs. Embedding the
full content in `audit.json` was rejected because it would duplicate data, and
running tests during an audit because audits never execute code.
