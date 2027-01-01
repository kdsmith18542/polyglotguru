# AI providers and egress policy

The optional `pcara-ai` layer connects PCARA to a language model. Only
`pcara cryptosec ai-review` uses it. Scans, checks and audits never call a
model, and nothing leaves your machine until you name a provider and set a
budget.

```sh
pcara ai status --json   # configured providers and policy; makes no network calls
```

## Providers

| Name | Key | Notes |
|---|---|---|
| `opencodego` | `OPENCODE_API_KEY` | Default, with model `deepseek-v4.1-flash` |
| `openrouter` | `OPENROUTER_API_KEY` | The only provider with per-request retention controls |
| `openai` | `OPENAI_API_KEY` | Temperature is left out for reasoning models |
| `anthropic` | `ANTHROPIC_API_KEY` | Tool calls are not supported |
| `muse` | `MODEL_API_KEY` | Meta Model API |
| `mimo` | `MIMO_API_KEY` | Xiaomi MiMo; JSON mode only, so PCARA checks the schema itself |
| `gemini` | `GEMINI_API_KEY` | Tool calls are not supported |
| `local` | `PCARA_LOCAL_AI_URL` | An OpenAI-compatible server such as Ollama, llama.cpp or vLLM |
| `replay:FILE` | None | Recorded answers, with no network |

Every provider except `opencodego` needs an explicit `--model`. Keys come from
the environment or from the [dashboard settings](UI.md#api-keys); environment
variables win.

The default model is a starting point. Its review quality has not been measured
on a live benchmark.

## What may leave your machine

Each request is labeled with the kind of data it holds. The library denies
every hosted call until a provider is configured.

| Data | Local server | Hosted provider | Settings requested |
|---|---|---|---|
| Public | Allowed | Allowed | Data collection allowed |
| Metadata or excerpt | Allowed | Allowed | No data collection |
| Full source | Allowed | Only with an explicit opt-in for that provider | No data collection, zero retention |
| Sensitive, or not labeled | Allowed | Only with a recorded authorization | No data collection, zero retention |

An AI review always counts as full source. It needs
`--allow-source-egress <provider>` and either `--max-tokens` or `--max-cost`.

**Check your provider's retention terms before sending source.** Only
OpenRouter accepts the retention settings on each request. For every other
hosted provider PCARA records the setting but cannot enforce it, so you have to
choose a model and account with the terms you need. Terms differ between models
of the same provider and change over time.

## Safeguards

- **Redaction:** private keys, bearer tokens, common API key formats, secret
  assignments and credentials in addresses are removed before a request is
  sent. Pattern matching cannot catch every secret.
- **Budget:** a call that cannot fit in the remaining tokens or cost is refused.
  A response that goes over the cap is rejected and ends the run.
- **Structured output:** replies must match the requested schema or the call
  fails.
- **Records:** every call, including a denied one, is recorded with the
  provider, model, usage, policy decision and a hash of the content. Prompts
  and keys are never recorded.
- **Keys:** keys are masked in debug output and errors.

A model's answer cannot add facts to the graph, mark a finding as validated or
run a tool.

## Limits

- Streaming and OpenRouter embeddings are not supported.
- The adapters are tested against recorded responses, not live services.
