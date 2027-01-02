"""Policy and packaging tests for release/ops follow-ups (stdlib + PyYAML)."""

from __future__ import annotations

import hashlib
import json
import re
import subprocess
import sys
import tarfile
import tempfile
import textwrap
import zipfile
from pathlib import Path

import yaml

import generate_sbom

ROOT = Path(__file__).resolve().parents[1]
DIGEST_RE = re.compile(r"^[^@\s]+:[^@\s]+@sha256:[0-9a-f]{64}$")
EXPECTED_TARGETS = {
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
    "x86_64-apple-darwin",
    "aarch64-apple-darwin",
    "x86_64-pc-windows-msvc",
}


def test_compose_and_all_dockerfiles_pin_image_digests():
    compose = yaml.safe_load((ROOT / "docker-compose.dev.yml").read_text(encoding="utf-8"))
    for name, service in compose["services"].items():
        image = service.get("image")
        if image:
            assert DIGEST_RE.match(image), f"{name} image not digest-pinned: {image}"
            assert ":latest@" not in image, name

    dockerfiles = sorted(
        path
        for path in ROOT.rglob("Dockerfile*")
        if "target" not in path.parts and ".git" not in path.parts
    )
    assert dockerfiles, "no Dockerfiles found"
    for path in dockerfiles:
        from_lines = [
            line.strip()
            for line in path.read_text(encoding="utf-8").splitlines()
            if line.strip().startswith("FROM ")
        ]
        assert len(from_lines) == 1, path
        image = from_lines[0].split()[1]
        assert DIGEST_RE.match(image), f"{path} image not digest-pinned: {image}"
        assert ":latest@" not in image, path

    sbom = json.loads(
        (ROOT / "services" / "v1-sbom.cdx.json").read_text(encoding="utf-8")
    )
    sbom_digests = {
        prop["value"]
        for component in sbom["components"]
        for prop in component.get("properties", [])
        if prop.get("name") == "pcara:image_digest"
    }
    for path in [ROOT / "docker-compose.dev.yml", *dockerfiles]:
        for match in re.finditer(r"(?:image:\s*|FROM\s+)(\S+@sha256:[0-9a-f]{64})", path.read_text(encoding="utf-8")):
            digest = match.group(1).split("@", 1)[1]
            assert digest in sbom_digests, f"{digest} missing from v1 SBOM ({path})"


SHA_PIN_RE = re.compile(r"^[^@\s]+@[0-9a-f]{40}$")


def _workflow(name: str) -> tuple[str, dict]:
    text = (ROOT / ".github" / "workflows" / name).read_text(encoding="utf-8")
    return text, yaml.safe_load(text)


def _pinned_action(step: dict) -> bool:
    uses = str(step.get("uses", ""))
    return bool(SHA_PIN_RE.match(uses.split()[0])) if uses else False


def test_ci_packages_and_verifies_all_release_targets():
    _, workflow = _workflow("ci.yml")
    jobs = workflow["jobs"]
    assert {"rust", "platform-tests", "package", "cross-verify", "coverage", "release-policy"} <= set(jobs)
    package = jobs["package"]
    include = package["strategy"]["matrix"]["include"]
    targets = {entry["target"] for entry in include}
    assert targets == EXPECTED_TARGETS
    for entry in include:
        assert entry["os"], entry
        if entry["target"] == "x86_64-pc-windows-msvc":
            assert entry["ext"] == ".exe"
        else:
            assert entry.get("ext", "") == ""
        if "linux" in entry["target"]:
            assert re.match(r"ubuntu-\d", entry["os"]), "pin Linux builds: glibc sets the oldest supported system"
    package_text = json.dumps(package)
    assert "cargo build --release --locked --target" in package_text
    assert "scripts/package_release.py" in package_text
    upload = next(
        step for step in package["steps"] if str(step.get("uses", "")).startswith("actions/upload-artifact@")
    )
    assert _pinned_action(upload)
    cross = jobs["cross-verify"]
    assert cross["needs"] == "package"
    assert {entry["target"] for entry in cross["strategy"]["matrix"]["include"]} == EXPECTED_TARGETS
    cross_text = json.dumps(cross)
    assert "doctor" in cross_text and "--json" in cross_text and ".sha256" in cross_text
    download = next(
        step for step in cross["steps"] if str(step.get("uses", "")).startswith("actions/download-artifact@")
    )
    assert _pinned_action(download)


