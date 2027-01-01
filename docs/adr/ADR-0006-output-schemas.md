# ADR-0006: Output schemas and versioning

**Status:** Accepted, 2026-12-05

## Context

Other tools have to read PCARA's output without depending on its code.

## Decision

1. Every output format has a versioned JSON Schema in `schemas/`.
2. Each export carries its schema version, producer version, content-derived
   snapshot ID, repository identity, parser versions, completeness and
   limitations.
3. Paths are relative to the repository, in POSIX form. Host paths and user
   names never appear.
4. Every graph edge records how it was found and whether it is confirmed,
   candidate, inferred or unresolved. AI output never creates a graph fact.
5. Findings carry a rule, severity, confidence, evidence and remediation.
6. Minor versions may add optional fields. Removing or changing a field takes a
   major version.
7. The same input and tool versions give the same output. Timestamps are kept
   apart from compared content.
8. `pcara validate` checks exports against the schemas.

## Consequences

Schema changes are reviewed as contract changes, and consumers can test against
the published fixtures. Exposing the database layout or using only Protobuf was
rejected: JSON is easier to inspect and compare.
