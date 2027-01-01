# CryptoSec reference

CryptoSec is an optional PCARA module for auditing crypto projects: Solidity
contracts, Rust node and wallet code, or both in one repository. It records
what was examined, normalizes findings from static analyzers, and carries them
through review, reporting, policy gates and signed bundles.

> **An audit here is a static review aid, not a professional audit.** Findings
> are candidates until a person confirms them, and an audit with no findings
> does not show that the code is safe.

For a step-by-step guide see [CRYPTOSEC-WORKFLOW.md](CRYPTOSEC-WORKFLOW.md). For
measured detection results see [CRYPTOSEC-BENCHMARK.md](CRYPTOSEC-BENCHMARK.md).

## Commands

| Command | Purpose |
|---|---|
| `pcara cryptosec audit <repo>` | Classify the project and build an audit |
| `pcara cryptosec triage <audit>` | Apply review decisions from a file |
| `pcara cryptosec review <audit>` | Review findings in a local browser page |
| `pcara cryptosec decisions <audit>` | Export the latest review decisions |
| `pcara cryptosec report <audit>` | Write an HTML or Markdown report |
| `pcara cryptosec gate <audit>` | Fail CI when findings break a policy |
| `pcara cryptosec compare <old> <new>` | Compare two audits after fixes |
| `pcara cryptosec keygen`, `inspect-key` | Create and inspect signing keys |
| `pcara cryptosec bundle`, `verify-bundle` | Create and verify report bundles |
| `pcara cryptosec dependencies <repo>` | Record declared Foundry and Hardhat dependencies |
| `pcara cryptosec test-results <file>` | Record Forge or Cargo test results |
| `pcara cryptosec worker ...` | Run a project's tools in a sandbox (opt-in, Linux) |
| `pcara cryptosec ai-review <audit>` | Review an audit with a language model (opt-in) |

Add `--help` to any command for its options.

## Audits

### Project types

| Repository has | Audited as | Manifest version |
|---|---|---|
| Solidity only | EVM | `1.0.0` |
| Rust only | Rust | `1.1.0` |
| Solidity and Rust | EVM, with the Rust part added | `1.2.0` |
| Neither | Refused | |

- **EVM:** reads Foundry and Hardhat configuration, compiler and EVM versions
  and Solidity pragmas. Hardhat's JavaScript configuration is read as text and
  never executed.
- **Rust:** reads the pinned toolchain and Cargo packages. Anchor and Solana,
  CosmWasm and ink! projects are labeled from their dependencies. There are no
  rules specific to those frameworks yet.

Python, Go, TypeScript, Move, Vyper and Cairo projects are not supported.

### Findings

`audit` imports analyzer output; it does not run analyzers. Both flags can be
repeated:

- `--sarif FILE` for SARIF 2.1.0, including `findings.sarif` from `pcara check`.
- `--slither-json FILE` for Slither's JSON. Pass `--slither-version`, because
  the file does not record it.

Each finding keeps its tool, version, severity and status, and is linked to the
file and symbol it points to. Locations outside the repository are skipped with
a diagnostic. Slither is not bundled; only its output is read.

### Output

| File | Contents |
|---|---|
| `audit.json` | Project, scope, tools, coverage, status, limitations and file digests |
| `findings.json` | Normalized findings |
| `findings.sarif` | The same findings as SARIF |
| `report.md` | A readable report |
| `cbom.json` | CycloneDX 1.7 inventory of the cryptography in use |

The same inputs always give the same files. `audit.json` has one of three
states:

| Status | Meaning |
|---|---|
| `static-analysis-not-run` | No analyzer results were supplied |
| `static-analysis-imported` | Results were imported and validated |
| `static-analysis-partial` | Something was only partly read; see the diagnostics |

### Threat model

`--threat-model FILE` records what the review assumes. Without it the audit says
`not-collected`. At least one list must have an entry:

```json
{
  "assets": ["Vault user deposits"],
  "actors": ["unprivileged depositor", "external attacker contract"],
  "trust_boundaries": ["contract versus arbitrary external caller"],
  "assumptions": ["Solidity 0.8.24 on EVM cancun is the deployment target."]
}
```

### Attached evidence

An audit can carry extra evidence. Each file is checked against its schema,
copied beside the audit, listed in `audit.json` with its digest, shown in
reports and included in bundles.

| Flag | Evidence |
|---|---|
| `--dependencies` | Declared dependencies, read from configuration |
| `--test-results` | Recorded test results |
| `--economic-inputs` | Assumptions about fees, rates and limits that you supply |
| `--worker-result` | The record of a sandboxed run |
| `--ai-review` | An AI review of the same audit |

Evidence adds context. It does not change the audit's findings, status, ID or
gate results. Anything doubtful, such as a failed run or an unknown tool
version, is listed under the audit's unknowns. Editing an attached file makes
the audit fail to load.

## Review and gating

### Triage

`triage --decisions FILE` and the local review page both record decisions in
this form:

```json
{
  "decisions": [{
    "finding_id": "finding:sha256:...",
    "status": "needs-review",
    "reviewer": "security-auditor",
    "rationale": "Confirm external-call ordering with a regression test.",
    "reviewed_at": "2026-12-15T17:00:00Z",
    "evidence_refs": ["tests/Vault.reentrancy.t.sol"]
  }]
}
```

The status is `candidate`, `needs-review`, `reproduced`, `validated`,
`resolved`, `false-positive`, `accepted-risk` or a namespaced value such as
`team:triaged`. Each decision is added to the finding's history. Applying the
same decision twice changes nothing.

### Local review page

`pcara cryptosec review <audit>` serves the review page on a loopback address
and prints a link with a random token. It saves decisions straight into the
audit directory. It has no accounts or TLS, so do not expose it, and run only
one writer per audit.

