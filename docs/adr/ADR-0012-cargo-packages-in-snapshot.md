# ADR-0012: Cargo packages in the snapshot

**Status:** Accepted, 2026-12-22

## Context

Rules about consensus code or cryptography apply to a crate, not to a single
file, so they need to know which crate a file belongs to and what it depends
on.

## Decision

1. The snapshot lists every Cargo package with its version, root, workspace and
   declared dependencies, including scope, version requirement, path and
   rename.
2. Manifests are parsed as TOML. No `cargo` command, build script, lockfile or
   network access is used. Workspace inheritance is applied.
3. A path dependency inside the repository is resolved. Registry and Git
   dependencies are unresolved. Features and target tables are recorded but not
   evaluated.
4. In the graph, packages are nodes that contain their files and have
   `depends_on` edges.
5. An unreadable manifest is a warning, not a failure.

## Consequences

Findings and the cryptography inventory can be grouped by crate. Resolved
versions from `Cargo.lock` are not recorded. `cargo metadata` was rejected
because it runs build tooling and may use the network.
