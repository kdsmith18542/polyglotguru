# Legacy v1 application

The first version of PCARA was a Python, Node and React application run with
Docker Compose. It is kept under `services/`, `frontend/` and `database/` as
migration material. It is not the supported product: use the Rust engine
described in the [README](../README.md) instead.

The stack takes only security and migration fixes. Do not expose it to an
untrusted network.

## Running it

The services start only with the `legacy` Compose profile:

```sh
cp .env.example .env
# Set JWT_SECRET in .env, for example with: openssl rand -hex 32
docker compose -f docker-compose.dev.yml --profile legacy up --build
```

The API refuses to start without a strong `JWT_SECRET`. Every port is published
on `127.0.0.1` only:

| Service | Address |
|---|---|
| Frontend | http://localhost:3001 |
| API gateway | http://localhost:8081 (API docs at `/docs`) |
| PostgreSQL | `localhost:5433` |
| Redis | `localhost:6380`, password in `REDIS_PASSWORD` |
| ChromaDB | http://localhost:8001 |

The database and Redis passwords in `docker-compose.dev.yml` and `.env.example`
are development defaults. Change them for anything beyond local use.

## What works

- Python, JavaScript and C# analyzers run as workers. The Go and Java analyzer
  directories exist, but Compose does not start them.
- The analyzers use simple heuristics and do not run build tools from the
  repositories they clone.
- The AI question endpoint is disabled and always returns HTTP 503. Nothing is
  sent to an external provider.

## API and UI coverage

FastAPI is a compatibility layer only; new features go to the Rust engine.
Every route in `services/api-gateway/main.py` is listed here with the page that
uses it.

| Route | Sign-in | Used by |
|---|---|---|
| `GET /health` | No | Health checks only |
| `POST /auth/register` | No | Register page |
| `POST /auth/login` | No | Login page |
| `POST /repositories` | Yes | Repositories page, add form |
| `GET /repositories` | Yes | Repositories page and dashboard count |
| `GET /repositories/{repository_id}` | Yes | Repositories page, details dialog |
| `POST /analysis` | Yes | Repositories page, run dialog |
| `GET /analysis/{job_id}` | Yes | Analysis page |
| `POST /rag/query` | Yes | None; always returns 503 |

There is no endpoint that lists all jobs, so the dashboard shows those totals
as "Not exposed" rather than as zero.

The Analysis page reads results through `frontend/src/services/contracts.js`.
When a result holds findings in the PCARA `finding` `1.0.0` format, the page
validates and shows them. Older analyzer output appears in its own section and
is never converted into findings. Unknown or missing fields are shown as
unknown.

## Tests

```sh
node --test frontend/tests/contracts.test.cjs
python3 services/api-gateway/test_v1_ui_policy.py
python3 services/api-gateway/test_auth_secret.py
python3 services/api-gateway/test_rag_disabled.py
python3 services/api-gateway/test_v1_clone.py
python3 services/api-gateway/test_v1_hardening.py
python3 services/api-gateway/test_v1_job_lifecycle.py
```

`python3 test-setup.py` is a smoke test for a running stack.
