# ADR-0017: Policy gate and audit comparison

**Status:** Accepted, 2026-12-16

## Context

Teams want CI to fail on agreed conditions and want to see what changed between
two audits, without overstating what static results show.

## Decision

1. `gate` evaluates severity, status and review criteria on an existing audit.
   At least one is required. It exits `0` on pass and `3` on failure.
   `resolved`, `false-positive` and `accepted-risk` findings count as closed.
2. `compare` matches findings by rule, file, symbol, title, description and
   occurrence. It never matches by finding ID, which depends on the snapshot,
   or by line number alone.
3. `decisions` exports the latest review decisions in the same format that
   `triage` reads.
4. `audit` accepts several analyzer files and keeps each one's origin.
5. `verify-bundle --require-signed` rejects unsigned bundles.

## Consequences

Moved code can appear as one resolved and one new finding, which is preferred
over a wrong match. A missing finding does not prove a fix.
