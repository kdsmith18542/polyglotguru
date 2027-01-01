# CryptoSec benchmark

The benchmark measures whether `pcara check` finds published security bugs in
real crypto projects. Each project is pinned to a release that later received
security fixes. The advisories that affect the pinned release are the ground
truth.

There are two corpora, and their results are never added together:

- **Reference corpus:** five projects, one for each kind of code CryptoSec
  covers. The rules were written with its bugs in view.
  ([`corpus.json`](../benchmarks/cryptosec/corpus.json))
- **Held-out corpus:** twelve projects that no rule was written or tuned
  against. It estimates what the rules find in new code.
  ([`heldout.json`](../benchmarks/cryptosec/heldout.json))

| | Reference | Held-out |
|---|---:|---:|
| Known bugs | 26 | 52 |
| Class hits | 15 | 1 |
| Class hits that point at the bug | 12 | 0 |
| Broad-rule hits that point at the bug | n/a | 4 |
| File hits | 24 | 25 |
| Findings | 323 | 959 |
| Unmatched alarms | 17 | 61 |
| Inventory items found | 12 of 12 | 15 of 20 |

- **Script:** [`scripts/cryptosec_benchmark.py`](../scripts/cryptosec_benchmark.py)
- **Script tests:** [`scripts/test_cryptosec_benchmark.py`](../scripts/test_cryptosec_benchmark.py) (run in CI)

[`BENCHMARK.md`](BENCHMARK.md) covers performance, and
[`G2-CORPUS.md`](G2-CORPUS.md) covers the accuracy of cross-language bridges.

## Run it

```sh
cargo build --release --locked -p pcara-cli
python3 scripts/cryptosec_benchmark.py --pcara target/release/pcara
python3 scripts/cryptosec_benchmark.py --pcara target/release/pcara --json   # machine-readable
python3 scripts/cryptosec_benchmark.py --project bdk-wallet                  # one project
python3 scripts/cryptosec_benchmark.py --offline                             # check the manifest only
python3 scripts/cryptosec_benchmark.py --pcara target/release/pcara \
  --manifest benchmarks/cryptosec/heldout.json                               # held-out corpus
```

The script fetches each pinned commit into `target/cryptosec-bench/` (about
130 MB for the reference corpus and 250 MB for the held-out one), refuses to
continue if the checkout is not that commit, and runs `pcara check --allow-partial --no-cache`. It reads the source and never
builds or runs it. It exits 0 whatever the score. A project that `pcara check`
cannot analyse is marked `FAILED` and scored as if nothing was found.

## Reference corpus

