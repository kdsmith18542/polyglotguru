# ADR-0007: Cross-language link model

**Status:** Accepted, 2026-12-14

## Context

Extractors for HTTP, gRPC, C FFI, message queues, configuration and generated
code all produce links between two places in the code. They need one shared
format, and a name that merely looks alike must never be presented as a
confirmed link.

## Decision

1. The snapshot has a `bridges` list. Each bridge has:
   - a `bridge_id` derived from its kind, state, endpoints and extractors;
   - a `kind`: `http`, `grpc`, `ffi`, `message`, `shared_schema`,
     `shared_config`, `generated` or `other`;
   - a `state`: `confirmed`, `candidate`, `inferred` or `unresolved`;
   - a `confidence` of `high`, `medium` or `low`, never a made-up number;
   - a source and a target with file, symbol, role, method and range;
   - evidence that names the extractor, its version and the facts it found.
2. A confirmed bridge needs two independent endpoints and two independent
   pieces of evidence:
   - HTTP: method and normalized path match. A path match with a different or
     unknown method is a candidate.
   - gRPC and C FFI: package, service and method, or exported symbol, match.
   - Message queues: broker and topic match. An unknown broker makes it a
     candidate, and two different brokers are never linked.
   - Configuration: code looks up the exact key.
   - Generated code: a marker and an explicit schema path or a unique package.
3. Extraction reads files only. It never runs code, generators or build tools.
4. In the graph, a route becomes a `route` node with `defines_route` and
   `calls_route` edges, and each bridge becomes a `bridges_to` edge.

## Consequences

Consumers can filter candidates but must not promote them without their own
evidence. New extractors reuse the same model. Measured accuracy and limits are
in [G2-CORPUS.md](../G2-CORPUS.md).
