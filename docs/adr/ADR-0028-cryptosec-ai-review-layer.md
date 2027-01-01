# ADR-0028: AI review

**Status:** Accepted, 2026-12-24

## Context

A language model can suggest problems that no rule describes, but it can also
invent them, and using a hosted model means sending source code away.

## Decision

### 1. A separate command

`pcara cryptosec ai-review` reads a finished audit, rescans the repository and
stops if the code has changed. It writes one file, which `audit --ai-review`
attaches as evidence. Scans, checks and audits never call a model.

### 2. Consent and budget

- Requests count as full source code. A hosted provider is refused unless
  `--allow-source-egress` names it and `--max-tokens` or `--max-cost` is set.
- The default provider is `opencodego` with model `deepseek-v4.1-flash`. Every
  other provider needs an explicit model.
- Only OpenRouter accepts retention settings per request. For the others the
  operator has to choose a suitable model and account.
- Secrets are redacted before sending. Records keep hashes and usage, never
  prompts.
- `replay:FILE` uses recorded answers, for tests and repeatable results.

### 3. What is reviewed

Functions with findings, state-changing Solidity entry points, and Rust
functions that handle RPC, peers, consensus or keys, together with the
functions they call within two steps. The most severe come first, up to
`--max-areas`, 25 by default. Each request holds the function, its direct
callers and callees within a line budget, and the findings in those lines.

### 4. Quoted evidence

Each claim must quote exact lines. It is dropped, with the reason recorded, when
the file, lines or quote do not match the source that was shown.

### 5. Refutation

A second request argues against each remaining claim. Its objections count only
if their quotes also match.

### 6. States

- **Confirmed:** overlaps a finding of the same kind, or a data-flow finding,
  and was not refuted.
- **Likely:** found only by the model and not refuted.
- **Candidate:** every other claim with valid quotes.

All of them have status `candidate` and are never marked validated. Reports list
confirmed and likely claims, with candidates in an appendix.

### 7. Measurement

Quality is to be measured on the CryptoSec benchmark. Until a run with a live
model exists, no claim is made about it.

## Consequences

The free engine makes no network calls. Trusting a model's citations, sending
whole repositories and calling a model inside `audit` were all rejected.
Refuted claims are kept because a refutation is also a model's opinion.
