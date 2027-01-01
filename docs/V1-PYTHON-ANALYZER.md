# Ported v1 Python analyzer

`pcara analyze-v1` runs the Python analyzer from the
[legacy application](LEGACY-V1.md), rewritten in Rust on Tree-sitter. It keeps
the original output shape for comparison and also emits normalized findings.

```sh
pcara analyze-v1 fixtures/v1-python-parity --json
pcara analyze-v1 path/to/repo --analysis-types security_analysis,complexity_analysis --json
```

| Analysis type | What it reports | Normalized output |
|---|---|---|
| `syntax_analysis` | Valid and total files, per-file counts, syntax errors | Diagnostics `v1.python.syntax_error` and `v1.python.invalid_utf8` |
| `dependency_analysis` | Module map and per-file imports | `imports` edges with evidence |
| `complexity_analysis` | Cyclomatic complexity per function, flagged above 10 | `PCARA.V1.PY.HIGH_COMPLEXITY` |
| `security_analysis` | Direct calls to `eval`, `exec`, `compile`, `__import__`, `input`, `raw_input` and `open` | `PCARA.V1.PY.DANGEROUS_CALL.<name>` |
| `architecture_analysis` | Package structure and model/view/controller file names | Legacy output only |

Findings follow `finding.schema.json` `1.0.0` with status `candidate`, a
repository-relative location and the analyzer's name and version as evidence.

## Compatibility with the original

`crates/pcara-analyzers/tests/parity.rs` runs the original Python analyzer and
the port on the same fixture and compares all five results. The port keeps
these behaviors of the original on purpose:

- `async def` functions are not counted.
- Control flow in a nested function counts toward the enclosing function.
- Files with syntax errors are skipped by every pass except syntax analysis.
- Attribute calls such as `obj.eval(...)` are not flagged.

Two things differ: lists are emitted in a fixed order, and syntax error
messages come from Tree-sitter, so their wording is not identical.

## Limits

The analyzer matches syntax. It does not check types or follow data, so each
finding needs a human look.