def test_release_workflow_uses_ci_built_artifacts():
    text, workflow = _workflow("release.yml")
    assert "workflow_dispatch:" in text
    assert not re.search(r"^\s*push:", text, re.M), "release must not be tag-triggered"
    jobs = workflow["jobs"]
    assert {"check", "publish"} <= set(jobs)
    check_text = json.dumps(jobs["check"])
    assert "ci.yml" in check_text
    assert "pcara-dist-*" in check_text
    assert "run-id" in check_text
    assert "SHA256SUMS" in check_text and "CHANGELOG.md" in check_text
    assert all(_pinned_action(step) for step in jobs["check"]["steps"] if step.get("uses"))
    publish_text = json.dumps(jobs["publish"])
    assert "SHA256SUMS" in publish_text and "sha256sum -c" in publish_text
    assert "gh release create" in publish_text and "--draft" in publish_text
    for target in EXPECTED_TARGETS:
        assert target in check_text and target in publish_text
    assert all(_pinned_action(step) for step in jobs["publish"]["steps"] if step.get("uses"))


def _changelog_section(changelog, version="0.1.0"):
    """Run the release workflow's own changelog step against `changelog`."""
    text, _ = _workflow("release.yml")
    body = re.search(r"changelog-section\.md <<'PY'\n(.*?)\n\s*PY\n", text, re.S).group(1)
    with tempfile.TemporaryDirectory() as temp:
        (Path(temp) / "CHANGELOG.md").write_text(changelog, encoding="utf-8")
        return subprocess.run(
            [sys.executable, "-c", textwrap.dedent(body), version], cwd=temp, capture_output=True, text=True
        )


def test_release_notes_come_from_a_complete_changelog_section():
    released = "## [0.1.0] - 2027-01-01\n\n- First.\n\n## [0.0.1]\n\n- Old.\n"
    for head in ("", "## [Unreleased]\n\n"):
        result = _changelog_section(head + released)
        assert result.returncode == 0, result.stderr
        assert "- First." in result.stdout and "- Old." not in result.stdout
    pending = _changelog_section("## [Unreleased]\n\n- Pending.\n\n" + released)
    assert pending.returncode == 1 and "unreleased changes" in pending.stderr
    assert _changelog_section(released, "0.2.0").returncode == 1


def test_dependency_list_check_finds_drift():
    lock = '[[package]]\nname = "a"\nversion = "1.0.0"\n'
    sbom = json.dumps({"components": [{"name": "a", "version": "1.0.0"}]})
    assert generate_sbom.drift(lock, sbom, "| a | 1.0.0 | MIT | x |\n") == []
    assert generate_sbom.drift(lock, sbom, "| a | 0.9.0 | MIT | x |\n") == [
        "THIRD_PARTY.md is missing a 1.0.0",
        "THIRD_PARTY.md lists unused a 0.9.0",
    ]
    text, _ = _workflow("release.yml")
    assert "scripts/generate_sbom.py --check" in text


def test_sbom_names_the_workspace_version():
    import tomllib

    cargo = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))
    sbom = json.loads((ROOT / "sbom.cdx.json").read_text(encoding="utf-8"))
    assert (
        sbom["metadata"]["component"]["version"]
        == cargo["workspace"]["package"]["version"]
    )


def test_workflows_pin_actions_to_full_shas_and_dependabot_exists():
    for path in sorted((ROOT / ".github" / "workflows").glob("*.yml")):
        for match in re.finditer(r"uses:\s*([^\s#]+)", path.read_text(encoding="utf-8")):
            ref = match.group(1)
            if ref.startswith("./"):
                continue
            assert SHA_PIN_RE.match(ref), f"{path}: action is not pinned to a full SHA: {ref}"
    dependabot = yaml.safe_load((ROOT / ".github" / "dependabot.yml").read_text(encoding="utf-8"))
    assert dependabot["version"] == 2
    ecosystems = {entry["package-ecosystem"] for entry in dependabot["updates"]}
    assert {"github-actions", "cargo"} <= ecosystems


def test_ci_coverage_job_enforces_thresholds_and_uploads_lcov():
    _, workflow = _workflow("ci.yml")
    coverage = workflow["jobs"]["coverage"]
    thresholds = coverage["env"]
    assert set(thresholds) >= {
        "COVERAGE_MIN_FUNCTIONS",
        "COVERAGE_MIN_LINES",
        "COVERAGE_MIN_REGIONS",
    }
    assert int(thresholds["COVERAGE_MIN_FUNCTIONS"]) >= 80
    assert int(thresholds["COVERAGE_MIN_LINES"]) >= 80
    assert int(thresholds["COVERAGE_MIN_REGIONS"]) >= 75
    runs = "\n".join(step.get("run", "") for step in coverage["steps"])
    assert "--fail-under-functions" in runs
    assert "--fail-under-lines" in runs
    assert "--fail-under-regions" in runs
    assert "--lcov" in runs and "lcov.info" in runs
    upload = next(
        step for step in coverage["steps"] if str(step.get("uses", "")).startswith("actions/upload-artifact@")
    )
    assert _pinned_action(upload)
    assert upload["with"]["path"] == "lcov.info"
    assert "release-policy" in workflow["jobs"]


