# Schemas and extension protocol

PCARA publishes the format of everything it writes as JSON Schema (Draft
2020-12), so other tools can read its output without depending on its code. It
also defines a protocol for running external analyzers as extensions.

## Published schemas

The schemas are in [`schemas/`](../schemas/) and built into the `pcara` binary:

```sh
pcara schemas --output target/schemas   # write every schema and registry.json
pcara validate pcara-out                # check a snapshot and graph pair
```

| Schema | Version | Describes |
|---|---|---|
| `project-snapshot` | `0.2.0` | Files, symbols, imports, references, packages and cross-language links |
| `graph` | `0.2.0` | The typed code graph |
| `finding` | `1.0.0` | One normalized finding: rule, severity, confidence, status, locations, evidence and remediation |
| `check-report` | `1.0.0` | What `pcara check` ran, covered, skipped and does not check |
| `extension-manifest` | `1.0` | An external extension: entry point, capabilities, permissions and integrity |
| `extension-protocol` | `1.0.0` | Extension requests and responses |
| `artifact` | `1.0.0` | Metadata of a content-addressed file |
| `event` | `1.0.0` | An event envelope |
| `cryptosec-audit` | `1.2.0` | A CryptoSec audit manifest. Solidity-only audits are written as `1.0.0`, Rust-only as `1.1.0` and mixed as `1.2.0` |
| `cryptosec-bundle` | `1.1.0` | A report bundle and its signature. `1.0.0` bundles still verify |
| `cryptosec-dependencies` | `1.0.0` | Declared Foundry and Hardhat dependencies |
| `cryptosec-economic-inputs` | `1.0.0` | Economic assumptions supplied by the operator |
| `cryptosec-test-results` | `1.1.0` | Recorded Forge or Cargo test results. Forge results recorded outside the worker are written as `1.0.0` |
| `cryptosec-worker-profile` | `1.0.0` | What the sandboxed worker may run, and its limits |
| `cryptosec-worker-result` | `1.0.0` | Evidence from one worker run |
| `cryptosec-ai-review` | `1.0.0` | The result of an AI review |
| `pcara-release-signature` | `1.0.0` | The signature over a release's checksums |

`registry.json` lists the same set with file names and schema addresses.

### Compatibility

- A minor version may add optional fields. Removing or renaming a field, or
  changing its meaning, takes a major version and a migration note.
- Schema and crate copies are compared in CI.
- `fixtures/contracts-v1/` holds a valid example of each contract.

## Extensions

An extension is an external program that receives one JSON request on standard
input and returns one JSON response on standard output.

```sh
pcara extension validate manifest.json
pcara extension run --manifest manifest.json --request request.json --json
```

Before running anything, PCARA validates the manifest against its schema and
requires protocol version `1`, `network: none`, `filesystem:
input-artifacts-only`, and no permission to execute repository code or write to
the repository.

The program is started directly, without a shell, in a new temporary directory
and with a cleared environment that holds only `PATH`, isolated home and temp
directories, the locale and the protocol version. Time and output size are
limited, and the run can be cancelled. Every response is checked against the
schema, the request ID, the extension's identity and the snapshot ID.

A `partial` response is kept as partial. A response of `failed`, `unsupported`,
`cancelled` or `timed_out` is an error, never an empty success.

**The adapter is not a sandbox.** It limits what an extension is given, but the
operating system still lets the program read files and use the network. Run
only extensions you trust. Running a project's own code belongs to the
[CryptoSec worker](CRYPTOSEC.md#sandboxed-worker).
