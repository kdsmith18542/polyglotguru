# ADR-0003: Tree-sitter parsing and capability tiers

**Status:** Accepted, 2026-12-05. Amended by
[ADR-0011](ADR-0011-cryptosec-language-order.md), which adds Rust and Solidity.

## Context

PCARA needs one parsing approach for many languages that works on incomplete
code and never builds the project. Syntax alone cannot answer every question,
so the output has to say what was and was not established.

## Decision

1. Tree-sitter supplies syntax, declarations and imports.
2. It does not supply call graphs, data flow, macro expansion or overload
   resolution. References found from syntax are marked heuristic or unresolved.
3. Compiler-based adapters may add facts later. Each fact records its source,
   and no adapter runs project code during a scan.
4. Python and TypeScript come first.
5. Every language declares its grammar version, capability tier and known
   limitations. Scans report the tier they reached.

## Consequences

New languages can be added one at a time with a clear statement of support.
Cross-language links can work from schemas where no call graph exists. Compiler
APIs for TypeScript were rejected for the first version because of their size.
