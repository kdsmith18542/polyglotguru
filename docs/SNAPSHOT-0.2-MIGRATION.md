# Migrating from schema 0.1.0 to 0.2.0

Schema `0.2.0` applies to the PCARA project snapshot and graph. Fields that
existed in `0.1.0` keep their meaning apart from the rename below. `pcara
validate` accepts only the current version, so regenerate stored exports with
`pcara scan`.

## Snapshot

| Area | 0.1.0 | 0.2.0 |
|---|---|---|
| `schema_version` | `"0.1.0"` | `"0.2.0"` |
| `repository.revision` | Commit SHA or null | Renamed to `repository.commit_sha` |
| `repository` | `root_name`, `vcs`, `revision`, `dirty` | Adds `origin` (remote address without credentials, or null) and `tree_hash` (or null). Scanning a subdirectory finds the enclosing Git repository |
| `inventory.completeness` | Absent | `complete`, `partial` or `failed` |
| `artifacts` | Absent | `graph_sha256` and `file_manifest_sha256` |
| `analysis` | Absent | `engine_version` and `parser_versions` |
| `imports[].bindings` | Absent | Imported and local names, with their target file and symbol |
| `packages` | Absent | Cargo packages and declared dependencies |
| `bridges` | Absent | Cross-language links with evidence ([ADR-0007](adr/ADR-0007-bridge-identity.md)) |
| `evidence` | `method`, `parser`, `parser_version` | Adds optional `file_path`, `range` and `facts` |
| `snapshot_id` | Hash of schema, engine, profile and files | Also covers the scan policy and parser versions |
| JSON layout | Field order of the code | Keys sorted, two-space indent, trailing newline |

## Graph

- New node kinds: `route` and `package`.
- New edge kinds: `defines_route`, `calls_route`, `bridges_to` and
  `depends_on`.
- References resolved through imports have `resolution: "resolved"` and
  `confidence: "high"`. Unresolved references stay in the snapshot and produce
  no edge.

## Checklist for consumers

1. Accept `0.2.0` and reject unknown major versions.
2. Read the commit from `repository.commit_sha`. Treat `origin` and
   `tree_hash` as nullable, and `dirty: null` as unknown.
3. Show `inventory.completeness` so partial scans are visible.
4. Check `artifacts.graph_sha256` when pairing files, or run `pcara validate
   <export-dir>`.
5. Read names from `imports[].bindings` instead of parsing `target`.
6. Keep the `state` and `evidence` of every bridge, and do not treat a
   `candidate` as `confirmed`.
