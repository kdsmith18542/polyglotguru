# SARIF import and export

PCARA converts SARIF 2.1.0 results to its normalized `finding` format and back.

```sh
pcara sarif import results.sarif --snapshot-id pcara:sha256:<id> --json
pcara sarif export findings.json --output findings.sarif
```

`pcara check` writes `findings.sarif` itself, and `pcara cryptosec audit
--sarif` imports SARIF files directly.

## Import

- **Version:** only `2.1.0` is accepted. The `$schema` address is not fetched.
- **Tool:** the driver name and version are kept as evidence, with the original
  level, kind, status and fingerprints.
- **Status:** a valid `properties.status` is kept (`candidate`, `needs-review`,
  `reproduced`, `validated`, `resolved`, `false-positive`, `accepted-risk` or a
  namespaced `name:value`). Anything else becomes `candidate`, with the
  original recorded.
- **Severity:** `properties.severity` when valid, otherwise from the level:
  `error` is high, `warning` medium, `note` low and `none` informational.
- **Confidence:** `properties.confidence` when valid, otherwise from the rule's
  precision, or `unassessed`.
- **Locations:** paths must be relative to the repository. Absolute paths,
  drive letters, `file:` addresses and `..` are rejected. Results with only a
  logical location become graph references; results with no location are
  skipped with a diagnostic.
- **Identity:** finding IDs are deterministic. A valid
  `partialFingerprints.pcaraFindingId` is reused.

## Export

`pcara sarif export` validates the findings and writes one run with unique
rules, locations and levels. Severity, confidence, status, impact, rule facts
and extensions travel in each result's `properties`, and remediation in the
rule's `help`. Importing the file again restores them, so a `pcara check`
finding keeps its details in a CryptoSec audit.

## Limits

- Taxonomies, code flows, fixes, suppressions and rule relationships are not
  converted.
- Only the facts of the first `rule-match` evidence item survive a round trip.
  Other evidence, preconditions, limitations and unknowns do not.

Fixtures are in `fixtures/sarif-v2.1/`.
