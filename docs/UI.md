# Local dashboard

`pcara ui` serves a dashboard for PCARA exports and CryptoSec audits in your
browser. It is part of the `pcara` binary, makes no network requests and runs
no repository code.

```sh
pcara check . --allow-partial --output pcara-out
pcara cryptosec audit . --output cryptosec-out --force
pcara ui . --export pcara-out --audit cryptosec-out
```

Open the printed address on the same machine. It contains a random token that
changes each time:

```text
http://127.0.0.1:PORT/ui/<token>/
```

Without `--export` or `--audit`, the command looks for `pcara-out` and
`cryptosec-out` inside the repository. `--port N` picks a fixed port, and
`--json` prints the address as JSON.

## Pages

| Page | Shows |
|---|---|
| Overview | Repository, languages, snapshot and graph counts, diagnostics and limitations |
| Findings | Rule findings, and what the check covered |
| CryptoSec | Audit status, findings, limitations, attached evidence, the cryptography inventory and the HTML report |
| AI status | Configured providers and the egress policy, without contacting them |
| Settings | Dashboard configuration and API keys |

The analysis pages are read-only.

## API keys

The Settings page can save keys for the optional
[AI providers](AI-PROVIDERS.md).

- Keys are saved unencrypted in `credentials.json`, under `%APPDATA%\pcara` on
  Windows and `~/.config/pcara` (or `$XDG_CONFIG_HOME/pcara`) elsewhere. Set
  `PCARA_CONFIG_DIR` to use another folder.
- The file has mode `0600` on Unix. On Windows it inherits the permissions of
  your user profile.
- Environment variables win over saved keys.
- A saved key is never shown again. The page shows only whether one is set and
  where it comes from.
- New `pcara` commands pick up a change at once, including those started by the
  MCP server.

## Security

- The server binds to `127.0.0.1` only, and this cannot be changed.
- Every page needs the token in its address. Only the key form accepts changes,
  and only from the same origin.
- Pages run no scripts and load nothing external. All text from your files is
  escaped.
- Requests are limited to 16 KiB and JSON files to 64 MiB.

The dashboard has no accounts or TLS. Do not expose it through a proxy.
