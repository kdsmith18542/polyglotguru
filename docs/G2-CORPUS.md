# Cross-language links: patterns, accuracy and limits

PCARA links the two sides of a cross-language call, such as a TypeScript client
and the Python route it reaches. Each link (a "bridge" in the schemas) carries
the evidence found on each side and one of two states:

- **Confirmed:** independent evidence on both sides agrees.
- **Candidate:** the sides probably match, but something is missing or
  different, such as the HTTP method.

[ADR-0007](adr/ADR-0007-bridge-identity.md) defines the model.

## Supported patterns

| Kind | Read from | Confirmed when |
|---|---|---|
| HTTP and OpenAPI | Python route decorators (with FastAPI router prefixes); Rust axum routers, actix-web and Rocket route attributes; Go `net/http`, gorilla/mux, chi, gin, echo and fiber routes; OpenAPI JSON and YAML; TypeScript and JavaScript clients, including helpers that wrap `fetch`; `@hey-api/openapi-ts` generated clients | Method and normalized path match |
| Tauri commands | Rust `#[tauri::command]` functions; TypeScript and JavaScript `invoke` calls | The name is registered with `generate_handler!` and only one command has it |
| gRPC | `.proto` files; Python, Go, C# and JavaScript/TypeScript servers; TypeScript and JavaScript clients | Package, service and method match |
| C FFI | C headers; Python `ctypes`, CFFI and ctypesgen wrappers; Rust `extern "C"` | The exported symbol matches |
| Message queues | Kafka, RabbitMQ, Redis, NATS and SQS calls in Python, TypeScript/JavaScript, Rust, Go and C# | Broker and topic match |
| Shared configuration | Keys in JSON, YAML, TOML, INI, properties and env files | Code looks the key up explicitly |
| Generated code | Files with a generated-code marker | The file names its schema, or its Protobuf package is unique |

## Accuracy on real repositories

Three public repositories are pinned by commit. The expected links were
reviewed by hand from the source, independently of the scanner.

| Repository | Commit | Kind | Expected | Found | Precision | Recall | Candidates |
|---|---|---|---:|---:|---:|---:|---:|
| [full-stack-fastapi-template](https://github.com/fastapi/full-stack-fastapi-template) | `a79cf1cd` | HTTP | 23 | 23 | 1.000 | 1.000 | 22 |
| [opentelemetry-demo](https://github.com/open-telemetry/opentelemetry-demo) | `59dae126` | gRPC | 12 | 12 | 1.000 | 1.000 | 0 |
| [ctypesgen](https://github.com/ctypesgen/ctypesgen) | `a90952dd` | C FFI | 1 | 1 | 1.000 | 1.000 | 0 |

Expected and found count distinct identities, such as one method and path. The
22 candidates all share a path with a real route but use a different method, so
they are correctly left unconfirmed.

These repositories were also used to improve the extractors, and they use clean,
static patterns. **The scores do not predict accuracy on other code.** Message
queues and shared configuration are tested on synthetic fixtures only.

### Reproduce it

```sh
cargo build --release --locked -p pcara-cli
python3 scripts/g2_corpus.py --pcara target/release/pcara \
  --corpus-dir target/g2-corpus --output-dir target/g2-output
```

The script clones the pinned commits, scans and validates them, and compares
the result with the expected links. It never runs code from the repositories.
It fails if a checkout differs from its pin or any score drops below 1.0.

## Known limits

- **HTTP:** only routes and requests with a literal path are read. Computed
  prefixes and conditional routers are not evaluated, nor are actix-web
  `scope`, Rocket `mount` and chi `Mount` prefixes. A Go route that does not
  state its method gives a candidate at most. Python and Go HTTP clients are
  not read. Request and response bodies are not compared.
- **HTTP base addresses:** a base such as `${API_BASE}` is applied when it is a
  constant with a literal value. Otherwise it is assumed to add no path, and the
  host is never compared, so a request to another service with the same method
  and path is linked too.
- **Tauri:** links have the kind `other`; the extractor names `rust-tauri-command`
  and `typescript-tauri-invoke` identify them. Plugin commands and events are
  not read.
- **gRPC:** C++ and Java servers, asynchronous Python frameworks and dynamic
  registration are not covered.
- **Message queues and configuration:** topics and keys built at run time,
  unknown client libraries, includes and interpolation are not followed.
- **Generated code:** ambiguous packages and unknown schema references produce
  no link. Generators are never run.
- **C FFI:** preprocessor macros, function pointers and variadic functions are
  not modeled.
- Patterns the extractors do not recognize are left out, so a missing link does
  not prove that two components are independent.
