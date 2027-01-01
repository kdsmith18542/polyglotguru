# PolyForge

PolyForge is an optional PCARA module for repositories with several packages in
different languages. It finds the packages and how they depend on each other,
plans tasks in the right order, and works out which packages a change affects.
It also produces license reports, a software bill of materials (SBOM) and policy
checks.

Planning and reporting read files only. Tasks run only in the
[CryptoSec worker](CRYPTOSEC.md#sandboxed-worker), a gVisor sandbox on Linux;
there is no way to run them directly on the host.

## Commands

| Command | Purpose |
|---|---|
| `detect` | List the packages in a workspace |
| `graph` | Print the package graph as text, JSON, DOT or Mermaid |
| `plan <task>` | Show which tasks would run, in order |
| `affected` | List packages affected by changed files or a Git range |
| `explain` | Explain a package, a task, an affected result or a cache result |
| `context` | Describe the workspace for scripts and coding agents |
| `diagnostics`, `summary` | Report problems and an overview |
| `lock`, `verify-lock` | Write `Forge.lock`, and detect drift from it |
| `ci github` | Generate a GitHub Actions workflow that plans tasks without running them |
| `licenses`, `sbom` | Report licenses, or write a CycloneDX 1.7 SBOM |
| `audit normalize`, `audit plan` | Normalize recorded vulnerability reports, or plan audit tasks |
| `policy check` | Check licenses, vulnerabilities, lockfiles and install scripts |
| `analyzers` | List the built-in audit tasks |
| `worker-profile <task>` | Create a worker profile for planned tasks |
| `run`, `build`, `test` | Run planned tasks in the worker |
| `cache`, `cache stats`, `clean` | Show cache keys, show cache size, or delete the local cache |
| `cache-server` | Serve a shared cache over HTTP |

Each is a subcommand of `pcara polyforge`. Add `--help` for its options. Try it
on a fixture:

```sh
pcara polyforge detect fixtures/polyforge-polyglot
pcara polyforge graph fixtures/polyforge-polyglot --format mermaid
pcara polyforge plan build fixtures/polyforge-polyglot
pcara polyforge affected fixtures/polyforge-polyglot \
  --changed crates/core/src/lib.rs --task build
```

## `Forge.toml` (or `PolyForge.toml`)

The root config is optional. Supported sections:

```toml
[workspace]
name = "example-polyrepo"
members = ["crates/*", "apps/*"]   # relative paths / simple * and ** globs
exclude = ["target", "node_modules"]
plugin_files = ["plugins/cmake.toml"]  # optional manifest-only plugins (relative)

[policy]
require_lockfiles = true        # error when an ecosystem package has no lockfile
license_policy = "warn"         # off | warn | error
security_policy = "warn"        # off | warn | error

[policy.licenses]
allow = ["MIT", "Apache-2.0", "BSD-3-Clause"]
deny = ["GPL-3.0"]

[policy.vulnerabilities]
fail_on = "critical"            # unknown | info | low | medium | high | critical
warn_on = "medium"

[policy.scripts]
allow_postinstall = false       # flags npm preinstall/install/postinstall/prepare

[tools]
rust = "stable"
node = "22"

[cache]
enabled = true              # default true
path = ".polyforge/cache"   # relative, workspace-confined; default shown
mode = "local"              # local cache is always used

# Optional remote cache. Never put tokens or secret keys in config.
[cache.remote]
backend = "http"            # http (default, PolyForge cache-server) or s3
url = "http://127.0.0.1:8787"   # http:// or https:// base, no credentials/query
token_env = "POLYFORGE_CACHE_TOKEN"  # HTTP bearer token env var
pull = true                 # pull on local miss (default true)
push = false                # push newly stored/local-hit entries (default false)
timeout_seconds = 15        # 1..=300

# S3-compatible alternative (path-style addressing, SigV4, env-only credentials):
# [cache.remote]
# backend = "s3"
# url = "https://s3.example.com"   # endpoint base URL; no path/query credentials
# bucket = "polyforge-cache"
# region = "us-east-1"
# prefix = "team/cache"            # optional relative object key prefix
# path_style = true                # only path-style is supported
# access_key_env = "AWS_ACCESS_KEY_ID"
# secret_key_env = "AWS_SECRET_ACCESS_KEY"
# session_token_env = "AWS_SESSION_TOKEN"  # optional
# pull = true
# push = true

[tasks.build]
description = "Build all packages"
depends_on = ["^build"]
cmd = "optional command override"
cache = true
inputs = ["src/**"]
outputs = []
sandbox = false
network = "allowed"
env_passthrough = []

[dependencies]
"services/worker" = ["crates/core"]   # manual workspace-local dependency edge
```

- `[tasks.<name>]` replaces a built-in task of the same name, or adds a task to
  every package. A task with no command is skipped with a warning.
- `argv` is the exact command to run. The worker refuses tasks that only have a
  shell-style `cmd`.
- `outputs` lists the files to cache, as plain relative paths.
- `[package]` (`name`, `kind`) declares a package in a workspace that has none.
- Unknown fields are ignored.

Built-in `audit` tasks exist for Rust (`cargo audit`), Node (`npm audit
--json`), Python (`pip-audit`) and Go (`govulncheck ./...`). They run only in
the worker, which has no network, so the image must contain the tool and its
vulnerability database. `pcara polyforge analyzers` lists them.

## Plugins

A plugin is a TOML file that adds tasks for a build system. It contains no code.
List plugins in `[workspace] plugin_files`, for example `plugins/cmake.toml`:

```toml
[plugin]
name = "cmake"
version = "0.1.0"

[detect]
files = ["CMakeLists.txt"]   # basename anywhere, or a workspace-relative glob if it contains '/'

[tasks.configure]
argv = ["cmake", "-S", ".", "-B", "build"]
inputs = ["CMakeLists.txt"]
cache = true

[tasks.build]
depends_on = ["configure"]
argv = ["cmake", "--build", "build"]
```

If a detection file sits in an existing package, the tasks are added to it.
Otherwise a package of kind `plugin:<name>` is created. Tasks in `Forge.toml`
override plugin tasks with the same name. When two plugins define the same task,
the later one wins with a warning. A workspace can load up to 64 plugins of 2
MiB each.

## Packages and dependencies

- **Rust** (`Cargo.toml`): package name/version and dependencies from
  `[dependencies]`, `[dev-dependencies]`, `[build-dependencies]` and
  `[target.*.dependencies]`; local `path` dependencies and matching workspace
  package names form edges. Default tasks: `build`, `test`, `lint`, `fmt`.
- **Node** (`package.json`): name/version, dependency groups and scripts;
  default tasks exist for the `build`, `test` and `lint` scripts when present.
- **Python** (`pyproject.toml` `[project]` or `[tool.poetry]`, otherwise
  `requirements.txt` when no other package manifest is in that directory):
  dependency names are matched against workspace package names; default tasks:
  `test`, `lint`, `fmt`.
- **Go** (`go.mod`): module path/name, `require` entries; local module matches
  form edges; default tasks: `build`, `test`, `lint`.
- **Generic** (`[package]` / task-only workspace): tasks come from `Forge.toml`.

Build output, `node_modules`, `vendor`, `.git` and similar directories are
skipped, as are the configured excludes. The walk stops at 50,000 files. Only
dependencies between packages in the workspace become edges.

Task dependency syntax in `depends_on`:

- `build` — the same package's `build` task;
- `^build` — the `build` task of each direct workspace dependency package;
- `//crates/api:build` — a specific package task;
- `*:test` — all packages' `test` tasks.

Cycles are reported as `PF-GRAPH-001`, and missing dependencies as
`polyforge.task.dependency_missing`.

## Output formats

JSON documents carry explicit schema-version strings:

| Command / file | `schema_version` / version |
|---|---|
| `detect --json` | `polyforge.detect.v1` |
| `graph --json` | `polyforge.graph.v1` |
| `plan --json` | `polyforge.plan.v1` |
| `affected --json` | `polyforge.affected.v1` |
| `context --json` | `polyforge.context.v1` |
| `explain --json` | `polyforge.explain.v1` |
| `explain affected --json` | `polyforge.explain-affected.v1` |
| `explain cache --json` | `polyforge.cache-explain.v1` |
| `cache --json` | `polyforge.cache.v1` |
| `cache stats --json` / `cache-stats --json` | `polyforge.cache-stats.v1` |
| `clean --json` | `polyforge.cache-clean.v1` |
| `cache-hit.json` (local/remote hit evidence) | `polyforge.cache-hit.v1` |
| `analyzers --json` | `polyforge.analyzers.v1` |
| `audit normalize` | `polyforge.audit.v1` |
| `licenses --json` | `polyforge.licenses.v1` |
| `sbom` | CycloneDX JSON `bomFormat: CycloneDX`, `specVersion: 1.7` |
| `policy check --json` | `polyforge.policy.v1` (exit 3 when `passed` is false) |
| `diagnostics --json` | `polyforge.diagnostics.v1` |
| `summary --format json` | `polyforge.summary.v1` |
| `--recorded FILE` input | `polyforge.recorded.v1` |
| `run --json` / `polyforge-out/run.json` | `polyforge.run.v1` |
| HTTP remote cache routes | `/v1/cache/tasks/<sha256>/entry.json` and `/outputs/<path>` |
| `Forge.lock` | `version = 1` with graph/config/package/task/tool/lockfile hashes |

## Lockfile

`Forge.lock` holds hashes of the graph, configuration, manifests, tasks, policy,
declared tools and ecosystem lockfiles. `verify-lock` exits `3` when any of them
changed. It records the inputs of a build. It does not prove that the build is
reproducible.

## Licenses, SBOM and policy

These commands read manifests and never fetch anything. Manifests list only
direct dependencies and their declared versions. To add resolved versions,
licenses or transitive dependencies, pass a `polyforge.recorded.v1` file with
`--recorded`. The
[supply-chain fixture](../fixtures/polyforge-supply-basic/README.md) has
examples.

`audit normalize` converts a report from cargo-audit, npm audit, pip-audit or
govulncheck to one format, which `policy check --audit FILE` can read.

`policy check` applies the `[policy]` section and exits `3` on an error:

| Code | Problem |
|---|---|
| `PF-LICENSE-001` | A denied license |
| `PF-LICENSE-002` | A dependency with no known license, when an allow list is set |
| `PF-LICENSE-003` | A license that is not on the allow list |
| `PF-LOCK-001` | A missing lockfile, when lockfiles are required |
| `PF-VULN-001` | A vulnerability at or above a threshold |
| `PF-SCRIPT-001` | An npm install script, when they are not allowed |

Licenses are matched by name. Combined expressions such as `MIT OR GPL-3.0` are
approximated.

## Running tasks

`run` needs a worker profile, a matching toolchain image, and a Linux x86_64
host that meets the
[worker's requirements](CRYPTOSEC.md#sandboxed-worker):

```sh
pcara polyforge worker-profile build . \
  --rootfs-sha256 <hex> --sbom-sha256 <hex> --archive-format tar \
  --reviewer <name> --review-date 2026-12-24 --runtime-version <version> \
  --output profile.json
pcara polyforge run build . --profile profile.json --image rootfs.tar
```

Tasks run in order, and the run stops at the first failure. `build` and `test`
are short forms of `run build` and `run test`. With `--strict`, the lockfiles
must be present and up to date, and a toolchain version recorded, before
anything starts.

## Caching

A task is cached when caching is enabled, its `cache` is true and it declares
`outputs`. The key covers the task, its input files, configuration, tools,
lockfiles, graph and worker profile. On a match, PolyForge checks every file's
size and digest, restores the outputs and skips the task. `--no-cache` turns this
off, and `explain cache <task>` says why a task was or was not reused.

### Shared cache

`[cache.remote]` connects to a shared cache. This feature is experimental.
Downloads are verified before use, and uploads happen only with `push = true`.
If the shared cache is unavailable, the task runs in the worker as usual.

- **`http`:** the server built into PCARA. It requires a token, read from an
  environment variable on both sides, and has no TLS. Use it on a trusted
  network or behind an HTTPS proxy.

  ```sh
  export POLYFORGE_CACHE_TOKEN=<token>
  pcara polyforge cache-server --dir cache-data
  ```

- **`s3`:** any S3-compatible store with path-style addresses. Credentials come
  only from environment variables. Multipart uploads and bucket creation are
  not supported, and expiry is up to the store.

## Limits

- Cargo features, build scripts, macros and package-manager resolution are not
  evaluated.
- Tool versions come from configuration files, not from installed tools.
- `affected --base` runs a read-only `git diff`. Pass `--changed` to avoid it.
- Plugins are configuration only. Code plugins and hosted caching are not
  available.
