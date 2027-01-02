#!/usr/bin/env python3
"""Regenerate sbom.cdx.json and THIRD_PARTY.md from cargo metadata.

With --check, write nothing and fail if either file does not list exactly the
packages in Cargo.lock. The check needs Python 3.11 or newer, but not cargo.
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
GENERATED_ON = "2027-01-02"
TIMESTAMP = f"{GENERATED_ON}T00:00:00Z"


def drift(lock_text: str, sbom_text: str, third_party_text: str) -> list[str]:
    import tomllib

    locked = {(p["name"], p["version"]) for p in tomllib.loads(lock_text)["package"]}
    listed = {
        "sbom.cdx.json": {
            (c["name"], c["version"]) for c in json.loads(sbom_text)["components"]
        },
        "THIRD_PARTY.md": set(
            re.findall(r"^\| ([\w-]+) \| (\d\S*) \|", third_party_text, re.M)
        ),
    }
    problems = []
    for name, packages in listed.items():
        problems += [f"{name} is missing {n} {v}" for n, v in sorted(locked - packages)]
        problems += [f"{name} lists unused {n} {v}" for n, v in sorted(packages - locked)]
    return problems


def check() -> int:
    problems = drift(
        *(
            (ROOT / name).read_text(encoding="utf-8")
            for name in ("Cargo.lock", "sbom.cdx.json", "THIRD_PARTY.md")
        )
    )
    for problem in problems:
        print(f"error: {problem}", file=sys.stderr)
    if not problems:
        print("sbom.cdx.json and THIRD_PARTY.md match Cargo.lock")
    return 1 if problems else 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="verify only; write nothing")
    if parser.parse_args().check:
        return check()
    metadata = json.loads(
        subprocess.check_output(
            ["cargo", "metadata", "--format-version", "1", "--locked"],
            cwd=ROOT,
            text=True,
        )
    )
    packages = sorted(
        metadata["packages"],
        key=lambda package: (package["name"].lower(), package["name"], package["version"]),
    )
    product_version = next(p["version"] for p in packages if p["name"] == "pcara-cli")
    components = []
    rows = []
    for package in packages:
        name = package["name"]
        version = package["version"]
        license_expression = package.get("license") or "UNKNOWN"
        repository = (
            package.get("repository")
            or package.get("homepage")
            or f"https://crates.io/crates/{name}"
        )
        components.append(
            {
                "bom-ref": f"pkg:cargo/{name}@{version}",
                "licenses": [{"expression": license_expression}],
                "name": name,
                "purl": f"pkg:cargo/{name}@{version}",
                "type": "library",
                "version": version,
            }
        )
        rows.append(f"| {name} | {version} | {license_expression} | {repository} |")
    sbom = {
        "bomFormat": "CycloneDX",
        "components": components,
        "metadata": {
            "component": {
                "bom-ref": f"pcara-workspace@{product_version}",
                "licenses": [{"expression": "Apache-2.0"}],
                "name": "pcara",
                "type": "application",
                "version": product_version,
            },
            "timestamp": TIMESTAMP,
            "tools": {
                "components": [
                    {
                        "name": "pcara-workspace",
                        "type": "application",
                        "version": product_version,
                    }
                ]
            },
        },
        "specVersion": "1.5",
        "version": 1,
    }
    (ROOT / "sbom.cdx.json").write_text(
        json.dumps(sbom, indent=2, sort_keys=True) + "\n", encoding="utf-8"
    )
    header = f"""# Third-party dependency inventory

Generated from `Cargo.lock` / `cargo metadata` on {GENERATED_ON}. The PCARA
workspace itself is licensed under Apache-2.0 (see `LICENSE`); the crates
below retain their own licenses. Review this inventory before redistribution
or public binary release; the machine-readable SBOM is `sbom.cdx.json`.

| Crate | Version | License | Source |
|---|---|---|---|
"""
    (ROOT / "THIRD_PARTY.md").write_text(
        header + "\n".join(rows) + "\n", encoding="utf-8"
    )
    print(f"wrote sbom.cdx.json and THIRD_PARTY.md with {len(components)} components")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
