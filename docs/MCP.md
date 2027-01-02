# MCP server for AI coding tools

`pcara mcp` is a local [Model Context Protocol](https://modelcontextprotocol.io/)
server. It lets OpenCode, Claude Code, Codex and other MCP clients call PCARA
over standard input and output. By default it makes no network requests, calls
no AI provider and runs no repository code.

## Setup

Install `pcara` first, as described in the [README](../README.md#install). Then
configure your client to start `pcara mcp`. Relative paths are resolved from
the server's working directory, normally the project root. If `pcara` is not on
your `PATH`, use its full path.

### OpenCode

Add the server to `opencode.jsonc` (V2 uses `mcp.servers`):

```jsonc
{
  "$schema": "https://opencode.ai/config.json",
  "mcp": {
    "servers": {
      "pcara": {
        "type": "local",
        "command": ["pcara", "mcp"],
        "cwd": "."
      }
    }
  }
}
```

### Claude Code

```sh
claude mcp add --transport stdio pcara -- pcara mcp
```

Or add a project-scoped `.mcp.json`:

```json
{
  "mcpServers": {
    "pcara": {
      "command": "pcara",
      "args": ["mcp"]
    }
  }
}
```

### Codex

Add to `~/.codex/config.toml` or a trusted project's `.codex/config.toml`:

```toml
[mcp_servers.pcara]
command = "pcara"
args = ["mcp"]
```

### Other clients

Run `pcara` with the argument `mcp` over standard input and output
(newline-delimited JSON-RPC 2.0), without a shell wrapper.

## Tools

| Tool | What it does | Writes artifacts |
|---|---|---|
| `pcara_doctor` | Check embedded schemas, grammars, workspace and version. | No |
| `pcara_ai_status` | Report configured AI providers, default provider/model and egress policy. Offline; no network calls or keys printed. | No |
| `pcara_languages` | Detect languages and achieved capability tiers. | No |
| `pcara_scan` | Write `snapshot.json` and `graph.json` (default `pcara-out`). | Yes |
| `pcara_check` | Scan and run the open rules; write `findings.json`, `findings.sarif`, `check.json`. | Yes |
| `pcara_validate` | Validate a snapshot, graph or export directory pair. | No |
| `pcara_query` | Run a deterministic read-only graph query. | No |
| `pcara_impact` | Compute reverse blast-radius impact for a changed file or symbol. `warnings` lists known gaps. | No |
| `pcara_cryptosec_audit` | Build a CryptoSec static audit (`audit.json`, `findings.json`, `findings.sarif`, `report.md`, `cbom.json`). | Yes |
| `pcara_cryptosec_gate` | Evaluate CryptoSec audit gate criteria. | No |
| `pcara_cryptosec_compare` | Compare two CryptoSec audits as a retest diff. | No |
| `pcara_cryptosec_ai_review` | **Opt-in:** run an AI review of an audit. Listed only with `--allow-ai-review`. | Yes (`output`) |

Results are JSON, as text and as MCP `structuredContent`, up to 256 KiB per
call. A failed policy gate is a normal result with `ok: false`, not a tool
error.

Tools write only inside the `output` path they are given. Pass `force: true` to
overwrite existing files.

These commands are not available over MCP; run them yourself:

- `cryptosec worker run` and `extension run`, which start other programs;
- key generation, bundle signing and `release sign` or `release verify`;
- the local review server.

## AI review

The `pcara_cryptosec_ai_review` tool exists only when you start the server with
a flag:

```sh
pcara mcp --allow-ai-review
```

Each call must also name the provider in `allow_source_egress` and set
`max_tokens` or `max_cost`. The review sends source code to that provider, so
read [AI-PROVIDERS.md](AI-PROVIDERS.md) and check the provider's retention
terms first.

To enable it in a client, add `--allow-ai-review` after `mcp` in the command.
Remove it to return to the offline tools.

## Protocol

The server supports MCP `2026-07-28` and the earlier `initialize` handshake
(`2025-11-25`, `2025-06-18`, `2025-03-26` and `2024-11-05`). Unknown tools and
malformed messages return JSON-RPC errors. Invalid arguments and command
failures return a result with `isError: true`, so the client can correct the
call.

Each tool runs a fixed `pcara` command without a shell. Arguments that start
with `-` are rejected, so a value cannot be read as an option. Your client's own
approval settings still apply.
