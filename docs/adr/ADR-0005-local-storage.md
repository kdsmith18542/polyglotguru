# ADR-0005: Local workspace storage

**Status:** Accepted, 2026-12-05

## Context

Incremental scans and stored results need a local index, and PCARA must not
require a database server.

## Decision

1. A workspace is a SQLite database, `.pcara/workspace.db`, and a directory of
   files named by their SHA-256, `.pcara/artifacts/`.
2. Snapshots and exports are immutable files. The database indexes them and
   never changes them.
3. The database uses write-ahead logging, foreign keys, a busy timeout and
   explicit schema migrations, with one writer at a time.
4. The workspace is a cache. It can be deleted and rebuilt by scanning again.
5. No secrets are stored, and encryption at rest is out of scope.

## Consequences

Scans work with no services. A backup is the database plus the artifact
directory. Loose JSON files were rejected because queries and invalidation need
an index.
