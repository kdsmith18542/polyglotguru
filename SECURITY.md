# Security policy

## Reporting a vulnerability

Please do not report a vulnerability in a public issue, pull request or
discussion. [Report it privately on GitHub](https://github.com/kdsmith18542/polyglotguru/security/advisories/new)
instead, with the affected version or commit, the impact, and steps to
reproduce it that do not run untrusted code. Leave out credentials and private
source code.

## Supported versions

PCARA is pre-1.0. Fixes go to `main` and, once releases are published, to the
latest release. The legacy v1 application under `services/` and `frontend/`
receives only security and migration fixes.

## Security model

- **Repository content is untrusted data.** Source, comments, manifests,
  schemas and build scripts are parsed, never followed or executed. Scan, check
  and audit commands run no repository code, package hooks, build tools or
  tests, and make no network requests.
- **One opt-in execution path.** `pcara cryptosec worker run` runs an
  allow-listed command inside gVisor on Linux, with no network, a read-only
  repository and hard resource limits. It refuses to run when a control is
  missing and never falls back to the host.
- **AI is off by default.** Source reaches a hosted provider only when you name
  it with `--allow-source-egress` and set a token or cost cap. Secrets are
  redacted first, and request records hold no prompts or keys. The patterns
  that redact secrets cannot catch every one.
- **Local servers stay local.** The review server and dashboard bind to loopback
  addresses, use a random per-session token and validate request origins. They
  have no accounts or TLS, so do not expose them through a proxy. The PolyForge
  cache server requires a bearer token and has no TLS of its own.
- **Report bundles are checked without being extracted.** Size, path, digest and
  signature checks run on the archive in memory. A signature proves who signed
  which bytes, not that the findings are correct.
- **Signing keys are yours to protect.** Private keys are written with mode
  `0600` on Unix, and a key file that others can read is refused. Trusted and
  revoked key lists are local files, not a certificate authority.

Findings are candidates until someone reproduces them. No PCARA output
certifies that code is secure.

## Known limits

- The ML-DSA-65 implementation (`fips204`) has not had a third-party audit.
  Hybrid signatures also require a valid Ed25519 signature.
- No release signing key has been published, so release archives would carry
  checksums only. See [docs/RELEASE-SIGNING.md](docs/RELEASE-SIGNING.md).
- On Windows, key files inherit the permissions of their folder.

## Dependencies and builds

Cargo dependencies are locked. CI runs `cargo audit` and `cargo deny`, compiles
the fuzz targets and audits the hash-pinned legacy Python dependencies. GitHub
Actions are pinned to commit SHAs and container images to digests.
[THIRD_PARTY.md](THIRD_PARTY.md) and `sbom.cdx.json` list the resolved Rust
packages. Report dependency concerns through the same private channel.