### Policy gate

`gate` needs at least one rule and exits `3` when a rule fails:

- `--fail-on-severity LEVEL` for open findings at or above a severity.
  `resolved`, `false-positive` and `accepted-risk` findings are closed.
- `--fail-on-status STATUS`, repeatable.
- `--require-reviewed` when every finding must have a review decision.

### Comparing audits

`compare` sorts findings into new, resolved and persisting, and marks changed
statuses. It matches by rule, file, symbol, title and description, not by line
number. Code that moved can therefore appear as one resolved and one new
finding. A finding that disappears is not proof of a fix.

## Report bundles

`bundle` packs an audit, its reports and its evidence into one `.tar.gz` file.
The same audit and key always give the same bytes. `verify-bundle` checks the
archive's size, paths, digests, schemas and signature in memory, without
extracting it.

### Signatures

Keys are hybrid by default: Ed25519 and ML-DSA-65 (FIPS 204) both sign, and both
must verify. `keygen --algorithm ed25519` creates a classical key instead.

| Verification option | Effect |
|---|---|
| `--public-key FILE` | Require this signer |
| `--trusted-keys FILE` | Require any signer in the list |
| `--revoked-keys FILE` | Reject these signers, even when they are trusted |
| `--require-signed` | Reject unsigned bundles |
| `--require-post-quantum` | Reject unsigned and Ed25519-only bundles |

Without a trusted key, a valid signature shows only that the bundle is intact,
not who signed it, and the command warns about that.

Key lists are text files with one key per line; blank lines and `#` comments
are ignored. Revoked lists also accept key IDs (`key:sha256:...`). Trust is
exact: trusting a hybrid key does not trust its Ed25519 half alone. Revoking an
Ed25519 key also revokes hybrid keys that contain it.

These lists are local files. There is no certificate authority or online
revocation. `fips204`, the ML-DSA-65 implementation, has not had a third-party
audit.

## Cryptography inventory

`pcara check` lists every use of cryptography that a quantum computer could
break (rule `PQC-INV-001`), with the NIST replacement and an exposure tier.
From most to least exposed:

1. Consensus or validator keys
2. Transaction or wallet signing
3. Long-lived published keys
4. Peer-to-peer handshakes
5. Session keys
6. Unclassified
7. Development or build only

The tier is a heuristic based on names, callers, paths and packages. The
finding says which one decided it.

CryptoSec writes the same inventory to `cbom.json` in CycloneDX 1.7 format. It
covers algorithms the code imports, calls or depends on. It does not find keys,
certificates or protocols in a running system.

## Sandboxed worker

`pcara cryptosec worker run` is the only PCARA command that runs a project's own
code. It runs one allow-listed command inside [gVisor](https://gvisor.dev) and
records the result. No other command calls it.

Requirements:

- Linux on x86_64, and a `runsc` binary of the version named in the profile.
- Root, or cgroup v2 delegation with the `uidmap` tools and subordinate IDs for
  your user. For example, start it with `systemd-run --user --scope -p
  Delegate=yes`. Ubuntu 23.10 and later also restrict unprivileged user
  namespaces through AppArmor.
- A toolchain image as a root filesystem archive. The worker downloads nothing.

If any control cannot be applied, the worker refuses to run.

### Profiles

A worker profile is a JSON file that follows the
[`cryptosec-worker-profile`](../schemas/cryptosec-worker-profile.schema.json)
schema. It pins the `runsc` version and the image digest, names the image's
software inventory and license review, and lists the allowed commands, output
paths and limits. See the
[example](../fixtures/contracts-v1/cryptosec-worker-profile.valid.json).

| Subcommand | What it does |
|---|---|
| `validate-profile` | Checks a profile and prints its digest |
| `plan` | Prints the sandbox configuration without running anything |
| `prepare-image` | Rewrites an exported image so its digest is reproducible |
| `run` | Runs one command |

### Controls

- No network; the repository, dependencies and image are read-only.
- An unprivileged user with no capabilities, and one size-limited scratch
  directory.
- Limits on CPU, memory, processes, output and time. At the time limit the whole
  sandbox is killed.
- Only declared outputs are copied out, never through a symlink.

The result directory holds `worker-result.json`, the logs and the outputs. The
result records a digest of the repository it ran on, and an audit says whether
that matches the code being audited.

Without root, gVisor cannot load its device filter. The sandbox's host
processes then run as your own user.

## AI review

`pcara cryptosec ai-review` asks a model to look for problems the rules do not
cover. It is off unless you run it. With a hosted provider it sends source code,
so you must name the provider and set a budget. Read
[AI-PROVIDERS.md](AI-PROVIDERS.md) first.

How it works:

1. It rescans the repository and stops if the code differs from the audit.
2. It picks up to 25 risky functions (`--max-areas`): those with findings,
   state-changing Solidity entry points, and Rust code that handles RPC, peers,
   consensus or keys.
3. The model proposes problems and must quote the exact lines. Claims whose
   quotes do not match the source are dropped.
4. A second pass argues against each remaining claim.

| State | Meaning |
|---|---|
| Confirmed | Overlaps an existing finding of the same kind, and was not refuted |
| Likely | Found only by the model, and not refuted |
| Candidate | Everything else that quoted real lines |

"Confirmed" refers to agreement between the two sources. No AI finding is ever
marked as validated. The quality of reviews with live models has not been
measured.

## Limits

- No fuzzing, symbolic execution, fork simulation or exploit reproduction is
  built in. Results from such tools can be imported as SARIF.
- Coverage figures describe which files were parsed, not test coverage.
- Dependency records are what the configuration declares, not a resolved
  dependency tree or a vulnerability scan.
- Results recorded outside the worker are not verified against the code.