def _run_package(binary: Path, target: str, tag: str, output_dir: Path) -> tuple[Path, Path]:
    result = subprocess.run(
        [
            sys.executable,
            str(ROOT / "scripts" / "package_release.py"),
            "--binary",
            str(binary),
            "--target",
            target,
            "--tag",
            tag,
            "--output-dir",
            str(output_dir),
        ],
        check=True,
        capture_output=True,
        text=True,
    )
    lines = [line for line in result.stdout.splitlines() if line.strip()]
    assert len(lines) == 2, result.stdout
    return Path(lines[0]), Path(lines[1])


def test_package_release_tar_gz_layout_and_checksum():
    with tempfile.TemporaryDirectory() as temp:
        temp_path = Path(temp)
        binary = temp_path / "pcara"
        binary.write_bytes(b"#!/bin/sh\necho pcara\n")
        binary.chmod(0o755)
        archive, checksum = _run_package(
            binary,
            "x86_64-unknown-linux-gnu",
            "v9.9.9",
            temp_path / "dist",
        )
        root = "pcara-v9.9.9-x86_64-unknown-linux-gnu"
        assert archive.name == f"{root}.tar.gz"
        assert checksum.read_text(encoding="utf-8") == (
            f"{hashlib.sha256(archive.read_bytes()).hexdigest()}  {archive.name}\n"
        )
        with tarfile.open(archive, "r:gz") as bundle:
            names = bundle.getnames()
            assert f"{root}/pcara" in names
            assert f"{root}/schemas/registry.json" in names
            assert f"{root}/schemas/finding.schema.json" in names
            assert f"{root}/schemas/project-snapshot.schema.json" in names
            for required in ("LICENSE", "NOTICE", "THIRD_PARTY.md", "sbom.cdx.json", "CHANGELOG.md", "README.md"):
                assert f"{root}/{required}" in names
            binary_info = bundle.getmember(f"{root}/pcara")
            assert binary_info.mode & 0o111
            assert bundle.extractfile(f"{root}/pcara").read() == binary.read_bytes()
            assert bundle.extractfile(f"{root}/schemas/registry.json").read() == (
                ROOT / "schemas" / "registry.json"
            ).read_bytes()


def test_package_release_windows_zip_layout_and_checksum():
    with tempfile.TemporaryDirectory() as temp:
        temp_path = Path(temp)
        binary = temp_path / "pcara.exe"
        binary.write_bytes(b"MZ fake windows binary")
        archive, checksum = _run_package(
            binary,
            "x86_64-pc-windows-msvc",
            "v9.9.9",
            temp_path / "dist",
        )
        root = "pcara-v9.9.9-x86_64-pc-windows-msvc"
        assert archive.name == f"{root}.zip"
        assert checksum.read_text(encoding="utf-8") == (
            f"{hashlib.sha256(archive.read_bytes()).hexdigest()}  {archive.name}\n"
        )
        with zipfile.ZipFile(archive) as bundle:
            names = set(bundle.namelist())
            assert f"{root}/pcara.exe" in names
            assert f"{root}/schemas/registry.json" in names
            assert f"{root}/LICENSE" in names
            assert bundle.read(f"{root}/pcara.exe") == binary.read_bytes()


def test_package_release_rejects_invalid_inputs():
    with tempfile.TemporaryDirectory() as temp:
        temp_path = Path(temp)
        binary = temp_path / "pcara"
        binary.write_bytes(b"binary")
        result = subprocess.run(
            [
                sys.executable,
                str(ROOT / "scripts" / "package_release.py"),
                "--binary",
                str(binary),
                "--target",
                "x86_64-unknown-linux-gnu",
                "--tag",
                "../bad",
                "--output-dir",
                str(temp_path / "dist"),
            ],
            capture_output=True,
            text=True,
        )
        assert result.returncode == 1
        assert "invalid release tag" in result.stderr
        result = subprocess.run(
            [
                sys.executable,
                str(ROOT / "scripts" / "package_release.py"),
                "--binary",
                str(temp_path / "missing"),
                "--target",
                "x86_64-unknown-linux-gnu",
                "--tag",
                "v9.9.9",
                "--output-dir",
                str(temp_path / "dist"),
            ],
            capture_output=True,
            text=True,
        )
        assert result.returncode == 1
        assert "release binary not found" in result.stderr


if __name__ == "__main__":
    for name in sorted(globals()):
        if name.startswith("test_") and callable(globals()[name]):
            globals()[name]()
    print("release/ops policy and packaging checks passed")
