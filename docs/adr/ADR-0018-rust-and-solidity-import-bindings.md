# ADR-0018: Rust and Solidity import resolution

**Status:** Accepted, 2026-12-22

## Context

Python and TypeScript imports already resolve to the file and symbol they name.
Rust and Solidity recorded only the import path, so references stopped at the
file boundary.

## Decision

1. Rust and Solidity use the existing `bindings` field. The schema does not
   change.
2. Rust records each `use` leaf with its alias. `*` is a wildcard, `as _` binds
   nothing and `extern crate` binds a module. Solidity records named,
   namespace and wildcard imports.
3. Rust paths are resolved through `crate`, `self`, `super`, inline modules,
   module files, workspace crates and `pub use` re-exports, up to four levels.
   Visibility is not checked.
4. A name that cannot be followed stays in the snapshot as unresolved.
5. Wildcards record the module they open. Names that might come from them are
   not guessed.

## Consequences

Graph references can cross files in both languages. Third-party imports stay
unresolved but countable. Method calls, macros, `#[path]` attributes and
Solidity remappings are not resolved. Language servers were rejected because
they run project tooling.
