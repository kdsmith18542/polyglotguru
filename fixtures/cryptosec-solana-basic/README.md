# cryptosec-solana-basic fixture

A synthetic Anchor-style Solana Rust program (no third-party code, never built
or executed) for project classification.

- `Anchor.toml` and the `anchor-lang` dependency in `Cargo.toml` mark the
  project as `ecosystem: rust` with additive `frameworks` labels `anchor`,
  `cargo` and `solana` (they do not change the audit schema version).
- `src/lib.rs` is a minimal Anchor program; `pcara cryptosec audit` reports it
  as a Rust project and executes nothing.
