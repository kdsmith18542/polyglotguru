# CryptoSec benchmark corpora

- `corpus.json`, the reference corpus, pins five real crypto projects and lists
  the published issues that affect each pinned release, plus the
  quantum-vulnerable primitives each uses.
- `heldout.json`, the held-out corpus, does the same for twelve projects that no
  rule was written against. It also records how they were selected and which
  advisories were left out.

`scripts/cryptosec_benchmark.py` fetches the pinned commits at run time and
scores `pcara check` against this ground truth. No project source is kept in
this repository.

See [`docs/CRYPTOSEC-BENCHMARK.md`](../../docs/CRYPTOSEC-BENCHMARK.md) for both
corpora, how scoring works, how to reproduce it and the results.