| Project | Kind | Release | License | Known bugs | Inventory items |
|---|---|---|---|---:|---:|
| [Zebra](https://github.com/ZcashFoundation/zebra) | Zcash node | `v7.0.0` | MIT OR Apache-2.0 | 15 | 6 |
| [Lighthouse](https://github.com/sigp/lighthouse) | Ethereum consensus client | `v8.2.3` | Apache-2.0 | 4 | 2 |
| [BDK wallet](https://github.com/bitcoindevkit/bdk_wallet) | Bitcoin wallet library | `wallet-3.2.0` | MIT OR Apache-2.0 | 1 | 1 |
| [OpenZeppelin Contracts](https://github.com/OpenZeppelin/openzeppelin-contracts) | Solidity contracts | `v4.7.2` | MIT | 6 | 1 |
| [Consensus specs](https://github.com/ethereum/consensus-specs) | Consensus specification (Python) | `v1.7.0` | CC0-1.0 | 0 | 2 |

The manifest holds the exact commits. The BDK wallet bug has no advisory; it is
described in the 3.2.1 release notes. The consensus specs are included for the
post-quantum inventory only.

## Scoring

For each known bug the manifest records the advisory, its severity, the release
that fixed it, a bug class and the source files that the advisory or its fix
names.

- **Class hit:** a finding in one of the bug's files comes from a rule written
  for the bug's class (`RULES_BY_CLASS` in the script). This is the main score.
- **File hit:** any finding, from any rule, is in one of the bug's files. Most
  of these are coincidence.
- **Broad-rule hit:** the same, for rules that target a class but report many
  findings of uneven value (`BROAD_RULES_BY_CLASS`). `RUST-PANIC-001` targets
  panics on untrusted input; `RUST-ARITH-001` and `SOL-ECON-002` target
  arithmetic. Broad-rule hits are not class hits, and these rules raise no
  unmatched alarms. The reference corpus has no bug of either class.
- **Unmatched alarm:** a finding from a rule in `RULES_BY_CLASS` outside the
  files of the bugs it targets. It is a false alarm or a bug nobody has
  published.
- **Inventory hit:** a `PQC-INV-001` finding names an expected algorithm.
- **Exposure:** the reported exposure tier of an inventory item (see
  [ADR-0029](adr/ADR-0029-post-quantum-exposure-and-cbom.md)) against the tier a
  reviewer expects, exactly or within the same group (high, medium, low).

## Reference results

| Project | Files analysed | Findings | Class hits | File hits | Unmatched alarms | Inventory |
|---|---:|---:|---:|---:|---:|---:|
| Zebra | 749 of 1,462 | 174 | 6 / 15 | 14 / 15 | 6 | 6 / 6 |
| Lighthouse | 898 of 1,234 | 80 | 2 / 4 | 3 / 4 | 10 | 2 / 2 |
| BDK wallet | 45 of 68 | 49 | 1 / 1 | 1 / 1 | 1 | 1 / 1 |
| OpenZeppelin Contracts | 266 of 487 | 18 | 6 / 6 | 6 / 6 | 0 | 1 / 1 |
| Consensus specs | 544 of 751 | 2 | n/a | n/a | 0 | 2 / 2 |
| **Total** | | **323** | **15 / 26** | **24 / 26** | **17** | **12 / 12** |

Exposure: 5 of 10 exact, 7 of 10 in the right group.

### Findings by rule

| Rule | Findings | Kind |
|---|---:|---|
| `PQC-INV-001` | 96 | inventory |
| `RUST-PANIC-001` | 92 | robustness |
| `RUST-ARITH-001` | 46 | arithmetic |
| `RUST-UNSAFE-001` | 25 | inventory |
| `RUST-NONDET-001` | 21 | determinism |
| `RUST-SECRET-001` | 9 | secrets |
| Rules that target a bug class | 34 | see the tables below |

### What each class hit shows

A class hit only says that the right kind of rule fired in the right file. Each
one was read by hand:

| Bug | Rule | The finding points at |
|---|---|---|
| OpenZeppelin [GHSA-4h98-2769-gh6h](https://github.com/OpenZeppelin/openzeppelin-contracts/security/advisories/GHSA-4h98-2769-gh6h) | `SOL-SIG-001` | the bug |
| OpenZeppelin [GHSA-wprv-93r4-jj2p](https://github.com/OpenZeppelin/openzeppelin-contracts/security/advisories/GHSA-wprv-93r4-jj2p) | `SOL-PROOF-001` | the bug |
| OpenZeppelin [GHSA-93hq-5wgc-jc82](https://github.com/OpenZeppelin/openzeppelin-contracts/security/advisories/GHSA-93hq-5wgc-jc82) | `SOL-ARRAYS-001` | the bug |
| OpenZeppelin [GHSA-5h3x-9wvq-w4m2](https://github.com/OpenZeppelin/openzeppelin-contracts/security/advisories/GHSA-5h3x-9wvq-w4m2) | `SOL-FRONTRUN-001` | the bug |
| OpenZeppelin [GHSA-mx2q-35m2-x2rh](https://github.com/OpenZeppelin/openzeppelin-contracts/security/advisories/GHSA-mx2q-35m2-x2rh) | `SOL-PROXY-001` | the bug |
| OpenZeppelin [GHSA-g4vp-m682-qqmp](https://github.com/OpenZeppelin/openzeppelin-contracts/security/advisories/GHSA-g4vp-m682-qqmp) | `SOL-CALLDATA-001` | the bug |
| BDK wallet [pull request 660](https://github.com/bitcoindevkit/bdk_wallet/releases/tag/wallet-3.2.1) | `RUST-UNVERIFIED-001` | the bug |
| Zebra [GHSA-8qxv-5f2c-452c](https://github.com/ZcashFoundation/zebra/security/advisories/GHSA-8qxv-5f2c-452c) | `RUST-UNBOUNDED-001` | the bug |
| Zebra [GHSA-j8gf-c4rj-6jv5](https://github.com/ZcashFoundation/zebra/security/advisories/GHSA-j8gf-c4rj-6jv5) | `RUST-COPY-001` | the bug |
| Zebra [GHSA-64rh-c68m-hq57](https://github.com/ZcashFoundation/zebra/security/advisories/GHSA-64rh-c68m-hq57) | `RUST-JOBS-001` | the bug |
| Zebra [GHSA-pp38-3hgc-wcc3](https://github.com/ZcashFoundation/zebra/security/advisories/GHSA-pp38-3hgc-wcc3) | `RUST-STARVE-001` | the bug |
| Lighthouse [GHSA-8rp4-6f4x-5j4p](https://github.com/sigp/lighthouse/security/advisories/GHSA-8rp4-6f4x-5j4p) | `RUST-UNBOUNDED-001` | the bug |
| Lighthouse [GHSA-rvxr-393q-q925](https://github.com/sigp/lighthouse/security/advisories/GHSA-rvxr-393q-q925) | `RUST-UNBOUNDED-001` | a related bug in the same file |
| Zebra [GHSA-vw2c-5w35-x5q6](https://github.com/ZcashFoundation/zebra/security/advisories/GHSA-vw2c-5w35-x5q6) | `RUST-UNBOUNDED-001` | other code in the same file |
| Zebra [GHSA-hj54-2mfv-4xg8](https://github.com/ZcashFoundation/zebra/security/advisories/GHSA-hj54-2mfv-4xg8) | `RUST-UNBOUNDED-001` | other code in the same file |

So 12 of the 26 bugs are found, one more is close, and two hits are
coincidence.

### On the fixed releases

| Rule | Fixed release | Result |
|---|---|---|
| `SOL-SIG-001` | OpenZeppelin `v4.7.3` | quiet |
| `SOL-ARRAYS-001`, `SOL-PROXY-001` | OpenZeppelin `v4.8.3` | quiet |
| `SOL-PROOF-001` | OpenZeppelin `v4.9.2` | quiet |
| `SOL-CALLDATA-001` | OpenZeppelin `v4.9.3` | quiet |
| `SOL-FRONTRUN-001` | OpenZeppelin `v4.9.1` | still reports: the fix is opt-in and sits in another contract file |
| `RUST-UNVERIFIED-001` | BDK wallet `3.2.1` | quiet |
| `RUST-UNBOUNDED-001` | Zebra `v7.1.0` | quiet on the checkpoint queue, still reports the orphan queue |
| `RUST-UNBOUNDED-001` | Lighthouse `v8.3.0` | quiet on the request map |
| `RUST-COPY-001` | Zebra `v7.1.0` | quiet |
| `RUST-JOBS-001` | Zebra `v7.2.0` | quiet |
| `RUST-STARVE-001` | Zebra `v7.2.0` | quiet on the fixed loop |

### Bugs not found

| Bug | Class | What finding it needs |
|---|---|---|
| Zebra GHSA-hvw5-x88g-2q8w, GHSA-g9rc-89v4-hhvf | data-authenticity | knowing that the block hash does not cover the coinbase height |
| Zebra GHSA-7jvw-68q7-xfh4 | data-authenticity | knowing that a block body is checked against its header later |
| Zebra GHSA-65g4-c4v4-9rfq, GHSA-g9wm-xjq3-x3c2 | data-authenticity | knowing how peers are chosen for a retry |
| Zebra GHSA-2wx4-g5cf-32pf | resource-exhaustion | knowing which checks are cheap and must come first |
| Zebra GHSA-423j-2vj4-j5x4 | resource-exhaustion | knowing the network's signature-operation limit |
| Zebra GHSA-m44m-9r8r-r64j | input-validation | knowing what a forged child block can change |
| Zebra GHSA-65jc-h9m4-f844 | error-handling | knowing which errors an honest peer can cause |
| Lighthouse GHSA-22w9-383x-536m | consensus-logic | knowing when a validator can still be slashed |
| Lighthouse GHSA-v572-mgjq-2m7h | data-authenticity | knowing that one fork's blob data skips a check the others have |

These depend on the protocol's rules, not on a code pattern. They are work for
a reviewer with the specification, or for
[AI review](adr/ADR-0028-cryptosec-ai-review-layer.md).

### Outside the reference corpus

The same rules were run on code they were not written against. Counts are
findings, none of them a published bug of that project:

| Rule | Code | Findings |
|---|---|---:|
| `SOL-PROXY-001` | Solidity set | 1, the same proxy pattern in an older OpenZeppelin-derived proxy |
| `SOL-PROOF-001`, `SOL-FRONTRUN-001` | Solidity set | 0 |
| `SOL-SIG-001` | Solidity set | 11 |
| `SOL-CALLDATA-001` | Solidity set | 2 |
| `SOL-ECON-001` | Solidity set | 6 |
| `SOL-ARRAYS-001`, `SOL-ECON-002`, `SOL-ECON-003` | Solidity set | 0 |
| `RUST-JOBS-001` | Rust set | 1 |
| `RUST-COPY-001`, `RUST-STARVE-001` | Rust set | 0 |
| `RUST-UNBOUNDED-001` | Rust set | 57 |
| `RUST-UNVERIFIED-001` | Rust set | 15 |

- **Solidity set:** OpenZeppelin Contracts `v5.1.0`, Safe `v1.4.1`, Permit2
  `a9f1e5cd`, Uniswap v3-core `5ea68a77`, solmate `89365b88`, Compound
  `a3214f67`, stablecoin-evm `fc85788b`, Nouns `2213eea1` and Solady
  `213c210e`.
- **Rust set:** rust-lightning `v0.1.1`, reth `cc668d52`, fuel-core `3db01b57`,
  Grin `f3cb6f80` and litep2p `71ba66aa`.

## Held-out corpus

| Project | Kind | Release | License | Known bugs | Inventory items |
|---|---|---|---|---:|---:|
| [Nimiq](https://github.com/nimiq/core-rs-albatross) | Blockchain node | `v1.2.2` | Apache-2.0 | 15 | 3 |
| [Nervos CKB](https://github.com/nervosnetwork/ckb) | Blockchain node | `v0.33.0` | MIT | 10 | 1 |
| [rust-libp2p](https://github.com/libp2p/rust-libp2p) | Networking stack | `libp2p-v0.56.0` | MIT | 5 | 4 |
| [CosmWasm](https://github.com/CosmWasm/cosmwasm) | Contract runtime | `v2.0.1` | Apache-2.0 | 5 | 2 |
| [Kora](https://github.com/solana-foundation/kora) | Solana fee payer | `v2.0.4` | MIT | 2 | 1 |
| [cggmp21](https://github.com/LFDT-Lockness/cggmp21) | Threshold signing library | `v0.6.2` | MIT OR Apache-2.0 | 1 | 1 |
| [The Graph](https://github.com/graphprotocol/contracts) | Solidity contracts | `v6.0.0` | GPL-2.0-or-later | 3 | 1 |
| [tBTC v2](https://github.com/threshold-network/tbtc-v2) | Solidity contracts | `solidity/v1.5.1` | GPL-3.0-only | 2 | 1 |
| [Modular Account](https://github.com/alchemyplatform/modular-account) | Solidity contracts | `v2.0.0` | GPL-3.0-or-later | 2 | 2 |
| [ENS v1](https://github.com/ensdomains/ens-contracts) | Solidity contracts | `0.0.21` | MIT | 1 | 2 |
| [RISC Zero Ethereum](https://github.com/risc0/risc0-ethereum) | Solidity contracts | `v2.1.0` | Apache-2.0 | 1 | 1 |
| [ENS v2](https://github.com/ensdomains/contracts-v2) | Solidity contracts | `v2-mainnet-deployment-1` | MIT | 5 | 1 |

Projects and bugs are chosen by a fixed rule, recorded in the manifest's
`selection` field:

- Projects named elsewhere on this page are left out.
- **Rust nodes, networking stacks and contract runtimes:** every project with
  five or more reviewed advisories with a fixed release in the
  [GitHub Advisory Database](https://github.com/github/advisory-database).
- **Rust wallets and signers:** every project with two or more.
- **Solidity:** every contract repository found through that database or a web
  search for repository advisories, with at least one advisory fixed in a later
  release of its source.
- **Release:** the one that the most of the project's advisories affect. The
  newest wins a tie.
- **Bugs:** every advisory that affects that release, whatever its class.
  Sixteen are left out, each with a reason in `excluded_issues`: duplicates,
  bugs in a dependency, no fixed release, no published location, or not present
  in the pinned code.

## Held-out results

| Project | Files analysed | Findings | Class hits | Broad-rule hits | File hits | Unmatched alarms | Inventory |
|---|---:|---:|---:|---:|---:|---:|---:|
| Nimiq | 709 of 853 | 352 | 0 / 15 | 7 / 15 | 11 / 15 | 11 | 1 / 3 |
| Nervos CKB | 430 of 544 | 112 | 1 / 10 | 1 / 10 | 6 / 10 | 16 | 1 / 1 |
| rust-libp2p | 440 of 649 | 98 | 0 / 5 | 1 / 5 | 1 / 5 | 32 | 4 / 4 |
| CosmWasm | 223 of 473 | 152 | 0 / 5 | 1 / 5 | 4 / 5 | 0 | 2 / 2 |
| Kora | 150 of 249 | 64 | 0 / 2 | 0 / 2 | 2 / 2 | 0 | 1 / 1 |
| cggmp21 | 41 of 140 | 8 | 0 / 1 | 0 / 1 | 1 / 1 | 0 | 1 / 1 |
| The Graph | failed | 0 | 0 / 3 | 0 / 3 | 0 / 3 | 0 | 0 / 1 |
| tBTC v2 | 388 of 635 | 112 | 0 / 2 | 0 / 2 | 0 / 2 | 2 | 1 / 1 |
| Modular Account | 123 of 261 | 7 | 0 / 2 | 0 / 2 | 0 / 2 | 0 | 2 / 2 |
| ENS v1 | 142 of 318 | 4 | 0 / 1 | 0 / 1 | 0 / 1 | 0 | 1 / 2 |
| RISC Zero Ethereum | 146 of 261 | 26 | 0 / 1 | 0 / 1 | 0 / 1 | 0 | 0 / 1 |
| ENS v2 | 391 of 642 | 24 | 0 / 5 | 0 / 5 | 0 / 5 | 0 | 1 / 1 |
| **Total** | | **959** | **1 / 52** | **10 / 52** | **25 / 52** | **61** | **15 / 20** |

`pcara check` stops on The Graph with `refusing to write invalid export`,
because one test file there is named `serviceRegistry.test..ts` and gets an
empty symbol name. Its three bugs count as missed. With that file removed, the
check runs and still finds none of the three (101 findings, 2 unmatched
alarms). Those counts are not in the table.

### Held-out findings by rule

| Rule | Findings | Kind |
|---|---:|---|
| `RUST-PANIC-001` | 354 | robustness |
| `PQC-INV-001` | 237 | inventory |
| `RUST-ARITH-001` | 116 | arithmetic |
| `RUST-UNSAFE-001` | 112 | inventory |
| `RUST-UNBOUNDED-001` | 45 | targets a bug class |
| `RUST-SECRET-001` | 38 | secrets |
| `RUST-NONDET-001` | 30 | determinism |
| `RUST-UNVERIFIED-001` | 15 | targets a bug class |
| `SOL-ECON-001` | 9 | economic risk |
| `SOL-ARRAYS-001` | 2 | targets a bug class |
| `RUST-JOBS-001` | 1 | targets a bug class |

The unmatched alarms are 43 from `RUST-UNBOUNDED-001`, 15 from
`RUST-UNVERIFIED-001`, 2 from `SOL-ARRAYS-001` and 1 from `RUST-JOBS-001`.

### What each held-out hit shows

Each class hit and broad-rule hit was read by hand:

| Bug | Rule | The finding points at |
|---|---|---|
| Nervos CKB [GHSA-48vq-8jqv-gm6f](https://github.com/nervosnetwork/ckb/security/advisories/GHSA-48vq-8jqv-gm6f) | `RUST-UNBOUNDED-001` | other code in the same file |
| Nimiq [GHSA-27w2-87xv-37c6](https://github.com/nimiq/core-rs-albatross/security/advisories/GHSA-27w2-87xv-37c6) | `RUST-PANIC-001` | the bug |
| Nimiq [GHSA-mw3q-r9wh-h2ff](https://github.com/nimiq/core-rs-albatross/security/advisories/GHSA-mw3q-r9wh-h2ff) | `RUST-PANIC-001` | the bug, as one of 70 findings in that file |
| Nimiq [GHSA-h9cc-w26m-j342](https://github.com/nimiq/core-rs-albatross/security/advisories/GHSA-h9cc-w26m-j342) | `RUST-PANIC-001` | the bug (the second of its two panics) |
| CosmWasm [GHSA-vmqh-5232-v43r](https://github.com/CosmWasm/cosmwasm/security/advisories/GHSA-vmqh-5232-v43r) | `RUST-PANIC-001` | the bug |
| Nimiq [GHSA-j99g-7rqw-q9jg](https://github.com/nimiq/core-rs-albatross/security/advisories/GHSA-j99g-7rqw-q9jg) | `RUST-PANIC-001` | other code in the same file |
| Nimiq [GHSA-48m6-486p-9j8p](https://github.com/nimiq/core-rs-albatross/security/advisories/GHSA-48m6-486p-9j8p) | `RUST-PANIC-001` | other code in the same file |
| Nimiq [GHSA-vghx-352f-93jm](https://github.com/nimiq/core-rs-albatross/security/advisories/GHSA-vghx-352f-93jm) | `RUST-PANIC-001` | other code in the same file |
| Nimiq [GHSA-5rg2-xv9j-gv5p](https://github.com/nimiq/core-rs-albatross/security/advisories/GHSA-5rg2-xv9j-gv5p) | `RUST-PANIC-001` | other code in the same file |
| Nervos CKB [GHSA-pr39-8257-fxc2](https://github.com/nervosnetwork/ckb/security/advisories/GHSA-pr39-8257-fxc2) | `RUST-PANIC-001` | other code in the same file |
| rust-libp2p [GHSA-xqmp-fxgv-xvq5](https://github.com/libp2p/rust-libp2p/security/advisories/GHSA-xqmp-fxgv-xvq5) | `RUST-PANIC-001` | other code in the same file |

No class hit points at its bug, and four broad-rule hits do. One more bug is
reported by a rule that is scored for another class: `RUST-ARITH-001` points at
the subtraction that panics in Nimiq
[GHSA-vc34-39q2-m6q3](https://github.com/nimiq/core-rs-albatross/security/advisories/GHSA-vc34-39q2-m6q3).
Counting it, a rule points at 5 of the 52 bugs.

On the fixed releases:

| Bug | Fixed release | Result |
|---|---|---|
| Nimiq GHSA-27w2-87xv-37c6, GHSA-h9cc-w26m-j342 | `v1.4.0` | quiet |
| Nimiq GHSA-vc34-39q2-m6q3 | `v1.3.0` | quiet on the fixed subtraction |
| Nimiq GHSA-mw3q-r9wh-h2ff | `v1.5.0` | still reports: the fix rejects the input earlier |
| CosmWasm GHSA-vmqh-5232-v43r | `v2.0.7` | still reports: the fix checks the index first |

### Held-out bugs by class

"Rule exists" means that a class rule or a broad rule for that class covers the
project's language.

| Class | Bugs | Rule exists | A rule points at the bug |
|---|---:|---:|---:|
| Panic on untrusted input | 17 | 17 | 5 |
| Resource exhaustion | 8 | 8 | 0 |
| Signature verification | 4 | 4 | 0 |
| Access control | 4 | 4 | 0 |
| Arithmetic | 4 | 4 | 0 |
| Consensus logic | 3 | 0 | 0 |
| Input validation | 3 | 2 | 0 |
| Proof verification | 2 | 1 | 0 |
| Error handling | 2 | 0 | 0 |
| Business logic | 2 | 0 | 0 |
| Denial of service | 1 | 1 | 0 |
| Front-running | 1 | 1 | 0 |
| Reentrancy | 1 | 0 | 0 |

## Limits

- The rules were written with the 26 reference bugs in view, so the reference
  score overstates what CryptoSec finds in code it has not seen.
- The held-out corpus is small: 52 bugs in 12 projects, and 15 of them in Nimiq.
  One project can move the score by many points, and a difference of a few bugs
  means little. It covers only projects that publish advisories.
- The held-out corpus measures unseen code only until a rule is changed because
  of it. After that it needs new projects.
- Ground truth is file-level. The tables of hits above are a reading by hand and
  are not computed by the script.
- The bug lists are the published advisories, not every bug in the releases.
- Twelve of the 26 reference bugs take their files from a fix commit, a fix pull
  request or references pinned to the next release (`location_source` in the manifest).
- `SOL-ECON-001` and `SOL-ECON-003` target no bug class in either corpus. No
  `SOL-ECON` rule reports anything in the reference corpus.
- `pcara cryptosec audit` is not run, because it imports results from analyzers
  that the benchmark does not run.
