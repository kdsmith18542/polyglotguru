# ADR-0027: Sandboxed worker policy

**Status:** Accepted, 2026-12-22. Meets the requirements of
[ADR-0022](ADR-0022-cryptosec-tier-c-worker-gate.md).

## Context

Running a project's own tests gives evidence that static analysis cannot, but
the code is untrusted. A container alone shares the host kernel. gVisor puts its
own kernel in between, at a measured cost: builds were about 2.1 to 2.4 times
slower, compiles and tests about 1.7 to 1.8 times slower, and fuzzing about 7%
slower.

## Decision

### 1. Scope

- `pcara cryptosec worker` is the only path that may execute repository code.
  No other command calls it.
- If any control below cannot be enforced, nothing runs. There is no fallback to
  the host.
- Results are marked as executed evidence. They are attached to an audit as
  context and never promote a finding.

### 2. Backend

- gVisor `runsc`, started directly. Docker is not required.
- The `runsc` version is pinned in the profile and checked before each run,
  along with its digest when one is given.

### 3. Worker profile

A versioned JSON profile declares:

- the `runsc` version and the toolchain image, by digest, with its software
  inventory and license review;
- the allowed commands as exact arguments, with time limits. No shell string is
  evaluated;
- the inputs, one scratch directory, and the outputs with size limits;
- limits on CPU, memory, processes, scratch space, output and time;
- `network: none`, the only accepted value;
- an explicit environment. Nothing is inherited from the host.

### 4. Controls

- A network namespace with loopback only.
- A read-only image, repository and dependencies. Only the scratch directory is
  writable, and it is discarded.
- An unprivileged user, no capabilities and `no_new_privileges`.
- cgroup limits on CPU, memory and processes. `--ignore-cgroups` is never used.
  Running without root requires cgroup v2 delegation.
- A time limit enforced from outside the sandbox, which kills all of it.
- Limited logs. Outputs are copied only from declared paths and never through a
  symlink.
- Cleanup on every exit path.

### 5. Toolchain images

Images are root filesystem archives pinned by SHA-256 and prepared by the
operator. The worker downloads nothing.

### 6. Conformance tests

CI runs tests under real gVisor that try to reach the network, read host files,
write to the repository and image, exhaust processes, memory and disk, escape
through symlinks and `..`, flood the logs and ignore the kill signal. Each must
fail safely.

### 7. Platforms

Linux on x86_64 only. Elsewhere the worker reports that it is unsupported, and
importing recorded output remains available.

## Consequences

Project code can run with strong isolation at a cost in speed and disk space.
Hosts without cgroup v2 delegation need root. Plain containers were rejected
because of the shared kernel, and downloading dependencies during a run because
it would need network access.
