# ADR-0002: Command-line contract

**Status:** Accepted, 2026-12-05

## Context

PCARA has to be scriptable and work without a server, a database or a network.
The command line is its main interface, so names, output and exit codes need to
stay stable.

## Decision

1. Output is versioned JSON in a directory chosen with `--output`, or
   `./pcara-out`. Machine-readable text goes to standard output only when asked
   for; messages go to standard error.
2. Exit codes are `0` success, `1` execution error, `2` invalid arguments, `3`
   a failed policy threshold and `4` a partial analysis. No code means "secure".
3. Commands, flags and output shapes stay stable within a major version.
4. The CLI and the library use the same engine code.
5. `scan` never executes repository code and needs no service or network.
6. Existing output is not overwritten without `--force`.

## Consequences

Tests run the CLI as a process, which also covers exit codes and output. A
server can use the same engine later. An HTTP-first design was rejected because
local and CI use would depend on a running service.
