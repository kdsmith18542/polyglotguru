# ADR-0015: Local review server

**Status:** Accepted, 2026-12-15

## Context

Reviewers need to read findings and record decisions without editing JSON.
Finding text comes from untrusted repositories and tools.

## Decision

1. `pcara cryptosec review` serves a review page using only the standard
   library.
2. It binds to loopback addresses only and refuses any other address.
3. Each run creates a random 256-bit token. It is part of the page address and
   is also required as a header on changes. `Host` and `Origin` are checked, no
   CORS headers are sent, and request sizes and times are limited.
4. The page has no external assets and a strict content security policy. All
   text is escaped and never inserted into scripts.
5. Decisions go through the same code as file-based triage, so history and
   audit IDs are preserved.

## Consequences

There are no accounts, TLS or remote access. A shared or hosted review service
would need a separate design. Only one writer should use an audit at a time.
