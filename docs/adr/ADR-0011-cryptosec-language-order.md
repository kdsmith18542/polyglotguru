# ADR-0011: Rust and Solidity parsing

**Status:** Accepted, 2026-12-22. Amends
[ADR-0003](ADR-0003-tree-sitter-strategy.md).

## Context

CryptoSec has to cover smart contracts and the node, consensus and wallet code
around them. Most of that code is Solidity and Rust.

## Decision

1. Rust is added first, then Solidity, as Tree-sitter adapters with the same
   capability tiers as Python and TypeScript.
2. The adapters read syntax only. Macros are not expanded, `cfg` attributes are
   not evaluated, and no code is built or run.
3. CryptoSec is a separate component that reads the exported snapshot and
   graph, so the engine stays general.
4. Vyper, Move and Cairo wait until a grammar can be pinned and fixtures exist.

## Consequences

Rust covers both on-chain programs and node code, so it reaches the most code
per adapter. C#, Java, Go, C and C++ are still read only for cross-language
links.
