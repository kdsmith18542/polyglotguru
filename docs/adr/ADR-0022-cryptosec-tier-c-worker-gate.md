# ADR-0022: Requirements before running project code

**Status:** Accepted, 2026-12-18. The requirements are met by
[ADR-0027](ADR-0027-cryptosec-sandboxed-worker-policy.md).

## Context

Building, testing or fuzzing a project runs its code. The extension adapter
limits time and output, but it is not a sandbox, so it cannot be used for this.

## Decision

No CryptoSec command may run project code until a worker exists with:

1. A versioned profile that lists the allowed commands, pinned tools, limits
   and outputs.
2. Isolation enforced by the operating system: no network, no host writes, an
   unprivileged user, resource limits and a guaranteed kill, with tests that
   try to break out.
3. Pinned toolchains with a software inventory and license review, and no
   downloads at run time.
4. An explicit command of its own, which `audit` never calls and which never
   falls back to the host.
5. Results marked as executed evidence, apart from imported output.

## Consequences

Until then, and on platforms without the worker, tools are run externally and
their output is imported.
